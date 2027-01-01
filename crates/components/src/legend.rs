//! Legend: what marks, colors or gestures mean, a mark, a text and an optional value at the end
//! (`specs/LEGEND.md`).

use std::sync::Arc;

use egui::{
    Color32, CornerRadius, Galley, Rect, Response, Role, Sense, Ui, UiBuilder, Vec2, WidgetInfo,
    pos2, vec2,
};
use rusty_theme::{Theme, Weight};

use crate::Glyph;
use crate::common::{access, setters};

/// `.ui-chart-legend__item { gap: 4px }`: between a mark and its text.
const MARK_GAP: f32 = 4.0;
/// `.ui-chart-legend { gap: 4px 12px }`: between items on one line, and a text and its value.
const ITEM_GAP: f32 = 12.0;
/// The least of it, where a line would else break into rows.
const TIGHT_GAP: f32 = 6.0;
/// `.ui-chart-legend__item { padding: 2px }`: above and below a line of small text.
const PAD: f32 = 2.0;

/// The mark at the start of an item.
#[derive(Clone, Copy, Debug)]
enum Mark {
    Glyph(Glyph, Option<Color32>),
    Dot(Color32),
    Square(Color32),
    Line(Color32),
}

impl Mark {
    fn size(self, theme: &Theme) -> Vec2 {
        match self {
            Self::Glyph(..) => Vec2::splat(theme.tokens.icon_size_lg),
            // The swatches of a chart's legend: an 8px square and an 18px line 2px thick.
            Self::Dot(_) | Self::Square(_) => Vec2::splat(8.0),
            Self::Line(_) => vec2(18.0, 2.0),
        }
    }

    fn paint(self, ui: &Ui, rect: Rect, theme: &Theme) {
        let painter = ui.painter();
        match self {
            Self::Glyph(glyph, color) => {
                glyph.paint(painter, rect, color.unwrap_or_else(|| theme.text()));
            }
            Self::Dot(color) => {
                painter.circle_filled(rect.center(), rect.width() / 2.0, color);
            }
            Self::Square(color) => {
                painter.rect_filled(rect, rusty_theme::radius(theme.tokens.radius_xs), color);
            }
            Self::Line(color) => {
                painter.rect_filled(rect, CornerRadius::ZERO, color);
            }
        }
    }
}

/// One entry of a [`Legend`].
#[must_use]
#[derive(Clone, Debug)]
pub struct LegendItem {
    label: String,
    mark: Option<Mark>,
    value: String,
    muted: bool,
}

impl LegendItem {
    /// An entry that says `label`, without a mark.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            mark: None,
            value: String::new(),
            muted: false,
        }
    }

    setters! {
        /// Marks it with a glyph in the text color.
        glyph(glyph: Glyph) => mark = Some(Mark::Glyph(glyph, None));
        /// Marks it with a dot of `color`.
        dot(color: Color32) => mark = Some(Mark::Dot(color));
        /// Marks it with a square of `color`.
        square(color: Color32) => mark = Some(Mark::Square(color));
        /// Marks it with a line of `color`.
        line(color: Color32) => mark = Some(Mark::Line(color));
        /// A value at the end, strong, such as the length a color stands for; empty draws none.
        value(value: impl Into<String>) = value.into();
        /// Draws the value muted, for words in place of a value, such as "None found".
        muted_value(muted: bool) => muted = muted;
    }

    /// Marks it with a glyph in `color`.
    pub fn colored_glyph(mut self, glyph: Glyph, color: Color32) -> Self {
        self.mark = Some(Mark::Glyph(glyph, Some(color)));
        self
    }
}

/// How a [`Legend`] lays its items out.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum LegendLayout {
    /// One under the other, the texts on one column and the values on another. The default.
    #[default]
    Rows,
    /// Side by side on one line.
    Line,
    /// On one line where that takes at most this width, with the items up to half the gap closer to
    /// each other, else in rows: for a note over a view, the
    /// [`ViewOverlay::free_width`](crate::ViewOverlay::free_width) of its corner.
    LineWithin(f32),
}

