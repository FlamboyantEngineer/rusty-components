//! Text and comparison labs: code blocks, math, attachments, media, diffs and markdown.

use egui::Ui;
use rusty_components::{
    AttachmentData, AttachmentList, AttachmentParts, AttachmentPartsSize, AttachmentStatus, Button,
    CodeBlock, CodeBlockVariant, CodeLineMark, CompareTreeNode, DocumentBlock, Glyph, Hotspot,
    ImageHotspots, InlineTextDiff, InlineTextDiffView, Markdown, MarkdownBlock, MarkupImagePolicy,
    MathDisplay, MathField, MathPreview, MediaItem, MediaViewer, MergeConflictResolution,
    MergeView, MessageReferenceData, MessageReferenceLink, MessageReferencePresentation,
    MessageToken, RedlineCompare, RedlineCompareLayout, RedlineDecision, RedlineDecisions, Switch,
    TextDiff, TextDiffLayout, TextDiffLine, TokenKind, Tone, TreeCompare, attachment_group,
    inline_text_diff_excerpt, inline_word_diff,
};

use crate::section::{caption, listed, reported, section};

/// What the text samples keep between frames.
#[derive(Debug)]
pub struct TextState {
    applied: Option<String>,
    /// The long sample log, once its lab opened.
    log: Option<String>,
    equation: String,
    inline_math: String,
    math_event: Option<String>,
    composer: Vec<AttachmentData>,
    attachment_event: Option<String>,
    picked_parts: Vec<String>,
    hotspot_zoom: f64,
    hotspot_event: Option<String>,
    viewer_open: bool,
    viewer_selected: String,
    viewer_event: Option<String>,
    diff_split: bool,
    diff_notes: bool,
    diff_current: Option<usize>,
    tree_changes_only: bool,
    merge_show_base: bool,
    merge_resolutions: Vec<MergeConflictResolution>,
    merge_event: Option<String>,
    redline_split: bool,
    redline_decisions: RedlineDecisions,
    redline_event: Option<String>,
    markdown_images: bool,
    markdown_event: Option<String>,
    address_event: Option<String>,
}

impl Default for TextState {
    fn default() -> Self {
        Self {
            applied: None,
            log: None,
            equation: r"\int_0^1 x^2\,dx = \frac{1}{3}".to_owned(),
            inline_math: r"\alpha + \beta".to_owned(),
            math_event: None,
            composer: composer_files(),
            attachment_event: None,
            picked_parts: vec!["sun".to_owned()],
            hotspot_zoom: 100.0,
            hotspot_event: None,
            viewer_open: true,
            viewer_selected: String::new(),
            viewer_event: None,
            diff_split: false,
            diff_notes: true,
            diff_current: None,
            tree_changes_only: false,
            merge_show_base: true,
            merge_resolutions: Vec::new(),
            merge_event: None,
            redline_split: false,
            redline_decisions: RedlineDecisions::new(),
            redline_event: None,
            markdown_images: false,
            markdown_event: None,
            address_event: None,
        }
    }
}

const TYPESCRIPT: &str = r"// Sum the hours logged against each bed.
export function totalHours(entries: Entry[]): Map<string, number> {
  const totals = new Map<string, number>();
  for (const entry of entries) {
    const hours = totals.get(entry.bed) ?? 0;
    totals.set(entry.bed, hours + entry.hours * 1.5);
  }
  return totals;
}
";

const TERMINAL: &str = "$ cargo run --release \\
    --bin harvest
   Compiling harvest v0.1.0
    Finished release in 4.2s
$ ls beds
north.toml  south.toml";

const YAML: &str = "# Planting plan
season: spring
beds:
  - name: north
    rows: 4
    covered: yes
  - name: south
    rows: 6
    covered: no";

const LONG: &str = r"SELECT bed, SUM(hours) AS total FROM entries WHERE season = 'spring' AND logged_at >= '2026-03-01' GROUP BY bed ORDER BY total DESC LIMIT 10;";

/// The lines of a long sample log.
fn long_log() -> String {
    (0..200_000_u32)
        .map(|n| {
            let (bed, weight) = (n * 7 % 24 + 1, n * 13 % 97 + 3);
            let note = if n % 9 == 0 {
                ", the last crates of the row went to the kitchen behind the greenhouse"
            } else {
                ""
            };
            format!("{n:>6}  bed {bed:>2}  picked {weight:>2} kg of beans{note}\n")
        })
        .collect::<Vec<_>>()
        .concat()
}

