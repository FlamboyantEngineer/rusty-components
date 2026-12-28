//! The glyphs lab: every glyph of ui-components by its provider name, the full-color file glyphs,
//! the animated tool glyphs live and frame by frame, running and finished tool calls that show
//! them and their first frames, and every drawn glyph by its source name (RC-GLYPH).

use egui::{Rect, Sense, Ui, vec2};
use rusty_components::{
    AnimatedGlyph, Button, ChatSteps, ChatToolCall, ChatToolKind, Glyph, StepsAction, ToolCallData,
    ToolCallStatus, ToolCallVariant,
};
use rusty_theme::{Theme, Weight};

use crate::section::{caption, cycled, row, section};

/// The kinds of tool call, each with a sample call.
const KINDS: [(ChatToolKind, &str, &str); 6] = [
    (ChatToolKind::Read, "read_file", "notes/plan.md"),
    (ChatToolKind::Command, "run_command", "cargo test"),
    (ChatToolKind::Search, "search_files", "\"invoice\""),
    (ChatToolKind::Fetch, "fetch_page", "example.com/weather"),
    (ChatToolKind::Other, "translate", "three paragraphs"),
    (ChatToolKind::Edit, "edit_file", "notes/plan.md"),
];

/// Draws the glyphs lab.
pub fn glyphs(ui: &mut Ui) {
    named(ui);
    custom(ui);
    full_color(ui);
    animated(ui);
    running_calls(ui);
    finished_calls(ui);
    drawn(ui);
}

/// One cell: the glyph at 24 px over its name, the name also its tooltip.
fn cell(ui: &mut Ui, name: &str, paint: impl FnOnce(&Ui, Rect)) {
    let (rect, response) = ui.allocate_exact_size(vec2(128.0, 56.0), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let theme = Theme::of(ui);
    let glyph = Rect::from_center_size(rect.center_top() + vec2(0.0, 18.0), vec2(24.0, 24.0));
    paint(ui, glyph);
    ui.painter().text(
        rect.center_bottom() - vec2(0.0, 8.0),
        egui::Align2::CENTER_CENTER,
        name,
        theme.font(theme.tokens.font_size_xs, Weight::Regular),
        theme.muted(),
    );
    let _ = response.on_hover_text(name);
}

/// Cells in rows that fill the width.
fn cells<T>(
    ui: &mut Ui,
    id: &str,
    items: impl IntoIterator<Item = T>,
    mut draw: impl FnMut(&mut Ui, T),
) {
    let columns = ((ui.available_width() / 132.0).floor() as usize).max(1);
    egui::Grid::new(id).spacing([4.0, 4.0]).show(ui, |ui| {
        for (index, item) in items.into_iter().enumerate() {
            draw(ui, item);
            if index % columns == columns - 1 {
                ui.end_row();
            }
        }
    });
}

fn named(ui: &mut Ui) {
    section(
        ui,
        "Every glyph by name",
        &format!(
            "All {} named glyphs, including the Heroicons playback controls, each drawn at 24 px with a 1.5 stroke in the text color. Glyph::named finds a glyph by its name.",
            Glyph::NAMED.len()
        ),
        |ui| {
            let color = Theme::of(ui).text();
            cells(ui, "named", Glyph::NAMED, |ui, (name, glyph)| {
                cell(ui, name, |ui, rect| glyph.paint(ui.painter(), rect, color));
            });
        },
    );
}

fn full_color(ui: &mut Ui) {
    section(
        ui,
        "File glyphs, full color",
        "The circuit board, the schematic and the symbol and footprint libraries keep their own colors in every theme; the other file glyphs take the text color. Shown at 24, 32 and 48 px.",
        |ui| {
            let color = Theme::of(ui).text();
            let files = Glyph::NAMED.into_iter().filter(|(name, _)| {
                name.starts_with("file")
                    || ["document", "archive-box", "film", "image", "audio"].contains(name)
            });
            for size in [24.0, 32.0, 48.0] {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(16.0, 8.0);
                    for (name, glyph) in files.clone() {
                        let (rect, response) =
                            ui.allocate_exact_size(vec2(size, size), Sense::hover());
                        glyph.paint(ui.painter(), rect, color);
                        let _ = response.on_hover_text(name);
                    }
                });
                ui.add_space(8.0);
            }
            caption(
                ui,
                "file-circuit-board, file-schematic, file-symbol-library and file-footprint-library, large:",
            );
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(24.0, 8.0);
                for glyph in [
                    Glyph::CircuitBoard,
                    Glyph::Schematic,
                    Glyph::SymbolLibrary,
                    Glyph::FootprintLibrary,
                ] {
                    let (rect, _) = ui.allocate_exact_size(vec2(96.0, 96.0), Sense::hover());
                    glyph.paint(ui.painter(), rect, color);
                }
            });
        },
    );
}

