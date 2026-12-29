//! The files a PDF carries: read when it opens, listed in the sidebar's Attachments tab, pinned
//! over the pages and opened in place of them, driven by role and label as a reader would
//! (RC-PDF-VIEWER-12).

use std::sync::Arc;

use egui::{Role, vec2};
use egui_kittest::Harness;
use rusty_components::{PdfAttachment, PdfAttachmentFile, PdfAttachmentKind, PdfStatus, PdfViewer};

use super::super::support::Drive as _;
use super::wakes::Wakes;

/// A parts sheet of one page that carries a STEP model, an STL mesh, a PNG drawing, a two-page
/// PDF datasheet and a text file, and pins a second mesh, `fixture.stl`, to its page.
const PARTS: &[u8] = include_bytes!("../../../../labs/samples/parts-sheet.pdf");

/// The host: what the viewer reported, and the files its reader drew.
struct Host {
    source: Arc<[u8]>,
    hidden: bool,
    query: String,
    matches: usize,
    sidebar: bool,
    reads: bool,
    status: PdfStatus,
    attachments: Arc<[PdfAttachment]>,
    shown: Option<PdfAttachment>,
    drawn: Vec<(String, usize)>,
    saved: Vec<PdfAttachmentFile>,
    errors: Vec<(PdfAttachment, String)>,
}

impl Host {
    fn new() -> Self {
        Self {
            source: Arc::from(PARTS),
            hidden: false,
            query: String::new(),
            matches: 0,
            sidebar: true,
            reads: true,
            status: PdfStatus::Loading,
            attachments: Arc::from([]),
            shown: None,
            drawn: Vec::new(),
            saved: Vec::new(),
            errors: Vec::new(),
        }
    }
}

fn harness(host: Host) -> Harness<'static, Host> {
    let mut harness = Harness::builder()
        .with_size(vec2(1200.0, 760.0))
        .build_ui_state(
            |ui, host: &mut Host| {
                if host.hidden {
                    return;
                }
                let source = Arc::clone(&host.source);
                let reads = host.reads;
                let mut drawn = Vec::new();
                let mut viewer = PdfViewer::new("parts", Some(&source))
                    .label("Parts sheet")
                    .search_query(&mut host.query)
                    .default_sidebar_open(host.sidebar);
                if reads {
                    // The host's reader draws meshes and leaves every other file to the viewer.
                    viewer = viewer.attachment_reader(|ui, file| {
                        if file.attachment.media_type != "model/stl" {
                            return false;
                        }
                        ui.label(format!(
                            "Mesh {} of {} bytes",
                            file.attachment.name,
                            file.bytes.len()
                        ));
                        drawn.push((file.attachment.name.clone(), file.bytes.len()));
                        true
                    });
                }
                let response = viewer.show(ui);
                host.status = response.status;
                host.attachments = response.attachments;
                host.matches = response.search.total;
                host.shown = response.attachment_shown;
                host.drawn.extend(drawn);
                host.saved.extend(response.save_attachment);
                host.errors.extend(response.attachment_error);
            },
            host,
        );
    wait(&mut harness, |host| host.status == PdfStatus::Open);
    harness
}

fn wait(harness: &mut Harness<'static, Host>, done: impl Fn(&Host) -> bool) {
    let wakes = Wakes::of(&harness.ctx);
    harness.step();
    while !done(harness.state()) {
        wakes.next("the viewer did not settle");
        harness.step();
    }
    harness.run_steps(2);
}

