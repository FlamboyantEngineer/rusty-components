//! Bar chart (RC-CHART-5).

use std::hash::Hash;

use egui::{CornerRadius, Rect, Stroke, StrokeKind, Ui};
use rusty_theme::Theme;

use super::frame::{self, Parts, RefAxis, Side, Table, Tick};
use super::marks::{self, Hit, Mark, Nav, Tip};
use super::scale::{Band, Linear, tick_count};
use super::{
    Options, Reference, Spread, format, frame_options, series, series_color, values_summary,
};
use crate::layout::length_or;
use crate::{Tone, common::setters};

/// One series of a bar chart: a value per category; a value that is not finite draws no bar.
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct BarSeries {
    id: String,
    label: String,
    tone: Option<Tone>,
    values: Vec<f64>,
}

series!(BarSeries);

impl BarSeries {
    /// A series named `label`, keyed by `id`, with one value per category.
    pub fn new(
        id: impl Into<String>,
        label: impl Into<String>,
        values: impl IntoIterator<Item = f64>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            tone: None,
            values: values.into_iter().collect(),
        }
    }

    /// Colors the series with a tone instead of its category color.
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = Some(tone);
        self
    }
}

/// How a category's values share its band.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BarLayout {
    /// Side by side, a tenth of the band between bars. The default.
    #[default]
    Grouped,
    /// Piled into one bar: positive values up from zero, negative values down.
    Stacked,
}

/// Which way the bars grow.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BarOrientation {
    /// Bars rise from a bottom category axis. The default.
    #[default]
    Vertical,
    /// Bars grow right from a left category axis.
    Horizontal,
}

/// A bar chart: a band per category, a bar per value (RC-CHART-5).
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// use rusty_components::{BarChart, BarSeries};
/// BarChart::new("crates", "Crates sold")
///     .categories(["Q1", "Q2", "Q3", "Q4"])
///     .series(BarSeries::new("apples", "Apples", [42.0, 55.0, 61.0, 48.0]))
///     .show(ui);
/// # });
/// ```
#[must_use]
pub struct BarChart {
    id_salt: egui::IdSalt,
    label: String,
    categories: Vec<String>,
    series: Vec<BarSeries>,
    layout: BarLayout,
    orientation: BarOrientation,
    height: f32,
    min_value: Option<f64>,
    max_value: Option<f64>,
    references: Vec<Reference>,
    category_label: String,
    options: Options,
}

impl BarChart {
    /// A chart titled `label`; `id_salt` keys its state.
    pub fn new(id_salt: impl Hash + std::fmt::Debug, label: impl Into<String>) -> Self {
        Self {
            id_salt: egui::IdSalt::new(id_salt),
            label: label.into(),
            categories: Vec::new(),
            series: Vec::new(),
            layout: BarLayout::default(),
            orientation: BarOrientation::default(),
            height: 240.0,
            min_value: None,
            max_value: None,
            references: Vec::new(),
            category_label: "Category".to_owned(),
            options: Options::default(),
        }
    }

    /// The categories, one band each.
    pub fn categories<S: Into<String>>(mut self, categories: impl IntoIterator<Item = S>) -> Self {
        self.categories = categories.into_iter().map(Into::into).collect();
        self
    }

    /// Adds a series.
    pub fn series(mut self, series: BarSeries) -> Self {
        self.series.push(series);
        self
    }

    setters! {
        /// Grouped or stacked bars.
        layout(layout: BarLayout) = layout;
        /// Vertical or horizontal bars.
        orientation(orientation: BarOrientation) = orientation;
    }

    /// The drawing's height in points, 240 by default; one that is not finite or is below zero
    /// leaves it as it was.
    pub fn height(mut self, height: f32) -> Self {
        self.height = length_or(height, self.height);
        self
    }

    /// Shows how `values` are spread instead of categories of the caller's (RC-CHART-5.4): `bars`
    /// ranges of the same width from the lowest value to the highest, each named by `name` from
    /// the value at its middle, and one series keyed `id` and named `label` that counts the values
    /// in each. Values that are not finite count nowhere; values that are all the same make one
    /// bar.
    pub fn distribution(
        self,
        id: impl Into<String>,
        label: impl Into<String>,
        values: impl IntoIterator<Item = f64>,
        bars: usize,
        name: impl Fn(f64) -> String,
    ) -> Self {
        let values: Vec<f64> = values.into_iter().filter(|v| v.is_finite()).collect();
        let low = values.iter().copied().fold(f64::INFINITY, f64::min);
        let high = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let bars = match values.len() {
            0 => 0,
            // Halves, as the whole spread of two large numbers can pass the largest one.
            _ if high / 2.0 - low / 2.0 > 0.0 => bars.max(1),
            _ => 1,
        };
        let edge = |at: f64| low * (1.0 - at) + high * at;
        let mut counts = vec![0_u32; bars];
        for value in &values {
            let share = (value / 2.0 - low / 2.0) / (high / 2.0 - low / 2.0);
            // Not a number where all values are the same, which the cast reads as 0.
            let bar = ((share * bars as f64) as usize).min(bars.saturating_sub(1));
            if let Some(count) = counts.get_mut(bar) {
                *count = count.saturating_add(1);
            }
        }
        let names: Vec<String> = (0..bars)
            .map(|bar| name(edge((bar as f64 + 0.5) / bars as f64)))
            .collect();
        let counts = counts.into_iter().map(f64::from);
        let mut chart = self.categories(names);
        chart.series = vec![BarSeries::new(id, label, counts)];
        chart
    }