/// What the marks, colors or gestures of a view mean, read as a list (RC-LEGEND-1). The series
/// toggles of a chart are the chart's own, and a continuous ramp is a `ColorLegend`.
///
/// ```
/// # egui::__run_test_ui(|ui| {
/// use egui::Color32;
/// use rusty_components::{Legend, LegendItem};
///
/// ui.add(
///     Legend::new([
///         LegendItem::new("Footpath").line(Color32::BROWN).value("3.2 km"),
///         LegendItem::new("Ferry").line(Color32::BLUE).value("None").muted_value(true),
///     ])
///     .name("Routes")
///     .full_width(true),
/// );
/// # });
/// ```
#[must_use = "add it with `ui.add(legend)`"]
#[derive(Clone, Debug)]
pub struct Legend {
    items: Vec<LegendItem>,
    name: Option<String>,
    layout: LegendLayout,
    full_width: bool,
}

/// An item's texts, measured.
struct Measured {
    label: Arc<Galley>,
    value: Option<Arc<Galley>>,
    mark: Vec2,
}

impl Measured {
    /// The value and the gap before it.
    fn value_width(&self) -> f32 {
        self.value
            .as_ref()
            .map_or(0.0, |value| value.size().x + ITEM_GAP)
    }
}

impl Legend {
    /// A legend of `items` in rows.
    pub fn new(items: impl IntoIterator<Item = LegendItem>) -> Self {
        Self {
            items: items.into_iter().collect(),
            name: None,
            layout: LegendLayout::Rows,
            full_width: false,
        }
    }

    setters! {
        /// Names the list, as `aria-label` does.
        name(name: impl Into<String>) = Some(name.into());
        /// Rows or one line.
        layout(layout: LegendLayout) = layout;
        /// Rows take the width there is, so values stand at its end; off, they are as wide as they
        /// need.
        full_width(full: bool) => full_width = full;
    }

    /// The items' texts; labels wrap so that `width` holds a row, where one is given.
    fn measure(&self, ui: &Ui, theme: &Theme, width: Option<f32>) -> Vec<Measured> {
        let size = theme.tokens.font_size_sm;
        let layout = |text: &str, weight, color, wrap: f32| {
            let font = theme.font(size, weight);
            ui.fonts_mut(|fonts| fonts.layout(text.to_owned(), font, color, wrap.max(1.0)))
        };
        let marks = self.mark_column(theme);
        let mut measured: Vec<Measured> = self
            .items
            .iter()
            .map(|item| {
                let value = (!item.value.is_empty()).then(|| {
                    let (weight, color) = if item.muted {
                        (Weight::Regular, theme.muted())
                    } else {
                        (Weight::Strong, theme.text())
                    };
                    layout(&item.value, weight, color, f32::INFINITY)
                });
                Measured {
                    label: layout("", Weight::Regular, theme.text(), f32::INFINITY),
                    value,
                    mark: item.mark.map_or(Vec2::ZERO, |mark| mark.size(theme)),
                }
            })
            .collect();
        // Every label wraps in the room the widest value leaves, as the rows' value column is as
        // wide as that value (ui's grid `auto minmax(0, 1fr) auto`).
        let values = measured
            .iter()
            .map(Measured::value_width)
            .fold(0.0, f32::max);
        let wrap = width.map_or(f32::INFINITY, |width| width - marks - values);
        for (measured, item) in measured.iter_mut().zip(&self.items) {
            measured.label = layout(&item.label, Weight::Regular, theme.text(), wrap);
        }
        measured
    }

    /// The column of the marks with the gap after it; none without marks.
    fn mark_column(&self, theme: &Theme) -> f32 {
        let marks = self.items.iter().filter_map(|item| item.mark);
        marks
            .map(|mark| mark.size(theme).x + MARK_GAP)
            .fold(0.0, f32::max)
    }