/// Presses the control `role` named `pressed`, then steps until `done` holds: the worker's
/// answers are watched from before the press, so none is missed.
fn press_until(
    harness: &mut Harness<'static, Host>,
    (role, pressed): (Role, &str),
    done: impl Fn(&Harness<'static, Host>) -> bool,
) {
    let wakes = Wakes::of(&harness.ctx);
    harness.click(role, pressed).run_steps(1);
    while !done(harness) {
        wakes.next(pressed);
        harness.step();
    }
    harness.run_steps(1);
}

fn names(attachments: &[PdfAttachment]) -> Vec<(&str, Option<usize>, PdfAttachmentKind)> {
    attachments
        .iter()
        .map(|file| (file.name.as_str(), file.page, file.kind))
        .collect()
}

// RC-PDF-VIEWER-12.1: the catalog's files in order, then the pinned one with its page; a kind
// from each name.
#[test]
fn rc_pdf_viewer_12_1_reads_the_files_a_document_carries() {
    let harness = harness(Host::new());
    assert_eq!(
        names(&harness.state().attachments),
        [
            ("bracket.step", None, PdfAttachmentKind::Model),
            ("bracket.stl", None, PdfAttachmentKind::Model),
            ("drawing.png", None, PdfAttachmentKind::Image),
            ("datasheet.pdf", None, PdfAttachmentKind::Pdf),
            ("notes.txt", None, PdfAttachmentKind::File),
            ("fixture.stl", Some(0), PdfAttachmentKind::Model),
        ]
    );
    let step = &harness.state().attachments[0];
    assert_eq!(step.media_type, "model/step");
    assert_eq!(step.description, "Bracket, STEP AP214");
}

// RC-PDF-VIEWER-12.2, 12.4: the Attachments tab lists the files; a model opens in the caller's
// reader in place of the pages, and Back brings the pages and focus back.
#[test]
fn rc_pdf_viewer_12_2_12_4_opens_a_model_in_the_callers_reader() {
    let mut harness = harness(Host::new());
    harness.click(Role::Tab, "Attachments").run_steps(2);
    assert!(harness.shows(Role::Button, "Download bracket.stl"));
    press_until(
        &mut harness,
        (Role::Button, "bracket.stl, Bracket mesh for printing"),
        |harness| harness.shows_label("Mesh bracket.stl of 2167 bytes"),
    );
    assert_eq!(
        harness
            .state()
            .shown
            .as_ref()
            .map(|file| file.name.as_str()),
        Some("bracket.stl")
    );
    assert!(harness.has_focus(Role::Button, "Back to Parts sheet"));
    // The toolbar and the pages give way to the file.
    assert!(!harness.shows(Role::Button, "Sidebar"));
    harness
        .click(Role::Button, "Back to Parts sheet")
        .run_steps(3);
    assert_eq!(harness.state().shown, None);
    assert!(harness.shows(Role::Button, "Sidebar"));
    assert!(harness.has_focus(Role::Button, "bracket.stl, Bracket mesh for printing"));
}

// RC-PDF-VIEWER-12.4: a file the caller's reader leaves shows that it cannot be shown here.
#[test]
fn rc_pdf_viewer_12_4_a_file_the_reader_leaves_says_so() {
    let mut harness = harness(Host::new());
    harness.click(Role::Tab, "Attachments").run_steps(2);
    press_until(
        &mut harness,
        (Role::Button, "bracket.step, Bracket, STEP AP214"),
        |harness| harness.shows_label("bracket.step can't be shown here."),
    );
    assert_eq!(harness.state().drawn, []);
}

// RC-PDF-VIEWER-12.4: without a reader, a file the viewer does not open says it cannot be shown.
#[test]
fn rc_pdf_viewer_12_4_without_a_reader() {
    let mut host = Host::new();
    host.reads = false;
    let mut harness = harness(host);
    harness.click(Role::Tab, "Attachments").run_steps(2);
    press_until(&mut harness, (Role::Button, "notes.txt"), |harness| {
        harness.shows_label("notes.txt can't be shown here.")
    });
    assert_eq!(
        harness.state().shown.as_ref().map(|file| file.kind),
        Some(PdfAttachmentKind::File)
    );
}

// RC-PDF-VIEWER-12.4: an attached PDF opens in a viewer of its own, with its own pages.
#[test]
fn rc_pdf_viewer_12_4_an_attached_pdf_opens_nested() {
    let mut harness = harness(Host::new());
    harness.click(Role::Tab, "Attachments").run_steps(2);
    press_until(
        &mut harness,
        (Role::Button, "datasheet.pdf, Two-page datasheet"),
        |harness| {
            harness.shows(Role::Toolbar, "datasheet.pdf controls")
                && harness.shows(Role::Region, "Page 1")
        },
    );
    assert!(harness.shows_label("of 2"));
}

// RC-PDF-VIEWER-12.3: the page's pin opens the file it pins.
#[test]
fn rc_pdf_viewer_12_3_the_pin_opens_its_file() {
    let mut host = Host::new();
    host.sidebar = false;
    let mut harness = harness(host);
    press_until(
        &mut harness,
        (Role::Button, "Open attachment fixture.stl"),
        |harness| !harness.state().drawn.is_empty(),
    );
    assert_eq!(harness.state().drawn[0].0, "fixture.stl");
    harness
        .click(Role::Button, "Back to Parts sheet")
        .run_steps(3);
    assert!(harness.has_focus(Role::Button, "Open attachment fixture.stl"));
}

// RC-PDF-VIEWER-12.5: Save hands the file and its bytes to the host, from the list and from the
// file view.
#[test]
fn rc_pdf_viewer_12_5_save_hands_the_file_to_the_host() {
    let mut harness = harness(Host::new());
    harness.click(Role::Tab, "Attachments").run_steps(2);
    press_until(
        &mut harness,
        (Role::Button, "Download notes.txt"),
        |harness| !harness.state().saved.is_empty(),
    );
    let saved = harness.state().saved[0].clone();
    assert_eq!(saved.attachment.name, "notes.txt");
    assert_eq!(&saved.bytes[..], b"Torque the bolts to 9 N m.\n");
    harness
        .click(Role::Button, "drawing.png, Outline drawing")
        .run_steps(2);
    press_until(
        &mut harness,
        (Role::Button, "Download drawing.png"),
        |harness| harness.state().saved.len() == 2,
    );
    assert!(harness.state().saved[1].bytes.starts_with(b"\x89PNG"));
}

// RC-PDF-VIEWER-12.5: the host receives downloads and failed reads inside an attached PDF.
#[test]
fn rc_pdf_viewer_12_5_nested_downloads_and_errors_reach_the_host() {
    let nested = super::catalog_pdf(
        "/Names << /EmbeddedFiles << /Names [
            (broken.txt) << /F (broken.txt) /EF << /F 5 0 R >> >>
            (notes.txt) << /F (notes.txt) /EF << /F 6 0 R >> >>
        ] >> >>",
        [
            "<< /Length 3 /Filter /ASCIIHexDecode >>\nstream\nZZ>\nendstream".to_owned(),
            "<< /Length 8 >>\nstream\nRead me.\nendstream".to_owned(),
        ],
    );
    let mut host = Host::new();
    host.source = super::catalog_pdf(
        "/Names << /EmbeddedFiles << /Names [
            (guide.pdf) << /F (guide.pdf) /EF << /F 5 0 R >> >>
        ] >> >>",
        [format!(
            "<< /Length {} >>\nstream\n{}\nendstream",
            nested.len(),
            str::from_utf8(&nested).expect("the generated PDF is ASCII")
        )],
    );
    let mut harness = harness(host);
    harness.click(Role::Tab, "Attachments").run_steps(2);
    press_until(&mut harness, (Role::Button, "guide.pdf"), |harness| {
        harness.shows(Role::Toolbar, "guide.pdf controls") && harness.shows(Role::Region, "Page 1")
    });
    harness.click(Role::Button, "More options").run_steps(2);
    harness.click_label("Download").run_steps(2);
    assert_eq!(harness.state().saved.len(), 1);
    assert_eq!(harness.state().saved[0].attachment.name, "guide.pdf");
    assert_eq!(harness.state().saved[0].bytes, nested);

    harness.click(Role::Button, "Sidebar").run_steps(2);
    harness.click(Role::Tab, "Attachments").run_steps(2);
    press_until(
        &mut harness,
        (Role::Button, "Download notes.txt"),
        |harness| harness.state().saved.len() == 2,
    );
    assert_eq!(harness.state().saved[1].attachment.name, "notes.txt");
    assert_eq!(&harness.state().saved[1].bytes[..], b"Read me.");
    press_until(
        &mut harness,
        (Role::Button, "Download broken.txt"),
        |harness| !harness.state().errors.is_empty(),
    );
    let state = harness.state();
    assert_eq!(state.saved.len(), 2);
    assert_eq!(state.errors.len(), 1);
    assert_eq!(state.errors[0].0.name, "broken.txt");
    assert_ne!(state.errors[0].1, "");
    assert_eq!(state.shown.as_ref(), Some(&state.saved[0].attachment));
}

