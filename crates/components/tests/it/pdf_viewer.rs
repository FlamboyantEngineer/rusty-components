//! Behaviour of the PDF viewer on real documents drawn by hayro, driven through the
//! accessibility tree by role and label, with keys and presses as a reader would. The engine works
//! on its own thread, so the tests step frames until it has answered.

use std::fmt::Write as _;
use std::sync::Arc;
use std::time::Duration;

use egui::{Event, Key, Modifiers, PointerButton, Pos2, Role, pos2, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    PdfDocument, PdfDownload, PdfLinkTarget, PdfMenuTarget, PdfOutlineItem, PdfPageSpot,
    PdfPageTextRead, PdfPageViewport, PdfPosition, PdfRevealRect, PdfSearch, PdfSearchOptions,
    PdfSearchStatus, PdfSelection, PdfStatus, PdfViewer, PdfZoom, pdf_zoom_levels,
    resolve_zoom_levels, resolve_zoom_percent, zoom_scale,
};

use super::support::{
    Drive as _, button_event, copied_texts, names_of, opened_links, wheel_event, wheel_turn,
    window_of,
};

use wakes::Wakes;

#[path = "../../src/pdf_viewer/wakes.rs"]
mod wakes;

/// The files a PDF carries (RC-PDF-VIEWER-12), sharing this module's wakes.
#[path = "pdf_attachments.rs"]
mod attachments;

/// Three pages of 420 by 595 points.
const REPORT: &[u8] = include_bytes!("../../../../labs/samples/seasonal-report.pdf");
/// The same report behind the password `orchard`.
const LOCKED: &[u8] = include_bytes!("../../../../labs/samples/seasonal-report-locked.pdf");

/// A text-only PDF of `count` pages of 420 by 595 points.
fn long_pdf(count: usize) -> Arc<[u8]> {
    let mut objects = vec![String::new(); 4 + count * 2];
    let kids = (0..count)
        .map(|index| format!("{} 0 R", 4 + index * 2))
        .collect::<Vec<_>>()
        .join(" ");
    "<< /Type /Catalog /Pages 2 0 R >>".clone_into(&mut objects[1]);
    objects[2] = format!("<< /Type /Pages /Kids [{kids}] /Count {count} >>");
    "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".clone_into(&mut objects[3]);
    for index in 0..count {
        let id = 4 + index * 2;
        let content = format!("BT /F1 18 Tf 48 520 Td (Page {}) Tj ET", index + 1);
        objects[id] = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 420 595] /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>",
            id + 1
        );
        objects[id + 1] = format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        );
    }
    write_pdf(&objects)
}

/// A PDF of the `objects`, numbered from 1 by their place: number 1 is its catalog.
fn write_pdf(objects: &[String]) -> Arc<[u8]> {
    let mut body = String::from("%PDF-1.4\n");
    let mut offsets = Vec::new();
    for (id, object) in objects.iter().enumerate().skip(1) {
        offsets.push(body.len());
        write!(body, "{id} 0 obj\n{object}\nendobj\n").expect("writing to a String cannot fail");
    }
    let xref = body.len();
    write!(body, "xref\n0 {}\n0000000000 65535 f \n", objects.len())
        .expect("writing to a String cannot fail");
    for offset in offsets {
        writeln!(body, "{offset:010} 00000 n ").expect("writing to a String cannot fail");
    }
    write!(
        body,
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        objects.len()
    )
    .expect("writing to a String cannot fail");
    Arc::from(body.into_bytes())
}

/// A one-page PDF whose catalog also holds `entries`, with `extra` objects from number 5.
fn catalog_pdf(entries: &str, extra: impl IntoIterator<Item = String>) -> Arc<[u8]> {
    let mut objects = vec![
        String::new(),
        format!("<< /Type /Catalog /Pages 2 0 R {entries} >>"),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 420 595] /Contents 4 0 R >>".to_owned(),
        "<< /Length 0 >>\nstream\n\nendstream".to_owned(),
    ];
    objects.extend(extra);
    write_pdf(&objects)
}

/// A one-page PDF whose page holds `entries` (its box, resources and annotations) and draws
/// `content`, with `extra` objects from number 5.
fn page_pdf(entries: &str, content: &str, extra: impl IntoIterator<Item = String>) -> Arc<[u8]> {
    let mut objects = vec![
        String::new(),
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        format!("<< /Type /Page /Parent 2 0 R /Contents 4 0 R {entries} >>"),
        format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ),
    ];
    objects.extend(extra);
    write_pdf(&objects)
}

/// The host: the bytes, the caller's zoom and page, and what the viewer reported.
struct Host {
    source: Option<Arc<[u8]>>,
    zoom: PdfZoom,
    page: usize,
    controls_page: bool,
    default_page: usize,
    status: PdfStatus,
    page_count: usize,
    percent: f64,
    drawing: bool,
    missing_maps: Vec<String>,
    errors: Vec<String>,
    page_errors: Vec<(usize, String)>,
    zoom_changes: Vec<(PdfZoom, f64)>,
    page_changes: Vec<usize>,
    position: Option<PdfPosition>,
    /// The caller holds the query, options and match while `controls_search` is set.
    controls_search: bool,
    query: String,
    options: PdfSearchOptions,
    match_index: usize,
    find_controls: bool,
    page_menu: bool,
    search: PdfSearch,
    match_changes: Vec<usize>,
    selection: Option<PdfSelection>,
    selection_changes: usize,
    clicks: Vec<PdfPageSpot>,
    menu_actions: Vec<(String, PdfMenuTarget)>,
    destination: Option<String>,
    reveal: Option<PdfRevealRect>,
    overlay: bool,
    outline: Vec<PdfOutlineItem>,
    followed: Vec<PdfLinkTarget>,
    viewports: Vec<PdfPageViewport>,
    document: Option<PdfDocument>,
    default_sidebar_open: bool,
    /// The host shows something else in the viewer's place.
    hidden: bool,
    /// A dialog with one button lies over the viewer.
    dialog: bool,
    sidebar_open: bool,
    rotation: u16,
    rotations: Vec<u16>,
    downloads: Vec<PdfDownload>,
}

impl Host {
    fn new(source: Option<Arc<[u8]>>) -> Self {
        Self {
            source,
            zoom: PdfZoom::PageWidth,
            page: 0,
            controls_page: true,
            default_page: 0,
            status: PdfStatus::Loading,
            page_count: 0,
            percent: 0.0,
            drawing: false,
            missing_maps: Vec::new(),
            errors: Vec::new(),
            page_errors: Vec::new(),
            zoom_changes: Vec::new(),
            page_changes: Vec::new(),
            position: None,
            controls_search: false,
            query: String::new(),
            options: PdfSearchOptions::default(),
            match_index: 0,
            find_controls: true,
            page_menu: false,
            search: PdfSearch::default(),
            match_changes: Vec::new(),
            selection: None,
            selection_changes: 0,
            clicks: Vec::new(),
            menu_actions: Vec::new(),
            destination: None,
            reveal: None,
            overlay: false,
            outline: Vec::new(),
            followed: Vec::new(),
            viewports: Vec::new(),
            document: None,
            default_sidebar_open: false,
            hidden: false,
            dialog: false,
            sidebar_open: false,
            rotation: 0,
            rotations: Vec::new(),
            downloads: Vec::new(),
        }
    }
}

fn harness(host: Host, size: egui::Vec2) -> Harness<'static, Host> {
    window_of(size, host, |ui, host: &mut Host| {
        if host.hidden {
            return;
        }
        let mut viewer = PdfViewer::new("viewer", host.source.as_ref())
            .label("Report")
            .zoom(&mut host.zoom)
            .default_page(host.default_page)
            .find_controls(host.find_controls)
            .destination(host.destination.as_deref())
            .reveal_rect(host.reveal)
            .default_sidebar_open(host.default_sidebar_open);
        if host.overlay {
            viewer = viewer.page_overlay(|ui, viewport| {
                ui.label(format!("Stamp on page {}", viewport.page + 1));
            });
        }
        if host.controls_search {
            viewer = viewer
                .search_query(&mut host.query)
                .search_options(&mut host.options)
                .match_index(&mut host.match_index);
        }
        if host.page_menu {
            viewer = viewer
                .page_menu(|spot| {
                    vec![("note".to_owned(), format!("Note on page {}", spot.page + 1))]
                })
                .selection_menu(|_| vec![("quote".to_owned(), "Quote".to_owned())]);
        }
        let response = if host.controls_page {
            viewer.page(&mut host.page).show(ui)
        } else {
            let response = viewer.show(ui);
            host.page = response.current_page;
            response
        };
        host.status = response.status;
        host.page_count = response.page_count;
        host.percent = response.zoom_percent;
        host.drawing = response.drawing;
        host.missing_maps = response.missing_character_maps.to_vec();
        host.errors.extend(response.error);
        host.page_errors.extend(response.page_error);
        host.zoom_changes.extend(response.zoom_changed);
        host.page_changes.extend(response.page_changed);
        if let Some(position) = response.visible_position {
            host.position = Some(position);
        }
        host.search = response.search;
        host.match_changes.extend(response.match_changed);
        if response.selection_changed {
            host.selection = response.selection;
            host.selection_changes += 1;
        }
        host.clicks.extend(response.page_click);
        host.menu_actions.extend(response.menu_action);
        host.outline = response.outline.to_vec();
        host.followed.extend(response.link_followed);
        host.viewports = response.page_viewports;
        host.document = response.document;
        host.sidebar_open = response.sidebar_open;
        host.rotation = response.rotation;
        host.rotations.extend(response.rotation_changed);
        host.downloads.extend(response.download);
        if host.dialog {
            egui::Modal::new(egui::Id::unique("dialog")).show(ui.ctx(), |ui| {
                let _agree = ui.button("Agree");
            });
        }
    })
}

