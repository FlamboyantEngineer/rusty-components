//! Scales: numbers and calendar days to positions, with round ticks (ui-components SCALES.md).

use super::format;
use super::frame::Tick;
use crate::Date;

/// A linear scale from a domain of numbers to a range of positions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Linear {
    /// The domain's first and second ends.
    pub domain: (f64, f64),
    /// The positions the domain's ends map to.
    pub range: (f32, f32),
    /// About how many ticks to draw.
    pub count: usize,
}

const TENFOLD: f64 = 7.071_067_811_865_476; // sqrt(50)
const FIVEFOLD: f64 = 3.162_277_660_168_379_5; // sqrt(10)
const TWOFOLD: f64 = std::f64::consts::SQRT_2;

/// A round step (1, 2 or 5 times a power of ten) splitting `span` into about `count` parts.
pub fn tick_step(span: f64, count: usize) -> Option<f64> {
    if span.is_nan() || span <= 0.0 || !span.is_finite() {
        return None;
    }
    let raw = span / count.max(1) as f64;
    let power = 10f64.powf(raw.log10().floor());
    let error = raw / power;
    let factor = if error >= TENFOLD {
        10.0
    } else if error >= FIVEFOLD {
        5.0
    } else if error >= TWOFOLD {
        2.0
    } else {
        1.0
    };
    let step = power * factor;
    // A span near the smallest number has no step: its power of ten rounds to zero.
    (step.is_finite() && step > 0.0).then_some(step)
}

/// Whether adding `step` changes both ends: below that resolution no tick differs from the next.
fn resolves((low, high): (f64, f64), step: f64) -> bool {
    low + step > low && high - step < high
}

fn to_multiple(count: f64, step: f64) -> f64 {
    let decimals = i32::try_from(format::step_decimals(step)).unwrap_or(20);
    let factor = 10f64.powi(decimals);
    (count * step * factor).round() / factor
}

/// How far `value` lies from `low` (0) to `high` (1), also where the ends are further apart than a
/// number can say.
pub(crate) fn fraction(value: f64, (low, high): (f64, f64)) -> f64 {
    let span = high - low;
    if span.is_finite() {
        (value - low) / span
    } else {
        (value / 2.0 - low / 2.0) / (high / 2.0 - low / 2.0)
    }
}

/// `value` as an axis's fixed end: one that is not a finite number fixes nothing (RC-CHART-3.3).
pub(crate) fn finite_end(value: Option<f64>) -> Option<f64> {
    value.filter(|value| value.is_finite())
}

/// Widens `low..high` to whole tick steps, twice so the step settles.
pub fn nice(low: f64, high: f64, count: usize) -> (f64, f64) {
    let (mut low, mut high) = (low.min(high), low.max(high));
    for _ in 0..2 {
        let Some(step) = tick_step(high - low, count) else {
            break;
        };
        let ends = (
            to_multiple((low / step).floor(), step),
            to_multiple((high / step).ceil(), step),
        );
        if !ends.0.is_finite() || !ends.1.is_finite() {
            break;
        }
        (low, high) = ends;
    }
    (low, high)
}

/// The most ticks an axis aims for, however long it is.
const MOST_TICKS: usize = 500;

/// About one tick per `spacing` pixels of `length`, and never fewer than two.
pub fn tick_count(length: f32, spacing: f32) -> usize {
    ((length / spacing).round() as usize).clamp(2, MOST_TICKS)
}

impl Linear {
    /// A scale over `low..high` (never reversed) made nice at the ends not fixed by `fixed_low`
    /// or `fixed_high`; an end fixed to a number that is not finite is left out.
    pub fn bounded(
        (low, high): (f64, f64),
        (fixed_low, fixed_high): (Option<f64>, Option<f64>),
        range: (f32, f32),
        count: usize,
    ) -> Self {
        let (fixed_low, fixed_high) = (finite_end(fixed_low), finite_end(fixed_high));
        let low = fixed_low.unwrap_or(low);
        let high = fixed_high.unwrap_or(high);
        let (low, high) = if super::same(low, high) {
            (low, low + 1.0)
        } else {
            (low.min(high), low.max(high))
        };
        let nice = nice(low, high, count);
        let is_fixed = |value: f64| fixed_low == Some(value) || fixed_high == Some(value);
        let domain = (
            if is_fixed(low) { low } else { nice.0 },
            if is_fixed(high) { high } else { nice.1 },
        );
        Self {
            domain,
            range,
            count,
        }
    }

