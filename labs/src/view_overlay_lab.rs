//! The view overlay lab: a strip of tools, controls, notes, tool cards and an offer over a made-up
//! map, in two views at once (specs/VIEW-OVERLAY.md, specs/TOOL-CARD.md); and the legend lab
//! (specs/LEGEND.md).

use egui::{Align2, Color32, Rect, Sense, Shape, Stroke, Ui, UiBuilder, pos2, vec2};
use rusty_components::{
    Banner, Button, Checkbox, FeedbackAction, Glyph, Legend, LegendItem, LegendLayout, PropertyRow,
    SegmentedChoice, Separator, Size, Space, Switch, Theme, ToolCard, ToolbarRow, ViewOverlay,
    context_menu, toolbar_separator,
};

use crate::section::{caption, log, section};

/// The height of the large map.
const HEIGHT: f32 = 460.0;

/// What the maps of the lab keep between frames.
#[derive(Debug)]
pub struct ViewOverlayLab {
    zoom: f32,
    measuring: bool,
    options: bool,
    offer: bool,
    metric: bool,
    snap: bool,
    layers: [bool; 3],
    small_zoom: f32,
}

impl Default for ViewOverlayLab {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            measuring: true,
            options: false,
            offer: false,
            metric: true,
            snap: true,
            layers: [true; 3],
            small_zoom: 1.0,
        }
    }
}

/// The colors of the ways on the map.
fn ways(theme: &Theme) -> [Color32; 2] {
    [theme.tokens.success.color(), theme.tokens.info.color()]
}

/// A map of rings around a hill, with a path and a ferry.
fn paint_map(ui: &Ui, rect: Rect, zoom: f32) {
    let theme = Theme::of(ui);
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, theme.canvas());
    let middle = rect.center();
    for ring in 1..12_u8 {
        let radius = f32::from(ring) * 34.0 * zoom;
        painter.circle_stroke(middle, radius, Stroke::new(1.0, theme.border()));
    }
    let at = |x: f32, y: f32| middle + vec2(x, y) * zoom;
    let [path, ferry] = ways(&theme);
    let line = |points: Vec<egui::Pos2>, color| Shape::line(points, Stroke::new(2.0, color));
    painter.add(line(
        vec![at(-150.0, 90.0), at(-60.0, 20.0), at(10.0, -40.0)],
        path,
    ));
    painter.add(line(
        vec![at(-150.0, 90.0), at(-20.0, 120.0), at(90.0, 70.0)],
        ferry,
    ));
}

/// A map in the room left in `ui`; returns its place.
fn map(ui: &mut Ui, zoom: f32) -> Rect {
    let rect = ui.available_rect_before_wrap();
    paint_map(ui, rect, zoom);
    if ui.allocate_rect(rect, Sense::click()).clicked() {
        log(ui, "Map pressed");
    }
    rect
}

/// The buttons that zoom, over the middle of the bottom edge.
fn zoom_controls(ui: &Ui, over: &ViewOverlay, zoom: &mut f32) {
    let item = over.at(Align2::CENTER_BOTTOM, "zoom").label("Zoom");
    item.controls(ui, |ui| {
        if ui.add(Button::tool(Glyph::Plus, "Zoom in")).clicked() {
            *zoom = (*zoom * 1.25).min(4.0);
        }
        if ui.add(Button::tool(Glyph::Minus, "Zoom out")).clicked() {
            *zoom = (*zoom / 1.25).max(0.25);
        }
        if ui.add(Button::tool(Glyph::ArrowPath, "Reset")).clicked() {
            *zoom = 1.0;
        }
    });
}