/// Steps frames until `done` holds, as the engine answers from its thread.
fn wait(harness: &mut Harness<'static, Host>, done: impl Fn(&Host) -> bool) {
    let wakes = Wakes::of(&harness.ctx);
    harness.step();
    while !done(harness.state()) {
        wakes.next("the viewer did not settle");
        harness.step();
    }
    harness.run_steps(2);
}

fn open(host: Host) -> Harness<'static, Host> {
    open_sized(host, vec2(800.0, 600.0))
}

/// Opens the report wide enough for the whole toolbar, find row included.
fn open_wide(host: Host) -> Harness<'static, Host> {
    open_sized(host, vec2(1100.0, 700.0))
}

fn open_sized(host: Host, size: egui::Vec2) -> Harness<'static, Host> {
    let mut harness = harness(host, size);
    wait(&mut harness, |host| {
        host.status == PdfStatus::Open && !host.drawing
    });
    harness
}

fn report() -> Arc<[u8]> {
    Arc::from(REPORT)
}

#[test]
fn rc_pdf_viewer_3_1_3_7_ladder_and_fits_resolve() {
    let levels = pdf_zoom_levels();
    assert_eq!(levels.len(), 40);
    assert_eq!((levels[0], levels[39]), (25.0, 1000.0));
    assert_eq!(
        resolve_zoom_levels(Some(&[50.0, 100.0, 200.0])),
        [50.0, 100.0, 200.0]
    );
    assert_eq!(resolve_zoom_levels(Some(&[100.0])), levels);
    assert_eq!(resolve_zoom_levels(Some(&[100.0, 50.0])), levels);
    assert_eq!(resolve_zoom_levels(Some(&[0.0, 50.0])), levels);
    let page = Some(vec2(420.0, 595.0));
    // 100% is the printed size: 420 points are 560 screen points wide.
    assert!((zoom_scale(100.0) - 4.0 / 3.0).abs() < 1e-6);
    let width = resolve_zoom_percent(PdfZoom::PageWidth, &levels, page, Some(vec2(560.0, 300.0)));
    assert!((width - 100.0).abs() < 1e-9);
    // Fitting the width shows the whole width, also below the lowest level, at 200% at most.
    let narrow = resolve_zoom_percent(PdfZoom::PageWidth, &levels, page, Some(vec2(100.0, 300.0)));
    assert!((narrow - 100.0 / 5.6).abs() < 1e-3, "{narrow}");
    let wide = resolve_zoom_percent(PdfZoom::PageWidth, &levels, page, Some(vec2(5000.0, 300.0)));
    assert!((wide - 200.0).abs() < 1e-9);
    // Fitting the page takes the tighter side.
    let fit = resolve_zoom_percent(PdfZoom::PageFit, &levels, page, Some(vec2(560.0, 397.0)));
    assert!((fit - 50.0).abs() < 0.1, "{fit}");
    assert!(
        (resolve_zoom_percent(PdfZoom::Percent(5000.0), &levels, page, None) - 1000.0).abs() < 1e-9
    );
}

#[test]
fn rc_pdf_viewer_1_1_2_1_opens_the_document_and_draws_its_pages() {
    let mut harness = open(Host::new(Some(report())));
    assert_eq!(harness.state().page_count, 3);
    assert_eq!(harness.state().errors, Vec::<String>::new());
    let document = harness.get_by_role_and_label(Role::Document, "Report");
    assert!(!document.accesskit_node().is_busy());
    harness.get_by_role_and_label(Role::Toolbar, "Report controls");
    assert!(harness.shows_label("of 3"));
    // The same bytes in a new `Arc`, as read again by the host, are the same document.
    harness.state_mut().controls_page = false;
    harness.click(Role::Button, "Next page").run_steps(3);
    assert_eq!(harness.state().page, 1);
    harness.state_mut().source = Some(report());
    for _ in 0..4 {
        harness.step();
        assert_eq!(harness.state().status, PdfStatus::Open);
        assert_eq!(harness.state().page, 1);
    }
    // Other bytes are a new document, which starts at its first page.
    harness.state_mut().source = Some(other_report());
    wait(&mut harness, |host| {
        host.status == PdfStatus::Open && host.page == 0
    });
    assert_eq!(
        harness.state().position,
        Some(PdfPosition { page: 0, top: 0.0 })
    );
}

#[test]
fn rc_pdf_viewer_1_3_waits_for_bytes_still_coming() {
    let mut harness = harness(Host::new(None), vec2(800.0, 600.0));
    harness.run_steps(4);
    assert_eq!(harness.state().status, PdfStatus::Loading);
    let document = harness.get_by_role_and_label(Role::Document, "Report");
    assert!(document.accesskit_node().is_busy());
    assert!(harness.is_disabled(Role::Button, "Next page"));
    harness.state_mut().source = Some(report());
    wait(&mut harness, |host| host.status == PdfStatus::Open);
    assert!(!harness.is_disabled(Role::Button, "Next page"));
}

#[test]
fn rc_pdf_viewer_1_4_reports_a_document_that_does_not_open() {
    let broken: Arc<[u8]> = Arc::from(&b"%PDF-1.4\nnot a document"[..]);
    let mut harness = harness(Host::new(Some(broken)), vec2(800.0, 600.0));
    wait(&mut harness, |host| {
        matches!(host.status, PdfStatus::Failed(_))
    });
    assert_eq!(harness.state().errors.len(), 1);
    assert!(harness.shows_label("The document could not be opened."));
    harness.click_label("Retry").step();
    assert_eq!(harness.state().status, PdfStatus::Loading);
    wait(&mut harness, |host| {
        matches!(host.status, PdfStatus::Failed(_))
    });
    assert_eq!(harness.state().errors.len(), 2);
}

#[test]
fn rc_pdf_viewer_1_6_asks_for_the_password() {
    let mut harness = harness(Host::new(Some(Arc::from(LOCKED))), vec2(800.0, 600.0));
    wait(&mut harness, |host| host.status == PdfStatus::Locked);
    let field = harness.get_by_role_and_label(Role::PasswordInput, "Password");
    field.click();
    field.type_text("pear");
    harness.run_steps(2);
    harness.click(Role::Button, "Open").run_steps(2);
    wait(&mut harness, |_| true);
    let wakes = Wakes::of(&harness.ctx);
    harness.step();
    while !harness.shows_label("The password is incorrect. Try again.") {
        wakes.next("no refusal shown");
        harness.step();
    }
    assert_eq!(harness.state().status, PdfStatus::Locked);
    let field = harness.get_by_role_and_label(Role::PasswordInput, "Password");
    field.click();
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    field.type_text("orchard");
    harness.run_steps(2);
    assert!(!harness.shows_label("The password is incorrect. Try again."));
    harness.key_press(Key::Enter);
    wait(&mut harness, |host| host.status == PdfStatus::Open);
    assert_eq!(harness.state().page_count, 3);
}

#[test]
fn rc_pdf_viewer_1_7_4_4_opens_a_long_document_at_its_default_page() {
    let mut host = Host::new(Some(long_pdf(250)));
    host.default_page = 247;
    host.controls_page = false;
    let mut harness = open(host);
    assert_eq!(harness.state().page_count, 250);
    assert_eq!(harness.state().page, 247);
    assert_eq!(
        harness.state().position.map(|position| position.page),
        Some(247)
    );
    assert!(harness.shows_label("of 250"));
    // The keys of a reader in the focused pages: End and Home.
    harness.click(Role::Document, "Report").run_steps(2);
    harness.press(Key::End).run_steps(3);
    assert_eq!(harness.state().page, 249);
    harness.press(Key::Home).run_steps(3);
    assert_eq!(harness.state().page, 0);
}

#[test]
fn rc_pdf_viewer_4_2_4_3_goes_to_pages() {
    let mut harness = open(Host::new(Some(report())));
    assert_eq!(harness.state().page, 0);
    assert!(harness.is_disabled(Role::Button, "Previous page"));
    harness.click(Role::Button, "Next page").run_steps(3);
    assert_eq!(harness.state().page, 1);
    assert_eq!(harness.state().page_changes.last(), Some(&1));
    let field = harness.get_by_role_and_label(Role::SpinButton, "Page");
    field.click();
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    field.type_text("9");
    harness.press(Key::Enter).run_steps(3);
    // Limited to the document's pages.
    assert_eq!(harness.state().page, 2);
    assert!(harness.is_disabled(Role::Button, "Next page"));
    // The caller's page goes there.
    harness.state_mut().page = 0;
    harness.run_steps(3);
    assert_eq!(harness.state().page, 0);
    assert_eq!(
        harness.state().position,
        Some(PdfPosition { page: 0, top: 0.0 })
    );
}