/// The code block lab.
pub fn code_block(ui: &mut Ui, state: &mut TextState) {
    section(
        ui,
        "Highlighted code",
        "The language picks the highlighting; line numbers stay put while the code scrolls. \
         Apply reports the code to the host.",
        |ui| {
            let response = CodeBlock::new(TYPESCRIPT)
                .id_salt("ts")
                .language("ts")
                .title("hours.ts")
                .line_numbers(true)
                .apply(None)
                .show(ui);
            if response.applied.is_some() {
                state.applied = Some("hours.ts".to_owned());
            }
            caption(
                ui,
                &match &state.applied {
                    Some(name) => format!("Applied {name}."),
                    None => "Nothing applied yet.".to_owned(),
                },
            );
        },
    );
    section(
        ui,
        "Terminal",
        "Commands after the prompt, output muted; Copy takes the commands without their prompts.",
        |ui| {
            let _ = CodeBlock::new(TERMINAL)
                .id_salt("terminal")
                .variant(CodeBlockVariant::Terminal)
                .show(ui);
        },
    );
    section(
        ui,
        "Marked lines, small, with a footer",
        "Added, removed and highlighted lines, numbered from 12.",
        |ui| {
            let _ = CodeBlock::new(YAML)
                .id_salt("yaml")
                .language("yaml")
                .small(true)
                .line_numbers(true)
                .first_line_number(12)
                .mark_line(5, CodeLineMark::Removed)
                .mark_line(6, CodeLineMark::Added)
                .mark_line(2, CodeLineMark::Highlighted)
                .footer("plan.yaml, two beds")
                .show(ui);
        },
    );
    section(
        ui,
        "A text of any length",
        "200,000 lines in a box of their own, of which only those in view are laid out. Drag to select, a double click takes a word; Ctrl+A, Ctrl+C and Ctrl+F select all, copy and find. The second one is bare, for a view with a title of its own.",
        |ui| {
            let log = state.log.get_or_insert_with(long_log);
            let response = CodeBlock::new(log)
                .id_salt("log")
                .title("harvest.log")
                .line_numbers(true)
                .mark_line(3, CodeLineMark::Highlighted)
                .view_height(240.0)
                .allows_search(true)
                .show(ui);
            let selected = response.selection.map_or(0, |range| range.len());
            caption(ui, &format!("{selected} bytes selected."));
            ui.add_space(8.0);
            let _ = CodeBlock::new(log)
                .id_salt("log-bare")
                .title("harvest.log, bare")
                .view_height(120.0)
                .bare(true)
                .show(ui);
        },
    );
    section(
        ui,
        "A long line",
        "Scrolls sideways (Tab to it, then the arrows), or wraps.",
        |ui| {
            let _ = CodeBlock::new(LONG)
                .id_salt("long")
                .language("sql")
                .show(ui);
            ui.add_space(8.0);
            let _ = CodeBlock::new(LONG)
                .id_salt("long-wrapped")
                .language("sql")
                .title("Wrapped")
                .wrap(true)
                .show(ui);
        },
    );
}

const DISPLAY_MATH: &[(&str, &str)] = &[
    (
        "Fractions and roots",
        r"x = \frac{-b \pm \sqrt{b^2 - 4ac}}{2a}",
    ),
    (
        "Sums with limits",
        r"\sum_{i=1}^{n} i^2 = \frac{n(n+1)(2n+1)}{6}",
    ),
    (
        "Integrals",
        r"\int_0^\infty e^{-x^2}\,dx = \frac{\sqrt{\pi}}{2}",
    ),
    (
        "Matrices",
        r"A = \begin{pmatrix} 1 & 2 \\ 3 & 4 \end{pmatrix}, \quad \det A = -2",
    ),
    (
        "Cases",
        r"|x| = \begin{cases} x & x \ge 0 \\ -x & \text{otherwise} \end{cases}",
    ),
    (
        "Accents and roots",
        r"\hat{x} + \vec{v} + \overline{ab} + \sqrt[3]{y}",
    ),
    (
        "An augmented matrix",
        r"\left(\begin{array}{rr|r} 1 & -2 & 3 \\ 0 & 4 & 12 \end{array}\right)",
    ),
    (
        "A ruled array",
        r"\begin{array}{|l|c:c|} \hline n & n^2 & n^3 \\ \hline 2 & 4 & 8 \\ \hdashline 10 & 100 & 1000 \\ \hline \end{array}",
    ),
    (
        "Styled letters",
        r"\mathbf{\Sigma} \boldsymbol{\alpha} + \mathbf{\nabla} \hbar + \mathfrak{C} \in \mathbb{E} \subset \mathbb{R}, \quad \epsilon \phi",
    ),
    (
        "Script, Fraktur and double-struck",
        r"\mathcal{L}(f) \in \mathfrak{g} \otimes \mathbb{C}, \quad \mathbfcal{F} : \mathcal{A} \to \mathbb{N}, \quad \mathbffrak{S}_n",
    ),
    (
        "Bold Greek",
        r"\mathbf{\Sigma} = \boldsymbol{\mu} \boldsymbol{\mu}^T + \boldsymbol{\epsilon}, \quad \mathbf{\nabla} \cdot \boldsymbol{\omega} = 0",
    ),
    (
        "Colors",
        r"\textcolor{red}{a + b} = \textcolor{#2f81f7}{c} \quad \colorbox{yellow}{note}",
    ),
];

