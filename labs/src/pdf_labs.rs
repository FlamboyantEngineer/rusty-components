//! The PDF viewer lab: a short report, a long one, a protected one and documents that do not
//! open.

use std::sync::Arc;

use egui::{Rect, Stroke, StrokeKind, Ui, pos2};
use rusty_components::{
    Button, FindBar, PdfLinkTarget, PdfMenuTarget, PdfOutlineItem, PdfPageTextRead, PdfRevealRect,
    PdfSearchOptions, PdfStatus, PdfViewer, PdfZoom,
};
use rusty_theme::Theme;

use crate::section::{caption, section};

/// The three-page sample report, with an outline, named destinations and a web link.
const REPORT: &[u8] = include_bytes!("../samples/seasonal-report.pdf");
/// The same report behind the password `orchard`.
const LOCKED: &[u8] = include_bytes!("../samples/seasonal-report-locked.pdf");
/// A parts sheet carrying a STEP model, an STL mesh, a drawing, a datasheet and notes, with a
/// fixture mesh pinned to its page.
const PARTS: &[u8] = include_bytes!("../samples/parts-sheet.pdf");
/// The page of the long sample that alone holds the word `quinceberry`.
const LONG_MARKED_PAGE: usize = 248;

/// What the PDF viewer lab keeps between frames.
#[derive(Debug)]
pub struct PdfState {
    report: Arc<[u8]>,
    /// 250 generated pages, once the long document first draws.
    long: Option<Arc<[u8]>>,
    locked: Arc<[u8]>,
    broken: Arc<[u8]>,
    report_page: usize,
    report_zoom: PdfZoom,
    long_event: String,
    pending: bool,
    report_event: String,
    outside_query: String,
    outside_options: PdfSearchOptions,
    outside_index: usize,
    /// The outside find's count, current match and pending state, as the viewer last reported.
    outside_found: (usize, Option<usize>, bool),
    /// The named destination or rectangle the caller asks for this frame.
    going: Going,
    show_note: bool,
    moves_event: String,
    parts: Arc<[u8]>,
    parts_event: String,
}

/// What the links section asks of its viewer for one frame.
#[derive(Debug, Default)]
struct Going {
    destination: Option<&'static str>,
    reveal: Option<PdfRevealRect>,
}

/// The note the overlay draws and the reveal button brings into view, in page points.
const NOTE: Rect = Rect {
    min: pos2(260.0, 520.0),
    max: pos2(400.0, 580.0),
};

impl Default for PdfState {
    fn default() -> Self {
        Self {
            report: Arc::from(REPORT),
            long: None,
            locked: Arc::from(LOCKED),
            broken: Arc::from(&b"%PDF-1.4\nnot a document"[..]),
            report_page: 0,
            report_zoom: PdfZoom::PageWidth,
            long_event: String::new(),
            pending: true,
            report_event: String::new(),
            outside_query: "harvest".to_owned(),
            outside_options: PdfSearchOptions::default(),
            outside_index: 0,
            outside_found: (0, None, false),
            going: Going::default(),
            show_note: true,
            moves_event: String::new(),
            parts: Arc::from(PARTS),
            parts_event: String::new(),
        }
    }
}

/// The viewer at a fixed height in the lab's column.
fn stage(ui: &mut Ui, height: f32, content: impl FnOnce(&mut Ui)) {
    ui.allocate_ui(egui::vec2(ui.available_width(), height), |ui| {
        ui.set_min_height(height);
        content(ui);
    });
}

