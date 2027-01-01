//! A linked chart's channels and the measurements read from them (RC-CHART-15.1 to 15.3).

use std::sync::{Arc, OnceLock};

use super::state::{
    Bus, BusValue, ChannelState, ClockEdge, Radix, SampleMark, Sampling, StateStyle, States,
};
use crate::chart::scale::nice;
use crate::chart::viewport::AxisScale;
use crate::common::part::slice_part;
use crate::common::sort::OrderOnce as _;
use crate::{chart::Spread, common::setters};

/// One acquired sample: x, y (not finite when missing) and optional error limits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Sample {
    pub x: f64,
    pub y: f64,
    pub limits: Option<(f64, f64)>,
    /// The state of a state channel's sample (RC-CHART-17.1).
    pub state: Option<usize>,
    /// The value of a bus channel's sample (RC-CHART-17.7).
    pub value: Option<u64>,
}

/// Dropped samples a channel holds before it moves the kept ones over them, at the least.
const MIN_DROPPED: usize = 1024;

/// A channel's samples in x order. It reads as a slice of them; the oldest drop by moving where
/// that slice starts, and the memory they took is reclaimed once they are a quarter of the rest,
/// so a full stream does not move every sample on each push (RC-CHART-18.1).
#[derive(Clone, Debug, Default)]
pub(crate) struct Samples {
    all: Vec<Sample>,
    /// How many samples at the start of `all` have been dropped.
    dropped: usize,
}

impl Samples {
    fn push(&mut self, sample: Sample) {
        self.all.push(sample);
    }

    fn insert(&mut self, at: usize, sample: Sample) {
        self.all.insert(self.dropped + at, sample);
    }

    /// Drops the first `count` samples.
    fn drop_first(&mut self, count: usize) {
        self.dropped += count;
        if self.dropped >= (self.len() / 4).max(MIN_DROPPED) || self.is_empty() {
            self.all.drain(..self.dropped);
            self.dropped = 0;
        }
    }
}

impl From<Vec<Sample>> for Samples {
    fn from(all: Vec<Sample>) -> Self {
        Self { all, dropped: 0 }
    }
}

impl std::ops::Deref for Samples {
    type Target = [Sample];

    fn deref(&self) -> &[Sample] {
        slice_part(&self.all, self.dropped..)
    }
}

impl std::ops::DerefMut for Samples {
    fn deref_mut(&mut self) -> &mut [Sample] {
        self.all.get_mut(self.dropped..).unwrap_or_default()
    }
}

/// A fixed, labelled point on one channel (RC-CHART-15.2).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ChannelPoint {
    pub id: String,
    pub label: String,
    pub x: f64,
    pub y: f64,
}

/// One channel of a linked line chart: acquired samples along the shared x axis, with their own
/// y axis, and optional reference trace, acceptance band, threshold, baseline and points.
///
/// A channel is `Clone`, `Send` and `Sync`: build it once (on a worker if need be), keep it in an
/// `Arc` and hand the chart a clone each frame.
#[must_use]
#[derive(Clone)]
pub struct LinkedChannel {
    pub(crate) id: String,
    pub(crate) label: String,
    pub(crate) samples: Samples,
    pub(crate) unit: Option<String>,
    pub(crate) format_y: Option<Arc<dyn Fn(f64) -> String + Send + Sync>>,
    pub(crate) y_range: Option<(f64, f64)>,
    /// The name of the y axis that the channel shares, when it has none of its own.
    pub(crate) axis: Option<String>,
    pub(crate) y_scale: AxisScale,
    pub(crate) reference: Vec<(f64, f64)>,
    pub(crate) band: Vec<(f64, f64, f64)>,
    pub(crate) threshold: Option<f64>,
    pub(crate) baseline: Option<f64>,
    pub(crate) points: Vec<ChannelPoint>,
    /// Whether any sample carries limits, found once when the samples are read.
    pub(crate) has_limits: bool,
    /// A state channel's states (RC-CHART-17).
    pub(crate) states: Option<States>,
    /// Where the channel is sampled, from another channel's edges (RC-CHART-17.8).
    pub(crate) sampling: Option<Sampling>,
    /// The fitted y range, found on first use and kept until samples that reach past it arrive
    /// or samples at its edge drop (UIC-CHART-1.5, RC-CHART-18.1).
    home: OnceLock<Fit>,
}

/// A fitted y range and the lowest and highest sample values it was fitted to.
#[derive(Clone, Copy, Debug)]
struct Fit {
    range: (f64, f64),
    reach: Option<(f64, f64)>,
}

/// The values a sample holds on the y axis: its value and its limits.
fn sample_values(sample: &Sample) -> [f64; 3] {
    let (lower, upper) = sample.limits.unwrap_or((sample.y, sample.y));
    [sample.y, lower, upper]
}