/// The math preview lab.
pub fn math_preview(ui: &mut Ui, state: &mut TextState) {
    section(
        ui,
        "Display math",
        "LaTeX typeset to MathML and drawn through the allow-list, centered on its own line.",
        |ui| {
            for (name, source) in DISPLAY_MATH {
                caption(ui, name);
                let _ = MathPreview::new(source)
                    .id_salt(name)
                    .display(MathDisplay::Display)
                    .show(ui);
                ui.add_space(6.0);
            }
        },
    );
    section(
        ui,
        "Inline math",
        "Sits in its line of text; wider than its room, it scrolls sideways (Tab, then arrows).",
        |ui| {
            ui.horizontal(|ui| {
                ui.label("The area is");
                let _ = MathPreview::new(r"\pi r^2").id_salt("area").show(ui);
                ui.label("for a circle of radius");
                let _ = MathPreview::new("r").id_salt("radius").show(ui);
            });
            ui.add_space(6.0);
            ui.scope(|ui| {
                ui.set_max_width(260.0);
                let _ = MathPreview::new(
                    r"f(x) = a_0 + a_1 x + a_2 x^2 + a_3 x^3 + a_4 x^4 + a_5 x^5 + a_6 x^6",
                )
                .id_salt("wide")
                .show(ui);
            });
        },
    );
    section(
        ui,
        "Invalid and too long",
        "Why the source does not typeset, then the source as written.",
        |ui| {
            let _ = MathPreview::new(r"\frac{a}{")
                .id_salt("invalid")
                .display(MathDisplay::Display)
                .show(ui);
            ui.add_space(6.0);
            let _ = MathPreview::new(r"a + b + c + d + e + f")
                .id_salt("too-long")
                .max_length(12)
                .show(ui);
        },
    );
    section(
        ui,
        "Math field",
        "The source editor highlights commands, braces and digits; the preview follows it.",
        |ui| {
            let response = MathField::new("Equation", &mut state.equation)
                .id_salt("equation")
                .display(MathDisplay::Display)
                .description("Display math. Ctrl+Enter submits.")
                .submits(true)
                .show(ui);
            if let Some(source) = response.submitted {
                state.math_event = Some(format!("Submitted {source}"));
            }
            ui.add_space(12.0);
            let response = MathField::new("Inline symbol", &mut state.inline_math)
                .id_salt("inline")
                .submits(true)
                .cancels(true)
                .show(ui);
            if let Some(source) = response.submitted {
                state.math_event = Some(format!("Submitted {source}"));
            }
            if response.cancelled {
                state.math_event = Some("Cancelled".to_owned());
            }
            reported(
                ui,
                state.math_event.as_ref(),
                "Enter submits the inline field; Escape cancels it.",
            );
        },
    );
}

fn file(id: &str, name: &str, media_type: &str, size: u64) -> AttachmentData {
    AttachmentData {
        size: Some(size),
        url: Some(format!("https://example.com/files/{name}")),
        ..AttachmentData::new(id, name, media_type)
    }
}

fn scene(id: &str, name: &str, seed: u32) -> AttachmentData {
    AttachmentData {
        url: Some(format!("lab://scene/{seed}")),
        dimensions: Some(egui::vec2(320.0, 180.0)),
        size: Some(48_200),
        ..AttachmentData::new(id, name, "image/png")
    }
}

fn composer_files() -> Vec<AttachmentData> {
    vec![
        file("plan", "planting-plan.pdf", "application/pdf", 482_000),
        AttachmentData {
            status: Some(AttachmentStatus::Uploading),
            progress: Some(0.4),
            ..file("beds", "beds.zip", "application/zip", 3_400_000)
        },
        AttachmentData {
            error: Some("The server refused the file.".to_owned()),
            ..file("notes", "notes.txt", "text/plain", 2_100)
        },
        scene("photo", "north-bed.png", 2),
    ]
}

