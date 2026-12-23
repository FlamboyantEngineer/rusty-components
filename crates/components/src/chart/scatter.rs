//! Scatter chart (RC-CHART-10).

use std::hash::Hash;

use egui::{Stroke, Ui, pos2};
use rusty_theme::Theme;

use super::frame::{self, Parts, Side, Table};
use super::marks::{self, Hit, Mark, Nav, Tip};
use super::scale::{Linear, tick_count};
use super::{Options, Spread, format, frame_options, series_color, values_summary};
use crate::Tone;
use crate::layout::length_or;

/// One observation: an x, a y and an optional label. A coordinate that is not a finite number
/// draws nothing.
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct ScatterPoint {
    x: f64,
    y: f64,
    label: Option<String>,
}

impl ScatterPoint {
    /// An observation at `x`, `y`.
    pub fn new(x: f64, y: f64) -> Self {
        Self { x, y, label: None }
    }

    /// Names the observation in its tooltip, its name and the table.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    fn drawn(&self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }
}

impl From<(f64, f64)> for ScatterPoint {
    fn from((x, y): (f64, f64)) -> Self {
        Self::new(x, y)
    }
}

/// One series of a scatter chart; its observations are keyed by their position in it.
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct ScatterSeries {
    id: String,
    label: String,
    tone: Option<Tone>,
    points: Vec<ScatterPoint>,
}

impl ScatterSeries {
    /// A series named `label`, keyed by `id`.
    pub fn new<P: Into<ScatterPoint>>(
        id: impl Into<String>,
        label: impl Into<String>,
        points: impl IntoIterator<Item = P>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            tone: None,
            points: points.into_iter().map(Into::into).collect(),
        }
    }

    /// Colors the series with a tone instead of its category color.
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = Some(tone);
        self
    }
}

/// A scatter chart: observations on two linear axes (RC-CHART-10).
#[must_use]
pub struct ScatterChart {
    id_salt: egui::IdSalt,
    label: String,
    series: Vec<ScatterSeries>,
    height: f32,
    x_range: (Option<f64>, Option<f64>),
    y_range: (Option<f64>, Option<f64>),
    x_label: String,
    y_label: String,
    options: Options,
}

/// A nice extent of `values`; one value widens by a tenth of it either side, or by 1 for zero.
fn extent(values: impl Iterator<Item = f64>) -> (f64, f64) {
    let (low, high) = values.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), value| {
        (low.min(value), high.max(value))
    });
    if !low.is_finite() {
        return (0.0, 1.0);
    }
    if super::same(low, high) {
        let widen = if low == 0.0 { 1.0 } else { low.abs() / 10.0 };
        return ((low - widen).max(f64::MIN), (high + widen).min(f64::MAX));
    }
    (low, high)
}

impl ScatterChart {
    /// A chart titled `label`; `id_salt` keys its state.
    pub fn new(id_salt: impl Hash + std::fmt::Debug, label: impl Into<String>) -> Self {
        Self {
            id_salt: egui::IdSalt::new(id_salt),
            label: label.into(),
            series: Vec::new(),
            height: 240.0,
            x_range: (None, None),
            y_range: (None, None),
            x_label: "x".to_owned(),
            y_label: "y".to_owned(),
            options: Options::default(),
        }
    }

    /// Adds a series.
    pub fn series(mut self, series: ScatterSeries) -> Self {
        self.series.push(series);
        self
    }

    /// The drawing's height in points, 240 by default; one that is not finite or is below zero
    /// leaves it as it was.
    pub fn height(mut self, height: f32) -> Self {
        self.height = length_or(height, self.height);
        self
    }

    /// Fixes either end of the x axis; `None` follows the data.
    pub fn x_range(mut self, low: Option<f64>, high: Option<f64>) -> Self {
        self.x_range = (low, high);
        self
    }

    /// Fixes either end of the y axis; `None` follows the data.
    pub fn y_range(mut self, low: Option<f64>, high: Option<f64>) -> Self {
        self.y_range = (low, high);
        self
    }

    /// Names the x axis in names, tooltips and the table, `x` by default.
    pub fn x_label(mut self, label: impl Into<String>) -> Self {
        self.x_label = label.into();
        self
    }

    /// Names the y axis, `y` by default.
    pub fn y_label(mut self, label: impl Into<String>) -> Self {
        self.y_label = label.into();
        self
    }

    frame_options!();

    /// How far apart the x and the y values of every series are, hidden ones too.
    fn spans(&self) -> (f64, f64) {
        let span = |read: fn(&ScatterPoint) -> f64| {
            let points = self.series.iter().flat_map(|series| &series.points);
            Spread::of(points.map(read).filter(|value| value.is_finite())).span()
        };
        (span(|point| point.x), span(|point| point.y))
    }

    fn coordinates(&self, point: &ScatterPoint, (across, up): (f64, f64)) -> String {
        format!(
            "{} {}, {} {}",
            self.x_label,
            format::number_in(point.x, across),
            self.y_label,
            format::number_in(point.y, up)
        )
    }

