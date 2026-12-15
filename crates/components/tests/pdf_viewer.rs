//! Behaviour of the PDF viewer on real documents drawn by hayro, driven through the
//! accessibility tree by role and label, with keys and presses as a reader would. The engine works
//! on its own thread, so the tests step frames until it has answered.

use std::fmt::Write as _;
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::{Key, Modifiers, Role, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    PdfPosition, PdfStatus, PdfViewer, PdfZoom, pdf_zoom_levels, resolve_zoom_levels,
    resolve_zoom_percent, zoom_scale,
};

/// Three pages of 420 by 595 points.
const REPORT: &[u8] = include_bytes!("../../../labs/samples/seasonal-report.pdf");
/// The same report behind the password `orchard`.
const LOCKED: &[u8] = include_bytes!("../../../labs/samples/seasonal-report-locked.pdf");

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
    let mut body = String::from("%PDF-1.4\n");
    let mut offsets = Vec::new();
    for (id, object) in objects.iter().enumerate().skip(1) {
        offsets.push(body.len());
        let _ = write!(body, "{id} 0 obj\n{object}\nendobj\n");
    }
    let xref = body.len();
    let _ = write!(body, "xref\n0 {}\n0000000000 65535 f \n", objects.len());
    for offset in offsets {
        let _ = writeln!(body, "{offset:010} 00000 n ");
    }
    let _ = write!(
        body,
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        objects.len()
    );
    Arc::from(body.into_bytes())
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
    errors: Vec<String>,
    zoom_changes: Vec<(PdfZoom, f64)>,
    page_changes: Vec<usize>,
    position: Option<PdfPosition>,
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
            errors: Vec::new(),
            zoom_changes: Vec::new(),
            page_changes: Vec::new(),
            position: None,
        }
    }
}

fn harness(host: Host, size: egui::Vec2) -> Harness<'static, Host> {
    Harness::builder().with_size(size).build_ui_state(
        |ui, host: &mut Host| {
            let viewer = PdfViewer::new("viewer", host.source.as_ref())
                .label("Report")
                .zoom(&mut host.zoom)
                .default_page(host.default_page);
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
            host.errors.extend(response.error);
            host.zoom_changes.extend(response.zoom_changed);
            host.page_changes.extend(response.page_changed);
            if let Some(position) = response.visible_position {
                host.position = Some(position);
            }
        },
        host,
    )
}

/// Steps frames until `done` holds, as the engine answers from its thread.
fn wait(harness: &mut Harness<'static, Host>, done: impl Fn(&Host) -> bool) {
    let start = Instant::now();
    while !done(harness.state()) {
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "the viewer did not settle"
        );
        std::thread::sleep(Duration::from_millis(5));
        harness.step();
    }
    harness.run_steps(2);
}

fn open(host: Host) -> Harness<'static, Host> {
    let mut harness = harness(host, vec2(800.0, 600.0));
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
    // Fitting the width stays between 50% and 200%.
    let narrow = resolve_zoom_percent(PdfZoom::PageWidth, &levels, page, Some(vec2(100.0, 300.0)));
    assert!((narrow - 50.0).abs() < 1e-9);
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
    assert!(harness.query_by_label("of 3").is_some());
    // The same bytes in a new `Arc` are a new document, which starts at its first page.
    harness.state_mut().controls_page = false;
    harness
        .get_by_role_and_label(Role::Button, "Next page")
        .click();
    harness.run_steps(3);
    assert_eq!(harness.state().page, 1);
    harness.state_mut().source = Some(report());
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
    assert!(
        harness
            .get_by_role_and_label(Role::Button, "Next page")
            .accesskit_node()
            .is_disabled()
    );
    harness.state_mut().source = Some(report());
    wait(&mut harness, |host| host.status == PdfStatus::Open);
    assert!(
        !harness
            .get_by_role_and_label(Role::Button, "Next page")
            .accesskit_node()
            .is_disabled()
    );
}