/// The attachment lab.
pub fn attachment(ui: &mut Ui, state: &mut TextState) {
    crate::collection_labs::install_lab_images(ui.ctx());
    let schemes = ["lab".to_owned()];
    section(
        ui,
        "Files",
        "Chips with their type glyph, name and size; Download once complete.",
        |ui| {
            let files = [
                file("report", "season-report.pdf", "application/pdf", 1_240_000),
                file(
                    "archive",
                    "photos-2026.tar.gz",
                    "application/gzip",
                    52_000_000,
                ),
                file("data", "harvest.csv", "text/csv", 18_400),
                AttachmentData {
                    status: Some(AttachmentStatus::Uploading),
                    ..file("upload", "soil-survey.xlsx", "", 940_000)
                },
            ];
            let response = AttachmentList::new(&files).id_salt("files").show(ui);
            if let Some(id) = response.downloaded {
                state.attachment_event = Some(format!("Download {id}"));
            }
        },
    );
    section(
        ui,
        "Images",
        "A single image gets a large tile. Several share a row height. Open noon.png to preview a file identified by its extension. A failed image becomes a chip.",
        |ui| {
            let one = [scene("single", "evening-hills.png", 0)];
            let response = AttachmentList::new(&one)
                .id_salt("single")
                .schemes(&schemes)
                .show(ui);
            if let Some(id) = response.previewed {
                state.attachment_event = Some(format!("Preview {id}"));
            }
            ui.add_space(8.0);
            let gallery = [
                scene("a", "morning.png", 1),
                AttachmentData {
                    media_type: "application/octet-stream".to_owned(),
                    ..scene("b", "noon.png", 3)
                },
                scene("c", "dusk.png", 5),
                AttachmentData {
                    url: Some("lab://missing".to_owned()),
                    size: Some(51_000),
                    ..AttachmentData::new("d", "lost-photo.png", "image/png")
                },
            ];
            let response = AttachmentList::new(&gallery)
                .id_salt("gallery")
                .schemes(&schemes)
                .show(ui);
            if let Some(id) = response.previewed {
                state.attachment_event = Some(format!("Preview {id}"));
            }
        },
    );
    section(
        ui,
        "Composer",
        "Upload progress, an error with Retry, and remove buttons that keep focus in place.",
        |ui| {
            let response = AttachmentList::new(&state.composer)
                .id_salt("composer")
                .schemes(&schemes)
                .removes(true)
                .retries(true)
                .show(ui);
            if let Some(id) = response.removed {
                state.composer.retain(|file| file.id != id);
                state.attachment_event = Some(format!("Removed {id}"));
            }
            if let Some(id) = response.retried {
                if let Some(file) = state.composer.iter_mut().find(|file| file.id == id) {
                    file.error = None;
                    file.status = Some(AttachmentStatus::Uploading);
                    file.progress = Some(0.1);
                }
                state.attachment_event = Some(format!("Retry {id}"));
            }
            let files = [
                "Planting plan",
                "Seed list",
                "Soil survey",
                "Rota",
                "Minutes",
            ];
            let files = files.map(|name| {
                file(
                    name,
                    &format!("{name} for the spring.pdf"),
                    "application/pdf",
                    48_000,
                )
            });
            ui.add_space(8.0);
            let _composer = rusty_components::MessageComposer::new("attachment-row")
                .placeholder("Five files share one row")
                .width(480.0)
                .attachments(|ui| {
                    let _ = AttachmentList::new(&files).removes(true).show(ui);
                })
                .show(ui);
            ui.add_space(8.0);
            if ui.button("Reset").clicked() {
                state.composer = composer_files();
            }
            reported(
                ui,
                state.attachment_event.as_ref(),
                "Press a control to see what it reports.",
            );
        },
    );
    section(
        ui,
        "Composed parts",
        "Media beside a title and description, at three sizes, vertical, and failed.",
        |ui| {
            attachment_group(ui, "parts", |ui| {
                for (size, name) in [
                    (AttachmentPartsSize::Md, "md"),
                    (AttachmentPartsSize::Sm, "sm"),
                    (AttachmentPartsSize::Xs, "xs"),
                ] {
                    let _ = AttachmentParts::new(format!("budget-{name}.pdf"))
                        .description("220 KB")
                        .glyph(Glyph::DocumentPdf)
                        .size(size)
                        .action(Glyph::XMark, "Remove")
                        .show(ui);
                }
            });
            ui.add_space(8.0);
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| {
                let _ = AttachmentParts::new("hills.png")
                    .description("48 KB")
                    .image("lab://scene/4")
                    .vertical(true)
                    .show(ui);
                let _ = AttachmentParts::new("draft.docx")
                    .description("Upload failed")
                    .glyph(Glyph::Document)
                    .status(AttachmentStatus::Error)
                    .action(Glyph::ArrowPath, "Retry")
                    .show(ui);
            });
        },
    );
}

/// The landscape's parts, as hotspots: toggles the reader picks, a locked one and an advisory one.
fn landscape_parts(picked: &[String]) -> Vec<Hotspot> {
    let pick = |id: &str| picked.iter().any(|p| p == id);
    vec![
        Hotspot::new("sky", "Sky", [4.0, 6.0, 40.0, 30.0])
            .pressed(pick("sky"))
            .tone(Tone::Info)
            .message("Clear"),
        Hotspot::new("sun", "Sun", [62.0, 14.0, 20.0, 34.0]).pressed(pick("sun")),
        Hotspot::new("west-hill", "West hill", [2.0, 58.0, 42.0, 38.0]).pressed(pick("west-hill")),
        Hotspot::new("east-hill", "East hill", [56.0, 62.0, 40.0, 34.0])
            .disabled(true)
            .tone(Tone::Warning)
            .message("Closed for planting"),
    ]
}