fn animated(ui: &mut Ui) {
    section(
        ui,
        "Animated tool glyphs",
        "Live at 24 and 48 px, then eight frames. The book shows a single turn, including the page edge-on at the spine. The other glyphs show a full loop. Under reduced motion the live glyphs rest on their first frame.",
        |ui| {
            let theme = Theme::of(ui);
            let color = theme.text();
            for glyph in AnimatedGlyph::ALL {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(16.0, 8.0);
                    let (label, _) = ui.allocate_exact_size(vec2(72.0, 48.0), Sense::hover());
                    ui.painter().text(
                        label.left_center(),
                        egui::Align2::LEFT_CENTER,
                        glyph.name(),
                        theme.font(theme.tokens.font_size_sm, Weight::Medium),
                        color,
                    );
                    for size in [24.0, 48.0] {
                        let (rect, _) = ui.allocate_exact_size(vec2(48.0, 48.0), Sense::hover());
                        glyph.paint(
                            ui,
                            Rect::from_center_size(rect.center(), vec2(size, size)),
                            color,
                        );
                    }
                    ui.separator();
                    for frame in 0..8 {
                        let (rect, _) = ui.allocate_exact_size(vec2(48.0, 48.0), Sense::hover());
                        let seconds = if glyph == AnimatedGlyph::Book {
                            // Sample the first turn (1.10–1.58 s) just before, at and after edge-on.
                            *cycled(&[1.10, 1.20, 1.30, 1.33, 1.34, 1.35, 1.42, 1.58], frame)
                        } else {
                            glyph.period() * frame as f32 / 8.0
                        };
                        ui.painter().rect_stroke(
                            rect,
                            rusty_components::theme::radius(theme.tokens.radius_sm),
                            egui::Stroke::new(1.0, theme.border()),
                            egui::StrokeKind::Inside,
                        );
                        glyph.paint_at(ui.painter(), rect.shrink(6.0), color, seconds);
                    }
                });
                ui.add_space(4.0);
            }
        },
    );
}

fn running_calls(ui: &mut Ui) {
    section(
        ui,
        "Running tool calls",
        "Each kind's call while it runs: its animated glyph in the accent color: the open book for a read, the document for an edit. The last group of steps shows its latest running call's glyph; turning animated tool glyphs off brings the spinner back.",
        |ui| {
            for (kind, name, target) in KINDS {
                let call = ToolCallData {
                    id: name.to_owned(),
                    name: name.to_owned(),
                    target: Some(target.to_owned()),
                    kind,
                    status: ToolCallStatus::Running,
                    ..ToolCallData::default()
                };
                ui.push_id(name, |ui| ChatToolCall::new(&call).show(ui));
                ui.add_space(6.0);
            }
            caption(ui, "As rows in a group of steps:");
            let mut open = Some(true);
            let response = ChatSteps::new("running-steps")
                .running(true)
                .running_kind(Some(ChatToolKind::Fetch))
                .expanded(&mut open)
                .show(ui, |ui| {
                    for (kind, name, target) in KINDS.into_iter().take(4) {
                        let call = ToolCallData {
                            id: name.to_owned(),
                            name: name.to_owned(),
                            target: Some(target.to_owned()),
                            kind,
                            status: if kind == ChatToolKind::Fetch {
                                ToolCallStatus::Running
                            } else {
                                ToolCallStatus::Succeeded
                            },
                            ..ToolCallData::default()
                        };
                        ui.push_id(name, |ui| {
                            ChatToolCall::new(&call)
                                .variant(ToolCallVariant::Row)
                                .show(ui)
                        });
                    }
                });
            let _ = response;
            caption(ui, "With animated glyphs off:");
            let call = ToolCallData {
                id: "still".to_owned(),
                name: "fetch_page".to_owned(),
                target: Some("example.com".to_owned()),
                kind: ChatToolKind::Fetch,
                status: ToolCallStatus::Running,
                ..ToolCallData::default()
            };
            ChatToolCall::new(&call).animates_glyph(false).show(ui);
        },
    );
}