/// What the pointer does, in the lower right corner beside the controls or over them.
fn gestures(ui: &Ui, over: &ViewOverlay) {
    let within = over.free_width(ui, Align2::RIGHT_BOTTOM);
    let item = over.at(Align2::RIGHT_BOTTOM, "gestures");
    item.show(ui, |ui| {
        let legend = Legend::new([
            LegendItem::new("Pan · drag").glyph(Glyph::Pan),
            LegendItem::new("Zoom · wheel").glyph(Glyph::ZoomPerspective),
            LegendItem::new("Turn · right drag").glyph(Glyph::Orbit),
        ]);
        let legend = legend
            .name("Pointer gestures")
            .layout(LegendLayout::LineWithin(within));
        let shown = ui.add(legend).interact(Sense::click());
        let _ = context_menu(&shown, |menu| {
            if menu.item("Other gestures").clicked() {
                log(ui, "Other gestures chosen");
            }
        });
    });
}

fn tools(ui: &mut Ui, state: &mut ViewOverlayLab) {
    let row = ToolbarRow::new("map-tools").label("Map tools").edge(true);
    row.size(Size::Sm).space(Space::Xs).show(ui, |row| {
        row.leading(|ui| {
            let _ = ui.add(Button::tool(Glyph::Plus, "Add a place"));
            toolbar_separator(ui);
            let toggles = [
                (
                    &mut state.measuring,
                    Glyph::Ruler,
                    "Measure",
                    "the distance between two places",
                ),
                (
                    &mut state.options,
                    Glyph::Cog6Tooth,
                    "Options",
                    "what the map shows",
                ),
                (
                    &mut state.offer,
                    Glyph::ArrowPath,
                    "Update",
                    "the offer of a newer map",
                ),
            ];
            for (on, glyph, label, about) in toggles {
                let button = Button::tool(glyph, label).about(about).selected(*on);
                if ui.add(button).clicked() {
                    *on = !*on;
                }
            }
        });
    });
}

fn cards(ui: &Ui, over: &ViewOverlay, state: &mut ViewOverlayLab) {
    if state.measuring {
        let theme = Theme::of(ui);
        let [path, ferry] = ways(&theme);
        let card = ToolCard::new("measure", "Measure").show(ui, over, |ui| {
            PropertyRow::new("Units").show(ui, |ui| {
                let units = SegmentedChoice::new(&mut state.metric, [(true, "km"), (false, "mi")]);
                ui.add(units.label("Units").size(Size::Sm));
            });
            ui.add(Switch::new(&mut state.snap, "Snap to ways").size(Size::Sm));
            ui.add(Separator::horizontal().spacing(0.0));
            let [walk, sail] = if state.metric {
                ["3.2 km", "5.1 km"]
            } else {
                ["2.0 mi", "3.2 mi"]
            };
            ui.add(
                Legend::new([
                    LegendItem::new("Footpath").dot(path).value(walk),
                    LegendItem::new("Ferry").dot(ferry).value(sail),
                    LegendItem::new("Road")
                        .dot(theme.muted())
                        .value("No road")
                        .muted_value(true),
                ])
                .name("Lengths")
                .full_width(true),
            );
        });
        state.measuring = !card.closed;
    }
    if state.options {
        let card = ToolCard::new("options", "Options").show(ui, over, |ui| {
            let names = ["Footpaths", "Ferries", "Heights"];
            for (on, name) in state.layers.iter_mut().zip(names) {
                ui.add(Checkbox::new(on, name).size(Size::Sm));
            }
        });
        state.options = !card.closed;
    }
    if state.offer {
        let item = over.at(Align2::RIGHT_TOP, "offer").label("Update");
        let shown = item.framed(false).max_width(420.0).show(ui, |ui| {
            Banner::new("offer")
                .description("The map changed since you opened it.")
                .action(FeedbackAction::new("review", "Review update"))
                .action(FeedbackAction::new("keep", "Keep this one"))
                .show(ui)
        });
        if let Some(action) = shown.inner.action {
            log(ui, format!("Offer: {action}"));
            state.offer = false;
        }
    }
}

/// `content` in a box of `size` with a border.
fn stage(ui: &mut Ui, size: egui::Vec2, content: impl FnOnce(&mut Ui)) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let mut child = ui.new_child(UiBuilder::new().max_rect(rect));
    child.shrink_clip_rect(rect);
    content(&mut child);
    let border = Stroke::new(1.0, Theme::of(ui).border());
    let painter = ui.painter();
    painter.rect_stroke(rect, 0.0, border, egui::StrokeKind::Inside);
}

