//! Sparkline (RC-CHART-12, RC-CHART-13): a word-sized line with no axes.

use egui::{Mesh, Pos2, Response, Role, Sense, Shape, Stroke, Ui, Vec2, Widget, WidgetInfo, pos2};
use rusty_theme::Theme;

use super::format;
use crate::Tone;

/// Line or area.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SparklineVariant {
    /// A line. The default.
    #[default]
    Line,
    /// A line over a faint area toward zero.
    Area,
}

/// A marked point of a sparkline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SparklineMarker {
    /// The first lowest value, in the danger color.
    Min,
    /// The first highest value, in the success color.
    Max,
    /// The last finite value, in the accent.
    Last,
}

/// A series drawn as a word-sized line, an image named by its label and described by its
/// lowest, highest and last values (RC-CHART-12).
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// ui.add(rusty_components::Sparkline::new([4.0, 9.0, 18.0, 15.0]).label("Sign-ins this week"));
/// # });
/// ```
#[must_use]
pub struct Sparkline {
    values: Vec<f64>,
    label: String,
    size: Vec2,
    variant: SparklineVariant,
    markers: Vec<SparklineMarker>,
    min_value: Option<f64>,
    max_value: Option<f64>,
}

/// The box's inset that keeps edge markers whole.
const INSET: f32 = 3.0;

impl Sparkline {
    /// A sparkline of `values`; a value that is not finite leaves a gap.
    pub fn new(values: impl IntoIterator<Item = f64>) -> Self {
        Self {
            values: values.into_iter().collect(),
            label: String::new(),
            size: Vec2::new(80.0, 24.0),
            variant: SparklineVariant::default(),
            markers: Vec::new(),
            min_value: None,
            max_value: None,
        }
    }

    /// Names the image.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// The box, 80 by 24 by default.
    pub fn size(mut self, width: f32, height: f32) -> Self {
        self.size = Vec2::new(width, height);
        self
    }

    /// Line or area.
    pub fn variant(mut self, variant: SparklineVariant) -> Self {
        self.variant = variant;
        self
    }

    /// Marks the lowest, highest or last value.
    pub fn markers(mut self, markers: impl IntoIterator<Item = SparklineMarker>) -> Self {
        self.markers = markers.into_iter().collect();
        self
    }

    /// The value at the bottom edge, by default the lowest.
    pub fn min_value(mut self, value: f64) -> Self {
        self.min_value = Some(value);
        self
    }

    /// The value at the top edge, by default the highest.
    pub fn max_value(mut self, value: f64) -> Self {
        self.max_value = Some(value);
        self
    }

    /// `Low 4, high 18, last 15`, or `No data` (RC-CHART-13.2).
    pub fn summary(&self) -> String {
        let finite: Vec<(usize, f64)> = self.finite().collect();
        let Some(&(_, last)) = finite.last() else {
            return "No data".to_owned();
        };
        let low = finite.iter().map(|(_, v)| *v).fold(f64::INFINITY, f64::min);
        let high = finite
            .iter()
            .map(|(_, v)| *v)
            .fold(f64::NEG_INFINITY, f64::max);
        format!(
            "Low {}, high {}, last {}",
            format::number(low),
            format::number(high),
            format::number(last)
        )
    }

    fn finite(&self) -> impl Iterator<Item = (usize, f64)> + '_ {
        self.values
            .iter()
            .copied()
            .enumerate()
            .filter(|(_, value)| value.is_finite())
    }

    /// The bottom and top values.
    fn bounds(&self) -> (f64, f64) {
        let low = self.finite().map(|(_, v)| v).fold(f64::INFINITY, f64::min);
        let high = self
            .finite()
            .map(|(_, v)| v)
            .fold(f64::NEG_INFINITY, f64::max);
        (
            self.min_value.unwrap_or(low),
            self.max_value.unwrap_or(high),
        )
    }
}