    /// The position of `value`, outside the range for a value outside the domain.
    pub fn map(&self, value: f64) -> f32 {
        let (d0, d1) = self.domain;
        let (r0, r1) = self.range;
        if super::same(d0, d1) {
            return f32::midpoint(r0, r1);
        }
        let position = r0 + (fraction(value, (d0, d1)) as f32) * (r1 - r0);
        if position.is_nan() {
            f32::midpoint(r0, r1)
        } else {
            position
        }
    }

    /// The position of `value`, held inside the range.
    pub fn map_clamped(&self, value: f64) -> f32 {
        let (r0, r1) = self.range;
        self.map(value).clamp(r0.min(r1), r0.max(r1))
    }

    /// The lower and higher ends of the domain.
    pub fn extent(&self) -> (f64, f64) {
        (
            self.domain.0.min(self.domain.1),
            self.domain.0.max(self.domain.1),
        )
    }

    /// The tick step, `None` for an empty domain or one too narrow for its size to tell ticks
    /// apart.
    pub fn step(&self) -> Option<f64> {
        let (low, high) = self.extent();
        tick_step(high - low, self.count).filter(|step| resolves((low, high), *step))
    }

    /// The round values inside the domain.
    pub fn ticks(&self) -> Vec<f64> {
        let (low, high) = self.extent();
        let Some(step) = self.step() else {
            return vec![low];
        };
        let first = (low / step - 1e-9).ceil();
        let last = (high / step + 1e-9).floor();
        if !first.is_finite() || !last.is_finite() {
            return vec![low];
        }
        let mut values: Vec<f64> = Vec::new();
        // Counts whole rounds: past 2^53 adding one to a tick's number would change nothing.
        for offset in 0..=(last - first).clamp(0.0, 1000.0) as u32 {
            let index = first + f64::from(offset);
            let value = to_multiple(index, step);
            if index <= last && value >= low && value <= high && values.last() != Some(&value) {
                values.push(value);
            }
        }
        values
    }

    /// `value` written as the axis writes it: with the step's decimals, or as any number on an axis
    /// without one.
    pub fn label(&self, value: f64) -> String {
        self.step().map_or_else(
            || format::number_in(value, 0.0),
            |step| format::number_with(value, format::step_decimals(step)),
        )
    }

    /// The ticks with their places and labels, as an axis paints them.
    pub(crate) fn tick_marks(&self) -> Vec<Tick> {
        self.ticks()
            .into_iter()
            .map(|value| Tick {
                position: self.map(value),
                label: self.label(value),
            })
            .collect()
    }
}

/// A band scale: a domain of `count` categories, each a band of a step of the range.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Band {
    start: f32,
    /// The distance from one band's start to the next.
    pub step: f32,
    /// The band's breadth, the step less its padding.
    pub bandwidth: f32,
}

impl Band {
    /// `count` bands over `range`, each leaving `padding` (0 to 1) of its step empty, half on
    /// each side.
    pub fn new(count: usize, range: (f32, f32), padding: f32) -> Self {
        let padding = padding.clamp(0.0, 1.0);
        let (low, high) = (range.0.min(range.1), range.0.max(range.1));
        let step = if count == 0 {
            0.0
        } else {
            (high - low) / count as f32
        };
        let bandwidth = step * (1.0 - padding);
        Self {
            start: low + (step - bandwidth) / 2.0,
            step,
            bandwidth,
        }
    }

    /// Where band `index` starts.
    pub fn map(&self, index: usize) -> f32 {
        self.start + index as f32 * self.step
    }

    /// The middle of band `index`.
    pub fn centre(&self, index: usize) -> f32 {
        self.map(index) + self.bandwidth / 2.0
    }
}