/// Sorts by x, keeping the given order at ties, and drops samples without a finite x.
fn ordered<T>(items: impl IntoIterator<Item = T>, x: impl Fn(&T) -> f64) -> Vec<T> {
    let mut items: Vec<T> = items
        .into_iter()
        .filter(|item| x(item).is_finite())
        .collect();
    items.order_by(|a, b| x(a).total_cmp(&x(b)));
    items
}

/// The items of `items`, sorted by x, whose x lies in `range`, with one more on each side so a
/// line reaches the edges (UIC-CHART-15.1: a neighbor across each viewport edge).
fn around<T>(items: &[T], x: impl Fn(&T) -> f64, range: (f64, f64)) -> &[T] {
    let start = items.partition_point(|item| x(item) < range.0);
    let end = items.partition_point(|item| x(item) <= range.1);
    slice_part(items, start.saturating_sub(1)..(end + 1).min(items.len()))
}

impl LinkedChannel {
    /// A channel named `label`, keyed by `id`, from `(x, y)` samples; a y that is not finite is
    /// missing and breaks the line.
    pub fn new(
        id: impl Into<String>,
        label: impl Into<String>,
        samples: impl IntoIterator<Item = (f64, f64)>,
    ) -> Self {
        Self::with_limits(
            id,
            label,
            samples.into_iter().map(|(x, y)| (x, y, f64::NAN, f64::NAN)),
        )
    }

    /// A channel whose samples carry `(x, y, lower, upper)`: a lower limit at or below the
    /// upper one shades an envelope at that x; other limits break it.
    pub fn with_limits(
        id: impl Into<String>,
        label: impl Into<String>,
        samples: impl IntoIterator<Item = (f64, f64, f64, f64)>,
    ) -> Self {
        let samples = ordered(
            samples.into_iter().map(|(x, y, lower, upper)| Sample {
                x,
                y,
                limits: (lower.is_finite() && upper.is_finite() && lower <= upper)
                    .then_some((lower, upper)),
                state: None,
                value: None,
            }),
            |sample| sample.x,
        );
        Self {
            id: id.into(),
            label: label.into(),
            has_limits: samples.iter().any(|s| s.limits.is_some()),
            home: OnceLock::new(),
            states: None,
            samples: Samples::from(samples),
            unit: None,
            format_y: None,
            y_range: None,
            axis: None,
            y_scale: AxisScale::Linear,
            reference: Vec::new(),
            band: Vec::new(),
            threshold: None,
            baseline: None,
            points: Vec::new(),
            sampling: None,
        }
    }

    /// A state channel named `label`, keyed by `id`: `samples` are `(x, state)`, each state an
    /// index into `states`, held until the next sample; an index past the list is missing and
    /// breaks the trace (RC-CHART-17.1).
    pub fn states(
        id: impl Into<String>,
        label: impl Into<String>,
        states: impl IntoIterator<Item = ChannelState>,
        samples: impl IntoIterator<Item = (f64, usize)>,
    ) -> Self {
        let states = States::new(states.into_iter().collect());
        let samples: Vec<(f64, f64, Option<usize>)> = samples
            .into_iter()
            .map(|(x, state)| {
                let known = state < states.list.len();
                (
                    x,
                    if known { states.y(state) } else { f64::NAN },
                    known.then_some(state),
                )
            })
            .collect();
        let mut channel = Self::new(id, label, samples.iter().map(|(x, y, _)| (*x, *y)));
        let codes = ordered(samples, |sample| sample.0);
        for (sample, (_, _, state)) in channel.samples.iter_mut().zip(codes) {
            sample.state = state;
        }
        channel.states = Some(states);
        channel
    }

    /// A bus channel named `label`, keyed by `id`, `bits` wide: each `(x, value)` sample is a
    /// value written in the bus's radix, one of the named `marks` (a start, an acknowledgement)
    /// or idle, and draws as a segment until the next sample (RC-CHART-17.7).
    pub fn bus(
        id: impl Into<String>,
        label: impl Into<String>,
        bits: u32,
        marks: impl IntoIterator<Item = ChannelState>,
        samples: impl IntoIterator<Item = (f64, BusValue)>,
    ) -> Self {
        let samples: Vec<(f64, BusValue)> = samples.into_iter().collect();
        let mut channel = Self::states(
            id,
            label,
            marks,
            samples.iter().map(|(x, value)| match value {
                BusValue::Mark(mark) => (*x, *mark),
                BusValue::Value(_) | BusValue::Idle => (*x, usize::MAX),
            }),
        );
        let values = ordered(samples, |sample| sample.0);
        for (sample, (_, value)) in channel.samples.iter_mut().zip(values) {
            if let BusValue::Value(value) = value {
                sample.value = Some(value);
                sample.y = 0.5;
            }
        }
        if let Some(states) = &mut channel.states {
            states.style = StateStyle::Segments;
            states.bus = Some(Bus {
                bits: bits.clamp(1, 64),
                radix: Radix::Hex,
            });
        }
        channel
    }