#[test]
fn rc_pdf_viewer_3_1_3_3_3_5_zooms_and_keeps_the_place() {
    let mut harness = open(Host::new(Some(report())));
    let fit = harness.state().percent;
    // 800 points less the border and the column's padding fit 420 points just over 130%.
    assert!(fit > 125.0 && fit < 140.0, "{fit}");
    harness.click(Role::Button, "Next page").run_steps(3);
    harness.click(Role::Button, "Zoom in").run_steps(3);
    assert_eq!(harness.state().zoom, PdfZoom::Percent(150.0));
    assert!((harness.state().percent - 150.0).abs() < 1e-9);
    assert_eq!(
        harness.state().zoom_changes.last(),
        Some(&(PdfZoom::Percent(150.0), 150.0))
    );
    // The reader stays on the page they were reading.
    assert_eq!(harness.state().page, 1);
    harness.click(Role::Document, "Report").run_steps(2);
    harness
        .press_with(Modifiers::COMMAND, Key::Minus)
        .run_steps(3);
    assert_eq!(harness.state().zoom, PdfZoom::Percent(125.0));
    harness
        .press_with(Modifiers::COMMAND, Key::Equals)
        .run_steps(3);
    assert_eq!(harness.state().zoom, PdfZoom::Percent(150.0));
    harness
        .press_with(Modifiers::COMMAND, Key::Num0)
        .run_steps(3);
    assert_eq!(harness.state().zoom, PdfZoom::PageWidth);
    // egui's own interface zoom never saw the keys.
    assert!((harness.ctx.zoom_factor() - 1.0).abs() < f32::EPSILON);
    assert_eq!(harness.state().page, 1);
}

#[test]
fn rc_pdf_viewer_3_2_4_6_fits_the_whole_page_and_pages_by_keys() {
    let mut harness = open(Host::new(Some(report())));
    harness.click(Role::Button, "Fit whole page").run_steps(3);
    assert_eq!(harness.state().zoom, PdfZoom::PageFit);
    assert!(harness.state().percent < 100.0);
    harness.click(Role::Document, "Report").run_steps(2);
    harness.press(Key::PageDown).run_steps(3);
    assert_eq!(harness.state().page, 1);
    harness.press(Key::PageDown).run_steps(3);
    assert_eq!(harness.state().page, 2);
    harness.press(Key::PageUp).run_steps(3);
    assert_eq!(harness.state().page, 1);
}

/// Types `text` into the find box, replacing what it holds.
fn find(harness: &mut Harness<'static, Host>, text: &str) {
    harness
        .click(Role::SearchInput, "Find in document")
        .run_steps(2);
    harness.press_with(Modifiers::COMMAND, Key::A).run_steps(1);
    harness
        .type_in(Role::SearchInput, "Find in document", text)
        .run_steps(2);
    wait(harness, |host| {
        !host.search.pending && !host.search.query.trim().is_empty()
    });
}

fn pointer(harness: &Harness<'static, Host>, at: Pos2, button: PointerButton, pressed: bool) {
    harness.event(button_event(at, button, pressed));
}

fn click_at(harness: &mut Harness<'static, Host>, at: Pos2, button: PointerButton) {
    harness.event(Event::PointerMoved(at));
    harness.run_steps(1);
    pointer(harness, at, button, true);
    pointer(harness, at, button, false);
    harness.run_steps(2);
}

fn drag(harness: &mut Harness<'static, Host>, from: Pos2, to: Pos2) {
    harness.event(Event::PointerMoved(from));
    harness.run_steps(1);
    pointer(harness, from, PointerButton::Primary, true);
    harness.run_steps(1);
    for step in 1..=4 {
        let t = step as f32 / 4.0;
        harness.event(Event::PointerMoved(from + (to - from) * t));
        harness.run_steps(1);
    }
    pointer(harness, to, PointerButton::Primary, false);
    harness.run_steps(2);
}

/// Where a point of the first page sits on screen, found by clicking the page once. Waits for the
/// page's text too, which selecting needs and the engine reads after the page may have drawn.
fn on_first_page(harness: &mut Harness<'static, Host>) -> impl Fn(Pos2) -> Pos2 + use<> {
    wait(harness, |host| {
        host.document
            .as_ref()
            .is_some_and(|document| matches!(document.page_text(0), PdfPageTextRead::Ready(_)))
    });
    let document = harness.rect_of(Role::Document, "Report");
    let probe = pos2(document.center().x, document.top() + 120.0);
    click_at(harness, probe, PointerButton::Primary);
    let spot = *harness
        .state()
        .clicks
        .last()
        .expect("the click reports its page spot");
    assert_eq!(spot.page, 0, "the probe lands on the first page");
    move |point: Pos2| probe + (point - spot.point) * spot.scale
}

/// Copies as the platform does on Ctrl or Command + C.
fn copied(harness: &mut Harness<'static, Host>) -> Option<String> {
    harness.event(Event::Copy);
    harness.step();
    copied_texts(harness).into_iter().next()
}

#[test]
fn rc_pdf_viewer_5_1_5_2_5_3_finds_and_steps_through_matches() {
    let mut harness = open_wide(Host::new(Some(report())));
    find(&mut harness, "HARVEST");
    assert_eq!(harness.state().search.status, PdfSearchStatus::Ready);
    assert_eq!(harness.state().search.total, 4);
    assert!(harness.shows_label("1 of 4"));
    harness.press(Key::Enter).run_steps(2);
    harness.press(Key::Enter).run_steps(3);
    assert!(harness.shows_label("3 of 4"));
    // The third match is on the second page, which the view moved to.
    wait(&mut harness, |host| host.page == 1);
    harness
        .press_with(Modifiers::SHIFT, Key::Enter)
        .run_steps(2);
    assert!(harness.shows_label("2 of 4"));
    for _ in 0..3 {
        harness.click(Role::Button, "Next match").run_steps(2);
    }
    assert!(harness.shows_label("1 of 4"));
    assert_eq!(harness.state().match_changes, [0, 1, 2, 1, 2, 3, 0]);
    find(&mut harness, "quince");
    assert!(harness.shows_label("No results"));
    assert_eq!(harness.state().search.total, 0);
}

#[test]
fn rc_pdf_viewer_5_4_5_5_5_6_5_9_5_10_caller_drives_the_find() {
    let mut host = Host::new(Some(report()));
    host.controls_search = true;
    host.find_controls = false;
    "harvest".clone_into(&mut host.query);
    let mut harness = open_wide(host);
    wait(&mut harness, |host| {
        host.search.status == PdfSearchStatus::Ready
    });
    assert_eq!(
        harness
            .query_all_by_role_and_label(Role::SearchInput, "Find in document")
            .count(),
        0
    );
    let search = harness.state().search.clone();
    assert_eq!(search.total, 4);
    assert_eq!(search.current, Some(0));
    assert_eq!(search.results.len(), 4);
    assert!(
        search
            .results
            .iter()
            .all(|result| result.text.eq_ignore_ascii_case("harvest"))
    );
    assert!(
        search
            .results
            .windows(2)
            .all(|pair| pair[0].page <= pair[1].page)
    );
    // The list is written once and shared until the matches change.
    harness.run_steps(2);
    let results = &harness.state().search.results;
    assert!(Arc::ptr_eq(&search.results, results), "the same list");
    // A new index, taken modulo the total, becomes current and comes into view.
    harness.state_mut().match_index = 6;
    harness.run_steps(3);
    assert_eq!(harness.state().search.current, Some(2));
    wait(&mut harness, |host| host.page == 1);
    // A blank query finds nothing and reads idle.
    harness.state_mut().query.clear();
    harness.run_steps(2);
    assert_eq!(harness.state().search.status, PdfSearchStatus::Idle);
    assert_eq!(harness.state().search.total, 0);
}

#[test]
fn rc_pdf_viewer_5_7_options_change_the_matches() {
    let mut host = Host::new(Some(report()));
    host.controls_search = true;
    "HARVEST".clone_into(&mut host.query);
    let mut harness = open_wide(host);
    wait(&mut harness, |host| {
        host.search.status == PdfSearchStatus::Ready
    });
    assert_eq!(harness.state().search.total, 4);
    harness.state_mut().options.match_case = true;
    harness.run_steps(2);
    assert_eq!(harness.state().search.total, 0);
    harness.state_mut().options = PdfSearchOptions {
        whole_words: true,
        ..PdfSearchOptions::default()
    };
    "harv".clone_into(&mut harness.state_mut().query);
    harness.run_steps(2);
    assert_eq!(harness.state().search.total, 0);
    harness.state_mut().options.whole_words = false;
    harness.run_steps(2);
    assert_eq!(harness.state().search.total, 4);
    // The options menu turns them on and off.
    harness.click(Role::Button, "Find options").run_steps(2);
    harness.click_label("Match case").run_steps(2);
    assert!(harness.state().options.match_case);
}

#[test]
fn rc_pdf_viewer_5_8_ctrl_f_focuses_the_find_box() {
    let mut harness = open_wide(Host::new(Some(report())));
    harness.focus(Role::Document, "Report").run_steps(2);
    harness.press_with(Modifiers::COMMAND, Key::F).run_steps(3);
    assert!(harness.has_focus(Role::SearchInput, "Find in document"));
}

#[test]
fn rc_pdf_viewer_11_2_11_3_8_2_selects_copies_and_reports_clicks() {
    let mut harness = open_wide(Host::new(Some(report())));
    let at = on_first_page(&mut harness);
    let click = harness.state().clicks[0];
    assert!(click.point.x > 0.0 && click.point.x < 420.0);
    assert!(click.scale > 0.0);
    // The title's first line, from its start to its end.
    drag(&mut harness, at(pos2(49.0, 69.0)), at(pos2(380.0, 69.0)));
    let selection = harness
        .state()
        .selection
        .clone()
        .expect("a selection is reported");
    assert_eq!(selection.page, 0);
    assert!(selection.text.starts_with("Seasonal"), "{}", selection.text);
    assert!(selection.first_line.top() < 69.0 && selection.first_line.bottom() > 69.0);
    let changes = harness.state().selection_changes;
    let text = copied(&mut harness).expect("Ctrl+C copies the selection");
    assert_eq!(text, selection.text);
    // A click clears the selection, once; the click that ended the drag reported no click.
    assert_eq!(harness.state().clicks.len(), 1);
    click_at(&mut harness, at(pos2(200.0, 150.0)), PointerButton::Primary);
    assert_eq!(harness.state().selection, None);
    assert_eq!(harness.state().selection_changes, changes + 1);
    assert_eq!(harness.state().clicks.len(), 2);
}