/// The view overlay lab.
pub fn view_overlay(ui: &mut Ui, state: &mut ViewOverlayLab) {
    section(
        ui,
        "Tools over a map",
        "A strip of tools along the top edge, controls, a note and a compass over the map. The cards open under the compass, one under the other; the gestures stand beside the zoom buttons, or over them in a narrow window.",
        |ui| {
            stage(ui, vec2(ui.available_width(), HEIGHT), |ui| {
                tools(ui, state);
                let rect = map(ui, state.zoom);
                let over = ViewOverlay::new(ui, "map", rect);
                // The compass is the map's own drawing: overlays keep clear of it.
                let compass = Rect::from_center_size(
                    pos2(rect.right() - 34.0, rect.top() + 34.0),
                    vec2(48.0, 48.0),
                );
                let theme = Theme::of(ui);
                let ring = Stroke::new(1.0, theme.muted());
                ui.painter()
                    .circle(compass.center(), 22.0, theme.surface(), ring);
                Glyph::ArrowUp.paint(ui.painter(), compass.shrink(14.0), theme.text());
                over.reserve(ui, compass);
                zoom_controls(ui, &over, &mut state.zoom);
                gestures(ui, &over);
                let scale = over.at(Align2::LEFT_BOTTOM, "scale").label("Scale");
                scale.show(ui, |ui| {
                    ui.label(format!("1 : {:.0}", 25_000.0 / state.zoom))
                });
                let list = over.at(Align2::LEFT_TOP, "layers").label("Layers");
                list.show(ui, |ui| {
                    ui.add(Button::new("Layers").size(Size::Sm).disclosure(false));
                });
                cards(ui, &over, state);
            });
        },
    );
    section(
        ui,
        "A small view beside it",
        "The same controls over a second, narrow map: its notes stack over the buttons, and nothing it places moves an overlay of the first.",
        |ui| {
            let width = 280.0_f32.min(ui.available_width());
            stage(ui, vec2(width, 220.0), |ui| {
                let rect = map(ui, state.small_zoom);
                let over = ViewOverlay::new(ui, "small", rect);
                zoom_controls(ui, &over, &mut state.small_zoom);
                gestures(ui, &over);
            });
        },
    );
}

/// The legend lab.
pub fn legend(ui: &mut Ui) {
    let theme = Theme::of(ui);
    let [path, ferry] = ways(&theme);
    section(
        ui,
        "Rows with values",
        "A dot, a square, a line or a glyph, its text, and a value at the end; words in place of a value are muted.",
        |ui| {
            let width = 240.0_f32.min(ui.available_width());
            ui.allocate_ui(vec2(width, 0.0), |ui| {
                ui.add(
                    Legend::new([
                        LegendItem::new("Footpath").line(path).value("3.2 km"),
                        LegendItem::new("Ferry, in summer and on public holidays")
                            .line(ferry)
                            .value("5.1 km"),
                        LegendItem::new("Forest").square(path).value("12 ha"),
                        LegendItem::new("Lake")
                            .dot(ferry)
                            .value("None")
                            .muted_value(true),
                        LegendItem::new("Viewpoint").glyph(Glyph::Eye).value("4"),
                    ])
                    .name("Map key")
                    .full_width(true),
                );
            });
        },
    );
    section(
        ui,
        "On one line",
        "Side by side where the width given holds them, else in rows.",
        |ui| {
            for width in [600.0, 200.0] {
                caption(ui, &format!("Within {width} points:"));
                ui.add(
                    Legend::new([
                        LegendItem::new("Pan · drag").glyph(Glyph::Pan),
                        LegendItem::new("Zoom · wheel").glyph(Glyph::ZoomPerspective),
                        LegendItem::new("Turn · right drag").glyph(Glyph::Orbit),
                    ])
                    .name("Pointer gestures")
                    .layout(LegendLayout::LineWithin(width)),
                );
            }
        },
    );
}