    /// Writes a bus channel's values in hexadecimal (the default), decimal or binary.
    pub fn radix(mut self, radix: Radix) -> Self {
        if let Some(bus) = self.states.as_mut().and_then(|states| states.bus.as_mut()) {
            bus.radix = radix;
        }
        self
    }

    /// The bus's radix, if the channel is a bus.
    pub(crate) fn bus_radix(&self) -> Option<Radix> {
        self.states.as_ref()?.bus.map(|bus| bus.radix)
    }

    /// Draws a state channel's states as steps (the default) or labelled segments.
    pub fn state_style(mut self, style: StateStyle) -> Self {
        if let Some(states) = &mut self.states {
            states.style = style;
            for sample in self.samples.iter_mut() {
                sample.y = sample.state.map_or(
                    if sample.value.is_some() {
                        0.5
                    } else {
                        f64::NAN
                    },
                    |state| states.y(state),
                );
            }
        }
        self
    }

    /// Writes state names in their runs (the default), or leaves them to the axis and the readings
    /// where a trace's levels say enough, such as a data line's 0 and 1.
    pub fn state_names(mut self, show: bool) -> Self {
        if let Some(states) = &mut self.states {
            states.names = show;
        }
        self
    }

    /// Marks where the channel is sampled: a point at each `edge` of the channel keyed `clock`,
    /// `delay` later on the x axis (RC-CHART-17.8). Two data lines can follow one clock with
    /// different edges and delays.
    pub fn sampled_on(mut self, clock: impl Into<String>, edge: ClockEdge, delay: f64) -> Self {
        let mark = self
            .sampling
            .as_ref()
            .map(|sampling| sampling.mark)
            .unwrap_or_default();
        self.sampling = Some(Sampling {
            clock: clock.into(),
            edge,
            delay,
            mark,
        });
        self
    }

    /// The shape and color of the sampling points [`LinkedChannel::sampled_on`] places
    /// (RC-CHART-17.8).
    pub fn sample_mark(mut self, mark: SampleMark) -> Self {
        if let Some(sampling) = &mut self.sampling {
            sampling.mark = mark;
        }
        self
    }

    /// The x of each `edge` in `range`: where the trace crosses the middle of its fitted range,
    /// at the sample for a state channel, interpolated for an amplitude (RC-CHART-17.8).
    pub(crate) fn edges(&self, edge: ClockEdge, range: (f64, f64)) -> Vec<f64> {
        let held = self.states.as_ref();
        let middle = held.map_or_else(
            || {
                let (low, high) = self.home();
                f64::midpoint(low, high)
            },
            States::middle,
        );
        // How far a sample lies above the middle: a state by its level, however it draws, so that
        // a clock drawn as segments has edges too; `None` for a gap or a floating state.
        let above = |sample: &Sample| -> Option<f64> {
            let y = match held {
                Some(states) => states.solid_level(sample.state?)?,
                None => sample.y,
            };
            y.is_finite().then_some(y - middle)
        };
        // A sample exactly on the middle belongs to the edge around it: the window reaches out to
        // the samples either side that say which way it goes.
        let on = |sample: &Sample| above(sample) == Some(0.0);
        let mut start = self.samples.partition_point(|s| s.x < range.0);
        let mut end = self.samples.partition_point(|s| s.x <= range.1);
        start = start.saturating_sub(1);
        while start > 0 && self.samples.get(start).is_some_and(on) {
            start -= 1;
        }
        while self.samples.get(end).is_some_and(on) {
            end += 1;
        }
        let end = (end + 1).min(self.samples.len());
        let mut found = Vec::new();
        // The last sample off the middle, and where the trace reached the middle since.
        let mut before: Option<(f64, &Sample)> = None;
        let mut reached = None;
        for sample in slice_part(&self.samples, start..end) {
            let Some(side) = above(sample) else {
                (before, reached) = (None, None);
                continue;
            };
            if side == 0.0 {
                reached = reached.or(Some(sample.x));
                continue;
            }
            if let Some((from, last)) = before
                && (from < 0.0) != (side < 0.0)
                && match edge {
                    ClockEdge::Rising => side > 0.0,
                    ClockEdge::Falling => side < 0.0,
                    ClockEdge::Both => true,
                }
            {
                let x = if held.is_some() {
                    sample.x
                } else {
                    reached.unwrap_or_else(|| last.x + from / (from - side) * (sample.x - last.x))
                };
                if x >= range.0 && x <= range.1 {
                    found.push(x);
                }
            }
            (before, reached) = (Some((side, sample)), None);
        }
        found
    }