    /// Draws the chart.
    pub fn show(self, ui: &mut Ui) -> frame::ChartResponse {
        let id = ui.make_persistent_id(self.id_salt);
        let memory = frame::Memory::load(ui, id, &self.options);
        let theme = Theme::of(ui);
        let shown: Vec<(usize, &ScatterSeries)> = self
            .series
            .iter()
            .enumerate()
            .filter(|(_, series)| !memory.is_hidden(&series.id))
            .collect();
        let ys = Spread::of(
            shown
                .iter()
                .flat_map(|(_, series)| series.points.iter())
                .filter(|point| point.drawn())
                .map(|point| point.y),
        );
        let legend = self.options.legend(
            &theme,
            self.series.len() > 1 || !memory.hidden.is_empty(),
            false,
            &mut self
                .series
                .iter()
                .map(|series| (series.id.as_str(), series.label.as_str(), series.tone)),
        );
        let (across, up) = self.spans();
        let blank = |value: f64, span: f64| {
            if value.is_finite() {
                format::number_in(value, span)
            } else {
                String::new()
            }
        };
        let table = |_: &frame::Memory| Table {
            columns: vec![
                "Point".to_owned(),
                "Series".to_owned(),
                self.x_label.clone(),
                self.y_label.clone(),
            ],
            rows: self
                .series
                .iter()
                .flat_map(|series| {
                    series.points.iter().enumerate().map(|(index, point)| {
                        vec![
                            point
                                .label
                                .clone()
                                .unwrap_or_else(|| (index + 1).to_string()),
                            series.label.clone(),
                            blank(point.x, across),
                            blank(point.y, up),
                        ]
                    })
                })
                .collect(),
        };
        let parts = Parts {
            summary: values_summary(shown.len(), ys, &[], up),
            empty: ys.count == 0,
            legend,
            table: &table,
        };
        frame::show(
            ui,
            id,
            &self.label,
            &self.options,
            memory,
            &parts,
            |ui, memory| self.draw(ui, id, memory, &shown),
        )
    }

    fn draw(
        &self,
        ui: &mut Ui,
        id: egui::Id,
        memory: &mut frame::Memory,
        shown: &[(usize, &ScatterSeries)],
    ) -> Option<frame::ValueRef> {
        let theme = Theme::of(ui);
        let (top, bottom, right) = (8.0, 24.0, 24.0);
        let drawn = || {
            shown
                .iter()
                .flat_map(|(_, series)| series.points.iter())
                .filter(|point| point.drawn())
        };
        let length = self.height - top - bottom;
        let ys = Linear::bounded(
            extent(drawn().map(|point| point.y)),
            self.y_range,
            (length, 0.0),
            tick_count(length, 40.0),
        );
        let left = frame::widest_label(ui, ys.ticks().into_iter().map(|t| ys.label(t))) + 12.0;
        let (_, plot) = frame::plot_rect(ui, self.height, (top, right, bottom, left));
        let ys = Linear {
            range: (plot.max.y, plot.min.y),
            ..ys
        };
        let xs = Linear::bounded(
            extent(drawn().map(|point| point.x)),
            self.x_range,
            (plot.min.x, plot.max.x),
            tick_count(plot.width(), 80.0),
        );
        frame::paint_axis(ui, plot, Side::Left, &ys.tick_marks(), true);
        frame::paint_axis(ui, plot, Side::Bottom, &xs.tick_marks(), true);
        let mut marks = Vec::new();
        for (row, (slot, series)) in shown.iter().enumerate() {
            let color = series_color(&theme, *slot, series.tone);
            let mut order: Vec<(usize, &_)> = series
                .points
                .iter()
                .enumerate()
                .filter(|(_, point)| point.drawn())
                .collect();
            order.sort_by(|(_, a), (_, b)| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
            let mut seen = marks::Places::default();
            for (index, point) in order {
                // A labelled observation is itself wherever it moves, another is its coordinates.
                let place = match &point.label {
                    Some(label) => seen.next(label),
                    None => seen.next((point.x.to_bits(), point.y.to_bits())),
                };
                marks.push(Mark {
                    key: (series.id.clone(), place),
                    index,
                    row,
                    along: point.x,
                    hit: Hit::Circle(pos2(xs.map_clamped(point.x), ys.map_clamped(point.y)), 4.0),
                    color,
                });
            }
        }
        let spans = self.spans();
        let describe = |_: usize, mark: &Mark| {
            let series = shown.get(mark.row)?.1;
            let point = series.points.get(mark.index)?;
            let coordinates = self.coordinates(point, spans);
            let name = match &point.label {
                Some(label) => format!("{}, {label}: {coordinates}", series.label),
                None => format!("{}: {coordinates}", series.label),
            };
            let tip = Tip {
                title: point.label.clone(),
                label: series.label.clone(),
                value: coordinates,
            };
            Some((name, tip))
        };
        let state = marks::interact(
            ui,
            id,
            memory,
            &marks,
            Nav::Series { swap: false },
            plot,
            &describe,
        );
        let painter = ui.painter();
        for (index, mark) in marks.iter().enumerate() {
            let Hit::Circle(centre, radius) = mark.hit else {
                continue;
            };
            let color = mark.color;
            let fill = if state.is_active(index) {
                color
            } else {
                color.gamma_multiply(0.6)
            };
            let stroke = if state.has_ring(index) {
                Stroke::new(3.0, theme.focus())
            } else {
                Stroke::new(1.0, color)
            };
            // An SVG stroke straddles the circle's edge; egui's lies outside it.
            painter.circle(centre, radius - stroke.width / 2.0, fill, stroke);
        }
        marks::active_ref(&marks, state)
    }
}