    setters! {
        /// Fixes the value axis's low end.
        min_value(value: f64) = Some(value);
        /// Fixes the value axis's high end.
        max_value(value: f64) = Some(value);
    }

    /// Adds a reference line or band along the value axis.
    pub fn reference(mut self, reference: Reference) -> Self {
        self.references.push(reference);
        self
    }

    /// Heads the table's category column, `Category` by default.
    pub fn category_label(mut self, label: impl Into<String>) -> Self {
        self.category_label = label.into();
        self
    }

    frame_options!();

    /// Draws the chart.
    pub fn show(self, ui: &mut Ui) -> frame::ChartResponse {
        let id = ui.make_persistent_id(self.id_salt);
        let memory = frame::Memory::load(ui, id, &self.options);
        let theme = Theme::of(ui);
        let shown = super::shown(&self.series, &memory);
        let values = Spread::of(
            shown
                .iter()
                .flat_map(|(_, series)| series.values.iter().take(self.categories.len()))
                .copied()
                .filter(|value| value.is_finite()),
        );
        let span = self.span();
        let several = self.series.len() > 1 || !memory.hidden.is_empty();
        let legend = self.options.legend(&theme, several, false, &self.series);
        let table = || Table {
            columns: std::iter::once(self.category_label.clone())
                .chain(self.series.iter().map(|series| series.label.clone()))
                .collect(),
            rows: self
                .categories
                .iter()
                .enumerate()
                .map(|(index, category)| {
                    std::iter::once(category.clone())
                        .chain(self.series.iter().map(|series| {
                            series
                                .values
                                .get(index)
                                .filter(|value| value.is_finite())
                                .map_or_else(String::new, |value| format::number_in(*value, span))
                        }))
                        .collect()
                })
                .collect(),
        };
        let parts = Parts {
            summary: &|| values_summary(shown.len(), values, &self.references, span),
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
            |ui, memory| self.draw(ui, id, memory, &shown, span),
        )
    }

    /// How far apart the values of every series are, hidden ones too.
    fn span(&self) -> f64 {
        let values = self.series.iter().flat_map(|series| &series.values);
        Spread::of(values.copied().filter(|value| value.is_finite())).span()
    }

    /// The power of two the values are divided by before they are summed: 1, unless a stack of
    /// the largest value, with room for a nice axis, would pass the largest number. Dividing by a
    /// power of two keeps every value's digits, so the bars keep their proportions (ui's
    /// `findValueUnit`, RC-CHART-5.1).
    fn unit(shown: &[(usize, &BarSeries)]) -> f64 {
        let values = shown.iter().flat_map(|(_, series)| &series.values);
        let largest = values
            .filter(|value| value.is_finite())
            .fold(0.0, |largest: f64, value| largest.max(value.abs()));
        // Room the nice axis and its ticks need beyond the values: 8 per series.
        let room = shown.len() as f64 * 8.0;
        let mut unit = 1.0;
        while !(largest / unit * room).is_finite() {
            unit *= 2.0;
        }
        unit
    }

    /// The lowest and highest ends the bars reach, in `unit`s, always including zero.
    fn extent(&self, shown: &[(usize, &BarSeries)], unit: f64) -> (f64, f64) {
        let (mut low, mut high) = (0.0f64, 0.0f64);
        for index in 0..self.categories.len() {
            let (mut above, mut below) = (0.0, 0.0);
            for (_, series) in shown {
                let Some(value) = series.values.get(index).filter(|v| v.is_finite()) else {
                    continue;
                };
                let value = &(value / unit);
                match self.layout {
                    BarLayout::Grouped => {
                        low = low.min(*value);
                        high = high.max(*value);
                    }
                    BarLayout::Stacked if *value >= 0.0 => above += value,
                    BarLayout::Stacked => below += value,
                }
            }
            low = low.min(below);
            high = high.max(above);
        }
        if high - low > 0.0 {
            (low, high)
        } else {
            (0.0, 1.0)
        }
    }