/// Image hotspots: toggles over an image, zoom by the control, keys and wheel, and a failure.
pub fn image_hotspots(ui: &mut Ui, state: &mut TextState) {
    crate::collection_labs::install_lab_images(ui.ctx());
    let natural = egui::vec2(320.0, 180.0);
    section(
        ui,
        "Parts of a picture",
        "Press a part to pick it; the east hill is locked. Zoom with the control, + and -, or the wheel.",
        |ui| {
            let parts = landscape_parts(&state.picked_parts);
            let response = ImageHotspots::new(
                "lab://landscape",
                "Hills under an evening sun",
                natural,
                &parts,
            )
            .label("Landscape")
            .zoom(&mut state.hotspot_zoom)
            .show_zoom_reset(true)
            .zooms_on_wheel(true)
            .id_salt("parts")
            .show(ui);
            if let Some(id) = response.action {
                if let Some(at) = state.picked_parts.iter().position(|p| *p == id) {
                    state.picked_parts.remove(at);
                } else {
                    state.picked_parts.push(id.clone());
                }
                state.hotspot_event = Some(format!("Pressed {id}"));
            }
            let picked = listed(&state.picked_parts, "nothing");
            caption(
                ui,
                &format!(
                    "Zoom {}%. Picked: {picked}. {}",
                    state.hotspot_zoom,
                    state
                        .hotspot_event
                        .as_deref()
                        .unwrap_or("Press a part to see what it reports.")
                ),
            );
        },
    );
    section(
        ui,
        "Failed image",
        "The hotspots stay where the image would be, under an alert.",
        |ui| {
            let parts = [Hotspot::new("door", "Door", [40.0, 50.0, 20.0, 45.0])];
            ImageHotspots::new("lab://missing", "A barn at dawn", natural, &parts)
                .label("Barn")
                .height(220.0)
                .id_salt("failed")
                .show(ui);
        },
    );
}

/// The media viewer's set: four pictures, a document the lab renders and a picture that fails.
fn viewer_items() -> Vec<MediaItem> {
    let scene = |n: u32, name: &str, caption: &str| {
        MediaItem::new(format!("scene-{n}"), name, format!("lab://scene/{n}"))
            .caption(caption)
            .download(format!("https://example.com/{name}"))
    };
    vec![
        scene(0, "evening-hills.png", "Hills under an evening sun"),
        scene(1, "morning.png", "The same hills at sunrise"),
        scene(3, "noon.png", "Noon over the valley"),
        MediaItem::new("notes", "planting-notes.pdf", "lab://notes.pdf")
            .media_type("application/pdf")
            .caption("A document the lab renders itself"),
        MediaItem::new("archive", "photos.zip", "lab://photos.zip").media_type("application/zip"),
        MediaItem::new("lost", "lost-photo.png", "lab://missing"),
        scene(5, "dusk.png", "Dusk"),
    ]
}

/// Media viewer: a lightbox over a set of pictures and files.
pub fn media_viewer(ui: &mut Ui, state: &mut TextState) {
    crate::collection_labs::install_lab_images(ui.ctx());
    let items = viewer_items();
    section(
        ui,
        "Lightbox",
        "Page with the buttons, thumbnails or arrow keys; zoom with the control, + and -, or the wheel; turn a picture.",
        |ui| {
            if ui.add(Button::new("Open the viewer")).clicked() {
                state.viewer_open = true;
            }
            let mut render = |ui: &mut Ui, item: &MediaItem| {
                if item.id != "notes" {
                    return false;
                }
                ui.add_space(24.0);
                ui.vertical_centered(|ui| {
                    ui.heading("Planting notes");
                    ui.label("Rows of beans along the east fence; squash by the gate.");
                    ui.label("Water twice a week until the seedlings are 10 cm tall.");
                });
                true
            };
            let response = MediaViewer::new("lab-viewer", &items)
                .selected(&mut state.viewer_selected)
                .zooms_on_wheel(true)
                .show_zoom_reset(true)
                .host_downloads(true)
                .render_item(&mut render)
                .show(ui.ctx(), &mut state.viewer_open);
            if let Some(id) = response.downloaded {
                state.viewer_event = Some(format!("Download {id}"));
            } else if let Some(id) = response.image_failed {
                state.viewer_event = Some(format!("Image failed: {id}"));
            }
            caption(
                ui,
                &format!(
                    "Shown: {}. {}",
                    if state.viewer_selected.is_empty() {
                        "the first item"
                    } else {
                        &state.viewer_selected
                    },
                    state
                        .viewer_event
                        .as_deref()
                        .unwrap_or("Download reports here.")
                ),
            );
        },
    );
}

const PLAN_BEFORE: &str = "# Planting plan
season: spring
water: twice a week
beds:
  - name: north
    rows: 4
    crop: beans
    covered: yes
  - name: south
    rows: 6
    crop: squash
    covered: no
  - name: east
    rows: 2
    crop: herbs
    covered: no
notes:
  - mulch the paths in April
  - check the fence after storms
  - order seed potatoes
  - sharpen the hoes
  - label every row
harvest: late summer
";

const PLAN_AFTER: &str = "# Planting plan
season: spring
water: three times a week
beds:
  - name: north
    rows: 5
    crop: runner beans
    covered: yes
  - name: south
    rows: 6
    crop: squash
    covered: yes
  - name: east
    rows: 2
    crop: herbs
    covered: no
notes:
  - mulch the paths in April
  - check the fence after storms
  - order seed potatoes
  - sharpen the hoes
  - label every row
  - net the berries in June
harvest: late summer
";

