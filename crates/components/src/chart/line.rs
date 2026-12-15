//! Line chart (RC-CHART-6).

use std::hash::Hash;

use egui::{Color32, Mesh, Pos2, Rect, Sense, Shape, Stroke, Ui, pos2, vec2};
use rusty_theme::Theme;

use super::format::Date;
use super::frame::{self, LegendItem, Parts, RefAxis, Side, Table, Tick};
use super::marks::{self, Hit, Mark, Nav, Tip};
use super::scale::{Linear, tick_count, time_ticks};
use super::{Options, Reference, XValue, format, frame_options, series_color, values_summary};
use crate::Tone;

/// One series of a line chart: points of an x (a number or a day) and a y; a y that is not a
/// finite number is missing and breaks the line.
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct LineSeries {
    id: String,
    label: String,
    tone: Option<Tone>,
    points: Vec<(XValue, f64)>,
}

impl LineSeries {
    /// A series named `label`, keyed by `id`.
    pub fn new<X: Into<XValue>>(
        id: impl Into<String>,
        label: impl Into<String>,
        points: impl IntoIterator<Item = (X, f64)>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            tone: None,
            points: points.into_iter().map(|(x, y)| (x.into(), y)).collect(),
        }
    }

    /// Colors the series with a tone; a neutral one is dashed.
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = Some(tone);
        self
    }
}

/// Lines, or lines over filled areas.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LineVariant {
    /// Lines and points. The default.
    #[default]
    Line,
    /// Also fills under each line, toward zero or the edge nearest it.
    Area,
}

/// A line chart over numbers or days (RC-CHART-6).
#[must_use]
pub struct LineChart {
    id_salt: egui::IdSalt,
    label: String,
    series: Vec<LineSeries>,
    variant: LineVariant,
    height: f32,
    min_value: Option<f64>,
    max_value: Option<f64>,
    references: Vec<Reference>,
    x_references: Vec<Reference>,
    connects_missing: bool,
    downsample: Option<bool>,
    category_label: String,
    options: Options,
}

/// A series' readable points in x order: x on the axis, y (maybe missing), and the place.
struct Read<'a> {
    slot: usize,
    series: &'a LineSeries,
    points: Vec<(f64, f64, XValue)>,
}

impl LineChart {
    /// A chart titled `label`; `id_salt` keys its state.
    pub fn new(id_salt: impl Hash + std::fmt::Debug, label: impl Into<String>) -> Self {
        Self {
            id_salt: egui::IdSalt::new(id_salt),
            label: label.into(),
            series: Vec::new(),
            variant: LineVariant::default(),
            height: 240.0,
            min_value: None,
            max_value: None,
            references: Vec::new(),
            x_references: Vec::new(),
            connects_missing: false,
            downsample: None,
            category_label: "Category".to_owned(),
            options: Options::default(),
        }
    }

    /// Adds a series.
    pub fn series(mut self, series: LineSeries) -> Self {
        self.series.push(series);
        self
    }

    /// Lines or areas.
    pub fn variant(mut self, variant: LineVariant) -> Self {
        self.variant = variant;
        self
    }