impl Widget for Sparkline {
    fn ui(self, ui: &mut Ui) -> Response {
        let (rect, response) = ui.allocate_exact_size(self.size, Sense::hover());
        let name = if self.label.is_empty() {
            self.summary()
        } else {
            self.label.clone()
        };
        response.widget_info(|| WidgetInfo::labeled(Role::Image, true, &name));
        let summary = self.summary();
        ui.ctx()
            .accesskit_node_builder(response.id, |node| node.set_description(summary));
        if !ui.is_rect_visible(rect) {
            return response;
        }
        let theme = Theme::of(ui);
        let color = theme.accent();
        let (low, high) = self.bounds();
        let count = self.values.len();
        let x_at = |index: usize| {
            if count <= 1 {
                rect.center().x
            } else {
                rect.min.x
                    + INSET
                    + (rect.width() - INSET * 2.0) * index as f32 / (count - 1) as f32
            }
        };
        let y_of = |value: f64| {
            let value = value.clamp(low.min(high), low.max(high));
            if high <= low {
                rect.center().y
            } else {
                let ratio = ((value - low) / (high - low)) as f32;
                rect.max.y - INSET - ratio * (rect.height() - INSET * 2.0)
            }
        };
        let zero = if low <= 0.0 && 0.0 <= high {
            y_of(0.0)
        } else if low > 0.0 || (super::same(high, low) && low >= 0.0) {
            rect.max.y - INSET
        } else {
            rect.min.y + INSET
        };
        let mut runs: Vec<Vec<Pos2>> = vec![Vec::new()];
        for (index, value) in self.values.iter().enumerate() {
            if value.is_finite() {
                if let Some(run) = runs.last_mut() {
                    run.push(pos2(x_at(index), y_of(*value)));
                }
            } else if runs.last().is_some_and(|run| !run.is_empty()) {
                runs.push(Vec::new());
            }
        }
        let painter = ui.painter();
        for run in runs.iter().filter(|run| run.len() > 1) {
            if self.variant == SparklineVariant::Area {
                let mut mesh = Mesh::default();
                for pair in run.windows(2) {
                    let base = mesh.vertices.len() as u32;
                    for point in [
                        pair[0],
                        pair[1],
                        pos2(pair[1].x, zero),
                        pos2(pair[0].x, zero),
                    ] {
                        mesh.colored_vertex(point, color.gamma_multiply(0.15));
                    }
                    mesh.add_triangle(base, base + 1, base + 2);
                    mesh.add_triangle(base, base + 2, base + 3);
                }
                painter.add(Shape::mesh(mesh));
            }
            painter.add(Shape::line(run.clone(), Stroke::new(1.5, color)));
        }
        for run in runs.iter().filter(|run| run.len() == 1) {
            painter.circle_filled(run[0], 1.5, color);
        }
        let finite: Vec<(usize, f64)> = self.finite().collect();
        let first_by = |better: fn(f64, f64) -> bool| {
            finite
                .iter()
                .copied()
                .reduce(|best, next| if better(next.1, best.1) { next } else { best })
        };
        for marker in &self.markers {
            let (point, fill) = match marker {
                SparklineMarker::Min => (first_by(|a, b| a < b), Tone::Danger.color(&theme)),
                SparklineMarker::Max => (first_by(|a, b| a > b), Tone::Success.color(&theme)),
                SparklineMarker::Last => (finite.last().copied(), color),
            };
            if let Some((index, value)) = point {
                painter.circle(
                    pos2(x_at(index), y_of(value)),
                    2.0,
                    fill,
                    Stroke::new(1.0, theme.canvas()),
                );
            }
        }
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_reads_low_high_and_last() {
        let line = Sparkline::new([4.0, f64::NAN, 18.0, 15.0, f64::NAN]);
        assert_eq!(line.summary(), "Low 4, high 18, last 15");
        assert_eq!(Sparkline::new([f64::NAN]).summary(), "No data");
    }
}