/// The PDF viewer lab.
pub fn pdf_viewer(ui: &mut Ui, state: &mut PdfState) {
    section(
        ui,
        "Report",
        "Zoom with the control, the fit buttons, Ctrl and the wheel or Ctrl + and -; page with the buttons, the field, or Home, End and Page Down in the focused pages. Find with the find row or Ctrl + F; drag over the text to select it, Ctrl + C or the context menu copies it. The menu at the end turns the pages and hands the document over to save.",
        |ui| {
            stage(ui, 560.0, |ui| {
                let response = PdfViewer::new("lab-report", Some(&state.report))
                    .label("Report")
                    .zoom(&mut state.report_zoom)
                    .page(&mut state.report_page)
                    .selection_menu(|_| vec![("quote".to_owned(), "Quote".to_owned())])
                    .page_menu(|spot| {
                        vec![(
                            "note".to_owned(),
                            format!("Add a note on page {}", spot.page + 1),
                        )]
                    })
                    .show(ui);
                if response.selection_changed {
                    state.report_event = match &response.selection {
                        Some(selection) => format!(
                            "Selected on page {}: \"{}\".",
                            selection.page + 1,
                            selection.text.replace('\n', " ")
                        ),
                        None => "Nothing selected.".to_owned(),
                    };
                }
                if let Some(degrees) = response.rotation_changed {
                    state.report_event = format!("Turned the pages to {degrees}°.");
                }
                if let Some(download) = &response.download {
                    state.report_event = format!(
                        "Download asked: {} ({} bytes) for the host to save.",
                        download.file_name,
                        download.bytes.len()
                    );
                }
                if let Some(spot) = response.page_click {
                    state.report_event = format!(
                        "Clicked page {} at {:.0}, {:.0} pt.",
                        spot.page + 1,
                        spot.point.x,
                        spot.point.y
                    );
                }
                if let Some((key, target)) = response.menu_action {
                    let place = match target {
                        PdfMenuTarget::Selection(selection) => {
                            format!("\"{}\"", selection.text.replace('\n', " "))
                        }
                        PdfMenuTarget::Page(spot) => format!("page {}", spot.page + 1),
                    };
                    state.report_event = format!("Chose {key} for {place}.");
                }
                let zoom = match state.report_zoom {
                    PdfZoom::Percent(_) => "a percentage".to_owned(),
                    PdfZoom::PageWidth => "fit page width".to_owned(),
                    PdfZoom::PageFit => "fit whole page".to_owned(),
                };
                ui.add_space(8.0);
                caption(
                    ui,
                    &format!(
                        "Page {} of {}, zoom {zoom} at {:.0}%.",
                        state.report_page + 1,
                        response.page_count,
                        response.zoom_percent
                    ),
                );
                caption(ui, &state.report_event);
            });
        },
    );
    section(
        ui,
        "Find from outside",
        "The caller draws the find controls outside the viewer and steps through the ordered results; the viewer highlights them and brings each into view.",
        |ui| outside_find(ui, state),
    );
    section(
        ui,
        "Links, destinations and overlays",
        "The report's links go to pages and to a web address; the buttons go to its named destinations and reveal a rectangle; the caller draws a note over page 2. The sidebar opens on the outline.",
        |ui| moves(ui, state),
    );
    section(
        ui,
        "Attached files",
        "The Attachments tab lists the sheet's five files and a sixth pinned to its page. The lab reads the STEP model, meshes and notes. PDFs and pictures open in the viewer. Open the datasheet and choose Download from its menu to see the file the host receives. Back returns to the sheet.",
        |ui| attached_files(ui, state),
    );
    section(
        ui,
        "Long report",
        "250 pages: only the pages near the view draw. It opens on page 248, with the page thumbnails in the sidebar.",
        |ui| {
            stage(ui, 520.0, |ui| {
                let long = state.long.get_or_insert_with(|| Arc::from(long_pdf(250)));
                let response = PdfViewer::new("lab-long", Some(long))
                    .label("Long report")
                    .default_sidebar_open(true)
                    .default_page(LONG_MARKED_PAGE - 1)
                    .default_zoom(PdfZoom::Percent(75.0))
                    .show(ui);
                if let Some(position) = response.visible_position {
                    state.long_event = format!(
                        "Top edge on page {} at {:.0} pt.",
                        position.page + 1,
                        position.top
                    );
                }
                ui.add_space(8.0);
                caption(ui, &state.long_event);
            });
        },
    );
    section(
        ui,
        "Protected",
        "The document asks for its password: orchard.",
        |ui| {
            stage(ui, 420.0, |ui| {
                let response = PdfViewer::new("lab-locked", Some(&state.locked))
                    .label("Protected report")
                    .show(ui);
                ui.add_space(8.0);
                caption(ui, &format!("Status: {}.", describe(&response.status)));
            });
        },
    );
    section(
        ui,
        "Loading and failure",
        "Bytes still coming keep the viewer loading; bytes that are no document show the error with Retry.",
        |ui| {
            ui.checkbox(&mut state.pending, "The bytes are still coming");
            ui.columns_const(|[left, right]| {
                stage(left, 240.0, |ui| {
                    let source = (!state.pending).then_some(&state.report);
                    let _ = PdfViewer::new("lab-pending", source)
                        .label("Pending report")
                        .default_zoom(PdfZoom::PageFit)
                        .show(ui);
                });
                stage(right, 240.0, |ui| {
                    let _ = PdfViewer::new("lab-broken", Some(&state.broken))
                        .label("Broken report")
                        .show(ui);
                });
            });
        },
    );
}