    /// Where each item goes from the top left corner, on one line with the gap `line` or in rows, and the width of the marks before its text.
    fn places(
        &self,
        theme: &Theme,
        measured: &[Measured],
        line: Option<f32>,
        room: f32,
    ) -> Vec<(Rect, f32)> {
        let small = theme.line_height(theme.tokens.font_size_sm);
        let height = |item: &Measured| {
            let text = item.label.size().y.max(small);
            text.max(item.mark.y) + 2.0 * PAD
        };
        if let Some(gap) = line {
            let tallest = measured.iter().map(height).fold(0.0, f32::max);
            let mut x = 0.0;
            let places = measured.iter().map(|item| {
                let mark = if item.mark.x > 0.0 {
                    item.mark.x + MARK_GAP
                } else {
                    0.0
                };
                let width = mark + item.label.size().x + item.value_width();
                let rect = Rect::from_min_size(pos2(x, 0.0), vec2(width, tallest));
                x += width + gap;
                (rect, mark)
            });
            return places.collect();
        }
        let marks = self.mark_column(theme);
        let label = measured.iter().map(|item| item.label.size().x);
        let value = measured.iter().map(Measured::value_width);
        let own = marks + label.fold(0.0, f32::max) + value.fold(0.0, f32::max);
        let width = if self.full_width { room } else { own };
        let mut y = 0.0;
        let places = measured.iter().map(|item| {
            let rect = Rect::from_min_size(pos2(0.0, y), vec2(width, height(item)));
            y = rect.bottom();
            (rect, marks)
        });
        places.collect()
    }

    /// Draws it from its top left corner.
    fn show_upright(&self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let room = ui.available_width();
        let natural = self.measure(ui, &theme, None);
        let end = |places: &[(Rect, f32)]| places.last().map_or(0.0, |(rect, _)| rect.right());
        let on_a_line = |gap| self.places(&theme, &natural, Some(gap), room);
        let line = match self.layout {
            LegendLayout::Rows => None,
            LegendLayout::Line => Some(on_a_line(ITEM_GAP)),
            LegendLayout::LineWithin(width) => {
                let over = (end(&on_a_line(ITEM_GAP)) - width).max(0.0);
                let gaps = natural.len().saturating_sub(1).max(1) as f32;
                let line = on_a_line((ITEM_GAP - over / gaps).max(TIGHT_GAP));
                // Half a point of slack takes up the rounding of the gaps.
                Some(line).filter(|line| end(line) <= width + 0.5)
            }
        };
        let (measured, places) = if let Some(line) = line {
            (natural, line)
        } else {
            let measured = self.measure(ui, &theme, Some(room));
            let places = self.places(&theme, &measured, None, room);
            (measured, places)
        };
        let size = places
            .iter()
            .fold(Vec2::ZERO, |size, (rect, _)| size.max(rect.max.to_vec2()));
        let mut builder = UiBuilder::new()
            .id_salt(("legend", ui.next_auto_id()))
            .accessibility_role(Role::List);
        if let Some(name) = &self.name {
            builder = builder.accessibility_label(name.clone());
        }
        access::scope(ui, builder, |ui| {
            let (all, _) = ui.allocate_exact_size(size, Sense::hover());
            for (index, ((item, measured), (place, marks))) in
                self.items.iter().zip(measured).zip(places).enumerate()
            {
                let rect = place.translate(all.min.to_vec2());
                // A mark stands level with the first line of its text.
                let text = theme.line_height(theme.tokens.font_size_sm);
                let first = rect.top() + PAD + text.max(measured.mark.y) / 2.0;
                if let Some(mark) = item.mark {
                    let center = pos2(rect.left() + (marks - MARK_GAP) / 2.0, first);
                    mark.paint(ui, Rect::from_center_size(center, measured.mark), &theme);
                }
                let lines = measured.label.rows.len().max(1) as f32;
                let label = measured.label.size().y;
                let at = pos2(rect.left() + marks, first - label / lines / 2.0);
                ui.painter().galley(at, measured.label, theme.text());
                if let Some(value) = measured.value {
                    let at = rect.right() - value.size().x;
                    let at = pos2(at, first - value.size().y / 2.0);
                    ui.painter().galley(at, value, theme.text());
                }
                let id = ui.unique_id().with(index);
                let response = ui.interact(rect, id, Sense::hover());
                access::widget_info(&response, &|| {
                    let name = format!("{} {}", item.label, item.value);
                    WidgetInfo::labeled(Role::ListItem, true, name.trim())
                });
            }
        })
        .response
    }
}

impl egui::Widget for Legend {
    fn ui(self, ui: &mut Ui) -> Response {
        crate::common::upright(ui, |ui| self.show_upright(ui))
    }
}