// RC-PDF-VIEWER-12.4: an attached picture opens zoomable once the host's image loaders decode it.
#[cfg(feature = "picture-loader")]
#[test]
fn rc_pdf_viewer_12_4_a_picture_opens_zoomable() {
    let mut harness = harness(Host::new());
    rusty_components::install_picture_loader(&harness.ctx);
    harness.click(Role::Tab, "Attachments").run_steps(2);
    press_until(
        &mut harness,
        (Role::Button, "drawing.png, Outline drawing"),
        |harness| harness.shows(Role::Image, "drawing.png"),
    );
    assert!(harness.shows(Role::Button, "Zoom in"));
}

// RC-PDF-VIEWER-12.1: an entry of the catalog's list, or an annotation of the page, that cannot be
// read hides none of the files after it.
#[test]
fn rc_pdf_viewer_12_1_a_damaged_entry_hides_no_other_file() {
    let listed = super::catalog_pdf(
        "/Names << /EmbeddedFiles << /Kids [ null 0 << /Names [
            (broken.txt) null
            (first.txt) << /F (first.txt) /EF << /F 5 0 R >> >>
            (other.txt) 9 0 R
            (last.txt) << /F (last.txt) /EF << /F 6 0 R >> >>
        ] >> ] >> >>",
        [text_stream("First"), text_stream("Last")],
    );
    let pinned = super::page_pdf(
        "/MediaBox [0 0 420 595] /Annots [ null 0
            << /Type /Annot /Subtype /FileAttachment /Rect [340 470 358 494]
               /FS << /F (pinned.txt) /EF << /F 5 0 R >> >> >>
        ]",
        "",
        [text_stream("Pinned")],
    );
    for (source, expected) in [
        (listed, &["first.txt", "last.txt"][..]),
        (pinned, &["pinned.txt"]),
    ] {
        let mut host = Host::new();
        host.source = source;
        let harness = harness(host);
        let names: Vec<&str> = harness
            .state()
            .attachments
            .iter()
            .map(|file| file.name.as_str())
            .collect();
        assert_eq!(names, expected);
    }
}