/// The text diff lab.
pub fn text_diff(ui: &mut Ui, state: &mut TextState) {
    section(
        ui,
        "Text diff",
        "Two versions of a plan, unified or side by side; move between changes with the arrows, n and p.",
        |ui| {
            ui.horizontal(|ui| {
                ui.add(Switch::new(&mut state.diff_split, "Side by side"));
                ui.add_space(16.0);
                ui.add(Switch::new(&mut state.diff_notes, "Line notes"));
            });
            ui.add_space(8.0);
            let layout = if state.diff_split {
                TextDiffLayout::Split
            } else {
                TextDiffLayout::Unified
            };
            let mut notes = |ui: &mut Ui, line: &TextDiffLine| {
                if line.id == "a6" {
                    ui.label("Runner beans climb: put the poles in before planting.");
                }
            };
            let mut diff = TextDiff::new(PLAN_BEFORE, PLAN_AFTER)
                .layout(layout)
                .label("Plan changes");
            if state.diff_notes {
                diff = diff.line_widget(&mut notes);
            }
            let response = diff.show(ui);
            state.diff_current = response.current;
            caption(
                ui,
                &match state.diff_current {
                    Some(change) => {
                        format!("Change {} of {}.", change + 1, response.counts.changes)
                    }
                    None => format!("{} changes.", response.counts.changes),
                },
            );
        },
    );
    section(
        ui,
        "Inline text diff",
        "One value's change in the flow of the text: every changed word, one excerpt, or the final text.",
        |ui| {
            let before = "Water the north bed twice a week until the seedlings are tall.";
            let after =
                "Water the north beds three times a week until the seedlings are 10 cm tall.";
            let words = inline_word_diff(before, after);
            let _ = InlineTextDiff::new(&words).show(ui);
            ui.add_space(8.0);
            let excerpt = inline_text_diff_excerpt(
                "The south bed grows squash, pumpkins and marrows along the fence.",
                "The south bed grows squash and melons along the fence.",
                12,
                100,
            );
            let _ = InlineTextDiff::new(&excerpt).show(ui);
            ui.add_space(8.0);
            let _ = InlineTextDiff::new(&words)
                .view(InlineTextDiffView::Final)
                .show(ui);
        },
    );
}

fn outline(id: &str, label: &str, children: Vec<CompareTreeNode>) -> CompareTreeNode {
    CompareTreeNode::new(id, label).children(children)
}

/// Two versions of a garden handbook's outline.
fn handbook(revised: bool) -> Vec<CompareTreeNode> {
    let soil = outline(
        "soil",
        "Soil",
        vec![
            outline("compost", "Compost", vec![]),
            outline("ph", if revised { "Testing pH" } else { "pH" }, vec![]),
        ],
    );
    let watering = outline("watering", "Watering", vec![]);
    let beds = if revised {
        outline(
            "beds",
            "Beds",
            vec![
                outline("north", "North bed", vec![]),
                outline("south", "South bed", vec![watering]),
                outline("east", "East bed", vec![]),
            ],
        )
    } else {
        outline(
            "beds",
            "Beds",
            vec![
                outline("north", "North bed", vec![watering]),
                outline("south", "South bed", vec![]),
            ],
        )
    };
    let mut tools = vec![
        outline("hoe", "Hoe", vec![]),
        outline("rake", "Rake", vec![]),
    ];
    if !revised {
        tools.push(outline("sieve", "Sieve", vec![]));
    }
    vec![
        outline("intro", "Introduction", vec![]),
        soil,
        beds,
        outline("tools", "Tools", tools),
        outline(
            "calendar",
            "Calendar",
            vec![
                outline("spring", "Spring", vec![]),
                outline("summer", "Summer", vec![]),
            ],
        ),
    ]
}

/// The tree compare lab.
pub fn tree_compare(ui: &mut Ui, state: &mut TextState) {
    section(
        ui,
        "Tree compare",
        "Two outlines aligned row by row; step with the arrows or F7, jump between a moved row's positions.",
        |ui| {
            let (before, after) = (handbook(false), handbook(true));
            let response = TreeCompare::new("lab-tree-compare", &before, &after)
                .changes_only(&mut state.tree_changes_only)
                .show(ui);
            caption(
                ui,
                &format!(
                    "Last focused: {}.",
                    response.current.as_deref().unwrap_or("none")
                ),
            );
        },
    );
}

const MERGE_BASE: &str = "# Planting plan
season: spring
water: twice a week
beds:
  - name: north
    rows: 4
    crop: beans
  - name: south
    rows: 6
    crop: squash
harvest: late summer
";

const MERGE_OURS: &str = "# Planting plan
season: spring
water: three times a week
beds:
  - name: north
    rows: 5
    crop: beans
  - name: south
    rows: 6
    crop: squash
harvest: late summer
notes: net the berries
";

const MERGE_THEIRS: &str = "# Planting plan
season: early spring
water: daily in July
beds:
  - name: north
    rows: 4
    crop: runner beans
  - name: south
    rows: 6
    crop: squash
harvest: early autumn
";

