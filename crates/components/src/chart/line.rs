//! Line chart (RC-CHART-6).

use std::borrow::Cow;
use std::hash::Hash;

use egui::{Color32, Pos2, Shape, Stroke, Ui, pos2};
use rusty_theme::Theme;

use super::frame::{self, Parts, RefAxis, Side, Table, Tick};
use super::marks::{self, Hit, Mark, Nav, Tip};
use super::path;
use super::scale::{Linear, tick_count, time_ticks};
use super::{
    Options, Reference, Spread, XValue, format, frame_options, series, series_color, values_summary,
};
use crate::Tone;
use crate::common::sort::OrderOnce as _;
use crate::layout::length_or;
use crate::{Date, common::setters};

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

series!(LineSeries);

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
    points: bool,
    category_label: String,
    options: Options,
}

/// A series' readable points in x order.
struct Read<'a> {
    slot: usize,
    series: &'a LineSeries,
    /// The host's own points when they are in order and all readable, as they mostly are.
    points: Cow<'a, [(XValue, f64)]>,
    /// Where each of `points` stands in the host's list, when that is not where it stands here.
    host: Option<Vec<usize>>,
    dates: bool,
    /// The finite values' count and range.
    values: Spread,
    /// The lowest and highest x.
    xs: (f64, f64),
}

impl<'a> Read<'a> {
    fn new(slot: usize, series: &'a LineSeries, dates: bool) -> Self {
        let place = |(x, _): &(XValue, f64)| x.read(dates);
        // Values already in x order skip the copy and the sort (UIC-CHART-6.6).
        let ready = series.points.iter().all(|point| place(point).is_some())
            && series.points.is_sorted_by(|a, b| {
                place(a)
                    .zip(place(b))
                    .is_some_and(|(a, b)| a.total_cmp(&b).is_le())
            });
        let (points, host) = if ready {
            (Cow::Borrowed(series.points.as_slice()), None)
        } else {
            let mut places: Vec<(f64, usize)> = series
                .points
                .iter()
                .enumerate()
                .filter_map(|(index, point)| place(point).map(|x| (x, index)))
                .collect();
            // Every point of a long series each frame: a sort of its own is three times as fast.
            places.sort_by(|a, b| a.0.total_cmp(&b.0));
            let host: Vec<usize> = places.into_iter().map(|(_, index)| index).collect();
            let points = host.iter().filter_map(|index| series.points.get(*index));
            (Cow::Owned(points.copied().collect()), Some(host))
        };
        let ends = points
            .first()
            .and_then(place)
            .zip(points.last().and_then(place));
        let finite = points.iter().map(|point| point.1).filter(|y| y.is_finite());
        Self {
            slot,
            series,
            values: Spread::of(finite),
            xs: ends.unwrap_or((f64::INFINITY, f64::NEG_INFINITY)),
            points,
            host,
            dates,
        }
    }

    /// The x of one of `points` on the axis, which reads them all.
    fn x(&self, (x, _): &(XValue, f64)) -> f64 {
        x.read(self.dates).unwrap_or_default()
    }

    /// The point at `index`: x on the axis, y (maybe missing), and the place.
    fn at(&self, index: usize) -> Option<(f64, f64, XValue)> {
        let point = self.points.get(index)?;
        Some((self.x(point), point.1, point.0))
    }

    /// The host's index of the point at `index` (RC-CHART-4.7).
    fn host_index(&self, index: usize) -> usize {
        self.host
            .as_ref()
            .and_then(|host| host.get(index))
            .copied()
            .unwrap_or(index)
    }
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
            points: true,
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

    /// The drawing's height in points, 240 by default; one that is not finite or is below zero
    /// leaves it as it was.
    pub fn height(mut self, height: f32) -> Self {
        self.height = length_or(height, self.height);
        self
    }