    /// The drawing's height in points, 240 by default.
    pub fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }

    /// Fixes the value axis's low end.
    pub fn min_value(mut self, value: f64) -> Self {
        self.min_value = Some(value);
        self
    }

    /// Fixes the value axis's high end.
    pub fn max_value(mut self, value: f64) -> Self {
        self.max_value = Some(value);
        self
    }

    /// Adds a reference along the value axis.
    pub fn reference(mut self, reference: Reference) -> Self {
        self.references.push(reference);
        self
    }

    /// Adds a reference along the x axis.
    pub fn x_reference(mut self, reference: Reference) -> Self {
        self.x_references.push(reference);
        self
    }

    /// Draws lines straight across missing values instead of breaking them.
    pub fn connects_missing(mut self, connects: bool) -> Self {
        self.connects_missing = connects;
        self
    }

    /// Keeps only each pixel column's first, lowest, highest and last value (`true`), or every
    /// value (`false`). By default a run longer than twice the plot's width is downsampled.
    pub fn downsample(mut self, downsample: bool) -> Self {
        self.downsample = Some(downsample);
        self
    }

    /// Heads the table's x column, `Category` by default.
    pub fn category_label(mut self, label: impl Into<String>) -> Self {
        self.category_label = label.into();
        self
    }

    frame_options!();

    /// Whether the x axis reads days: the first point decides.
    fn dates(&self) -> bool {
        self.series
            .iter()
            .find_map(|series| series.points.first())
            .is_some_and(|(x, _)| matches!(x, XValue::Date(_)))
    }

    fn read(&self, memory: &frame::Memory, dates: bool) -> Vec<Read<'_>> {
        self.series
            .iter()
            .enumerate()
            .filter(|(_, series)| !memory.is_hidden(&series.id))
            .map(|(slot, series)| {
                let mut points: Vec<(f64, f64, XValue)> = series
                    .points
                    .iter()
                    .filter_map(|(x, y)| x.read(dates).map(|read| (read, *y, *x)))
                    .collect();
                points.sort_by(|a, b| a.0.total_cmp(&b.0));
                Read {
                    slot,
                    series,
                    points,
                }
            })
            .collect()
    }

    fn table(&self, dates: bool) -> Table {
        let mut xs: Vec<(f64, XValue)> = self
            .series
            .iter()
            .flat_map(|series| series.points.iter())
            .filter_map(|(x, _)| x.read(dates).map(|read| (read, *x)))
            .collect();
        xs.sort_by(|a, b| a.0.total_cmp(&b.0));
        xs.dedup_by(|a, b| super::same(a.0, b.0));
        Table {
            columns: std::iter::once(self.category_label.clone())
                .chain(self.series.iter().map(|series| series.label.clone()))
                .collect(),
            rows: xs
                .iter()
                .map(|(read, x)| {
                    std::iter::once(x.text())
                        .chain(self.series.iter().map(|series| {
                            series
                                .points
                                .iter()
                                .find(|(other, _)| other.read(dates) == Some(*read))
                                .filter(|(_, y)| y.is_finite())
                                .map_or_else(String::new, |(_, y)| format::number(*y))
                        }))
                        .collect()
                })
                .collect(),
        }
    }

    /// Draws the chart.
    pub fn show(self, ui: &mut Ui) -> frame::ChartResponse {
        let id = ui.make_persistent_id(self.id_salt);
        let memory = frame::Memory::load(ui, id, &self.options);
        let theme = Theme::of(ui);
        let dates = self.dates();
        let read = self.read(&memory, dates);
        let values: Vec<f64> = read
            .iter()
            .flat_map(|series| series.points.iter().map(|point| point.1))
            .filter(|y| y.is_finite())
            .collect();
        let legend = self
            .options
            .show_legend
            .unwrap_or(self.series.len() > 1 || !memory.hidden.is_empty())
            .then(|| {
                self.series
                    .iter()
                    .enumerate()
                    .map(|(slot, series)| LegendItem {
                        id: series.id.clone(),
                        label: series.label.clone(),
                        color: series_color(&theme, slot, series.tone),
                    })
                    .collect()
            });
        let mut summary = values_summary(read.len(), &values, &self.references, false);
        let marked: Vec<String> = self
            .x_references
            .iter()
            .filter_map(|reference| reference.summary(dates))
            .collect();
        if !marked.is_empty() {
            let joiner = if summary.contains(". Marked: ") {
                ", "
            } else {
                ". Marked: "
            };
            summary = format!("{summary}{joiner}{}", super::join_list(&marked));
        }
        let table = |_: &frame::Memory| self.table(dates);
        let parts = Parts {
            summary,
            empty: values.is_empty(),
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
            |ui, memory| self.draw(ui, id, memory, &read, dates),
        )
    }

    #[allow(clippy::too_many_lines)]
    fn draw(
        &self,
        ui: &mut Ui,
        id: egui::Id,
        memory: &mut frame::Memory,
        read: &[Read<'_>],
        dates: bool,
    ) -> Option<frame::ValueRef> {
        let theme = Theme::of(ui);
        let width = ui.available_width();
        // The plot leaves 8 above, 24 below and 24 to the right (RC-CHART-4.6).
        let (top, bottom, right) = (8.0, 24.0, 24.0);
        let length = self.height - top - bottom;
        let ys = read
            .iter()
            .flat_map(|series| series.points.iter().map(|point| point.1))
            .filter(|y| y.is_finite());
        let (low, high) = ys.fold((0.0f64, 0.0f64), |(low, high), y| (low.min(y), high.max(y)));
        let values = Linear::bounded(
            (low, high),
            (self.min_value, self.max_value),
            (length, 0.0),
            tick_count(length, 40.0),
        );
        let left =
            frame::widest_label(ui, values.ticks().into_iter().map(|t| values.label(t))) + 12.0;
        let (rect, _) = ui.allocate_exact_size(vec2(width, self.height), Sense::hover());
        let plot = Rect::from_min_max(
            pos2(rect.min.x + left, rect.min.y + top),
            pos2(
                (rect.max.x - right).max(rect.min.x + left),
                rect.max.y - bottom,
            ),
        );
        let values = Linear {
            range: (plot.max.y, plot.min.y),
            ..values
        };
        let xs = read
            .iter()
            .flat_map(|series| series.points.iter().map(|point| point.0));
        let (x_low, x_high) = xs.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), x| {
            (low.min(x), high.max(x))
        });
        let count = tick_count(plot.width(), 80.0);
        let xscale = Linear {
            domain: (x_low, x_high),
            range: (plot.min.x, plot.max.x),
            count,
        };
        let x_ticks: Vec<Tick> = if dates {
            let (unit, ticks) = time_ticks(
                Date::from_days(x_low as i64),
                Date::from_days(x_high as i64),
                count.min(8),
            );
            ticks
                .into_iter()
                .map(|date| Tick {
                    position: xscale.map(date.days() as f64),
                    label: unit.label(date),
                })
                .collect()
        } else {
            xscale
                .ticks()
                .into_iter()
                .map(|x| Tick {
                    position: xscale.map(x),
                    label: xscale.label(x),
                })
                .collect()
        };
        let y_ticks: Vec<Tick> = values
            .ticks()
            .into_iter()
            .map(|y| Tick {
                position: values.map(y),
                label: values.label(y),
            })
            .collect();
        frame::paint_axis(ui, plot, Side::Left, &y_ticks, true);
        frame::paint_axis(ui, plot, Side::Bottom, &x_ticks, false);
        frame::paint_references(ui, plot, RefAxis::Up, &self.references, &|value| {
            value.read(false).map(|value| values.map(value))
        });
        frame::paint_references(ui, plot, RefAxis::Across, &self.x_references, &|value| {
            value.read(dates).map(|value| xscale.map(value))
        });
        let (domain_low, domain_high) = values.extent();
        let baseline = values.map(0.0f64.clamp(domain_low, domain_high));
        let mut marks = Vec::new();
        let mut drawn: Vec<(Color32, bool, Vec<Vec<Pos2>>)> = Vec::new();
        for (row, series) in read.iter().enumerate() {
            let color = series_color(&theme, series.slot, series.series.tone);
            let place =
                |point: &(f64, f64, XValue)| pos2(xscale.map(point.0), values.map_clamped(point.1));
            let runs = runs(&series.points, self.connects_missing);
            let mut lines = Vec::new();
            for run in runs {
                let kept = self.keep(&series.points, &run, &xscale, plot.width());
                lines.push(
                    kept.iter()
                        .map(|index| place(&series.points[*index]))
                        .collect(),
                );
                for index in kept {
                    let point = &series.points[index];
                    let at = point.2.text();
                    let text = format::number(point.1);
                    marks.push(Mark {
                        key: (series.series.id.clone(), index),
                        row,
                        along: point.0,
                        hit: Hit::Circle(place(point), 3.0),
                        name: format!("{}, {at}: {text}", series.series.label),
                        tip: Tip {
                            title: Some(at),
                            color,
                            label: series.series.label.clone(),
                            value: text,
                        },
                    });
                }
            }
            drawn.push((color, series.series.tone == Some(Tone::Neutral), lines));
        }
        let state = marks::interact(ui, id, memory, &marks, Nav::Series { swap: false }, plot);
        let painter = ui.painter_at(rect);
        if self.variant == LineVariant::Area {
            for (color, _, lines) in &drawn {
                for line in lines {
                    painter.add(area(line, baseline, color.gamma_multiply(0.15)));
                }
            }
        }
        for (color, dashed, lines) in &drawn {
            let stroke = Stroke::new(2.0, *color);
            for line in lines.iter().filter(|line| line.len() > 1) {
                if *dashed {
                    painter.extend(Shape::dashed_line(line, stroke, 4.0, 4.0));
                } else {
                    painter.add(Shape::line(line.clone(), stroke));
                }
            }
        }
        for (index, mark) in marks.iter().enumerate() {
            let Hit::Circle(centre, radius) = mark.hit else {
                continue;
            };
            let fill = if state.is_active(index) {
                mark.tip.color
            } else {
                theme.canvas()
            };
            let stroke = if state.has_ring(index) {
                Stroke::new(3.0, theme.focus())
            } else {
                Stroke::new(2.0, mark.tip.color)
            };
            painter.circle(centre, radius, fill, stroke);
        }
        marks::active_ref(&marks, state)
    }

    /// The indices of `run` to draw: all of them, or each pixel column's first, lowest, highest
    /// and last (RC-CHART-6.6).
    fn keep(
        &self,
        points: &[(f64, f64, XValue)],
        run: &[usize],
        xscale: &Linear,
        width: f32,
    ) -> Vec<usize> {
        let sample = self.downsample.unwrap_or(run.len() as f32 > width * 2.0);
        if !sample {
            return run.to_vec();
        }
        let mut kept = Vec::new();
        let mut column: Vec<usize> = Vec::new();
        let flush = |column: &mut Vec<usize>, kept: &mut Vec<usize>| {
            if column.is_empty() {
                return;
            }
            let by_y = |a: &&usize, b: &&usize| points[**a].1.total_cmp(&points[**b].1);
            let lowest = *column.iter().min_by(by_y).unwrap_or(&column[0]);
            let highest = *column.iter().max_by(by_y).unwrap_or(&column[0]);
            let mut chosen = vec![column[0], lowest, highest, column[column.len() - 1]];
            chosen.sort_unstable();
            chosen.dedup();
            kept.extend(chosen);
            column.clear();
        };
        let mut current = None;
        for &index in run {
            let pixel = xscale.map(points[index].0).floor();
            if current != Some(pixel) {
                flush(&mut column, &mut kept);
                current = Some(pixel);
            }
            column.push(index);
        }
        flush(&mut column, &mut kept);
        kept
    }
}