/// The merge view lab.
pub fn merge_view(ui: &mut Ui, state: &mut TextState) {
    section(
        ui,
        "Merge view",
        "Two edits of one plan merged three ways: take a side, both or the base, or edit a conflict's result.",
        |ui| {
            ui.add(Switch::new(&mut state.merge_show_base, "Show the base"));
            ui.add_space(8.0);
            let response = MergeView::new("lab-merge", MERGE_BASE, MERGE_OURS, MERGE_THEIRS)
                .show_base(state.merge_show_base)
                .label("Plan merge")
                .resolutions(&mut state.merge_resolutions)
                .show(ui);
            if let Some(result) = response.changed {
                state.merge_event = Some(format!(
                    "{} unresolved; the result has {} lines.",
                    result.unresolved,
                    result.text.lines().count()
                ));
            }
            reported(
                ui,
                state.merge_event.as_ref(),
                "Resolve a conflict to see the result reported.",
            );
        },
    );
}

/// The handbook before the edit, for the redline compare lab.
fn redline_old() -> Vec<DocumentBlock> {
    use rusty_components::{DocumentBlock as B, DocumentMark as M, DocumentMarkType as T};
    vec![
        B::heading(1, "Garden club handbook").id("title"),
        B::paragraph("Members meet on the first Saturday of each month at the north gate.")
            .id("meet"),
        B::heading(2, "Tools").id("tools"),
        B::paragraph("Return every tool to the shed before you leave.")
            .id("return")
            .mark(M::new(T::Bold, 0, 19)),
        B::list_item(1, "Gloves hang on the left wall.").id("gloves"),
        B::list_item(1, "Spades stand in the rack.").id("spades"),
        B::paragraph("Water the seedlings before noon in summer.").id("water"),
        B::quote("A garden is a friend you can visit any time.").id("quote"),
        B::code("rota: weekly\nlead: rotating").id("rota"),
        B::paragraph("Questions go to the club desk.").id("questions"),
    ]
}

/// The handbook after the edit.
fn redline_new() -> Vec<DocumentBlock> {
    use rusty_components::{DocumentBlock as B, DocumentMark as M, DocumentMarkType as T};
    vec![
        B::heading(1, "Garden club handbook").id("title"),
        B::paragraph("Water the seedlings before noon in summer.").id("water"),
        B::paragraph("Members meet on the second Saturday of each month at the south gate.")
            .id("meet"),
        B::heading(3, "Tools").id("tools"),
        B::paragraph("Return every tool to the shed before you leave.")
            .id("return")
            .mark(M::new(T::Italic, 0, 19)),
        B::list_item(1, "Gloves hang on the left wall.").id("gloves"),
        B::list_item(2, "Spare gloves are in the blue box.").id("spare"),
        B::paragraph("A garden is a friend you can visit any time.").id("quote"),
        B::code("rota: weekly\nlead: Sam").id("rota"),
        B::paragraph("Questions go to the club desk or the guide.")
            .id("questions")
            .mark(M::link(34, 43, "https://example.com/guide")),
    ]
}

/// The redline compare lab.
pub fn redline_compare(ui: &mut Ui, state: &mut TextState) {
    section(
        ui,
        "Redline compare",
        "Two versions of a handbook compared block by block: press n and p to step between changes, accept or reject each.",
        |ui| {
            ui.add(Switch::new(&mut state.redline_split, "Side by side"));
            ui.add_space(8.0);
            let layout = if state.redline_split {
                RedlineCompareLayout::Split
            } else {
                RedlineCompareLayout::Inline
            };
            let (old, new) = (redline_old(), redline_new());
            let response = RedlineCompare::new("lab-redline", &old, &new)
                .layout(layout)
                .label("Handbook changes")
                .decisions(&mut state.redline_decisions)
                .show(ui);
            if let Some(resolution) = response.resolved {
                let decision = match resolution.decision {
                    RedlineDecision::Accepted => "Accepted",
                    RedlineDecision::Rejected => "Rejected",
                };
                state.redline_event = Some(format!(
                    "{decision} the change to \"{}\"; {} of {} decided.",
                    resolution.row.block().text,
                    state.redline_decisions.len(),
                    response.counts.total()
                ));
            }
            reported(
                ui,
                state.redline_event.as_ref(),
                "Accept or reject a change to see the decision reported.",
            );
        },
    );
}

const MARKDOWN: &str = r#"# Garden club guide

