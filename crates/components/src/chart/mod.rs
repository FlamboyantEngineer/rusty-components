//! The chart family (`specs/CHART.md`): bar, line, donut and scatter charts, the calendar
//! heatmap and the sparkline, and the frame, legend, axes, references, tooltips and table they
//! share.
//!
//! Every chart is a named figure described by a text summary; every drawn value is a named
//! image that the keyboard reaches through one tab stop and that opens a tooltip; a toggle shows
//! the values as a table instead. Series take the eight category colors by position, or their
//! tone's color.

mod bar;
mod donut;
mod event;
pub(crate) use crate::format;
mod frame;
mod heatmap;
mod line;
mod linked;
mod marks;
mod path;
mod scale;
mod scatter;
mod sparkline;
mod viewport;

use egui::Color32;
use rusty_theme::Theme;

use crate::Tone;
pub use crate::date::Date;
pub use bar::{BarChart, BarLayout, BarOrientation, BarSeries};
pub use donut::{DonutChart, DonutSegment};
pub use event::{ChartEvent, EventChart};
pub use frame::{ChartResponse, ValueRef};
pub use heatmap::CalendarHeatmap;
pub use line::{LineChart, LineSeries, LineVariant};
pub use linked::{
    BusValue, ChannelState, ChannelStream, ChartCursor, ClockEdge, LinkedChannel, LinkedLayout,
    LinkedLineChart, LinkedResponse, Radix, SampleMark, SampleShape, StateStyle,
};
pub use scatter::{ScatterChart, ScatterPoint, ScatterSeries};
pub use sparkline::{Sparkline, SparklineMarker, SparklineVariant};
pub use viewport::{AxisScale, ViewResponse};

/// A position along an axis: a number, or a calendar day on a date axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum XValue {
    /// A number on a linear axis.
    Number(f64),
    /// A day on a date axis.
    Date(Date),
}

impl From<f64> for XValue {
    fn from(value: f64) -> Self {
        Self::Number(value)
    }
}

impl From<i32> for XValue {
    fn from(value: i32) -> Self {
        Self::Number(f64::from(value))
    }
}

impl From<Date> for XValue {
    fn from(value: Date) -> Self {
        Self::Date(value)
    }
}

impl XValue {
    /// The value on a numeric axis (`dates` false) or a date axis (days since 1970), or `None`
    /// when the axis cannot read it.
    fn read(self, dates: bool) -> Option<f64> {
        match (self, dates) {
            (Self::Number(value), false) if value.is_finite() => Some(value),
            (Self::Date(date), true) => Some(date.days() as f64),
            _ => None,
        }
    }

    /// The value as names, tooltips and tables write it, on an axis whose values are `span` apart.
    fn text(self, span: f64) -> String {
        match self {
            Self::Number(value) => format::number_in(value, span),
            Self::Date(date) => date.medium(),
        }
    }
}

/// A reference line or band drawn across a chart along one of its axes (RC-CHART-9).
#[derive(Clone, Debug, PartialEq)]
pub struct Reference {
    id: String,
    label: String,
    from: XValue,
    to: Option<XValue>,
    tone: Option<Tone>,
}

impl Reference {
    /// A dashed line at `value`.
    pub fn line(id: impl Into<String>, label: impl Into<String>, value: impl Into<XValue>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            from: value.into(),
            to: None,
            tone: None,
        }
    }

    /// A faint band from `from` to `to`.
    pub fn band(
        id: impl Into<String>,
        label: impl Into<String>,
        from: impl Into<XValue>,
        to: impl Into<XValue>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            from: from.into(),
            to: Some(to.into()),
            tone: None,
        }
    }

    /// Draws the reference in a tone's color instead of the text color.
    #[must_use]
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = Some(tone);
        self
    }

    /// The reference's id, which keys it among its axis's references.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// How the summary reads it (`Target: 40`, `Normal: 10 to 20`), or `None` when its values
    /// cannot be read on an axis of numbers (`dates` false) or dates whose values are `span` apart.
    fn summary(&self, dates: bool, span: f64) -> Option<String> {
        self.from.read(dates)?;
        match self.to {
            None => Some(format!("{}: {}", self.label, self.from.text(span))),
            Some(to) => {
                to.read(dates)?;
                Some(format!(
                    "{}: {} to {}",
                    self.label,
                    self.from.text(span),
                    to.text(span)
                ))
            }
        }
    }
}