fn describe(status: &PdfStatus) -> &'static str {
    match status {
        PdfStatus::Loading => "loading",
        PdfStatus::Locked => "waiting for the password",
        PdfStatus::Failed(_) => "failed",
        PdfStatus::Open => "open",
    }
}

fn escape(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('(', "\\(")
        .replace(')', "\\)")
}

fn page_content(number: usize, count: usize) -> String {
    let lines = [
        format!("Long Report, page {number}"),
        format!(
            "Section {}: rows {} to {}.",
            number.div_ceil(10),
            number * 10 - 9,
            number * 10
        ),
        if number == LONG_MARKED_PAGE {
            "The quinceberry harvest closes the report.".to_owned()
        } else {
            "Orchard rows were walked and counted.".to_owned()
        },
        format!("Page {number} of {count}"),
    ];
    lines
        .iter()
        .enumerate()
        .map(|(index, line)| {
            format!(
                "BT /F1 {} Tf 48 {} Td ({}) Tj ET",
                if index == 0 { 18 } else { 12 },
                520 - index * 28,
                escape(line)
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// A text-only PDF of `count` pages, each 420 by 595 points, built here so the lab keeps no
/// large file (ui-components' `createLongPdf`).
pub fn long_pdf(count: usize) -> Vec<u8> {
    let kids = (0..count)
        .map(|index| format!("{} 0 R", 4 + index * 2))
        .collect::<Vec<_>>()
        .join(" ");
    let mut objects: Vec<String> = Vec::with_capacity(4 + count * 2);
    objects.push(String::new());
    objects.push("<< /Type /Catalog /Pages 2 0 R >>".to_owned());
    objects.push(format!("<< /Type /Pages /Kids [{kids}] /Count {count} >>"));
    objects.push(
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
            .to_owned(),
    );
    for index in 0..count {
        let id = 4 + index * 2;
        let content = page_content(index + 1, count);
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 420 595] /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>",
            id + 1
        ));
        objects.push(format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ));
    }
    let mut body = String::from("%PDF-1.4\n");
    let mut offsets = Vec::with_capacity(objects.len());
    for (id, object) in objects.iter().enumerate().skip(1) {
        offsets.push(body.len());
        append(&mut body, format_args!("{id} 0 obj\n{object}\nendobj\n"));
    }
    let xref = body.len();
    append(
        &mut body,
        format_args!("xref\n0 {}\n0000000000 65535 f \n", objects.len()),
    );
    for offset in offsets {
        append(&mut body, format_args!("{offset:010} 00000 n \n"));
    }
    append(
        &mut body,
        format_args!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len()
        ),
    );
    body.into_bytes()
}

fn outside_find(ui: &mut Ui, state: &mut PdfState) {
    let total = state.outside_found;
    let blank = state.outside_query.trim().is_empty();
    let bar = FindBar::new(&mut state.outside_query)
        .label("Find everywhere")
        .matches((!blank).then_some(total.0), total.1)
        .pending(total.2 && !blank)
        .id_salt("lab-outside-find")
        .show(ui);
    if total.0 > 0 {
        if bar.next {
            state.outside_index = (state.outside_index + 1) % total.0;
        }
        if bar.previous {
            state.outside_index = (state.outside_index + total.0 - 1) % total.0;
        }
    }
    ui.add_space(8.0);
    stage(ui, 420.0, |ui| {
        let response = PdfViewer::new("lab-outside", Some(&state.report))
            .label("Report found from outside")
            .find_controls(false)
            .search_query(&mut state.outside_query)
            .search_options(&mut state.outside_options)
            .match_index(&mut state.outside_index)
            .show(ui);
        state.outside_found = (
            response.search.total,
            response.search.current,
            response.search.pending,
        );
        ui.add_space(8.0);
        let mut results = String::new();
        for (at, result) in response.search.results.iter().enumerate().take(6) {
            append(
                &mut results,
                format_args!(
                    "{}{}. page {}: {}",
                    if at == 0 { "" } else { "  ·  " },
                    at + 1,
                    result.page + 1,
                    result.text
                ),
            );
        }
        caption(ui, &results);
    });
}