    setters! {
        /// Fixes the value axis's low end.
        min_value(value: f64) = Some(value);
        /// Fixes the value axis's high end.
        max_value(value: f64) = Some(value);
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

    setters! {
        /// Draws lines straight across missing values instead of breaking them.
        connects_missing(connects: bool) = connects;
        /// Keeps only each pixel column's first, lowest, highest and last value (`true`), or every
        /// value (`false`). By default a run longer than twice the plot's width is downsampled.
        downsample(downsample: bool) = Some(downsample);
        /// Draws a point on every value (`true`, the default), or only the line (`false`) for a series
        /// too dense for points. Values stay focusable and named; the active one, and one with no
        /// neighbour to draw a line to, still show their point.
        points(points: bool) = points;
        /// Heads the table's x column, `Category` by default.
        category_label(label: impl Into<String>) = label.into();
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
            .map(|(slot, series)| Read::new(slot, series, dates))
            .collect()
    }

    /// How far apart the x and the y values of every series are: those of the shown ones `read`,
    /// and the hidden ones' own.
    fn spans(&self, memory: &frame::Memory, read: &[Read<'_>], dates: bool) -> (f64, f64) {
        let hidden = || {
            let hidden = self.series.iter().filter(|s| memory.is_hidden(&s.id));
            hidden.flat_map(|series| &series.points)
        };
        let xs = read.iter().flat_map(|series| [series.xs.0, series.xs.1]);
        let xs = xs.chain(hidden().filter_map(|(x, _)| x.read(dates)));
        let ys = Spread::of(hidden().map(|(_, y)| *y).filter(|y| y.is_finite()));
        let ys = read
            .iter()
            .fold(ys, |spread, series| spread.merge(series.values));
        // A series without a readable point has no first or last x.
        (Spread::of(xs.filter(|x| x.is_finite())).span(), ys.span())
    }

    fn table(&self, dates: bool, (across, up): (f64, f64)) -> Table {
        // Each series' points by x, earlier points first among equal x, so a row takes the first
        // point at its x as a search from the start would.
        let sorted: Vec<Vec<(f64, f64)>> = self
            .series
            .iter()
            .map(|series| {
                let mut points: Vec<(f64, usize, f64)> = series
                    .points
                    .iter()
                    .enumerate()
                    .filter_map(|(at, (x, y))| x.read(dates).map(|read| (read, at, *y)))
                    .collect();
                points.order_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
                points.into_iter().map(|(read, _, y)| (read, y)).collect()
            })
            .collect();
        let mut xs: Vec<(f64, XValue)> = self
            .series
            .iter()
            .flat_map(|series| series.points.iter())
            .filter_map(|(x, _)| x.read(dates).map(|read| (read, *x)))
            .collect();
        xs.order_by(|a, b| a.0.total_cmp(&b.0));
        // A row per exact x, as the cells match them: two x a rounding step apart are two rows.
        xs.dedup_by(|a, b| a.0.partial_cmp(&b.0) == Some(std::cmp::Ordering::Equal));
        // Walks every series alongside the rows: one pass, not a search per cell.
        let mut next = vec![0; sorted.len()];
        let rows = xs
            .iter()
            .map(|(read, x)| {
                let cells = sorted.iter().zip(next.iter_mut()).map(|(points, at)| {
                    while points.get(*at).is_some_and(|point| point.0 < *read) {
                        *at += 1;
                    }
                    points
                        .get(*at)
                        .filter(|(other, y)| {
                            other.partial_cmp(read) == Some(std::cmp::Ordering::Equal)
                                && y.is_finite()
                        })
                        .map_or_else(String::new, |(_, y)| format::number_in(*y, up))
                });
                std::iter::once(x.text(across)).chain(cells).collect()
            })
            .collect();
        Table {
            columns: std::iter::once(self.category_label.clone())
                .chain(self.series.iter().map(|series| series.label.clone()))
                .collect(),
            rows,
        }
    }

    /// Draws the chart.
    pub fn show(self, ui: &mut Ui) -> frame::ChartResponse {
        let id = ui.make_persistent_id(self.id_salt);
        let memory = frame::Memory::load(ui, id, &self.options);
        let theme = Theme::of(ui);
        let dates = self.dates();
        let read = self.read(&memory, dates);
        let values = read
            .iter()
            .fold(Spread::EMPTY, |spread, series| spread.merge(series.values));
        let several = self.series.len() > 1 || !memory.hidden.is_empty();
        let legend = self.options.legend(&theme, several, true, &self.series);
        let spans = self.spans(&memory, &read, dates);
        let summary = || {
            let summary = values_summary(read.len(), values, &self.references, spans.1);
            let marked: Vec<String> = self
                .x_references
                .iter()
                .filter_map(|reference| reference.summary(dates, spans.0))
                .collect();
            if marked.is_empty() {
                return summary;
            }
            let joiner = if summary.contains(". Marked: ") {
                ", "
            } else {
                ". Marked: "
            };
            format!("{summary}{joiner}{}", super::join_list(&marked))
        };
        let table = || self.table(dates, spans);
        let parts = Parts {
            summary: &summary,
            empty: values.count == 0,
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
            |ui, memory| self.draw(ui, id, memory, (&read, values), (dates, spans)),
        )
    }

    fn draw(
        &self,
        ui: &mut Ui,
        id: egui::Id,
        memory: &mut frame::Memory,
        (read, spread): (&[Read<'_>], Spread),
        (dates, spans): (bool, (f64, f64)),
    ) -> Option<frame::ValueRef> {
        let theme = Theme::of(ui);
        // The plot leaves 8 above, 24 below and 24 to the right (RC-CHART-4.6).
        let margins = (8.0, 24.0, 24.0);
        let extent = (spread.low.min(0.0), spread.high.max(0.0));
        let fixed = (self.min_value, self.max_value);
        let (values, rect, plot) = frame::value_axis(ui, extent, fixed, self.height, margins);
        let (x_low, x_high) = read
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), series| {
                (low.min(series.xs.0), high.max(series.xs.1))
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
            xscale.tick_marks()
        };
        let y_ticks = values.tick_marks();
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
        // Whether each mark stands alone in its run, with no line through it.
        let mut lone = Vec::new();
        let mut drawn: Vec<(&str, Color32, bool, Vec<Vec<Pos2>>)> = Vec::new();
        for (row, series) in read.iter().enumerate() {
            let color = series_color(&theme, series.slot, series.series.tone);
            let owner = marks::Series::new(id, &series.series.id);
            let place =
                |point: (f64, f64, XValue)| pos2(xscale.map(point.0), values.map_clamped(point.1));
            let runs = runs(&series.points, self.connects_missing);
            let mut lines = Vec::new();
            for run in runs {
                let kept = self.keep(series, &run, &xscale, plot.width());
                lines.push(
                    kept.iter()
                        .filter_map(|index| series.at(*index))
                        .map(place)
                        .collect(),
                );
                let single = kept.len() == 1;
                for index in kept {
                    let Some(point) = series.at(index) else {
                        continue;
                    };
                    lone.push(single);
                    // The points are in x order: those before it at its x come right before it.
                    let first = series.points.partition_point(|p| series.x(p) < point.0);
                    marks.push(Mark {
                        series: owner,
                        place: (point.0.to_bits(), index - first),
                        index: series.host_index(index),
                        row,
                        along: point.0,
                        hit: Hit::Circle(place(point), 3.0),
                        color,
                    });
                }
            }
            drawn.push((
                series.series.id.as_str(),
                color,
                series.series.tone == Some(Tone::Neutral),
                lines,
            ));
        }
        let describe = |_: usize, mark: &Mark<'_>| {
            let series = read.get(mark.row)?;
            let (x, y) = series.series.points.get(mark.index)?;
            let (place, text) = (x.text(spans.0), format::number_in(*y, spans.1));
            let name = format!("{}, {place}: {text}", series.series.label);
            let tip = Tip {
                title: Some(place),
                label: series.series.label.clone(),
                value: text,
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
        marks::click_nearest(ui, plot, &marks, memory);
        let painter = ui.painter_at(rect);
        if self.variant == LineVariant::Area {
            for (_, color, _, lines) in &drawn {
                for line in lines {
                    painter.add(area(line, baseline, color.gamma_multiply(0.15)));
                }
            }
        }
        // The highlighted series draws over the others, keeping its color and its place in the
        // keyboard's order (RC-CHART-2.4).
        let highlight = memory.highlight.as_deref();
        let last = |id: &str| Some(id) == highlight;
        drawn.order_by_key(|(id, ..)| last(id));
        for (_, color, dashed, lines) in &drawn {
            let stroke = Stroke::new(2.0, *color);
            for line in lines.iter().filter(|line| line.len() > 1) {
                if *dashed {
                    painter.extend(Shape::dashed_line(line, stroke, 4.0, 4.0));
                } else {
                    painter.add(Shape::line(line.clone(), stroke));
                }
            }
        }
        let mut order: Vec<(usize, (&Mark<'_>, bool))> =
            marks.iter().zip(lone.iter().copied()).enumerate().collect();
        order.order_by_key(|(_, (mark, _))| last(mark.series.id));
        for (index, (mark, alone)) in order {
            let Hit::Circle(centre, radius) = mark.hit else {
                continue;
            };
            let resting = !state.is_active(index) && !state.has_ring(index);
            if !self.points && resting && !alone {
                continue;
            }
            let fill = if state.is_active(index) {
                mark.color
            } else {
                theme.canvas()
            };
            let stroke = if state.has_ring(index) {
                Stroke::new(3.0, theme.focus())
            } else {
                Stroke::new(2.0, mark.color)
            };
            // An SVG stroke straddles the circle's edge; egui's lies outside it.
            painter.circle(centre, radius - stroke.width / 2.0, fill, stroke);
        }
        marks::active_ref(&marks, state)
    }

    /// The indices of `run` to draw: all of them, or each pixel column's first, lowest, highest
    /// and last (RC-CHART-6.5).
    fn keep(&self, series: &Read<'_>, run: &[usize], xscale: &Linear, width: f32) -> Vec<usize> {
        let sample = self.downsample.unwrap_or(run.len() as f32 > width * 2.0);
        if !sample {
            return run.to_vec();
        }
        path::decimate(
            run,
            |&at| series.at(at).map(|point| xscale.map(point.0).floor()),
            |&at| series.at(at).map_or(f64::NAN, |point| point.1),
        )
    }
}

/// The runs of finite values between missing ones, or one run across them.
fn runs(points: &[(XValue, f64)], connects: bool) -> Vec<Vec<usize>> {
    let finite = |point: &(XValue, f64)| point.1.is_finite();
    if connects {
        let all: Vec<usize> = (0..points.len())
            .zip(points)
            .filter(|(_, point)| finite(point))
            .map(|(index, _)| index)
            .collect();
        return if all.is_empty() {
            Vec::new()
        } else {
            vec![all]
        };
    }
    path::runs(points, finite)
        .into_iter()
        .map(|(start, run)| (start..start + run.len()).collect())
        .collect()
}

/// A filled area between `line` and the `baseline`, split where the line crosses it.
fn area(line: &[Pos2], baseline: f32, color: Color32) -> Shape {
    let down = |point: Pos2| Some((point, pos2(point.x, baseline)));
    let mut edges = Vec::with_capacity(line.len() * 2);
    edges.extend(line.first().map(|point| down(*point)));
    for pair in line.windows(2) {
        let &[a, b] = pair else {
            continue;
        };
        let (da, db) = (a.y - baseline, b.y - baseline);
        if da * db < 0.0 {
            let t = da / (da - db);
            let cross = pos2(a.x + (b.x - a.x) * t, baseline);
            edges.push(Some((cross, cross)));
        }
        edges.push(down(b));
    }
    path::strip(edges, color)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_values_break_runs() {
        let points: Vec<(XValue, f64)> = [1.0, f64::NAN, f64::NAN, 4.0, 5.0]
            .iter()
            .enumerate()
            .map(|(x, y)| (XValue::Number(x as f64), *y))
            .collect();
        assert_eq!(runs(&points, false), vec![vec![0], vec![3, 4]]);
        assert_eq!(runs(&points, true), vec![vec![0, 3, 4]]);
    }

    // RC-CHART-6.5: a series in order is read where the host keeps it, one out of order in order.
    #[test]
    fn points_in_order_are_not_copied() {
        let xs = |points: &[(f64, f64)]| {
            let series = LineSeries::new("a", "Alpha", points.iter().copied());
            let read = Read::new(0, &series, false);
            let xs: Vec<f64> = (0..).map_while(|at| read.at(at)).map(|p| p.0).collect();
            (matches!(read.points, Cow::Borrowed(_)), xs, read.xs)
        };
        let ordered = [(1.0, 4.0), (2.0, f64::NAN), (2.0, 6.0)];
        assert_eq!(xs(&ordered), (true, vec![1.0, 2.0, 2.0], (1.0, 2.0)));
        let mixed = [(3.0, 4.0), (f64::NAN, 5.0), (1.0, 6.0)];
        assert_eq!(xs(&mixed), (false, vec![1.0, 3.0], (1.0, 3.0)));
    }
}