/// The color of the series at `slot`: its tone's color, the strong border for a neutral tone,
/// else the category color of its position (RC-CHART-4.1).
pub fn series_color(theme: &Theme, slot: usize, tone: Option<Tone>) -> Color32 {
    let tokens = theme.tokens;
    match tone {
        Some(Tone::Neutral) => theme.border_strong(),
        Some(tone) => tone.color(theme),
        None => match slot {
            1 => tokens.category_1.color(),
            2 => tokens.category_2.color(),
            3 => tokens.category_3.color(),
            4 => tokens.category_4.color(),
            5 => tokens.category_5.color(),
            6 => tokens.category_6.color(),
            7 => tokens.category_7.color(),
            _ => tokens.category_0.color(),
        },
    }
}

/// Whether two readings are the same number, give or take rounding.
fn same(a: f64, b: f64) -> bool {
    (a - b).abs() <= f64::EPSILON * a.abs().max(b.abs())
}

/// `items` joined as an English list: `A`, `A and B`, `A, B, and C`.
fn join_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [first, second] => format!("{first} and {second}"),
        [rest @ .., last] => format!("{}, and {last}", rest.join(", ")),
    }
}

/// The summary of a bar, line or scatter chart (RC-CHART-4.5): `2 series, 12 values, from 3 to
/// 48`, then the references that can be read.
/// The values of every series, the hidden ones too, are `span` apart.
fn values_summary(series: usize, values: Spread, references: &[Reference], span: f64) -> String {
    let summary = format!(
        "{series} series, {} {}, from {} to {}",
        values.count,
        if values.count == 1 { "value" } else { "values" },
        format::number_in(values.low, span),
        format::number_in(values.high, span)
    );
    let marked: Vec<String> = references
        .iter()
        .filter_map(|reference| reference.summary(false, span))
        .collect();
    if marked.is_empty() {
        summary
    } else {
        format!("{summary}. Marked: {}", join_list(&marked))
    }
}

/// How many values a chart draws and their lowest and highest, found in one pass.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Spread {
    count: usize,
    low: f64,
    high: f64,
}

impl Spread {
    const EMPTY: Self = Self {
        count: 0,
        low: f64::INFINITY,
        high: f64::NEG_INFINITY,
    };

    fn of(values: impl IntoIterator<Item = f64>) -> Self {
        values.into_iter().fold(Self::EMPTY, |spread, value| Self {
            count: spread.count + 1,
            low: spread.low.min(value),
            high: spread.high.max(value),
        })
    }

    /// How far apart the lowest and the highest are, 0 without two or past every number.
    fn span(self) -> f64 {
        let span = self.high - self.low;
        if span.is_finite() { span } else { 0.0 }
    }

    /// The lowest and the highest, without values `None`.
    fn range(self) -> Option<(f64, f64)> {
        (self.low <= self.high).then_some((self.low, self.high))
    }

    fn merge(self, other: Self) -> Self {
        Self {
            count: self.count + other.count,
            low: self.low.min(other.low),
            high: self.high.max(other.high),
        }
    }
}

/// The options every framed chart shares, set through the chart's builder.
#[derive(Clone, Debug, Default)]
struct Options {
    summary: Option<String>,
    show_summary: bool,
    show_legend: Option<bool>,
    default_hidden: Vec<String>,
    default_table: bool,
}