/// The calendar unit a date axis ticks by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeUnit {
    /// Every day.
    Day,
    /// Every week, from Sunday.
    Week,
    /// Every month.
    Month,
    /// Every quarter: January, April, July, October.
    Quarter,
    /// Every `n` years.
    Year(i32),
}

impl TimeUnit {
    /// A tick's label: `Mar 5` for days and weeks, `Apr 2026` for months and quarters, `2026`.
    pub fn label(self, date: Date) -> String {
        match self {
            Self::Day | Self::Week => date.month_day(),
            Self::Month | Self::Quarter => date.month_year(),
            Self::Year(_) => date.ymd().0.to_string(),
        }
    }
}

fn boundaries(first: Date, last: Date, unit: TimeUnit) -> Vec<Date> {
    let mut dates = Vec::new();
    let push = |dates: &mut Vec<Date>, date: Date| {
        if date >= first && date <= last {
            dates.push(date);
        }
    };
    match unit {
        TimeUnit::Day => {
            for day in first.days()..=last.days().min(first.days() + 4000) {
                push(&mut dates, Date::from_days(day));
            }
        }
        TimeUnit::Week => {
            let mut date = first.add_days(i64::from((7 - first.weekday()) % 7));
            while date <= last && dates.len() < 4000 {
                push(&mut dates, date);
                let next = date.add_days(7);
                // Dates stop at the last one there is.
                if next <= date {
                    break;
                }
                date = next;
            }
        }
        TimeUnit::Month | TimeUnit::Quarter => {
            let months = if unit == TimeUnit::Month { 1 } else { 3 };
            let (_, month, _) = first.ymd();
            let offset = (i64::from(month) - 1).rem_euclid(months);
            let mut date = first.month_start(if first.ymd().2 == 1 && offset == 0 {
                0
            } else {
                months - offset
            });
            while date <= last && dates.len() < 4000 {
                push(&mut dates, date);
                let next = date.month_start(months);
                if next <= date {
                    break;
                }
                date = next;
            }
        }
        TimeUnit::Year(step) => {
            let (year, _, _) = first.ymd();
            // Counted wider than a year, which the steps can pass at either end of the calendar.
            let step = i64::from(step);
            let mut start = i64::from(year).div_euclid(step) * step;
            if start < i64::from(i32::MIN) {
                start += step;
            }
            let january = |year: i64| Date::new(i32::try_from(year).ok()?, 1, 1);
            while let Some(date) = january(start) {
                if date > last || dates.len() >= 4000 {
                    break;
                }
                push(&mut dates, date);
                start += step;
            }
        }
    }
    dates
}