    fn draw(
        &self,
        ui: &mut Ui,
        id: egui::Id,
        memory: &mut frame::Memory,
        shown: &[(usize, &BarSeries)],
        span: f64,
    ) -> Option<frame::ValueRef> {
        let theme = Theme::of(ui);
        let vertical = self.orientation == BarOrientation::Vertical;
        // The plot leaves 8 above, 24 below and 16 to the right (RC-CHART-4.6).
        let (top, bottom, right) = (8.0, 24.0, 16.0);
        let unit = Self::unit(shown);
        let extent = self.extent(shown, unit);
        let fixed = (
            self.min_value.map(|value| value / unit),
            self.max_value.map(|value| value / unit),
        );
        let (values, _, plot) = if vertical {
            frame::value_axis(ui, extent, fixed, self.height, (top, right, bottom))
        } else {
            let left = frame::widest_label(ui, self.categories.iter().cloned()) + 12.0;
            let length = (ui.available_width() - left - right).max(1.0);
            let scale = Linear::bounded(extent, fixed, (0.0, length), tick_count(length, 80.0));
            let (rect, plot) = frame::plot_rect(ui, self.height, (top, right, bottom, left));
            let range = (plot.min.x, plot.max.x);
            (Linear { range, ..scale }, rect, plot)
        };
        let bands = Band::new(
            self.categories.len(),
            if vertical {
                (plot.min.x, plot.max.x)
            } else {
                (plot.min.y, plot.max.y)
            },
            0.2,
        );
        let groups = Band::new(shown.len(), (0.0, bands.bandwidth), 0.1);
        // Over divided values the axis labels the values themselves, in scientific notation, and
        // leaves out a tick past the largest number.
        let value_ticks = if unit > 1.0 {
            let ticks = values.ticks().into_iter().map(|at| (at, at * unit));
            ticks
                .filter(|(_, value)| value.is_finite())
                .map(|(at, value)| Tick {
                    position: values.map(at),
                    label: format::scientific(value, 3),
                })
                .collect()
        } else {
            values.tick_marks()
        };
        let category_ticks: Vec<Tick> = self
            .categories
            .iter()
            .enumerate()
            .map(|(index, category)| Tick {
                position: bands.centre(index),
                label: category.clone(),
            })
            .collect();
        if vertical {
            frame::paint_axis(ui, plot, Side::Left, &value_ticks, true);
        } else {
            frame::paint_axis(ui, plot, Side::Bottom, &value_ticks, true);
        }
        let axis = if vertical {
            RefAxis::Up
        } else {
            RefAxis::Across
        };
        frame::paint_references(ui, plot, axis, &self.references, &|value| {
            value.read(false).map(|value| values.map(value / unit))
        });
        let owners: Vec<_> = shown
            .iter()
            .map(|(_, series)| marks::Series::new(id, &series.id))
            .collect();
        let mut marks = Vec::new();
        let mut seen = marks::Places::default();
        let places: Vec<_> = self.categories.iter().map(|name| seen.next(name)).collect();
        for (index, place) in places.into_iter().enumerate() {
            let (mut above, mut below) = (0.0, 0.0);
            for (row, ((slot, series), owner)) in shown.iter().zip(&owners).enumerate() {
                let Some(value) = series.values.get(index).copied().filter(|v| v.is_finite())
                else {
                    continue;
                };
                // Stacks sum in units, which never overflow.
                let value = value / unit;
                let base = match self.layout {
                    BarLayout::Grouped => 0.0,
                    BarLayout::Stacked if value >= 0.0 => {
                        above += value;
                        above - value
                    }
                    BarLayout::Stacked => {
                        below += value;
                        below - value
                    }
                };
                let (a, b) = (values.map_clamped(base), values.map_clamped(base + value));
                let (start, breadth) = match self.layout {
                    BarLayout::Grouped => (bands.map(index) + groups.map(row), groups.bandwidth),
                    BarLayout::Stacked => (bands.map(index), bands.bandwidth),
                };
                let bar = if vertical {
                    Rect::from_x_y_ranges(start..=start + breadth, a.min(b)..=a.max(b))
                } else {
                    Rect::from_x_y_ranges(a.min(b)..=a.max(b), start..=start + breadth)
                };
                marks.push(Mark {
                    series: *owner,
                    place,
                    index,
                    row,
                    along: index as f64,
                    hit: Hit::Rect(bar),
                    color: series_color(&theme, *slot, series.tone),
                });
            }
        }
        let describe = |_: usize, mark: &Mark<'_>| {
            let (series, index) = (shown.get(mark.row)?.1, mark.index);
            let category = self.categories.get(index)?;
            let text = series
                .values
                .get(index)
                .copied()
                .map_or_else(String::new, |value| format::number_in(value, span));
            let name = format!("{}, {category}: {text}", series.label);
            let tip = Tip {
                title: Some(category.clone()),
                label: series.label.clone(),
                value: text,
            };
            Some((name, tip))
        };
        let state = marks::interact(
            ui,
            id,
            memory,
            &marks,
            Nav::Series { swap: !vertical },
            plot,
            &describe,
        );
        let painter = ui.painter();
        for (index, mark) in marks.iter().enumerate() {
            let color = mark.color;
            let Hit::Rect(bar) = mark.hit else { continue };
            let fill = if state.is_active(index) {
                color.gamma_multiply(0.8)
            } else {
                color
            };
            let stroke = if state.has_ring(index) {
                Stroke::new(3.0, theme.focus())
            } else {
                Stroke::new(1.0, theme.canvas())
            };
            painter.rect(bar, CornerRadius::ZERO, fill, stroke, StrokeKind::Middle);
        }
        // Over the bars, whose outline would cut its line to pieces.
        let side = if vertical { Side::Bottom } else { Side::Left };
        frame::paint_axis(ui, plot, side, &category_ticks, false);
        marks::active_ref(&marks, state)
    }
}