Welcome to the club. Read the [first steps](#first-steps) before your first visit, and keep
this page **bookmarked**: it changes with the *seasons*. Old rules are ~~struck out~~.

## First steps

1. Pick up a key from the [club desk](https://example.com/desk).
2. Sign the rota.
3. Choose a bed:
   - north beds get the morning sun
   - south beds stay warm late

- [x] Read the safety notes
- [ ] Bring gloves, a hat and water in summer: the south beds have no shade between noon and five, and the [club desk](https://example.com/desk) is closed then

1. [x] Show the key at the gate
2. [ ] Return the tools

> A garden is a friend you can visit any time.
> Keep the gate closed behind you.

## Watering

| Bed | Days | Litres |
| :--- | :---: | ---: |
| North | Mon, Thu | 12 |
| South | daily | 20 |

Set the timer with `rota water --at 7:00`:

```toml
[timer]
start = "07:00"
minutes = 15
```

---

![Seed tray on the bench](https://example.com/tray.png "The seed tray")
"#;

/// The markdown lab.
pub fn markdown(ui: &mut Ui, state: &mut TextState) {
    section(
        ui,
        "Markdown",
        "A guide in Markdown: heading links scroll, code blocks draw through Code block, and images load or stay links.",
        |ui| {
            ui.add(Switch::new(&mut state.markdown_images, "Load images"));
            ui.add_space(8.0);
            let images = if state.markdown_images {
                MarkupImagePolicy::Show
            } else {
                MarkupImagePolicy::Link
            };
            let mut code = |ui: &mut Ui, block: &MarkdownBlock| {
                let MarkdownBlock::CodeBlock { language, text } = block else {
                    return false;
                };
                let mut code_block = CodeBlock::new(text.trim_end());
                if let Some(language) = language {
                    code_block = code_block.language(language.clone());
                }
                code_block.show(ui);
                true
            };
            let response = Markdown::new("lab-markdown", MARKDOWN)
                .images(images)
                .heading_id_prefix("guide-")
                .render_block(&mut code)
                .show(ui);
            if let Some(link) = response.clicked_link {
                state.markdown_event = Some(format!("Followed {link}."));
            }
            reported(
                ui,
                state.markdown_event.as_ref(),
                "Follow a link to see it reported.",
            );
        },
    );
    section(
        ui,
        "Line breaks and names with a bar",
        "Above as Markdown reads it, below with every line break drawn as typed. ~{NAME} is a name with a bar over it and strikes nothing.",
        |ui| {
            let typed = "Bring the map\nand the ~{OPEN}/~{SHUT} sign,\nnot the ~~tent~~.";
            for (id, breaks) in [("lab-markdown-joined", false), ("lab-markdown-typed", true)] {
                let _ = Markdown::new(id, typed).line_breaks(breaks).show(ui);
                ui.add_space(8.0);
            }
        },
    );
    section(
        ui,
        "References, tables and host links",
        "Table cells draw emphasis, code, links and reference chips. Links into the page itself (here the /guides/ and /notes/ addresses) are reported and never opened; others open as before. Drag across the paragraph to select it, chip included, and copy it.",
        |ui| {
            rusty_components::set_host_links(ui.ctx(), |url| {
                url.starts_with("/guides/") || url.starts_with("/notes/")
            });
            let tokens = reference_tokens(REFERENCES);
            let response = Markdown::new("lab-markdown-references", REFERENCES)
                .tokens(&tokens)
                .references(&reference_lookup)
                .show(ui);
            if let Some(link) = response.clicked_link {
                state.markdown_event = Some(format!("Reported {link}; nothing opened."));
            }
            reported(
                ui,
                state.markdown_event.as_ref(),
                "Follow a link or a chip's link to see it reported.",
            );
        },
    );
    plain_addresses(ui, state);
}

/// Text with links of the host's own scheme and web addresses nobody made links.
const PLAIN_ADDRESSES: &str = "[Item 12](item:12) waits for a reply. Its history is at https://example.com/items/12, the rules are at www.example.com/rules. `https://example.com/code` stays code, and [an unsafe one](javascript:alert) stays text.";

/// The section on links of a host's scheme and plain web addresses.
fn plain_addresses(ui: &mut Ui, state: &mut TextState) {
    section(
        ui,
        "Host schemes and plain web addresses",
        "The host lists its own item: scheme, whose links are only reported, and has web addresses written as plain text made links, which open in a new tab.",
        |ui| {
            let response = Markdown::new("lab-markdown-addresses", PLAIN_ADDRESSES)
                .link_schemes(&["item"])
                .web_links(true)
                .show(ui);
            if let Some(link) = response.clicked_link {
                state.address_event = Some(format!("Followed {link}."));
            }
            reported(
                ui,
                state.address_event.as_ref(),
                "Follow a link to see it reported.",
            );
        },
    );
}

/// A paragraph and a table naming the same record.
const REFERENCES: &str = "The order follows NOTE-4, see the [shipping guide](/guides/shipping) or the [public notes](https://example.com/notes).\n\n| Item | Size | Record |\n| --- | --- | --- |\n| *Soft* bolts | `M6` | NOTE-4 |\n| **Hard** washers | `M8` | [guide](/guides/washers) |\n";

/// Reference tokens over every `NOTE-4` of `text`.
fn reference_tokens(text: &str) -> Vec<MessageToken> {
    text.match_indices("NOTE-4")
        .map(|(start, found)| {
            let mut token = MessageToken::new(TokenKind::Reference, "note-4", found);
            token.range = start..start + found.len();
            token
        })
        .collect()
}

fn reference_lookup(reference: &MessageReferenceData) -> Option<MessageReferencePresentation> {
    (reference.id == "note-4").then(|| MessageReferencePresentation {
        name: Some("Packing list".into()),
        links: vec![MessageReferenceLink::new(
            "Open the packing list",
            Glyph::PencilSquare,
            "/notes/4",
        )],
        ..MessageReferencePresentation::default()
    })
}
