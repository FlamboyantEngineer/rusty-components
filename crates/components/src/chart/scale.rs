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
    step.is_finite().then_some(step)
}

fn to_multiple(count: f64, step: f64) -> f64 {
    let decimals = i32::try_from(format::step_decimals(step)).unwrap_or(20);
    let factor = 10f64.powi(decimals);
    (count * step * factor).round() / factor
}

/// Widens `low..high` to whole tick steps, twice so the step settles.
pub fn nice(low: f64, high: f64, count: usize) -> (f64, f64) {
    let (mut low, mut high) = (low.min(high), low.max(high));
    for _ in 0..2 {
        let Some(step) = tick_step(high - low, count) else {
            break;
        };
        low = to_multiple((low / step).floor(), step);
        high = to_multiple((high / step).ceil(), step);
    }
    (low, high)
}

/// About one tick per `spacing` pixels of `length`, and never fewer than two.
pub fn tick_count(length: f32, spacing: f32) -> usize {
    ((length / spacing).round() as usize).max(2)
}

impl Linear {
    /// A scale over `low..high` (never reversed) made nice at the ends not fixed by `fixed_low`
    /// or `fixed_high`.
    pub fn bounded(
        (low, high): (f64, f64),
        (fixed_low, fixed_high): (Option<f64>, Option<f64>),
        range: (f32, f32),
        count: usize,
    ) -> Self {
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
        let ratio = (value - d0) / (d1 - d0);
        r0 + (ratio as f32) * (r1 - r0)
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

    /// The tick step, `None` for an empty domain.
    pub fn step(&self) -> Option<f64> {
        let (low, high) = self.extent();
        tick_step(high - low, self.count)
    }

    /// The round values inside the domain.
    pub fn ticks(&self) -> Vec<f64> {
        let (low, high) = self.extent();
        let Some(step) = self.step() else {
            return vec![low];
        };
        let first = (low / step - 1e-9).ceil();
        let last = (high / step + 1e-9).floor();
        let mut values: Vec<f64> = Vec::new();
        let mut index = first;
        while index <= last && values.len() < 1000 {
            let value = to_multiple(index, step);
            if value >= low && value <= high && values.last() != Some(&value) {
                values.push(value);
            }
            index += 1.0;
        }
        values
    }

    /// `value` written as the axis writes it: with the step's decimals.
    pub fn label(&self, value: f64) -> String {
        format::number_with(value, self.step().map_or(0, format::step_decimals))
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
                date = date.add_days(7);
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
                date = date.month_start(months);
            }
        }
        TimeUnit::Year(step) => {
            let (year, _, _) = first.ymd();
            let mut start = year.div_euclid(step) * step;
            while let Some(date) = Date::new(start, 1, 1) {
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
        for step in [2, 5, 10, 20, 25, 50, 100, 200, 250, 500, 1000] {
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
}