#[test]
fn rc_pdf_viewer_8_1_8_3_8_4_context_menu_entries() {
    let mut host = Host::new(Some(report()));
    host.page_menu = true;
    let mut harness = open_wide(host);
    let at = on_first_page(&mut harness);
    click_at(
        &mut harness,
        at(pos2(200.0, 150.0)),
        PointerButton::Secondary,
    );
    harness.click_label("Note on page 1").run_steps(2);
    let (key, target) = harness.state().menu_actions[0].clone();
    assert_eq!(key, "note");
    let PdfMenuTarget::Page(spot) = target else {
        panic!("the page menu reports its page spot");
    };
    assert_eq!(spot.page, 0);
    assert!((spot.point.y - 150.0).abs() < 2.0, "{spot:?}");
    // Over a selection: Copy first, then the caller's entries.
    drag(&mut harness, at(pos2(49.0, 69.0)), at(pos2(380.0, 69.0)));
    click_at(
        &mut harness,
        at(pos2(100.0, 69.0)),
        PointerButton::Secondary,
    );
    assert!(harness.shows_label("Copy"));
    harness.click_label("Quote").run_steps(2);
    let (key, target) = harness.state().menu_actions[1].clone();
    assert_eq!(key, "quote");
    assert!(
        matches!(target, PdfMenuTarget::Selection(selection) if selection.text.starts_with("Seasonal"))
    );
}

fn titles(items: &[PdfOutlineItem]) -> Vec<String> {
    items
        .iter()
        .flat_map(|item| std::iter::once(item.title.clone()).chain(titles(&item.children)))
        .collect()
}

#[test]
fn rc_pdf_viewer_2_4_follows_links() {
    let mut harness = open(Host::new(Some(report())));
    // "See the markets on page 3" goes to the markets destination.
    harness.click(Role::Link, "Page 3");
    wait(&mut harness, |host| host.page == 2);
    assert!(matches!(
        harness.state().followed[..],
        [PdfLinkTarget::Destination(destination)] if destination.page == 2
    ));
    harness.focus(Role::Document, "Report");
    harness.key_press(Key::Home);
    wait(&mut harness, |host| host.page == 0);
    harness
        .get_by_role_and_label(Role::Link, "https://example.com/")
        .hover();
    harness.run_steps(60);
    // Its address shows, as a label of its own.
    assert_eq!(
        harness.query_all_by_label("https://example.com/").count(),
        2
    );
    harness
        .click(Role::Link, "https://example.com/")
        .run_steps(2);
    assert_eq!(
        harness.state().followed[1],
        PdfLinkTarget::Uri("https://example.com/".to_owned())
    );
}

#[test]
fn rc_pdf_viewer_4_5_goes_to_named_destinations() {
    let mut host = Host::new(Some(report()));
    host.destination = Some("varieties".to_owned());
    let mut harness = open(host);
    wait(&mut harness, |host| host.page == 1);
    // A name the document does not define does nothing.
    harness.state_mut().destination = Some("nowhere".to_owned());
    harness.run_steps(3);
    assert_eq!(harness.state().page, 1);
    harness.state_mut().destination = Some("markets".to_owned());
    wait(&mut harness, |host| host.page == 2);
}

#[test]
fn rc_pdf_viewer_7_1_7_2_7_3_overlays_viewports_and_revealed_rectangles() {
    let mut host = Host::new(Some(report()));
    host.overlay = true;
    let mut harness = open(host);
    assert!(harness.shows_label("Stamp on page 1"));
    let first = harness.state().viewports[0];
    assert_eq!(first.page, 0);
    assert!((first.rect.width() / first.scale - 420.0).abs() < 0.5);
    harness.state_mut().reveal = Some(PdfRevealRect {
        page: 1,
        rect: egui::Rect::from_min_size(pos2(48.0, 300.0), vec2(100.0, 20.0)),
    });
    wait(&mut harness, |host| {
        host.position
            .is_some_and(|position| position.page == 1 && (position.top - 300.0).abs() < 12.0)
    });
}

#[test]
fn rc_pdf_viewer_10_3_11_1_reads_the_outline_and_page_text() {
    let mut harness = open(Host::new(Some(report())));
    let found = titles(&harness.state().outline);
    assert!(found.contains(&"Varieties".to_owned()), "{found:?}");
    assert!(found.contains(&"Markets".to_owned()), "{found:?}");
    let document = harness.state().document.clone().expect("an open document");
    assert_eq!(document.page_count(), 3);
    assert_eq!(document.page_text(9), PdfPageTextRead::NoSuchPage);
    let wakes = Wakes::of(&harness.ctx);
    let text = loop {
        if let PdfPageTextRead::Ready(text) = document.page_text(2) {
            break text;
        }
        wakes.next("the page's text was not read");
        harness.step();
    };
    assert!(
        text.contains("Markets") || text.contains("market"),
        "{text}"
    );
    // A new document closes the handle.
    harness.state_mut().source = Some(other_report());
    harness.run_steps(2);
    assert_eq!(document.page_text(0), PdfPageTextRead::Closed);
}

/// Opens the report wide enough for the sidebar beside the whole toolbar.
fn open_with_room(host: Host) -> Harness<'static, Host> {
    open_sized(host, vec2(1200.0, 700.0))
}

fn is_selected(harness: &Harness<'static, Host>, role: Role, label: &str) -> bool {
    harness.is_selected(role, label) == Some(true)
}

#[test]
fn rc_pdf_viewer_10_1_10_3_the_sidebar_opens_on_the_outline() {
    let mut harness = open_with_room(Host::new(Some(report())));
    assert!(!harness.state().sidebar_open);
    assert!(!harness.shows(Role::Tab, "Pages"));
    harness.click(Role::Button, "Sidebar").run_steps(2);
    assert!(harness.state().sidebar_open);
    // A document with an outline opens the sidebar on it.
    assert!(is_selected(&harness, Role::Tab, "Outline"));
    harness.click(Role::TreeItem, "Markets");
    wait(&mut harness, |host| host.page == 2);
    harness.click(Role::Tab, "Pages").run_steps(2);
    assert!(is_selected(&harness, Role::ListBoxOption, "Page 3"));
    assert!(!is_selected(&harness, Role::ListBoxOption, "Page 2"));
    // The list scrolled the reader's page into view; the one above it shows too.
    harness.click(Role::ListBoxOption, "Page 2");
    wait(&mut harness, |host| host.page == 1);
    harness.run_steps(2);
    assert!(is_selected(&harness, Role::ListBoxOption, "Page 2"));
    // Closing the sidebar gives the pages its room back.
    harness.click(Role::Button, "Sidebar").run_steps(2);
    assert!(!harness.state().sidebar_open);
    assert!(!harness.shows(Role::ListBox, "Pages"));
}

#[test]
fn rc_pdf_viewer_10_2_thumbnails_follow_the_arrow_keys() {
    let mut host = Host::new(Some(long_pdf(12)));
    host.default_sidebar_open = true;
    let mut harness = open_with_room(host);
    assert!(harness.state().sidebar_open);
    // Without an outline the sidebar shows the pages alone.
    assert!(!harness.shows(Role::Tab, "Outline"));
    assert!(is_selected(&harness, Role::ListBoxOption, "Page 1"));
    harness.focus(Role::ListBoxOption, "Page 1").run_steps(1);
    harness.key_press(Key::ArrowDown);
    wait(&mut harness, |host| host.page == 1);
    harness.run_steps(2);
    let focused = harness.has_focus(Role::ListBoxOption, "Page 2");
    assert!(focused);
    harness.key_press(Key::End);
    wait(&mut harness, |host| host.page == 11);
    harness.run_steps(2);
    assert!(is_selected(&harness, Role::ListBoxOption, "Page 12"));
    // A document opening deep in shows its page's thumbnail.
    let mut host = Host::new(Some(long_pdf(40)));
    host.default_sidebar_open = true;
    host.default_page = 30;
    host.controls_page = false;
    let mut harness = open_with_room(host);
    harness.run_steps(2);
    assert!(is_selected(&harness, Role::ListBoxOption, "Page 31"));
}

#[test]
fn rc_pdf_viewer_10_4_the_sidebar_resizes_between_its_limits() {
    let mut host = Host::new(Some(report()));
    host.default_sidebar_open = true;
    let mut harness = open_with_room(host);
    let width = |harness: &Harness<'static, Host>| {
        harness
            .get_by_role_and_label(Role::Splitter, "Sidebar")
            .accesskit_node()
            .numeric_value()
            .unwrap_or_default()
    };
    assert!((width(&harness) - 200.0).abs() < 0.5);
    harness.focus(Role::Splitter, "Sidebar").run_steps(1);
    harness.press(Key::ArrowRight).run_steps(2);
    assert!(width(&harness) > 200.0);
    // The keys resize without moving the pages.
    assert_eq!(harness.state().page, 0);
    harness.press(Key::End).run_steps(2);
    assert!((width(&harness) - 480.0).abs() < 0.5);
    harness.press(Key::Home).run_steps(2);
    assert!((width(&harness) - 120.0).abs() < 0.5);
}

fn choose_command(harness: &mut Harness<'static, Host>, command: &str) {
    harness.click(Role::Button, "More options").run_steps(2);
    harness.click_label(command).run_steps(2);
}