/// The runs of finite values between missing ones, or one run across them.
fn runs(points: &[(f64, f64, XValue)], connects: bool) -> Vec<Vec<usize>> {
    let mut runs = vec![Vec::new()];
    for (index, point) in points.iter().enumerate() {
        if point.1.is_finite() {
            if let Some(run) = runs.last_mut() {
                run.push(index);
            }
        } else if !connects && runs.last().is_some_and(|run| !run.is_empty()) {
            runs.push(Vec::new());
        }
    }
    runs.retain(|run| !run.is_empty());
    runs
}

/// A filled area between `line` and the `baseline`, split where the line crosses it.
fn area(line: &[Pos2], baseline: f32, color: Color32) -> Shape {
    let mut mesh = Mesh::default();
    let mut quad = |a: Pos2, b: Pos2| {
        let base = mesh.vertices.len() as u32;
        for point in [a, b, pos2(b.x, baseline), pos2(a.x, baseline)] {
            mesh.colored_vertex(point, color);
        }
        mesh.add_triangle(base, base + 1, base + 2);
        mesh.add_triangle(base, base + 2, base + 3);
    };
    for pair in line.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let (da, db) = (a.y - baseline, b.y - baseline);
        if da * db < 0.0 {
            let t = da / (da - db);
            let cross = pos2(a.x + (b.x - a.x) * t, baseline);
            quad(a, cross);
            quad(cross, b);
        } else {
            quad(a, b);
        }
    }
    Shape::mesh(mesh)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_values_break_runs() {
        let points: Vec<(f64, f64, XValue)> = [1.0, f64::NAN, f64::NAN, 4.0, 5.0]
            .iter()
            .enumerate()
            .map(|(x, y)| (x as f64, *y, XValue::Number(x as f64)))
            .collect();
        assert_eq!(runs(&points, false), vec![vec![0], vec![3, 4]]);
        assert_eq!(runs(&points, true), vec![vec![0, 3, 4]]);
    }
}