    /// Adds samples after the last one: a stream's appends (RC-CHART-18.1). Samples are kept
    /// in x order; one earlier than the last is placed among the others.
    pub(crate) fn append(&mut self, samples: impl IntoIterator<Item = (f64, f64, Option<usize>)>) {
        for (x, y, state) in samples {
            if !x.is_finite() {
                continue;
            }
            let (y, state) = match &self.states {
                Some(states) => match state.filter(|state| *state < states.list.len()) {
                    Some(state) => (states.y(state), Some(state)),
                    None => (f64::NAN, None),
                },
                None => (y, None),
            };
            let sample = Sample {
                x,
                y,
                limits: None,
                state,
                value: None,
            };
            match self.samples.last() {
                Some(last) if last.x > x => {
                    let at = self.samples.partition_point(|s| s.x <= x);
                    self.samples.insert(at, sample);
                }
                _ => self.samples.push(sample),
            }
            // The fitted range grows while samples stream in.
            if let Some(fit) = self.home.get_mut()
                && y.is_finite()
                && (y < fit.range.0 || y > fit.range.1)
            {
                self.home = OnceLock::new();
            }
        }
    }

    /// Drops the oldest samples beyond `count`, and those more than `span` before the newest.
    pub(crate) fn keep(&mut self, count: Option<usize>, span: Option<f64>) {
        let mut start = count.map_or(0, |count| self.samples.len().saturating_sub(count));
        if let (Some(span), Some(last)) = (span, self.samples.last()) {
            let from = last.x - span;
            start = start.max(self.samples.partition_point(|s| s.x < from));
        }
        // Dropping a sample at the edge of what the range was fitted to lets it narrow.
        if let Some(Fit {
            reach: Some((low, high)),
            ..
        }) = self.home.get().copied()
            && self
                .samples
                .iter()
                .take(start)
                .flat_map(sample_values)
                .any(|value| value <= low || value >= high)
        {
            self.home = OnceLock::new();
        }
        self.samples.drop_first(start);
    }