#[test]
fn rc_pdf_viewer_9_1_9_2_turns_every_page() {
    let mut harness = open_with_room(Host::new(Some(report())));
    let link = harness.rect_of(Role::Link, "Page 3");
    assert!(link.width() > link.height());
    choose_command(&mut harness, "Rotate clockwise");
    wait(&mut harness, |host| host.rotation == 90 && !host.drawing);
    assert_eq!(harness.state().rotations, [90]);
    // The pages lie on their side, and their links turn with them.
    let page = harness.state().viewports[0];
    assert!(page.rect.width() > page.rect.height());
    assert!((page.rect.width() / page.scale - 595.0).abs() < 0.5);
    let link = harness.rect_of(Role::Link, "Page 3");
    assert!(link.height() > link.width());
    // The find still finds and shows its matches on the turned pages.
    find(&mut harness, "harvest");
    assert_eq!(harness.state().search.total, 4);
    choose_command(&mut harness, "Rotate counterclockwise");
    choose_command(&mut harness, "Rotate counterclockwise");
    wait(&mut harness, |host| host.rotation == 270 && !host.drawing);
    assert_eq!(harness.state().rotations, [90, 0, 270]);
    // A new document opens unturned.
    harness.state_mut().source = Some(other_report());
    wait(&mut harness, |host| {
        host.status == PdfStatus::Open && host.rotation == 0
    });
}

#[test]
fn rc_pdf_viewer_9_4_hands_the_document_over_to_save() {
    let mut harness = open_with_room(Host::new(Some(report())));
    choose_command(&mut harness, "Download");
    let downloads = &harness.state().downloads;
    assert_eq!(downloads.len(), 1);
    assert_eq!(downloads[0].file_name, "Report.pdf");
    assert_eq!(&downloads[0].bytes[..], REPORT);
}

// RC-PDF-VIEWER-2.4: a destination or a tree of names that holds itself ends, and the document
// opens.
#[test]
fn rc_pdf_viewer_2_4_navigation_that_holds_itself_ends() {
    let looped = catalog_pdf(
        "/Dests << /A 5 0 R /B [3 0 R /Fit] >>",
        ["<< /D 5 0 R >>".to_owned()],
    );
    let mut host = Host::new(Some(looped));
    host.destination = Some("A".to_owned());
    assert_eq!(open(host).state().page_count, 1);
    // Each of 30 levels lists the next one ten times: 10^30 nodes to a walk without a bound.
    let levels = (5..35).map(|id| {
        let kids = format!("{} 0 R ", id + 1).repeat(10);
        format!("<< /Kids [{kids}] >>")
    });
    let leaf = "<< /Names [(Seeds) [3 0 R /Fit]] >>".to_owned();
    let tree = catalog_pdf("/Names << /Dests 5 0 R >>", levels.chain([leaf]));
    assert_eq!(open(Host::new(Some(tree))).state().page_count, 1);
}

// RC-PDF-VIEWER-1.8: a viewer shown again after a while keeps its document, place and password.
#[test]
fn rc_pdf_viewer_1_8_returns_where_the_reader_left() {
    let mut harness = harness(Host::new(Some(Arc::from(LOCKED))), vec2(800.0, 600.0));
    wait(&mut harness, |host| host.status == PdfStatus::Locked);
    let field = harness.get_by_role_and_label(Role::PasswordInput, "Password");
    field.click();
    field.type_text("orchard");
    harness.run_steps(2);
    harness.click(Role::Button, "Open");
    wait(&mut harness, |host| {
        host.status == PdfStatus::Open && !host.drawing
    });
    harness.state_mut().page = 2;
    harness.run_steps(3);
    let position = harness.state().position;
    let document = harness.state().document.clone().expect("a document");
    harness.state_mut().hidden = true;
    harness.run_steps(80);
    assert_eq!(document.page_text(0), PdfPageTextRead::Closed);
    harness.state_mut().hidden = false;
    harness.step();
    assert_eq!(harness.state().status, PdfStatus::Open);
    assert_eq!(harness.state().page, 2);
    wait(&mut harness, |host| !host.drawing);
    assert_eq!(harness.state().position, position);
    wait(&mut harness, |_| {
        matches!(document.page_text(0), PdfPageTextRead::Ready(_))
    });
    assert_eq!(harness.state().errors, Vec::<String>::new());
}

// RC-PDF-VIEWER-1.9: an image that says it is far larger than its data fails its page, named in
// the resources, within a form or written in the content.
#[test]
fn rc_pdf_viewer_1_9_refuses_images_of_impossible_size() {
    const HUGE: &str = "/Width 2147483647 /Height 2147483647 /BitsPerComponent 8";
    let image = |entries: &str| {
        format!("<< /Type /XObject /Subtype /Image {entries} /Length 3 >>\nstream\nabc\nendstream")
    };
    let with = |object: &str| {
        format!("/MediaBox [0 0 300 400] /Resources << /XObject << /I {object} >> >>")
    };
    let form = "<< /Type /XObject /Subtype /Form /BBox [0 0 1 1] /Length 5 \
                /Resources << /XObject << /I 6 0 R >> >> >>\nstream\n/I Do\nendstream";
    let inks = "/A ".repeat(32);
    let draw = "300 0 0 400 0 0 cm /I Do";
    let files = [
        page_pdf(
            &with("5 0 R"),
            draw,
            [image(&format!("{HUGE} /ColorSpace /DeviceRGB"))],
        ),
        page_pdf(
            &with("5 0 R"),
            draw,
            [image(&format!("{HUGE} /ImageMask true"))],
        ),
        page_pdf(
            &with("5 0 R"),
            draw,
            [image(&format!(
                "/Width 16000 /Height 16000 /BitsPerComponent 8 \
                 /ColorSpace [/DeviceN [{inks}] /DeviceCMYK 7 0 R]"
            ))],
        ),
        page_pdf(
            &with("5 0 R"),
            draw,
            [
                form.to_owned(),
                image(&format!("{HUGE} /ColorSpace /DeviceGray")),
            ],
        ),
        page_pdf(
            "/MediaBox [0 0 300 400]",
            "300 0 0 400 0 0 cm BI /W 2147483647 /H 2147483647 /BPC 8 /CS /G ID abc EI",
            [],
        ),
    ];
    for (index, file) in files.into_iter().enumerate() {
        let mut harness = open(Host::new(Some(file)));
        wait(&mut harness, |host| !host.drawing);
        assert!(
            harness
                .query_by_label_contains("Page 1 could not be drawn.")
                .is_some(),
            "file {index}"
        );
    }
}

// RC-PDF-VIEWER-2.1: a page longer than the graphics card's largest texture draws at fewer
// pixels.
#[test]
fn rc_pdf_viewer_2_1_a_long_page_fits_the_largest_texture() {
    let mut host = Host::new(Some(page_pdf(
        "/MediaBox [0 0 200 14400]",
        "0 0 9 9 re f",
        [],
    )));
    host.zoom = PdfZoom::Percent(100.0);
    let mut harness = open(host);
    harness.set_pixels_per_point(2.0);
    harness.step();
    wait(&mut harness, |host| !host.drawing);
    let most = harness.ctx.input(|input| input.max_texture_side);
    let manager = harness.ctx.tex_manager();
    let manager = manager.read();
    let page = (manager.allocated())
        .find(|(_, meta)| meta.name.ends_with("-page-0"))
        .map(|(_, meta)| meta.resolution);
    assert_eq!(page.map(|size| size[1]), Some(most));
}

// RC-PDF-VIEWER-2.1, 3.7: a page box or a zoom that is no number never ends the application.
#[test]
fn rc_pdf_viewer_2_1_3_7_sizes_that_are_no_numbers() {
    let far = "9".repeat(39);
    let file = page_pdf(&format!("/MediaBox [-{far} -{far} {far} {far}]"), "", []);
    let harness = open(Host::new(Some(file)));
    assert_eq!(harness.state().status, PdfStatus::Open);
    let mut host = Host::new(Some(report()));
    host.zoom = PdfZoom::Percent(f64::NAN);
    let harness = open(host);
    assert!((harness.state().percent - 100.0).abs() < f64::EPSILON);
    let percent =
        |zoom, levels: &[f64]| resolve_zoom_percent(PdfZoom::Percent(zoom), levels, None, None);
    assert!((percent(75.0, &[200.0, 50.0]) - 75.0).abs() < f64::EPSILON);
    assert!((percent(300.0, &[f64::NAN, 200.0, 50.0]) - 200.0).abs() < f64::EPSILON);
    assert!((percent(f64::NAN, &[50.0, 200.0]) - 100.0).abs() < f64::EPSILON);
}

/// A link annotation to `address`, as a PDF string writes it, over `rect`.
fn link(rect: &str, address: &str) -> String {
    format!(
        "<< /Type /Annot /Subtype /Link /Rect [{rect}] \
         /A << /S /URI /URI ({address}) >> >>"
    )
}

// RC-PDF-VIEWER-2.4: a page naming thousands of links reads a bounded number and draws those in
// view; one whose place is no place is left out.
#[test]
fn rc_pdf_viewer_2_4_bounds_links() {
    let entries = format!(
        "/MediaBox [0 0 300 9000] /Annots [{}]",
        "5 0 R ".repeat(20_000)
    );
    let mut host = Host::new(Some(page_pdf(
        &entries,
        "",
        [link("0 0 50 50", "https://example.com/same")],
    )));
    host.zoom = PdfZoom::Percent(100.0);
    let harness = open(host);
    assert_eq!(harness.query_all_by_role(Role::Link).count(), 2);

    let far = "9".repeat(39);
    let entries = "/MediaBox [0 0 300 300] /Annots [5 0 R 6 0 R]";
    let extra = [
        link(&format!("-{far} 0 {far} 50"), "https://example.com/far"),
        link("0 0 50 50", "https://example.com/near"),
    ];
    let harness = open(Host::new(Some(page_pdf(entries, "", extra))));
    assert!(harness.shows_label("https://example.com/near"));
    assert_eq!(harness.query_all_by_role(Role::Link).count(), 1);
}