fn moves(ui: &mut Ui, state: &mut PdfState) {
    ui.horizontal(|ui| {
        if ui.add(Button::new("Varieties")).clicked() {
            state.going.destination = Some("varieties");
        }
        if ui.add(Button::new("Markets")).clicked() {
            state.going.destination = Some("markets");
        }
        if ui.add(Button::new("Reveal the note")).clicked() {
            state.going.reveal = Some(PdfRevealRect {
                page: 1,
                rect: NOTE,
            });
        }
        ui.checkbox(&mut state.show_note, "Draw the note");
    });
    ui.add_space(8.0);
    let show_note = state.show_note;
    let (fill, edge, radius) = {
        let theme = Theme::of(ui);
        (
            theme.tokens.highlight.color(),
            theme.tokens.accent.color(),
            theme.tokens.radius_sm,
        )
    };
    stage(ui, 460.0, |ui| {
        let mut viewer = PdfViewer::new("lab-moves", Some(&state.report))
            .label("Report with links")
            .default_sidebar_open(true)
            .destination(state.going.destination)
            .reveal_rect(state.going.reveal);
        if show_note {
            viewer = viewer.page_overlay(move |ui, viewport| {
                if viewport.page == 1 {
                    let rect = viewport.rect_to_screen(NOTE);
                    let painter = ui.painter();
                    painter.rect_filled(rect, radius, fill);
                    painter.rect_stroke(rect, radius, Stroke::new(1.0, edge), StrokeKind::Inside);
                }
            });
        }
        let response = viewer.show(ui);
        state.going = Going::default();
        if let Some(target) = &response.link_followed {
            state.moves_event = match target {
                PdfLinkTarget::Uri(address) => format!("Opened {address}."),
                PdfLinkTarget::Destination(place) => {
                    format!("Went to page {}.", place.page + 1)
                }
                PdfLinkTarget::Page(action) => format!("Went to the {action:?} page."),
            };
        }
        ui.add_space(8.0);
        caption(
            ui,
            &format!("Outline: {}.", outline_titles(&response.outline)),
        );
        let first_line = response
            .document
            .map(|document| match document.page_text(0) {
                PdfPageTextRead::Ready(text) => text.lines().next().unwrap_or_default().to_owned(),
                PdfPageTextRead::Pending => "reading".to_owned(),
                PdfPageTextRead::NoSuchPage | PdfPageTextRead::Failed | PdfPageTextRead::Closed => {
                    "unavailable".to_owned()
                }
            });
        caption(
            ui,
            &format!(
                "First line of page 1: {}.",
                first_line.as_deref().unwrap_or("not open")
            ),
        );
        caption(ui, &state.moves_event);
    });
}

fn outline_titles(items: &[PdfOutlineItem]) -> String {
    items
        .iter()
        .map(|item| {
            if item.children.is_empty() {
                item.title.clone()
            } else {
                format!("{} ({})", item.title, outline_titles(&item.children))
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Appends formatted text to `out`. Writing to a `String` cannot fail: its `fmt::Write`
/// implementation always answers `Ok`.
fn append(out: &mut String, args: std::fmt::Arguments<'_>) {
    #[expect(
        clippy::let_underscore_must_use,
        reason = "String's fmt::Write never returns an error"
    )]
    let _ = std::fmt::Write::write_fmt(out, args);
}

/// The parts sheet, its files opened by the lab's stand-in reader.
fn attached_files(ui: &mut Ui, state: &mut PdfState) {
    rusty_components::install_picture_loader(ui.ctx());
    stage(ui, 560.0, |ui| {
        let response = PdfViewer::new("lab-parts", Some(&state.parts))
            .label("Parts sheet")
            .default_sidebar_open(true)
            .attachment_reader(crate::pdf_attachment_host::read_lab_attachment)
            .show(ui);
        if let Some(saved) = response.save_attachment {
            state.parts_event = format!(
                "Save {} ({}, {} bytes).",
                saved.attachment.name,
                saved.attachment.media_type,
                saved.bytes.len()
            );
        }
        if let Some((file, reason)) = response.attachment_error {
            state.parts_event = format!("{} could not be read: {reason}.", file.name);
        }
        ui.add_space(8.0);
        caption(ui, &state.parts_event);
    });
}