    setters! {
        /// The amplitude's unit, written after the channel's name and in its readout column.
        unit(unit: impl Into<String>) = Some(unit.into());
        /// Draws the channel on the y axis `name`, which all the channels that name it share: one
        /// range that holds them all, one zoom and, in the overlay, one axis. They need the same
        /// unit and the same `y_scale`. Without it a channel has an axis of its own.
        axis(name: impl Into<String>) = Some(name.into());
        /// Writes amplitudes on the axis and in the readout.
        format_y(format_y: impl Fn(f64) -> String + Send + Sync + 'static)
            = Some(Arc::new(format_y));
    }

    /// Fixes the y axis's full range instead of fitting the data.
    pub fn y_range(mut self, low: f64, high: f64) -> Self {
        if low < high && low.is_finite() && high.is_finite() {
            self.y_range = Some((low, high));
        }
        self
    }

    /// Spaces y linearly (the default) or logarithmically; a log axis draws positive values only.
    pub fn y_scale(mut self, scale: AxisScale) -> Self {
        self.y_scale = scale;
        self.home = OnceLock::new();
        self
    }

    /// A dashed reference trace sampled on its own x grid.
    pub fn reference(mut self, samples: impl IntoIterator<Item = (f64, f64)>) -> Self {
        self.reference = ordered(samples, |sample| sample.0);
        self.home = OnceLock::new();
        self
    }

    /// An acceptance band of `(x, lower, upper)` on its own x grid, interpolated between its
    /// samples; a sample outside it is what "First sample outside band" finds.
    pub fn band(mut self, band: impl IntoIterator<Item = (f64, f64, f64)>) -> Self {
        self.band = ordered(band, |sample| sample.0);
        self.home = OnceLock::new();
        self
    }

    /// A horizontal level the crossing placements look for.
    pub fn threshold(mut self, value: f64) -> Self {
        self.threshold = value.is_finite().then_some(value);
        self.home = OnceLock::new();
        self
    }

    /// A horizontal resting level, drawn dotted.
    pub fn baseline(mut self, value: f64) -> Self {
        self.baseline = value.is_finite().then_some(value);
        self.home = OnceLock::new();
        self
    }

    /// A fixed point labelled `label` at `(x, y)`, keyed by `id` within the channel.
    pub fn point(
        mut self,
        id: impl Into<String>,
        label: impl Into<String>,
        x: f64,
        y: f64,
    ) -> Self {
        self.points.push(ChannelPoint {
            id: id.into(),
            label: label.into(),
            x,
            y,
        });
        self
    }

    /// The channel's name with its unit: `Voltage (V)`.
    pub(crate) fn title(&self) -> String {
        match &self.unit {
            Some(unit) => format!("{} ({unit})", self.label),
            None => self.label.clone(),
        }
    }

    /// A reading as the readout writes it: the state's name, else `≈` before an interpolated
    /// amplitude.
    pub(crate) fn text(&self, reading: Reading, radix: Option<Radix>) -> String {
        if let (Some(states), Some(state)) = (&self.states, reading.state) {
            return states
                .state(state)
                .map(|state| state.label.clone())
                .unwrap_or_default();
        }
        if let (Some(bus), Some(value)) = (self.states.as_ref().and_then(|s| s.bus), reading.value)
        {
            return bus.write(value, radix.unwrap_or(bus.radix));
        }
        let approx = if reading.interpolated { "≈" } else { "" };
        format!("{approx}{}", self.write(reading.y))
    }

    /// An amplitude as the channel writes it.
    pub(crate) fn write(&self, value: f64) -> String {
        self.format_y
            .as_ref()
            .map_or_else(|| crate::format::reading(value), |format_y| format_y(value))
    }

    /// How the y axis writes its ticks: the channel's own format, or `None` for the axis's, whose
    /// decimals follow its step.
    pub(crate) fn axis_format(&self) -> Option<&dyn Fn(f64) -> String> {
        self.format_y
            .as_deref()
            .map(|format_y| -> &dyn Fn(f64) -> String { format_y })
    }

    /// What the memory of the channel's y axis is kept by.
    pub(crate) fn axis_key(&self) -> &str {
        self.axis.as_deref().unwrap_or(&self.id)
    }

    /// The y axis's full range: `y_range`, else the samples, limits, reference, band, threshold
    /// and baseline, rounded outward on a linear axis.
    pub(crate) fn home(&self) -> (f64, f64) {
        match (self.y_range, &self.states) {
            (Some(range), _) => range,
            (None, Some(states)) => states.home(),
            (None, None) => {
                let fit = || Fit {
                    range: self.fit(),
                    reach: crate::chart::viewport::extent(
                        self.samples.iter().flat_map(sample_values),
                        self.y_scale,
                    ),
                };
                self.home.get_or_init(fit).range
            }
        }
    }

    /// The y range that fits the samples, limits, reference, band, threshold and baseline.
    fn fit(&self) -> (f64, f64) {
        let scale = self.y_scale;
        let values = self
            .samples
            .iter()
            .flat_map(sample_values)
            .chain(self.reference.iter().map(|r| r.1))
            .chain(self.band.iter().flat_map(|b| [b.1, b.2]))
            .chain(self.threshold)
            .chain(self.baseline);
        let Some((low, high)) = crate::chart::viewport::extent(values, scale) else {
            return if scale == AxisScale::Log {
                (1.0, 10.0)
            } else {
                (0.0, 1.0)
            };
        };
        match scale {
            AxisScale::Linear if crate::chart::same(low, high) => (low - 1.0, high + 1.0),
            AxisScale::Linear => nice(low, high, 5),
            AxisScale::Log => {
                let (low, high) = if crate::chart::same(low, high) {
                    (low / 10.0, high * 10.0)
                } else {
                    (
                        10f64.powf(low.log10().floor()),
                        10f64.powf(high.log10().ceil()),
                    )
                };
                (low.max(f64::MIN_POSITIVE), high.min(f64::MAX))
            }
        }
    }

    /// The x extent of the samples, reference and band on `scale`: each is sorted by x with
    /// finite x only, so its ends are its first and last value the scale can show.
    pub(crate) fn x_extent(&self, scale: AxisScale) -> Option<(f64, f64)> {
        fn ends<T>(items: &[T], x: impl Fn(&T) -> f64, scale: AxisScale) -> [f64; 2] {
            // A log axis shows positive x only: skip the rest at the start.
            let start = match scale {
                AxisScale::Linear => 0,
                AxisScale::Log => items.partition_point(|item| x(item) <= 0.0),
            };
            match (items.get(start), items.last()) {
                (Some(first), Some(last)) => [x(first), x(last)],
                _ => [f64::NAN; 2],
            }
        }
        let ends = [
            ends(&self.samples, |s| s.x, scale),
            ends(&self.reference, |r| r.0, scale),
            ends(&self.band, |b| b.0, scale),
        ];
        crate::chart::viewport::extent(ends.into_iter().flatten(), scale)
    }

    /// The samples whose x lies in `range`, with one more on each side so lines reach the edges.
    pub(crate) fn window(&self, range: (f64, f64)) -> &[Sample] {
        around(&self.samples, |s| s.x, range)
    }

    /// The reference samples in `range`, with one more on each side.
    pub(crate) fn reference_window(&self, range: (f64, f64)) -> &[(f64, f64)] {
        around(&self.reference, |r| r.0, range)
    }

    /// The band samples in `range`, with one more on each side.
    pub(crate) fn band_window(&self, range: (f64, f64)) -> &[(f64, f64, f64)] {
        around(&self.band, |b| b.0, range)
    }

    /// The samples strictly inside `range`, for the measurements.
    fn inside(&self, range: (f64, f64)) -> impl Iterator<Item = &Sample> {
        let start = self.samples.partition_point(|s| s.x < range.0);
        let end = self.samples.partition_point(|s| s.x <= range.1).max(start);
        slice_part(&self.samples, start..end).iter()
    }

    /// The reading at `x` (RC-CHART-15.2): the acquired sample there, else a value interpolated
    /// along the plotted segment between two valid samples, in the axes' displayed scales; `None`
    /// across a gap or outside the samples.
    pub(crate) fn sample_at(&self, x: f64, x_scale: AxisScale) -> Option<Reading> {
        if self.states.is_some() {
            // A state holds from its sample to the next (RC-CHART-17.4).
            let held = self.samples.partition_point(|s| s.x <= x).checked_sub(1)?;
            let sample = *self.samples.get(held)?;
            return (sample.state.is_some() || sample.value.is_some()).then_some(Reading {
                y: sample.y,
                interpolated: false,
                state: sample.state,
                value: sample.value,
            });
        }
        let after = self.samples.partition_point(|s| s.x < x);
        if let Some(exact) = self
            .samples
            .get(after)
            .filter(|s| crate::chart::same(s.x, x))
        {
            return exact.y.is_finite().then_some(Reading {
                y: exact.y,
                interpolated: false,
                state: None,
                value: None,
            });
        }
        let (a, b) = (
            self.samples.get(after.checked_sub(1)?)?,
            self.samples.get(after)?,
        );
        if !a.y.is_finite() || !b.y.is_finite() {
            return None;
        }
        let (xa, xb, xv) = (
            x_scale.forward(a.x)?,
            x_scale.forward(b.x)?,
            x_scale.forward(x)?,
        );
        let (ya, yb) = (self.y_scale.forward(a.y)?, self.y_scale.forward(b.y)?);
        let t = (xv - xa) / (xb - xa);
        Some(Reading {
            y: self.y_scale.back(ya + (yb - ya) * t),
            interpolated: true,
            state: None,
            value: None,
        })
    }

    /// The band's limits at `x`, interpolated linearly between its samples.
    fn band_at(&self, x: f64) -> Option<(f64, f64)> {
        let after = self.band.partition_point(|b| b.0 < x);
        if let Some(exact) = self.band.get(after).filter(|b| crate::chart::same(b.0, x)) {
            return Some((exact.1, exact.2));
        }
        let (a, b) = (self.band.get(after.checked_sub(1)?)?, self.band.get(after)?);
        let t = (x - a.0) / (b.0 - a.0);
        let lower = a.1 + (b.1 - a.1) * t;
        let upper = a.2 + (b.2 - a.2) * t;
        (lower <= upper).then_some((lower, upper))
    }

    /// Where a placement puts a mark, looking at the full-resolution samples in `range`
    /// (RC-CHART-15.3).
    pub(crate) fn place(&self, target: Target, range: (f64, f64)) -> Option<f64> {
        let valid = || self.inside(range).filter(|s| s.y.is_finite());
        match target {
            Target::Minimum => valid()
                .fold(None, |best: Option<&Sample>, s| match best {
                    Some(best) if best.y <= s.y => Some(best),
                    _ => Some(s),
                })
                .map(|s| s.x),
            Target::Maximum => valid()
                .fold(None, |best: Option<&Sample>, s| match best {
                    Some(best) if best.y >= s.y => Some(best),
                    _ => Some(s),
                })
                .map(|s| s.x),
            Target::Rising | Target::Falling => {
                let level = self.threshold?;
                let samples: Vec<&Sample> = self.inside(range).collect();
                samples.windows(2).find_map(|pair| {
                    let &[a, b] = pair else {
                        return None;
                    };
                    if !a.y.is_finite() || !b.y.is_finite() {
                        return None;
                    }
                    let crosses = match target {
                        Target::Rising => a.y < level && b.y >= level,
                        Target::Minimum | Target::Maximum | Target::Falling | Target::Outside => {
                            a.y > level && b.y <= level
                        }
                    };
                    crosses.then(|| a.x + (b.x - a.x) * (level - a.y) / (b.y - a.y))
                })
            }
            Target::Outside => valid()
                .find(|s| {
                    self.band_at(s.x)
                        .is_some_and(|(lower, upper)| s.y < lower || s.y > upper)
                })
                .map(|s| s.x),
        }
    }

    /// The largest minus the smallest valid sample in `range`.
    pub(crate) fn peak_to_peak(&self, range: (f64, f64)) -> Option<f64> {
        if self.states.is_some() {
            return None;
        }
        let values = self.inside(range).map(|s| s.y).filter(|y| y.is_finite());
        let (low, high) = Spread::of(values).range()?;
        Some(high - low)
    }
}

/// A channel's value at a coordinate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Reading {
    pub y: f64,
    /// Read between two samples rather than at one.
    pub interpolated: bool,
    /// A state channel's state there.
    pub state: Option<usize>,
    /// A bus channel's value there.
    pub value: Option<u64>,
}