impl Options {
    /// The legend's items, one per series in slot order, when the legend shows: as set, else
    /// `by_default` (RC-CHART-2.1).
    ///
    /// `lines` draws each swatch as a line, dashed for a neutral series, as a line chart draws
    /// them (RC-CHART-2.4); otherwise each is a square.
    fn legend<S: Series>(
        &self,
        theme: &Theme,
        by_default: bool,
        lines: bool,
        series: &[S],
    ) -> Option<Vec<frame::LegendItem>> {
        self.show_legend.unwrap_or(by_default).then(|| {
            series
                .iter()
                .enumerate()
                .map(|(slot, series)| frame::LegendItem {
                    id: series.id().to_owned(),
                    label: series.label().to_owned(),
                    color: series_color(theme, slot, series.own_tone()),
                    swatch: match (lines, series.own_tone()) {
                        (false, _) => frame::Swatch::Square,
                        (true, Some(Tone::Neutral)) => frame::Swatch::Dashed,
                        (true, _) => frame::Swatch::Line,
                    },
                })
                .collect()
        })
    }
}

/// What the legend tells a chart's series apart by.
trait Series {
    fn id(&self) -> &str;
    fn label(&self) -> &str;
    fn own_tone(&self) -> Option<Tone>;
}

/// Reads [`Series`] from a series' fields `id`, `label` and `tone`.
macro_rules! series {
    ($series:ty) => {
        impl crate::chart::Series for $series {
            fn id(&self) -> &str {
                &self.id
            }

            fn label(&self) -> &str {
                &self.label
            }

            fn own_tone(&self) -> Option<Tone> {
                self.tone
            }
        }
    };
}
use series;

/// The series the legend does not hide, each with its slot.
fn shown<'a, S: Series>(series: &'a [S], memory: &frame::Memory) -> Vec<(usize, &'a S)> {
    let all = series.iter().enumerate();
    all.filter(|(_, series)| !memory.is_hidden(series.id()))
        .collect()
}

/// Adds the shared frame options to a chart builder.
macro_rules! frame_options {
    () => {
        /// Describes the chart with `summary` instead of the generated one (RC-CHART-1.2).
        pub fn summary(mut self, summary: impl Into<String>) -> Self {
            self.options.summary = Some(summary.into());
            self
        }

        /// Shows the summary under the title; by default only assistive technology reads it.
        pub fn show_summary(mut self, show: bool) -> Self {
            self.options.show_summary = show;
            self
        }

        /// Draws the legend, or not, whatever the series (RC-CHART-2.1).
        pub fn show_legend(mut self, show: bool) -> Self {
            self.options.show_legend = Some(show);
            self
        }

        /// The series hidden when the chart first shows, by id.
        pub fn default_hidden<S: Into<String>>(mut self, ids: impl IntoIterator<Item = S>) -> Self {
            self.options.default_hidden = ids.into_iter().map(Into::into).collect();
            self
        }

        /// Starts in the table view (RC-CHART-1.3).
        pub fn default_table_view(mut self, table: bool) -> Self {
            self.options.default_table = table;
            self
        }
    };
}
use frame_options;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_join_in_english() {
        let items = |list: &[&str]| {
            list.iter()
                .map(|item| (*item).to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(join_list(&items(&["A"])), "A");
        assert_eq!(join_list(&items(&["A", "B"])), "A and B");
        assert_eq!(join_list(&items(&["A", "B", "C"])), "A, B, and C");
    }

    #[test]
    fn summaries_count_values_and_references() {
        let references = [
            Reference::line("goal", "Target", 40.0),
            Reference::band("normal", "Normal", 10.0, 20.0),
            Reference::line("day", "Release", Date::parse("2026-03-05").expect("a date")),
        ];
        assert_eq!(
            values_summary(2, Spread::of([3.0, 48.0, 12.0]), &references, 45.0),
            "2 series, 3 values, from 3 to 48. Marked: Target: 40 and Normal: 10 to 20"
        );
    }
}
