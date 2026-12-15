//! The PDF viewer lab: a short report, a long one, a protected one and documents that do not
//! open.

use std::fmt::Write as _;
use std::sync::Arc;

use egui::Ui;
use rusty_components::{FindBar, PdfMenuTarget, PdfSearchOptions, PdfStatus, PdfViewer, PdfZoom};

use crate::section::{caption, section};

/// The three-page sample report, with an outline, named destinations and a web link.
const REPORT: &[u8] = include_bytes!("../samples/seasonal-report.pdf");
/// The same report behind the password `orchard`.
const LOCKED: &[u8] = include_bytes!("../samples/seasonal-report-locked.pdf");
/// The page of the long sample that alone holds the word `quinceberry`.
const LONG_MARKED_PAGE: usize = 248;

/// What the PDF viewer lab keeps between frames.
#[derive(Debug)]
pub struct PdfState {
    report: Arc<[u8]>,
    long: Arc<[u8]>,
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
}

impl Default for PdfState {
    fn default() -> Self {
        Self {
            report: Arc::from(REPORT),
            long: Arc::from(long_pdf(250)),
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
        "Zoom with the control, the fit buttons, Ctrl and the wheel or Ctrl + and -; page with the buttons, the field, or Home, End and Page Down in the focused pages. Find with the find row or Ctrl + F; drag over the text to select it, Ctrl + C or the context menu copies it.",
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
        "Long report",
        "250 pages: only the pages near the view draw. It opens on page 248.",
        |ui| {
            stage(ui, 520.0, |ui| {
                let response = PdfViewer::new("lab-long", Some(&state.long))
                    .label("Long report")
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
            ui.columns(2, |columns| {
                stage(&mut columns[0], 240.0, |ui| {
                    let source = (!state.pending).then_some(&state.report);
                    let _ = PdfViewer::new("lab-pending", source)
                        .label("Pending report")
                        .default_zoom(PdfZoom::PageFit)
                        .show(ui);
                });
                stage(&mut columns[1], 240.0, |ui| {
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
    let mut objects: Vec<String> = vec![String::new(); 4 + count * 2];
    let kids = (0..count)
        .map(|index| format!("{} 0 R", 4 + index * 2))
        .collect::<Vec<_>>()
        .join(" ");
    "<< /Type /Catalog /Pages 2 0 R >>".clone_into(&mut objects[1]);
    objects[2] = format!("<< /Type /Pages /Kids [{kids}] /Count {count} >>");
    "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
        .clone_into(&mut objects[3]);
    for index in 0..count {
        let id = 4 + index * 2;
        let content = page_content(index + 1, count);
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
    let mut offsets = Vec::with_capacity(objects.len());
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
            let _ = write!(
                results,
                "{}{}. page {}: {}",
                if at == 0 { "" } else { "  ·  " },
                at + 1,
                result.page + 1,
                result.text
            );
        }
        caption(ui, &results);
    });
}