fn finished_calls(ui: &mut Ui) {
    section(
        ui,
        "Finished tool calls",
        "Once a call succeeded it shows the first frame of its kind's animated glyph: the book with its page lifted for a read, the document for an edit; a call of another kind shows the letter of its tool, else the wrench. A group of steps that ended leads with the same still glyph.",
        |ui| {
            for (kind, name, target) in KINDS {
                let call = ToolCallData {
                    id: format!("done-{name}"),
                    name: name.to_owned(),
                    target: Some(target.to_owned()),
                    kind,
                    status: ToolCallStatus::Succeeded,
                    duration_ms: Some(1200),
                    ..ToolCallData::default()
                };
                ui.push_id(("done", name), |ui| ChatToolCall::new(&call).show(ui));
                ui.add_space(6.0);
            }
            let nameless = ToolCallData {
                id: "done-nameless".to_owned(),
                name: "--".to_owned(),
                kind: ChatToolKind::Other,
                status: ToolCallStatus::Succeeded,
                ..ToolCallData::default()
            };
            ChatToolCall::new(&nameless).show(ui);
            caption(ui, "Groups of steps that ended:");
            for (kind, name, _) in KINDS {
                let actions = [StepsAction { kind, count: 2 }];
                let mut open = Some(false);
                ui.push_id(("ended", name), |ui| {
                    ChatSteps::new(("ended", name))
                        .actions(&actions)
                        .expanded(&mut open)
                        .show(ui, |_| {})
                });
            }
        },
    );
}

fn drawn(ui: &mut Ui) {
    section(
        ui,
        "Every drawn glyph",
        "Every glyph by its source name in ui-components (Heroicons outline, the library's own, the text and table glyphs, the file glyphs and the glyphs drawn from several strokes). Some stand for several provider names.",
        |ui| {
            let color = Theme::of(ui).text();
            cells(ui, "drawn", Glyph::ALL, |ui, glyph| {
                cell(ui, glyph.name(), |ui, rect| {
                    glyph.paint(ui.painter(), rect, color);
                });
            });
        },
    );
}

#[expect(
    clippy::expect_used,
    reason = "encoding a constant three-pixel image in memory cannot fail"
)]
fn custom(ui: &mut Ui) {
    const PEAK: Glyph = Glyph::outline("peak", "M3 19 L12 4 L21 19 Z M8 11 L12 14 L16 11");
    // A small three-color sample encoded once, with the same colors in either theme.
    static SWATCH: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    rusty_components::install_picture_loader(ui.ctx());
    let bytes = SWATCH.get_or_init(|| {
        let theme = Theme::new(rusty_components::theme::Flavor::Reference, false);
        let pixels = [theme.accent(), theme.on_fill(), theme.text()]
            .map(|color| color.to_srgba_unmultiplied())
            .concat();
        let mut png = Vec::new();
        image::ImageEncoder::write_image(
            image::codecs::png::PngEncoder::new(&mut png),
            &pixels,
            3,
            1,
            image::ExtendedColorType::Rgba8,
        )
        .expect("sample swatch");
        png
    });
    let swatch = Glyph::image("bytes://swatch.png", bytes);
    section(
        ui,
        "Custom glyphs",
        "The outline follows the button text. The image keeps its colors and aspect ratio.",
        |ui| {
            row(ui, |ui| {
                let _ = ui.add(Button::new("Summit").start_glyph(PEAK));
                let _ = ui.add(Button::new("Palette").start_glyph(swatch));
            });
        },
    );
}