#[test]
fn rc_pdf_viewer_1_4_reports_a_document_that_does_not_open() {
    let broken: Arc<[u8]> = Arc::from(&b"%PDF-1.4\nnot a document"[..]);
    let mut harness = harness(Host::new(Some(broken)), vec2(800.0, 600.0));
    wait(&mut harness, |host| {
        matches!(host.status, PdfStatus::Failed(_))
    });
    assert_eq!(harness.state().errors.len(), 1);
    assert!(
        harness
            .query_by_label("The document could not be opened.")
            .is_some()
    );
    harness.get_by_label("Retry").click();
    harness.step();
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
    harness.get_by_role_and_label(Role::Button, "Open").click();
    harness.run_steps(2);
    wait(&mut harness, |_| true);
    let start = Instant::now();
    while harness
        .query_by_label("The password is incorrect. Try again.")
        .is_none()
    {
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "no refusal shown"
        );
        std::thread::sleep(Duration::from_millis(5));
        harness.step();
    }
    assert_eq!(harness.state().status, PdfStatus::Locked);
    let field = harness.get_by_role_and_label(Role::PasswordInput, "Password");
    field.click();
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    field.type_text("orchard");
    harness.run_steps(2);
    assert!(
        harness
            .query_by_label("The password is incorrect. Try again.")
            .is_none()
    );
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
    assert!(harness.query_by_label("of 250").is_some());
    // The keys of a reader in the focused pages: End and Home.
    harness
        .get_by_role_and_label(Role::Document, "Report")
        .click();
    harness.run_steps(2);
    harness.key_press(Key::End);
    harness.run_steps(3);
    assert_eq!(harness.state().page, 249);
    harness.key_press(Key::Home);
    harness.run_steps(3);
    assert_eq!(harness.state().page, 0);
}

#[test]
fn rc_pdf_viewer_4_2_4_3_goes_to_pages() {
    let mut harness = open(Host::new(Some(report())));
    assert_eq!(harness.state().page, 0);
    assert!(
        harness
            .get_by_role_and_label(Role::Button, "Previous page")
            .accesskit_node()
            .is_disabled()
    );
    harness
        .get_by_role_and_label(Role::Button, "Next page")
        .click();
    harness.run_steps(3);
    assert_eq!(harness.state().page, 1);
    assert_eq!(harness.state().page_changes.last(), Some(&1));
    let field = harness.get_by_role_and_label(Role::TextInput, "Page");
    field.click();
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    field.type_text("9");
    harness.key_press(Key::Enter);
    harness.run_steps(3);
    // Limited to the document's pages.
    assert_eq!(harness.state().page, 2);
    assert!(
        harness
            .get_by_role_and_label(Role::Button, "Next page")
            .accesskit_node()
            .is_disabled()
    );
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
    harness
        .get_by_role_and_label(Role::Button, "Next page")
        .click();
    harness.run_steps(3);
    harness
        .get_by_role_and_label(Role::Button, "Zoom in")
        .click();
    harness.run_steps(3);
    assert_eq!(harness.state().zoom, PdfZoom::Percent(150.0));
    assert!((harness.state().percent - 150.0).abs() < 1e-9);
    assert_eq!(
        harness.state().zoom_changes.last(),
        Some(&(PdfZoom::Percent(150.0), 150.0))
    );
    // The reader stays on the page they were reading.
    assert_eq!(harness.state().page, 1);
    harness
        .get_by_role_and_label(Role::Document, "Report")
        .click();
    harness.run_steps(2);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Minus);
    harness.run_steps(3);
    assert_eq!(harness.state().zoom, PdfZoom::Percent(125.0));
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Equals);
    harness.run_steps(3);
    assert_eq!(harness.state().zoom, PdfZoom::Percent(150.0));
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Num0);
    harness.run_steps(3);
    assert_eq!(harness.state().zoom, PdfZoom::PageWidth);
    // egui's own interface zoom never saw the keys.
    assert!((harness.ctx.zoom_factor() - 1.0).abs() < f32::EPSILON);
    assert_eq!(harness.state().page, 1);
}

#[test]
fn rc_pdf_viewer_3_2_4_6_fits_the_whole_page_and_pages_by_keys() {
    let mut harness = open(Host::new(Some(report())));
    harness
        .get_by_role_and_label(Role::Button, "Fit whole page")
        .click();
    harness.run_steps(3);
    assert_eq!(harness.state().zoom, PdfZoom::PageFit);
    assert!(harness.state().percent < 100.0);
    harness
        .get_by_role_and_label(Role::Document, "Report")
        .click();
    harness.run_steps(2);
    harness.key_press(Key::PageDown);
    harness.run_steps(3);
    assert_eq!(harness.state().page, 1);
    harness.key_press(Key::PageDown);
    harness.run_steps(3);
    assert_eq!(harness.state().page, 2);
    harness.key_press(Key::PageUp);
    harness.run_steps(3);
    assert_eq!(harness.state().page, 1);
}