/// Where a placement looks (RC-CHART-15.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    Minimum,
    Maximum,
    Rising,
    Falling,
    Outside,
}

impl Target {
    pub const ALL: [Self; 5] = [
        Self::Minimum,
        Self::Maximum,
        Self::Rising,
        Self::Falling,
        Self::Outside,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Minimum => "Minimum",
            Self::Maximum => "Maximum",
            Self::Rising => "First rising crossing",
            Self::Falling => "First falling crossing",
            Self::Outside => "First sample outside band",
        }
    }
}

/// The first alphabetic id no cursor uses: A to Z, then AA, AB and on (RC-CHART-15.2).
pub(crate) fn next_id(taken: &[&str]) -> String {
    // Of the first `taken.len() + 1` names, one is free.
    (0..=taken.len())
        .map(|mut index| {
            let mut name = Vec::new();
            loop {
                name.push(b'A' + (index % 26) as u8);
                if index < 26 {
                    break;
                }
                index = index / 26 - 1;
            }
            name.reverse();
            String::from_utf8(name).unwrap_or_default()
        })
        .find(|name| !taken.contains(&name.as_str()))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-CHART-17.8: a clock's edges are where it crosses the middle of its levels.
    #[test]
    fn clock_edges_follow_the_chosen_edge() {
        let clock = LinkedChannel::states(
            "clk",
            "Clock",
            [ChannelState::new("0"), ChannelState::new("1")],
            [(0.0, 0), (1.0, 1), (2.0, 0), (3.0, 1), (4.0, 1)],
        );
        let range = (0.0, 4.0);
        assert_eq!(clock.edges(ClockEdge::Rising, range), vec![1.0, 3.0]);
        assert_eq!(clock.edges(ClockEdge::Falling, range), vec![2.0]);
        assert_eq!(clock.edges(ClockEdge::Both, range), vec![1.0, 2.0, 3.0]);
        let ramp = LinkedChannel::new("v", "Voltage", [(0.0, 0.0), (2.0, 4.0), (4.0, 0.0)]);
        let rising = ramp.edges(ClockEdge::Rising, range);
        assert_eq!(rising.len(), 1);
        assert!((rising[0] - 1.0).abs() < 1e-9, "{rising:?}");
    }

    fn wave() -> LinkedChannel {
        LinkedChannel::new(
            "v",
            "Voltage",
            [
                (0.0, 0.0),
                (1.0, 2.0),
                (2.0, f64::NAN),
                (3.0, -1.0),
                (4.0, 1.0),
            ],
        )
        .threshold(0.5)
        .band([(0.0, -0.5, 2.5), (4.0, -0.5, 0.5)])
    }

    // RC-CHART-15.2: readings are exact at samples, interpolated between, missing across gaps.
    #[test]
    fn readings_follow_the_plotted_segments() {
        let channel = wave();
        let exact = channel.sample_at(1.0, AxisScale::Linear);
        assert_eq!(
            exact,
            Some(Reading {
                y: 2.0,
                interpolated: false,
                state: None,
                value: None,
            })
        );
        let between = channel.sample_at(0.5, AxisScale::Linear);
        assert_eq!(
            between,
            Some(Reading {
                y: 1.0,
                interpolated: true,
                state: None,
                value: None,
            })
        );
        assert_eq!(channel.sample_at(1.5, AxisScale::Linear), None);
        assert_eq!(channel.sample_at(9.0, AxisScale::Linear), None);
    }

    // RC-CHART-15.3: placements read full-resolution samples in the visible range.
    #[test]
    fn placements_find_extremes_crossings_and_the_band() {
        let channel = wave();
        let all = (0.0, 4.0);
        assert_eq!(channel.place(Target::Minimum, all), Some(3.0));
        assert_eq!(channel.place(Target::Maximum, all), Some(1.0));
        assert_eq!(channel.place(Target::Rising, all), Some(0.25));
        assert_eq!(channel.place(Target::Rising, (2.0, 4.0)), Some(3.75));
        assert_eq!(channel.place(Target::Falling, all), None);
        // At x 3 the band runs from -0.5 to 1.0, so -1 is outside it.
        assert_eq!(channel.place(Target::Outside, all), Some(3.0));
        assert_eq!(channel.peak_to_peak(all), Some(3.0));
        assert_eq!(channel.peak_to_peak((3.5, 4.0)), Some(0.0));
    }

    // RC-CHART-15.1, UIC-CHART-1.5: the shared extent and the fitted y range are read once and
    // match a full pass over every x and value; a builder that changes them refits.
    #[test]
    fn extent_and_home_match_a_full_pass() {
        let channel = wave().reference([(-2.0, 1.0), (6.0, 7.0)]);
        for scale in [AxisScale::Linear, AxisScale::Log] {
            let xs = channel
                .samples
                .iter()
                .map(|s| s.x)
                .chain(channel.reference.iter().map(|r| r.0))
                .chain(channel.band.iter().map(|b| b.0));
            assert_eq!(
                channel.x_extent(scale),
                crate::chart::viewport::extent(xs, scale)
            );
        }
        assert_eq!(channel.x_extent(AxisScale::Linear), Some((-2.0, 6.0)));
        assert_eq!(channel.x_extent(AxisScale::Log), Some((1.0, 6.0)));
        let home = channel.home();
        assert_eq!(channel.home(), home);
        assert!(home.1 >= 7.0);
        assert!(channel.baseline(20.0).home().1 >= 20.0);
        assert_eq!(wave().y_range(-3.0, 3.0).home(), (-3.0, 3.0));
        let empty = LinkedChannel::new("e", "Empty", []);
        assert_eq!(empty.x_extent(AxisScale::Linear), None);
    }

    // RC-CHART-15.1, UIC-CHART-1.5: an app can build a channel once and keep it.
    #[test]
    fn channels_can_be_kept_and_shared() {
        let kept = wave().format_y(|value| format!("{value} V"));
        let shared = kept.clone();
        let written = std::thread::spawn(move || shared.write(2.5)).join();
        assert_eq!(written.ok(), Some(kept.write(2.5)));
        assert_eq!(kept.write(2.5), "2.5 V");
    }

    // RC-CHART-15.2: new cursors take the first free alphabetic id.
    #[test]
    fn new_ids_are_alphabetic() {
        assert_eq!(next_id(&["A", "B"]), "C");
        assert_eq!(next_id(&["B"]), "A");
        let taken: Vec<String> = (0..26).map(|i| ((b'A' + i) as char).to_string()).collect();
        let taken: Vec<&str> = taken.iter().map(String::as_str).collect();
        assert_eq!(next_id(&taken), "AA");
    }

    // RC-CHART-17.8: a sample exactly on the middle is part of the edge around it, and a state
    // clock has its edges however it draws.
    #[test]
    fn clock_edges_pass_through_the_middle() {
        let range = (0.0, 6.0);
        let through = LinkedChannel::new(
            "v",
            "Voltage",
            [
                (0.0, 0.0),
                (1.0, 2.0),
                (2.0, 4.0),
                (3.0, 2.0),
                (4.0, 2.0),
                (5.0, 0.0),
                (6.0, 2.0),
            ],
        );
        assert_eq!(through.edges(ClockEdge::Rising, range), vec![1.0]);
        assert_eq!(through.edges(ClockEdge::Falling, range), vec![3.0]);
        assert_eq!(through.edges(ClockEdge::Both, range), vec![1.0, 3.0]);
        // An edge whose level samples lie outside the view is still one.
        assert_eq!(
            through.edges(ClockEdge::Falling, (3.5, 3.9)),
            Vec::<f64>::new()
        );
        assert_eq!(through.edges(ClockEdge::Falling, (2.9, 3.1)), vec![3.0]);
        let touch = LinkedChannel::new(
            "t",
            "Touch",
            [(0.0, 0.0), (1.0, 2.0), (2.0, 0.0), (3.0, 4.0)],
        );
        assert_eq!(touch.edges(ClockEdge::Both, range), vec![2.5]);
        let states = [ChannelState::new("0"), ChannelState::new("1")];
        let clock = LinkedChannel::states(
            "clk",
            "Clock",
            states,
            [(0.0, 0), (1.0, 1), (2.0, 0), (3.0, 1)],
        )
        .state_style(StateStyle::Segments);
        assert_eq!(clock.edges(ClockEdge::Rising, range), vec![1.0, 3.0]);
        assert_eq!(clock.edges(ClockEdge::Falling, range), vec![2.0]);
    }
}