/// The stream of a file that holds `text`.
fn text_stream(text: &str) -> String {
    format!("<< /Length {} >>\nstream\n{text}\nendstream", text.len())
}

// RC-PDF-VIEWER-1.8, 12.4: a viewer hidden while it shows a file reads the file again when it is
// back, also when the file was still being read.
#[test]
fn rc_pdf_viewer_1_8_a_file_shown_before_the_viewer_was_hidden_opens_again() {
    for arrived in [true, false] {
        let mut harness = harness(Host::new());
        harness.click(Role::Tab, "Attachments").run_steps(2);
        let label = "bracket.stl, Bracket mesh for printing";
        let mesh = "Mesh bracket.stl of 2167 bytes";
        if arrived {
            press_until(&mut harness, (Role::Button, label), |harness| {
                harness.shows_label(mesh)
            });
        } else {
            harness.click(Role::Button, label).step();
        }
        harness.state_mut().hidden = true;
        harness.run_steps(70);
        harness.state_mut().hidden = false;
        harness.state_mut().drawn.clear();
        wait(&mut harness, |host| !host.drawn.is_empty());
        assert!(harness.shows_label(mesh));
    }
}

// RC-PDF-VIEWER-5.1, 12.4: a find the caller drives goes on while a file stands in the pages'
// place.
#[test]
fn rc_pdf_viewer_5_1_the_find_goes_on_behind_a_file() {
    let mut harness = harness(Host::new());
    harness.click(Role::Tab, "Attachments").run_steps(2);
    press_until(
        &mut harness,
        (Role::Button, "bracket.stl, Bracket mesh for printing"),
        |harness| harness.shows_label("Mesh bracket.stl of 2167 bytes"),
    );
    "pin".clone_into(&mut harness.state_mut().query);
    wait(&mut harness, |host| host.matches > 0);
    "no such words".clone_into(&mut harness.state_mut().query);
    wait(&mut harness, |host| host.matches == 0);
    harness.run();
    assert!(harness.shows_label("Mesh bracket.stl of 2167 bytes"));
}

// RC-PDF-VIEWER-12.4: a picture is freed when its file closes.
#[cfg(feature = "picture-loader")]
#[test]
fn rc_pdf_viewer_12_4_a_closed_picture_is_freed() {
    let mut harness = harness(Host::new());
    rusty_components::install_picture_loader(&harness.ctx);
    harness.click(Role::Tab, "Attachments").run_steps(2);
    let held = |harness: &Harness<'static, Host>| -> usize {
        let loaders = harness.ctx.loaders();
        let bytes = loaders.bytes.lock();
        bytes.iter().map(|loader| loader.byte_size()).sum()
    };
    let before = held(&harness);
    press_until(
        &mut harness,
        (Role::Button, "drawing.png, Outline drawing"),
        |harness| harness.shows(Role::Image, "drawing.png"),
    );
    assert!(held(&harness) > before);
    harness
        .click(Role::Button, "Back to Parts sheet")
        .run_steps(3);
    assert_eq!(held(&harness), before);
}