// RC-PDF-VIEWER-2.4: an address opens as written, without white space at its ends; a control character
// inside one, a web address without its slashes and a relative address make no link.
#[test]
fn rc_pdf_viewer_2_4_checks_the_addresses_of_links() {
    let addresses = [
        "HTTP://example.com",
        "http:page",
        r" https://example.com/padded\r\n",
        r"https://example.com/a\tb",
        r"https://example.com/\000",
        "page.html",
        "//example.com/page",
        "tel:+15550100",
    ];
    let extra = addresses.iter().zip(0..).map(|(address, row)| {
        let top = 300 - row * 40;
        link(&format!("0 {} 200 {top}", top - 30), address)
    });
    let entries = "/MediaBox [0 0 300 300] /Annots \
        [5 0 R 6 0 R 7 0 R 8 0 R 9 0 R 10 0 R 11 0 R 12 0 R]";
    let mut harness = open(Host::new(Some(page_pdf(entries, "", extra))));
    assert_eq!(harness.query_all_by_role(Role::Link).count(), 2);
    for address in ["HTTP://example.com", "https://example.com/padded"] {
        harness.click(Role::Link, address);
        // The frame that takes the click asks the platform to open the address.
        let opened = (0..4).find_map(|_| {
            harness.step();
            opened_links(&harness).pop()
        });
        assert_eq!(opened, Some((address.to_owned(), true)));
        assert_eq!(
            harness.state().followed.last(),
            Some(&PdfLinkTarget::Uri(address.to_owned()))
        );
    }
}

// RC-PDF-VIEWER-1.9: a file without its pages, such as one cut short, fails to open.
#[test]
fn rc_pdf_viewer_1_9_a_file_without_pages_fails() {
    let file = write_pdf(&[
        String::new(),
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [] /Count 0 >>".to_owned(),
    ]);
    let mut harness = harness(Host::new(Some(file)), vec2(640.0, 480.0));
    wait(&mut harness, |host| host.status != PdfStatus::Loading);
    assert!(matches!(harness.state().status, PdfStatus::Failed(_)));
}

/// A file whose one page holds an image far larger than its data, which fails to draw.
fn failing_page_pdf() -> Arc<[u8]> {
    page_pdf(
        "/MediaBox [0 0 300 400] /Resources << /XObject << /I 5 0 R >> >>",
        "300 0 0 400 0 0 cm /I Do",
        [
            "<< /Type /XObject /Subtype /Image /Width 2147483647 /Height 2147483647 \
          /BitsPerComponent 8 /ColorSpace /DeviceGray /Length 3 >>\nstream\nabc\nendstream"
                .to_owned(),
        ],
    )
}

#[test]
fn rc_pdf_viewer_2_6_a_page_that_fails_offers_retry() {
    let mut harness = open(Host::new(Some(failing_page_pdf())));
    wait(&mut harness, |host| !host.drawing);
    harness.run_steps(4);
    assert!(
        harness
            .query_by_label_contains("Page 1 could not be drawn.")
            .is_some()
    );
    // The failure is reported once, however many frames show it.
    assert_eq!(harness.state().page_errors.len(), 1);
    assert_eq!(
        harness.state().page_errors.first().map(|error| error.0),
        Some(0)
    );
    // The document itself stays open.
    assert_eq!(harness.state().status, PdfStatus::Open);
    harness.click(Role::Button, "Retry");
    wait(&mut harness, |host| host.page_errors.len() == 2);
    assert!(
        harness
            .query_by_label_contains("Page 1 could not be drawn.")
            .is_some()
    );
}

/// A wheel turn with Ctrl or Command over the middle of the viewer.
fn zoom_wheel(harness: &mut Harness<'static, Host>, unit: egui::MouseWheelUnit, delta: f32) {
    harness.event(egui::Event::PointerMoved(egui::pos2(400.0, 350.0)));
    harness.event(wheel_turn(unit, vec2(0.0, delta), Modifiers::COMMAND));
    harness.run_steps(3);
}

#[test]
fn rc_pdf_viewer_3_4_ctrl_and_the_wheel_step_the_zoom() {
    let mut harness = open(Host::new(Some(report())));
    // Point deltas add up into whole 100-point notches: 60 does nothing yet, 120 is one notch up.
    zoom_wheel(&mut harness, egui::MouseWheelUnit::Point, 60.0);
    assert_eq!(harness.state().zoom, PdfZoom::PageWidth);
    zoom_wheel(&mut harness, egui::MouseWheelUnit::Point, 60.0);
    assert_eq!(harness.state().zoom, PdfZoom::Percent(150.0));
    // A line delta steps once per event, down zooming out.
    zoom_wheel(&mut harness, egui::MouseWheelUnit::Line, -3.0);
    assert_eq!(harness.state().zoom, PdfZoom::Percent(125.0));
    // egui's own interface zoom never saw the wheel.
    assert!((harness.ctx.zoom_factor() - 1.0).abs() < f32::EPSILON);
}

#[test]
fn rc_pdf_viewer_6_1_the_controls_are_a_named_toolbar_in_order() {
    let harness = open_wide(Host::new(Some(report())));
    let toolbar = harness.get_by_role_and_label(Role::Toolbar, "Report controls");
    let pages = harness.rect_of(Role::Document, "Report");
    assert!(
        toolbar.rect().bottom() <= pages.top() + 0.5,
        "the controls sit above the pages"
    );
    let left = |role: Role, label: &str| harness.rect_of(role, label).left();
    let order = [
        left(Role::Button, "Sidebar"),
        left(Role::Button, "Zoom in"),
        left(Role::Button, "Fit page width"),
        left(Role::Button, "Previous page"),
        left(Role::SearchInput, "Find in document"),
        left(Role::Button, "More options"),
    ];
    assert!(
        order.array_windows().all(|&[before, after]| before < after),
        "{order:?}"
    );
}

// RC-PDF-VIEWER-6.1, RC-FOCUS-1.6: one Tab enters the controls and the next leaves them.
#[test]
fn rc_pdf_viewer_6_1_the_controls_are_one_tab_stop() {
    let mut harness = open_wide(Host::new(Some(report())));
    let inside = |harness: &Harness<'_, Host>| {
        harness
            .rect_of(Role::Toolbar, "Report controls")
            .contains_rect(
                harness
                    .get_by(|node| node.is_focused() && !node.is_disabled())
                    .rect(),
            )
    };
    harness.focus(Role::Button, "Sidebar").run();
    assert!(inside(&harness));
    harness.press(Key::ArrowRight).run();
    assert!(inside(&harness));
    assert!(!harness.has_focus(Role::Button, "Sidebar"));
    harness.press(Key::Tab).run();
    assert!(!inside(&harness), "Tab leaves the controls");
}

/// Steps `harness` for each repaint asked for at once, until none comes for a while; fails when
/// they never end.
#[track_caller]
fn assert_comes_to_rest(harness: &mut Harness<'static, Host>, what: &str) {
    let wakes = Wakes::of(&harness.ctx);
    harness.step();
    let mut frames = 0;
    while let Ok(delay) = wakes.0.recv_timeout(Duration::from_millis(400)) {
        if delay.is_zero() {
            harness.step();
            frames += 1;
        }
        assert!(frames < 400, "{what}: still drawing after {frames} frames");
    }
}

// RC-PDF-VIEWER-10.2: a thumbnail that fails to draw stays blank paper: it is not asked for again
// every frame, and Retry on its page tries both.
#[test]
fn rc_pdf_viewer_10_2_a_thumbnail_that_fails_is_not_drawn_again_and_again() {
    let mut host = Host::new(Some(failing_page_pdf()));
    host.default_sidebar_open = true;
    let mut harness = open_with_room(host);
    assert!(harness.state().sidebar_open);
    harness.get_by_role_and_label(Role::ListBoxOption, "Page 1");
    assert_comes_to_rest(&mut harness, "a failed thumbnail");
    harness.click(Role::Button, "Retry");
    wait(&mut harness, |host| host.page_errors.len() == 2);
    assert_comes_to_rest(&mut harness, "a failed thumbnail tried again");
}

// RC-PDF-VIEWER-5.10: a find held for a document that is locked or does not open waits without
// drawing, and one over many pages finishes on what the worker answers alone.
#[test]
fn rc_pdf_viewer_5_10_a_find_that_cannot_run_lets_the_viewer_rest() {
    let searched = |source: Arc<[u8]>, query: &str| {
        let mut host = Host::new(Some(source));
        host.controls_search = true;
        query.clone_into(&mut host.query);
        harness(host, vec2(800.0, 600.0))
    };
    let mut locked = searched(Arc::from(LOCKED), "harvest");
    wait(&mut locked, |host| host.status == PdfStatus::Locked);
    assert_comes_to_rest(&mut locked, "a locked document");
    assert_eq!(locked.state().search.status, PdfSearchStatus::Loading);

    let broken: Arc<[u8]> = Arc::from(&b"%PDF-1.4\nnot a document"[..]);
    let mut failed = searched(broken, "harvest");
    wait(&mut failed, |host| {
        matches!(host.status, PdfStatus::Failed(_))
    });
    assert_comes_to_rest(&mut failed, "a document that failed");
    assert_eq!(failed.state().search.status, PdfSearchStatus::Error);

    let mut long = searched(long_pdf(60), "Page");
    wait(&mut long, |host| host.search.total == 60);
    assert_eq!(long.state().search.status, PdfSearchStatus::Ready);
    assert_comes_to_rest(&mut long, "a finished find");
}

