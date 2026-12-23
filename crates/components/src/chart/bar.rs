//! Bar chart (RC-CHART-5).

use std::hash::Hash;

use egui::{CornerRadius, Rect, Stroke, StrokeKind, Ui};
use rusty_theme::Theme;

use super::frame::{self, Parts, RefAxis, Side, Table, Tick};
use super::marks::{self, Hit, Mark, Nav, Tip};
use super::scale::{Band, Linear, tick_count};
use super::{Options, Reference, Spread, format, frame_options, series_color, values_summary};
use crate::Tone;
use crate::layout::length_or;

/// One series of a bar chart: a value per category; a value that is not finite draws no bar.
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct BarSeries {
    id: String,
    label: String,
    tone: Option<Tone>,
    values: Vec<f64>,
}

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

    /// Grouped or stacked bars.
    pub fn layout(mut self, layout: BarLayout) -> Self {
        self.layout = layout;
        self
    }

    /// Vertical or horizontal bars.
    pub fn orientation(mut self, orientation: BarOrientation) -> Self {
        self.orientation = orientation;
        self
    }

    /// The drawing's height in points, 240 by default; one that is not finite or is below zero
    /// leaves it as it was.
    pub fn height(mut self, height: f32) -> Self {
        self.height = length_or(height, self.height);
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
        let shown: Vec<(usize, &BarSeries)> = self
            .series
            .iter()
            .enumerate()
            .filter(|(_, series)| !memory.is_hidden(&series.id))
            .collect();
        let values = Spread::of(
            shown
                .iter()
                .flat_map(|(_, series)| series.values.iter().take(self.categories.len()))
                .copied()
                .filter(|value| value.is_finite()),
        );
        let span = self.span();
        let legend = self.options.legend(
            &theme,
            self.series.len() > 1 || !memory.hidden.is_empty(),
            false,
            &mut self
                .series
                .iter()
                .map(|series| (series.id.as_str(), series.label.as_str(), series.tone)),
        );
        let table = |_: &frame::Memory| Table {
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
            summary: values_summary(shown.len(), values, &self.references, span),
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
            |ui, memory| self.draw(ui, id, memory, &shown),
        )
    }

    /// How far apart the values of every series are, hidden ones too.
    fn span(&self) -> f64 {
        let values = self.series.iter().flat_map(|series| &series.values);
        Spread::of(values.copied().filter(|value| value.is_finite())).span()
    }

    fn extent(&self, shown: &[(usize, &BarSeries)]) -> (f64, f64) {
        let (mut low, mut high) = (0.0f64, 0.0f64);
        for index in 0..self.categories.len() {
            let (mut above, mut below) = (0.0, 0.0);
            for (_, series) in shown {
                let Some(value) = series.values.get(index).filter(|v| v.is_finite()) else {
                    continue;
                };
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
        // A stack can add up past the largest number.
        let (low, high) = (low.max(f64::MIN), high.min(f64::MAX));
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
    ) -> Option<frame::ValueRef> {
        let theme = Theme::of(ui);
        let vertical = self.orientation == BarOrientation::Vertical;
        let width = ui.available_width();
        // The plot leaves 8 above, 24 below and 16 to the right (RC-CHART-4.6).
        let (top, bottom, right) = (8.0, 24.0, 16.0);
        let extent = self.extent(shown);
        let fixed = (self.min_value, self.max_value);
        let (values, left) = if vertical {
            let length = self.height - top - bottom;
            let scale = Linear::bounded(extent, fixed, (length, 0.0), tick_count(length, 40.0));
            let left = frame::widest_label(ui, scale.ticks().into_iter().map(|t| scale.label(t)));
            (scale, left + 12.0)
        } else {
            let left = frame::widest_label(ui, self.categories.iter().cloned()) + 12.0;
            let length = (width - left - right).max(1.0);
            let scale = Linear::bounded(extent, fixed, (0.0, length), tick_count(length, 80.0));
            (scale, left)
        };
        let (_, plot) = frame::plot_rect(ui, self.height, (top, right, bottom, left));
        let values = Linear {
            range: if vertical {
                (plot.max.y, plot.min.y)
            } else {
                (plot.min.x, plot.max.x)
            },
            ..values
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
        let value_ticks = values.tick_marks();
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
            frame::paint_axis(ui, plot, Side::Bottom, &category_ticks, false);
        } else {
            frame::paint_axis(ui, plot, Side::Bottom, &value_ticks, true);
            frame::paint_axis(ui, plot, Side::Left, &category_ticks, false);
        }
        let axis = if vertical {
            RefAxis::Up
        } else {
            RefAxis::Across
        };
        frame::paint_references(ui, plot, axis, &self.references, &|value| {
            value.read(false).map(|value| values.map(value))
        });
        let mut marks = Vec::new();
        let mut seen = marks::Places::default();
        let places: Vec<_> = self.categories.iter().map(|name| seen.next(name)).collect();
        for (index, place) in places.into_iter().enumerate() {
            let (mut above, mut below) = (0.0, 0.0);
            for (row, (slot, series)) in shown.iter().enumerate() {
                let Some(value) = series.values.get(index).copied().filter(|v| v.is_finite())
                else {
                    continue;
                };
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
                    key: (series.id.clone(), place),
                    index,
                    row,
                    along: index as f64,
                    hit: Hit::Rect(bar),
                    color: series_color(&theme, *slot, series.tone),
                });
            }
        }
        let span = self.span();
        let describe = |_: usize, mark: &Mark| {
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
        marks::active_ref(&marks, state)
    }
}
