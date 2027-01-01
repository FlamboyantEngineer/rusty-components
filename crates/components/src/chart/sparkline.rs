//! Sparkline (RC-CHART-12, RC-CHART-13): a word-sized line with no axes.

use crate::common::{access, setters};
use egui::{Pos2, Response, Role, Sense, Shape, Stroke, Ui, Vec2, Widget, WidgetInfo, pos2};
use rusty_theme::Theme;

use super::scale::{finite_end, fraction};
use super::{Spread, format, path};
use crate::Tone;
use crate::layout::length_or;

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

    /// The box, 80 by 24 by default; a side that is not finite or is below zero stays as it was.
    pub fn size(mut self, width: f32, height: f32) -> Self {
        self.size = Vec2::new(
            length_or(width, self.size.x),
            length_or(height, self.size.y),
        );
        self
    }

    setters! {
        /// Line or area.
        variant(variant: SparklineVariant) = variant;
        /// Marks the lowest, highest or last value.
        markers(markers: impl IntoIterator<Item = SparklineMarker>) = markers.into_iter().collect();
        /// The value at the bottom edge, by default the lowest.
        min_value(value: f64) = Some(value);
        /// The value at the top edge, by default the highest.
        max_value(value: f64) = Some(value);
    }

    /// `Low 4, high 18, last 15`, or `No data` (RC-CHART-13.2).
    pub fn summary(&self) -> String {
        let mut last = None;
        let spread = Spread::of(self.finite().map(|(_, value)| {
            last = Some(value);
            value
        }));
        let Some(last) = last else {
            return "No data".to_owned();
        };
        format!(
            "Low {}, high {}, last {}",
            format::number_in(spread.low, spread.span()),
            format::number_in(spread.high, spread.span()),
            format::number_in(last, spread.span())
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
        let Spread { low, high, .. } = Spread::of(self.finite().map(|(_, value)| value));
        (
            finite_end(self.min_value).unwrap_or(low),
            finite_end(self.max_value).unwrap_or(high),
        )
    }
}

impl Widget for Sparkline {
    fn ui(self, ui: &mut Ui) -> Response {
        let (rect, response) = ui.allocate_exact_size(self.size, Sense::hover());
        // The name and description are built only when a screen reader asks (egui calls these
        // closures only then).
        access::widget_info(&response, &|| {
            let name = if self.label.is_empty() {
                self.summary()
            } else {
                self.label.clone()
            };
            WidgetInfo::labeled(Role::Image, true, name)
        });
        access::accesskit_node(ui.ctx(), response.id, &mut |node| {
            node.set_description(self.summary());
        });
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
        // `low` sits at the bottom and `high` at the top, also when `low` is the higher: a
        // reversed pair draws upside down (ui's sparkline scale).
        let (bottom, top) = (rect.max.y - INSET, rect.min.y + INSET);
        let y_of = |value: f64| {
            let value = value.clamp(low.min(high), low.max(high));
            if high.partial_cmp(&low) == Some(std::cmp::Ordering::Equal) {
                rect.center().y
            } else {
                let ratio = fraction(value, (low, high)) as f32;
                bottom + ratio * (top - bottom)
            }
        };
        // The area meets zero inside the range, else the edge nearest zero (ui's `findBaseline`).
        let (low_edge, high_edge) = if low <= high {
            (bottom, top)
        } else {
            (top, bottom)
        };
        let zero = if 0.0 < low.min(high) {
            low_edge
        } else if 0.0 > low.max(high) {
            high_edge
        } else {
            y_of(0.0)
        };
        let runs: Vec<Vec<Pos2>> = path::runs(&self.values, |value| value.is_finite())
            .into_iter()
            .map(|(start, run)| {
                (start..)
                    .zip(run)
                    .map(|(index, value)| pos2(x_at(index), y_of(*value)))
                    .collect()
            })
            .collect();
        let painter = ui.painter();
        for run in runs.iter().filter(|run| run.len() > 1) {
            if self.variant == SparklineVariant::Area {
                let edges = run.iter().map(|point| Some((*point, pos2(point.x, zero))));
                painter.add(path::strip(edges, color.gamma_multiply(0.15)));
            }
            painter.add(Shape::line(run.clone(), Stroke::new(1.5, color)));
        }
        for run in runs.iter().filter(|run| run.len() == 1) {
            if let Some(&point) = run.first() {
                painter.circle_filled(point, 1.5, color);
            }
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
                // `r={2}`, whose edge straddles it.
                crate::common::paint_ring(
                    painter,
                    pos2(x_at(index), y_of(value)),
                    2.5,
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