// RC-PDF-VIEWER-9.2: a quarter turn swaps a thumbnail's width and height with its page's.
#[test]
fn rc_pdf_viewer_9_2_thumbnails_take_the_shape_of_the_turned_page() {
    let mut host = Host::new(Some(long_pdf(12)));
    host.default_sidebar_open = true;
    host.default_page = 8;
    host.controls_page = false;
    let mut harness = open_with_room(host);
    harness.run_steps(3);
    let option = |harness: &Harness<'static, Host>| {
        let node = harness.get_by_role_and_label(Role::ListBoxOption, "Page 9");
        node.rect()
    };
    let upright = option(&harness);
    choose_command(&mut harness, "Rotate clockwise");
    wait(&mut harness, |host| host.rotation == 90 && !host.drawing);
    harness.run_steps(3);
    let turned = option(&harness);
    assert!((turned.width() - upright.width()).abs() < 0.5);
    // Besides the paper an option has the same 6 px around it and its number under it.
    let paper = upright.width() - 12.0;
    let around = upright.height() - paper * 595.0 / 420.0;
    let height = around + paper * 420.0 / 595.0;
    assert!(
        (turned.height() - height).abs() < 1.0,
        "{turned:?} {upright:?}"
    );
    // The reader's page is still in the list's view.
    let list = harness.rect_of(Role::ListBox, "Pages");
    assert!(
        list.expand(0.5).contains_rect(turned),
        "{turned:?} in {list:?}"
    );
}

// RC-FOCUS-3.1, RC-PDF-VIEWER-11.3: only the primary button selects text; another keeps the
// selection its menu is for.
#[test]
fn rc_pdf_viewer_11_3_only_the_primary_button_selects() {
    let mut harness = open(Host::new(Some(report())));
    let at = on_first_page(&mut harness);
    let (from, to) = (at(pos2(49.0, 69.0)), at(pos2(380.0, 69.0)));
    drag(&mut harness, from, to);
    let selected = harness.state().selection.clone();
    assert!(selected.is_some(), "the primary button selects");
    for button in [PointerButton::Secondary, PointerButton::Middle] {
        harness.event(Event::PointerMoved(from));
        harness.run_steps(1);
        pointer(&harness, from, button, true);
        harness.run_steps(1);
        for step in 1..=3 {
            harness.event(Event::PointerMoved(from + vec2(4.0, 0.0) * step as f32));
            harness.run_steps(1);
        }
        pointer(&harness, from + vec2(12.0, 0.0), button, false);
        harness.run_steps(2);
        assert_eq!(harness.state().selection, selected, "{button:?}");
        assert_eq!(copied(&mut harness), selected.clone().map(|kept| kept.text));
    }
}

// RC-PDF-VIEWER-2.3: the pages scroll in a focusable document named "Document" unless `label`
// names it; a new document starts at its first page.
#[test]
fn rc_pdf_viewer_2_3_the_document_and_a_new_one() {
    struct Plain {
        source: Arc<[u8]>,
        status: PdfStatus,
        page: usize,
    }
    let mut harness = window_of(
        vec2(800.0, 600.0),
        Plain {
            source: long_pdf(4),
            status: PdfStatus::Loading,
            page: 0,
        },
        |ui, plain| {
            let response = PdfViewer::new("plain", Some(&plain.source)).show(ui);
            plain.status = response.status;
            plain.page = response.current_page;
        },
    );
    let wakes = Wakes::of(&harness.ctx);
    harness.step();
    while harness.state().status != PdfStatus::Open {
        wakes.next("the document did not open");
        harness.step();
    }
    harness.run_steps(2);
    let document = harness.get_by_role_and_label(Role::Document, "Document");
    document.focus();
    harness.run_steps(2);
    assert!(harness.has_focus(Role::Document, "Document"), "focusable");
    harness.press(Key::End).run_steps(3);
    assert_eq!(harness.state().page, 3);
    harness.state_mut().source = long_pdf(6);
    harness.state_mut().status = PdfStatus::Loading;
    harness.step();
    while harness.state().status != PdfStatus::Open {
        wakes.next("the new document did not open");
        harness.step();
    }
    harness.run_steps(3);
    assert_eq!(
        harness.state().page,
        0,
        "a new document starts at its first page"
    );

    let labelled = open(Host::new(Some(long_pdf(2))));
    assert!(labelled.shows(Role::Document, "Report"));
    assert!(!labelled.shows(Role::Document, "Document"));
}

/// A one-page PDF with a line in Helvetica and one in a Japanese font whose encoding is the
/// predefined character map `map`.
fn mapped_pdf(map: &str) -> Arc<[u8]> {
    page_pdf(
        "/MediaBox [0 0 420 595] /Resources << /Font << /F1 5 0 R /F2 6 0 R >> >>",
        "BT /F1 18 Tf 48 520 Td (Plain words) Tj ET BT /F2 18 Tf 48 480 Td <65E5672C> Tj ET",
        [
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
            format!(
                "<< /Type /Font /Subtype /Type0 /BaseFont /Garden /Encoding /{map} /DescendantFonts [7 0 R] >>"
            ),
            "<< /Type /Font /Subtype /CIDFontType0 /BaseFont /Garden /CIDSystemInfo << /Registry (Adobe) /Ordering (Japan1) /Supplement 2 >> /FontDescriptor 8 0 R >>".to_owned(),
            "<< /Type /FontDescriptor /FontName /Garden /Flags 4 /FontBBox [0 -200 1000 800] /ItalicAngle 0 /Ascent 800 /Descent -200 /CapHeight 700 /StemV 80 >>".to_owned(),
        ],
    )
}

#[test]
fn rc_pdf_viewer_2_7_says_which_character_map_is_missing() {
    let mut host = Host::new(Some(mapped_pdf("NoSuchMap-H")));
    "plain words".clone_into(&mut host.query);
    host.controls_search = true;
    let mut harness = open_wide(host);
    assert_eq!(harness.state().status, PdfStatus::Open);
    assert_eq!(harness.state().missing_maps, ["NoSuchMap-H"]);
    assert_eq!(harness.state().page_errors, Vec::new());
    harness.run_steps(2);
    assert!(
        harness
            .query_all_by_label_contains("NoSuchMap-H")
            .next()
            .is_some()
    );
    // The rest of the page is read.
    wait(&mut harness, |host| host.search.total == 1);
    harness.click_label("Dismiss").run_steps(3);
    assert!(
        harness
            .query_all_by_label_contains("NoSuchMap-H")
            .next()
            .is_none()
    );
}

// RC-PDF-VIEWER-4.1: the toolbar shows the page filling most of the view in a number field named
// "Page" after a "Page" label, then "of {total}".
#[test]
fn rc_pdf_viewer_4_1_the_page_in_the_toolbar() {
    let mut harness = open(Host::new(Some(long_pdf(5))));
    let field = harness.get_by_role_and_label(Role::SpinButton, "Page");
    assert_eq!(field.accesskit_node().value().as_deref(), Some("1"));
    let field = field.rect();
    let label = crate::drawing::painted_texts(&harness)
        .into_iter()
        .find(|text| text.text == "Page" && text.rect.right() <= field.left() + 1.0);
    assert!(label.is_some(), "a Page label before the field");
    let total = harness.rect_of_label("of 5");
    assert!(total.left() >= field.right() - 1.0, "of 5 after the field");
    harness.state_mut().page = 3;
    harness.run_steps(3);
    assert_eq!(
        harness.value_of(Role::SpinButton, "Page").as_deref(),
        Some("4")
    );
}

// RC-PDF-VIEWER-11.4: the position of the view's top edge is reported when it moves by a hundredth
// of a point or more, not again while it stays.
#[test]
fn rc_pdf_viewer_11_4_reports_the_position_once_it_moves() {
    let mut harness = open(Host::new(Some(long_pdf(5))));
    assert_eq!(
        harness.state().position,
        Some(PdfPosition { page: 0, top: 0.0 })
    );
    harness.state_mut().position = None;
    harness.run_steps(4);
    assert_eq!(
        harness.state().position,
        None,
        "not reported again while it stays"
    );
    harness.state_mut().page = 2;
    harness.run_steps(3);
    assert_eq!(
        harness.state().position,
        Some(PdfPosition { page: 2, top: 0.0 })
    );
}

#[test]
fn rc_pdf_viewer_2_7_rc_features_1_10_the_predefined_maps_come_with_their_feature() {
    let harness = open_wide(Host::new(Some(mapped_pdf("UniJIS-UCS2-H"))));
    let missing = harness.state().missing_maps.clone();
    if cfg!(feature = "pdf-cmaps") {
        assert_eq!(missing, Vec::<String>::new());
    } else {
        assert_eq!(missing, ["UniJIS-UCS2-H"]);
    }
}

#[test]
fn rc_pdf_viewer_4_6_shift_and_space_scroll_back() {
    let mut harness = open(Host::new(Some(report())));
    harness.click(Role::Document, "Report").run_steps(2);
    let top = |harness: &Harness<'static, Host>| {
        let at = harness
            .state()
            .position
            .expect("the viewer tells its place");
        at.page as f32 * 10_000.0 + at.top
    };
    let mut tops = Vec::new();
    for modifiers in [
        Modifiers::NONE,
        Modifiers::NONE,
        Modifiers::SHIFT,
        Modifiers::SHIFT,
    ] {
        harness.press_with(modifiers, Key::Space).run_steps(3);
        tops.push(top(&harness));
    }
    assert!(tops[1] > tops[0], "Space scrolls down: {tops:?}");
    assert!(
        tops[2] < tops[1] && tops[3] < tops[2],
        "Shift+Space scrolls up: {tops:?}"
    );
}