/// Calendar ticks between two days: the smallest unit whose boundaries inside number one to
/// `count` (UIC-SCALES-2.4), or every k-th tick of the coarsest unit that has any.
pub fn time_ticks(first: Date, last: Date, count: usize) -> (TimeUnit, Vec<Date>) {
    let count = count.max(1);
    let mut coarsest = None;
    for unit in [
        TimeUnit::Day,
        TimeUnit::Week,
        TimeUnit::Month,
        TimeUnit::Quarter,
        TimeUnit::Year(1),
    ] {
        let ticks = boundaries(first, last, unit);
        if !ticks.is_empty() {
            if ticks.len() <= count {
                return (unit, ticks);
            }
            coarsest = Some((unit, ticks));
        }
    }
    if let Some((TimeUnit::Year(_), _)) = coarsest {
        let years = i64::from(last.ymd().0) - i64::from(first.ymd().0);
        // 2 and 5, then 10, 20, 25 and 50 and so on by tens, as far as years are counted.
        let tens = (1..=9).map(|power| 10i32.pow(power));
        let longer = tens.flat_map(|ten| {
            [
                Some(ten),
                ten.checked_mul(2),
                (ten / 10).checked_mul(25),
                ten.checked_mul(5),
            ]
        });
        let steps = [2, 5].into_iter().chain(longer.flatten());
        // A step that is too short by far is not worth counting out.
        let most = i64::try_from(count).unwrap_or(i64::MAX).saturating_add(1);
        let long = |step: &i32| years / i64::from(*step) <= most;
        for step in steps.filter(long) {
            let ticks = boundaries(first, last, TimeUnit::Year(step));
            if !ticks.is_empty() && ticks.len() <= count {
                return (TimeUnit::Year(step), ticks);
            }
        }
    }
    match coarsest {
        Some((unit, ticks)) => {
            let keep = ticks.len().div_ceil(count);
            (unit, ticks.into_iter().step_by(keep).collect())
        }
        None => (TimeUnit::Day, Vec::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linear_ticks_are_round() {
        let scale = Linear::bounded((0.0, 61.0), (None, None), (200.0, 0.0), 5);
        assert_eq!(scale.domain, (0.0, 70.0));
        assert_eq!(
            scale.ticks(),
            vec![0.0, 10.0, 20.0, 30.0, 40.0, 50.0, 60.0, 70.0]
        );
        assert_eq!(scale.label(10.0), "10");
        let fine = Linear::bounded((0.0, 0.9), (None, None), (0.0, 100.0), 5);
        assert_eq!(fine.label(0.2), "0.2");
        let fixed = Linear::bounded((3.0, 48.0), (Some(0.0), Some(100.0)), (0.0, 1.0), 5);
        assert_eq!(fixed.domain, (0.0, 100.0));
    }

    #[test]
    fn bands_centre_in_steps() {
        let bands = Band::new(4, (0.0, 400.0), 0.2);
        assert!((bands.step - 100.0).abs() < 1e-4);
        assert!((bands.bandwidth - 80.0).abs() < 1e-4);
        assert!((bands.map(1) - 110.0).abs() < 1e-4);
    }

    #[test]
    fn time_ticks_pick_the_smallest_unit_that_fits() {
        let date = |text| Date::parse(text).expect("a date");
        let (unit, ticks) = time_ticks(date("2026-03-02"), date("2026-03-13"), 6);
        assert_eq!(unit, TimeUnit::Week);
        assert_eq!(ticks, vec![date("2026-03-08")]);
        let (unit, ticks) = time_ticks(date("2026-01-01"), date("2026-12-31"), 6);
        assert_eq!(unit, TimeUnit::Quarter);
        assert_eq!(ticks.len(), 4);
        assert_eq!(unit.label(ticks[1]), "Apr 2026");
        let (unit, _) = time_ticks(date("1990-01-01"), date("2026-12-31"), 8);
        assert_eq!(unit, TimeUnit::Year(5));
    }

    // RC-CHART-3.4: the years between ticks grow with the domain, to the ends of the calendar.
    #[test]
    fn year_ticks_spread_over_any_domain() {
        for (first, last, step) in [
            (0, 20_000, 5_000),
            (-1_000_000, 1_000_000, 500_000),
            (i32::MIN, i32::MAX, 1_000_000_000),
        ] {
            let january = |year| Date::new(year, 1, 1).expect("a date");
            let (unit, ticks) = time_ticks(january(first), january(last), 6);
            assert_eq!(unit, TimeUnit::Year(step));
            assert!((3..=6).contains(&ticks.len()), "{ticks:?}");
            for pair in ticks.windows(2) {
                assert_eq!(pair[1].ymd().0 - pair[0].ymd().0, step);
            }
        }
    }

    // RC-CHART-3.4: the ticks end, and tell their values apart, however close or large the ends.
    #[test]
    fn ticks_end_for_any_domain() {
        let ticks = |low, high| {
            Linear {
                domain: (low, high),
                range: (0.0, 400.0),
                count: 5,
            }
            .ticks()
        };
        assert_eq!(ticks(1e16, 1e16 + 4.0), vec![1e16]);
        assert_eq!(ticks(1e16, 1e16 + 40.0).len(), 5);
        assert_eq!(ticks(1.0, 1.0 + f64::EPSILON * 2.0), vec![1.0]);
        assert_eq!(ticks(5e-324, 1e-323), vec![5e-324]);
        assert_eq!(ticks(0.0, 10.0), vec![0.0, 2.0, 4.0, 6.0, 8.0, 10.0]);
        assert_eq!(tick_step(5e-324, 5), None);
        let (low, high) = nice(0.0, f64::MAX, 5);
        assert!(low.is_finite() && high.is_finite());
    }
}
