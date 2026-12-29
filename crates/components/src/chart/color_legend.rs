//! A read-only key to a host's numeric colors (RC-CHART-19).

use crate::common::sort::OrderOnce as _;
use crate::{common::access, layout::length_or};
use egui::{
    Color32, Mesh, Painter, Pos2, Rect, Response, Role, Sense, Shape, Stroke, StrokeKind, Ui, Vec2,
    Widget, WidgetText, pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

type Swatch = Box<dyn Fn(&Painter, Rect)>;

/// The lines of text that the title and the shortest readable ramp take.
const LEAST_ROWS: usize = 3;

/// A numeric color key. The caller samples its palette at normalized positions and
/// supplies ticks in the same coordinates, already formatted for the data.
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// use egui::Color32;
/// use rusty_components::ColorLegend;
/// let stops = [(0.0, Color32::BLUE), (1.0, Color32::YELLOW)];
/// ui.add(ColorLegend::new("Level", stops).unit("dB").ticks([(0.0, "-60"), (1.0, "0")]));
/// # });
/// ```
#[must_use]
pub struct ColorLegend {
    title: String,
    unit: String,
    stops: Vec<(f32, Color32)>,
    ticks: Vec<(f32, String)>,
    lines: Vec<f32>,
    swatches: Vec<(String, Swatch)>,
    size: Vec2,
    horizontal: bool,
}

/// Clamp before sorting so that the first value at each endpoint wins.
fn sorted<T>(pairs: impl IntoIterator<Item = (f32, T)>) -> Vec<(f32, T)> {
    let mut values: Vec<_> = pairs
        .into_iter()
        .filter(|(position, _)| position.is_finite())
        .map(|(position, value)| (position.clamp(0.0, 1.0).abs(), value))
        .collect();
    values.order_by(|a, b| a.0.total_cmp(&b.0));
    values.dedup_by(|a, b| a.0.total_cmp(&b.0).is_eq());
    values
}

impl ColorLegend {
    /// A vertical ramp. At least two distinct finite stops and one named tick are
    /// needed. The first and last colors extend to the ends of the bar.
    pub fn new(title: impl Into<String>, stops: impl IntoIterator<Item = (f32, Color32)>) -> Self {
        let mut stops = sorted(stops);
        if stops.len() >= 2 {
            if let Some(&(position, color)) = stops.first()
                && position > 0.0
            {
                stops.insert(0, (0.0, color));
            }
            if let Some(&(position, color)) = stops.last()
                && position < 1.0
            {
                stops.push((1.0, color));
            }
        }
        Self {
            title: title.into(),
            unit: String::new(),
            stops,
            ticks: Vec::new(),
            lines: Vec::new(),
            swatches: Vec::new(),
            size: vec2(120.0, 200.0),
            horizontal: false,
        }
    }

    /// Unit shown alongside the title. No conversion is made.
    pub fn unit(mut self, unit: impl Into<String>) -> Self {
        self.unit = unit.into();
        self
    }

    /// Positions and text, from bottom to top or left to right. Empty labels are ignored.
    pub fn ticks(mut self, ticks: impl IntoIterator<Item = (f32, impl Into<String>)>) -> Self {
        self.ticks = sorted(
            ticks
                .into_iter()
                .map(|(position, label)| (position, label.into()))
                .filter(|(_, label)| !label.trim().is_empty()),
        );
        self
    }

    /// Lines across the ramp at normalized positions, for marks made on the data.
    pub fn lines(mut self, lines: impl IntoIterator<Item = f32>) -> Self {
        self.lines = lines
            .into_iter()
            .filter(|p| (0.0..=1.0).contains(p))
            .collect();
        self
    }

    /// A separate key for an exceptional value, below the scale.
    pub fn swatch(self, label: impl Into<String>, color: Color32) -> Self {
        self.paint_swatch(label, move |painter, rect| {
            painter.rect_filled(rect, 0.0, color);
        })
    }

    /// A key that repeats a pattern used on the data. Painting is clipped to the swatch.
    pub fn paint_swatch(
        mut self,
        label: impl Into<String>,
        paint: impl Fn(&Painter, Rect) + 'static,
    ) -> Self {
        self.swatches.push((label.into(), Box::new(paint)));
        self
    }

    /// Draw left to right instead of bottom to top.
    pub fn horizontal(mut self) -> Self {
        self.horizontal = true;
        self
    }

    /// Its box (default 120 by 200). The legend also fits the available space. It is taller only
    /// where the title, a short ramp and the swatches need more, since a missing swatch would leave
    /// a color of the data without a name.
    pub fn size(mut self, width: f32, height: f32) -> Self {
        self.size = vec2(
            length_or(width, self.size.x),
            length_or(height, self.size.y),
        );
        self
    }

    fn empty(&self) -> bool {
        self.stops.len() < 2 || self.ticks.is_empty()
    }

    fn summary(&self) -> String {
        let mut labels = Vec::new();
        if self.empty() {
            labels.push("No data");
        } else {
            labels.extend(self.ticks.iter().map(|(_, label)| label.as_str()));
        }
        labels.extend(self.swatches.iter().map(|(label, _)| label.as_str()));
        labels.join(", ")
    }

    fn cross_section(&self, bar: Rect, t: f32) -> [Pos2; 2] {
        if self.horizontal {
            let x = bar.left() + t * bar.width();
            [pos2(x, bar.top()), pos2(x, bar.bottom())]
        } else {
            let y = bar.bottom() - t * bar.height();
            [pos2(bar.left(), y), pos2(bar.right(), y)]
        }
    }

    fn ramp(&self, painter: &Painter, bar: Rect, stroke: Stroke) {
        let mut mesh = Mesh::default();
        for &(position, color) in &self.stops {
            let Ok(k) = u32::try_from(mesh.vertices.len()) else {
                return;
            };
            for point in self.cross_section(bar, position) {
                mesh.colored_vertex(point, color);
            }
            if k >= 2 {
                mesh.add_triangle(k - 2, k - 1, k);
                mesh.add_triangle(k - 1, k, k + 1);
            }
        }
        painter.add(Shape::mesh(mesh));
        for &t in &self.lines {
            painter.line_segment(self.cross_section(bar, t), stroke);
        }
        painter.rect_stroke(bar, 0.0, stroke, StrokeKind::Inside);
    }
}

impl Widget for ColorLegend {
    fn ui(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let font = theme.control_font(Size::Sm, Weight::Regular);
        let line = theme.line_height(font.size);
        let thickness = Size::Sm.icon_size(theme.tokens);
        let gap = ui.spacing().item_spacing.x / 2.0;
        let ink = theme.text();
        let title = if self.unit.is_empty() {
            self.title.clone()
        } else {
            format!("{} [{}]", self.title, self.unit)
        };
        let rows = (LEAST_ROWS + self.swatches.len()) as f32;
        let wanted = vec2(self.size.x, self.size.y.max(rows * line));
        let (rect, response) = ui.allocate_exact_size(
            wanted.min(ui.available_size()).max(Vec2::ZERO),
            Sense::hover(),
        );
        access::info_labeled(&response, Role::Image, true, &title);
        access::accesskit_node(ui.ctx(), response.id, &mut |node| {
            node.set_description(self.summary());
        });
        if !rect.is_positive() || !ui.is_rect_visible(rect) {
            return response;
        }
        let painter = ui.painter_at(rect);
        let label = |text: &str, width: f32| {
            WidgetText::from(text).into_galley(
                ui,
                Some(egui::TextWrapMode::Truncate),
                width.max(0.0),
                font.clone(),
            )
        };
        let heading = label(&title, rect.width());
        painter.galley(rect.min, heading, ink);
        let top = rect.top() + line;
        let notes = (self.swatches.len() as f32 * line)
            .min((rect.height() - LEAST_ROWS as f32 * line).max(0.0));
        let bottom = rect.bottom() - (notes / line).floor() * line;
        let left = rect.left();
        for (i, (name, paint)) in self.swatches.iter().enumerate() {
            let y = bottom + i as f32 * line;
            if y + line > rect.bottom() || rect.width() <= thickness + gap {
                break;
            }
            let key = Rect::from_min_size(
                pos2(left, y + (line - thickness) / 2.0),
                Vec2::splat(thickness),
            );
            paint(&painter.with_clip_rect(key), key);
            painter.rect_stroke(
                key,
                0.0,
                Stroke::new(1.0, theme.border_strong()),
                StrokeKind::Inside,
            );
            let text = label(name, rect.width() - thickness - gap);
            painter.galley(pos2(key.right() + gap, y), text, ink);
        }
        let bar = if self.horizontal {
            Rect::from_min_max(
                pos2(left, top),
                pos2(rect.right(), (top + thickness).min(bottom - line - gap)),
            )
        } else {
            Rect::from_min_max(
                pos2(left, top + line / 2.0),
                pos2(left + thickness.min(rect.width()), bottom - line / 2.0),
            )
        };
        if self.empty() {
            painter.galley(
                pos2(left, top),
                label("No data", rect.width()),
                theme.muted(),
            );
        } else if bar.is_positive() {
            let stroke = Stroke::new(1.0, ink);
            self.ramp(&painter, bar, stroke);
            // Reserve the ends before fitting any of the intermediate labels.
            let mut occupied: Vec<Rect> = Vec::new();
            let mut ticks = self.ticks.iter();
            let ends = [ticks.next(), ticks.next_back()];
            for (t, value) in ends.into_iter().flatten().chain(ticks) {
                let [_, point] = self.cross_section(bar, *t);
                let (mark, width) = if self.horizontal {
                    (point + vec2(0.0, gap), (rect.width() - gap) / 2.0)
                } else {
                    (point + vec2(gap, 0.0), rect.right() - point.x - 2.0 * gap)
                };
                if width <= 0.0 {
                    break;
                }
                let text = label(value, width);
                let size = text.size();
                let pos = if self.horizontal {
                    let x = (mark.x - size.x / 2.0).clamp(left, (rect.right() - size.x).max(left));
                    pos2(x, mark.y)
                } else {
                    pos2(mark.x + gap, mark.y - size.y / 2.0)
                };
                let bounds = Rect::from_min_size(pos, size);
                if occupied.iter().any(|other| other.intersects(bounds)) {
                    continue;
                }
                occupied.push(bounds.expand(gap / 2.0));
                painter.line_segment([point, mark], stroke);
                painter.galley(pos, text, ink);
            }
        }
        response.on_hover_text(format!("{title}\n{}", self.summary()))
    }
}