// RC-PDF-VIEWER-3.5, 5.8: a dialog over the viewer is not in it: its keys leave the pages alone and
// the focus stays in it.
#[test]
fn rc_pdf_viewer_3_5_5_8_keys_in_a_dialog_over_the_pages_are_the_dialogs() {
    let mut harness = open_wide(Host::new(Some(report())));
    harness.state_mut().dialog = true;
    harness.run_steps(3);
    harness.focus(Role::Button, "Agree").run_steps(2);
    harness
        .press_with(Modifiers::COMMAND, Key::Equals)
        .run_steps(3);
    assert_eq!(harness.state().zoom, PdfZoom::PageWidth);
    harness.press_with(Modifiers::COMMAND, Key::F).run_steps(3);
    assert!(harness.has_focus(Role::Button, "Agree"));
}

// RC-PDF-VIEWER-2.3, RC-FOCUS-1.5: a link that leaves the view with its page, followed or
// scrolled away, leaves the focus to the document.
#[test]
fn rc_pdf_viewer_2_3_a_link_that_goes_leaves_the_focus_to_the_document() {
    let mut harness = open(Host::new(Some(report())));
    harness.focus(Role::Link, "Page 3");
    harness.key_press(Key::Enter);
    wait(&mut harness, |host| host.page == 2);
    harness.run_steps(4);
    assert!(harness.has_focus(Role::Document, "Report"));

    harness.key_press(Key::Home);
    wait(&mut harness, |host| host.page == 0);
    harness.focus(Role::Link, "Page 3");
    harness.run_steps(2);
    harness.hover_at(pos2(400.0, 300.0));
    for _ in 0..40 {
        harness.event(super::support::wheel_event(vec2(0.0, -100.0)));
        harness.step();
    }
    harness.run_steps(4);
    assert!(!harness.shows(Role::Link, "Page 3"));
    assert!(harness.has_focus(Role::Document, "Report"));
}

// RC-PDF-VIEWER-1.8: a context that is dropped takes the viewer, its worker and its document
// with it.
#[test]
fn rc_pdf_viewer_1_8_a_dropped_context_frees_its_document() {
    let bytes = report();
    let harness = open(Host::new(Some(Arc::clone(&bytes))));
    assert!(Arc::strong_count(&bytes) > 2);
    drop(harness);
    let start = std::time::Instant::now();
    while Arc::strong_count(&bytes) > 1 {
        assert!(
            start.elapsed() < std::time::Duration::from_secs(60),
            "{} hold the document",
            Arc::strong_count(&bytes)
        );
        std::thread::yield_now();
    }
}

// RC-PDF-VIEWER-11.4: a move of less than a hundredth of a point is not reported.
#[test]
fn a_position_moved_by_a_hair_is_not_reported() {
    let mut harness = open(Host::new(Some(long_pdf(5))));
    harness.hover_at(egui::pos2(300.0, 300.0));
    // Past the room over the first page.
    harness.event(super::support::wheel_event(egui::vec2(0.0, -100.0)));
    harness.run_steps(30);
    let before = harness
        .state()
        .position
        .map_or(0.0, |position| position.top);
    assert!(before > 1.0, "{before}");
    harness.state_mut().position = None;
    harness.event(super::support::wheel_event(egui::vec2(0.0, -0.005)));
    harness.run_steps(20);
    assert_eq!(harness.state().position, None);
    harness.event(super::support::wheel_event(egui::vec2(0.0, -0.05)));
    harness.run_steps(20);
    let moved = harness.state().position.map(|position| position.top);
    assert!(moved.is_some_and(|top| top > before), "{moved:?}");
}

// RC-PDF-VIEWER-2.8: each drawn page is a region of the document that tells its text by lines,
// placed on the page, also turned.
#[test]
fn a_page_tells_its_text_by_lines() {
    let mut harness = open_with_room(Host::new(Some(long_pdf(3))));
    let line = |harness: &Harness<'static, Host>| {
        let line = harness
            .query_all_by_role(Role::Label)
            .find(|node| node.accesskit_node().value().as_deref() == Some("Page 1"))?;
        let region = line.accesskit_node().parent()?;
        // Past the scrolled area's own boxes, which say nothing.
        let document = std::iter::successors(
            region.parent(),
            egui_kittest::kittest::AccessKitNode::parent,
        )
        .find(|node| node.role() != Role::GenericContainer)?;
        assert_eq!(region.role(), Role::Region);
        assert_eq!(region.label().as_deref(), Some("Page 1"));
        assert_eq!(document.role(), Role::Document);
        assert_eq!(document.label().as_deref(), Some("Report"));
        let page = harness.rect_of(Role::Region, "Page 1");
        assert!(page.contains_rect(line.rect()), "the line is on its page");
        Some(line.rect())
    };
    let wakes = Wakes::of(&harness.ctx);
    harness.step();
    while line(&harness).is_none() {
        wakes.next("the page's text did not come");
        harness.step();
    }
    let upright = line(&harness).expect("the page's line");
    assert!(upright.width() > upright.height());
    choose_command(&mut harness, "Rotate clockwise");
    wait(&mut harness, |host| host.rotation == 90 && !host.drawing);
    let turned = line(&harness).expect("the turned page's line");
    assert!(turned.height() > turned.width());
}

/// The report with a line of blanks after its end: other bytes that read the same.
fn other_report() -> Arc<[u8]> {
    REPORT.iter().copied().chain(*b"\n").collect()
}

// RC-PDF-VIEWER-6.1, RC-ZOOM-CONTROL-1.13: in a narrow viewer the slider goes first, the commands
// menu stays in sight, and the controls that do not fit scroll by the vertical wheel.
#[test]
fn rc_pdf_viewer_6_1_a_narrow_toolbar_keeps_its_menu() {
    let wide = open_sized(Host::new(Some(report())), vec2(1100.0, 600.0));
    assert_eq!(names_of(&wide, Role::Slider).len(), 1);
    let mut harness = open_sized(Host::new(Some(report())), vec2(180.0, 600.0));
    assert_eq!(names_of(&harness, Role::Slider), Vec::<String>::new());
    let menu = harness.rect_of(Role::Button, "More options");
    assert!(menu.left() >= 0.0 && menu.right() <= 180.0, "{menu:?}");
    let before = harness.rect_of(Role::Button, "Sidebar");
    harness.hover_at(before.center());
    harness.step();
    harness.event(wheel_event(vec2(0.0, -60.0)));
    harness.run_steps(20);
    let after = harness.rect_of(Role::Button, "Sidebar");
    assert!(after.left() < before.left() - 20.0, "{before:?} {after:?}");
    assert_eq!(harness.rect_of(Role::Button, "More options"), menu);
}

// RC-PDF-VIEWER-6.1: in a narrow viewer the find box shrinks, then the zoom goes into the menu and
// the find row to a line of its own, so
// the arrows of pages and matches stay in sight, also while a search reads its count.
#[test]
fn rc_pdf_viewer_6_1_the_arrows_stay_in_sight_in_a_narrow_toolbar() {
    for (width, zoom_shows) in [
        (770.0, true),
        (500.0, false),
        (430.0, false),
        (300.0, false),
    ] {
        let mut harness = open_sized(Host::new(Some(report())), vec2(width, 600.0));
        for query in ["", "orchard"] {
            if !query.is_empty() {
                find(&mut harness, query);
            }
            let menu = harness.rect_of(Role::Button, "More options");
            for label in ["Previous page", "Next page", "Previous match", "Next match"] {
                let arrow = harness.rect_of(Role::Button, label);
                assert!(
                    arrow.left() >= 0.0
                        && arrow.right()
                            <= if arrow.top() > menu.bottom() {
                                width
                            } else {
                                menu.left()
                            },
                    "{label} at {arrow:?} in {width}, {query:?}"
                );
            }
            let find = harness.rect_of(Role::SearchInput, "Find in document");
            assert!(find.width() >= 70.0, "{find:?}");
            assert_eq!(harness.shows(Role::Button, "Zoom in"), zoom_shows);
        }
        if !zoom_shows {
            harness.click(Role::Button, "More options").run_steps(4);
            harness.click_label("Fit whole page").run_steps(4);
            assert_eq!(harness.state().zoom, PdfZoom::PageFit);
            let before = harness.state().percent;
            harness.click(Role::Button, "More options").run_steps(4);
            harness.click_label("Zoom in").run_steps(4);
            assert!(harness.state().percent > before);
        }
    }
}

// RC-PDF-VIEWER-1.6: the password goes into its field without a click first, also after a wrong one.
#[test]
fn rc_pdf_viewer_1_6_the_password_field_takes_the_focus() {
    let mut harness = harness(Host::new(Some(Arc::from(LOCKED))), vec2(800.0, 600.0));
    wait(&mut harness, |host| host.status == PdfStatus::Locked);
    assert!(harness.has_focus(Role::PasswordInput, "Password"));
    harness.event(Event::Text("pear".to_owned()));
    harness.run_steps(2);
    harness.key_press(Key::Enter);
    let wakes = Wakes::of(&harness.ctx);
    harness.step();
    while !harness.shows_label("The password is incorrect. Try again.") {
        wakes.next("no refusal shown");
        harness.step();
    }
    harness.run_steps(2);
    assert!(harness.has_focus(Role::PasswordInput, "Password"));
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    harness.event(Event::Text("orchard".to_owned()));
    harness.run_steps(2);
    harness.key_press(Key::Enter);
    wait(&mut harness, |host| host.status == PdfStatus::Open);
}
