//! The rules of a number field (RC-NUMBER-FIELD-3), after ui-components' `decimal-rules.ts` and
//! the grid half of `decimal.ts`: bounds, a step grid and a scale; how a value is checked against
//! them, and how a value the reader typed or stepped settles onto them.

use super::decimal::{Decimal, Rounding, StepRounding, first_multiple};

/// What reading the draft does with a value outside the rules (`commitBehavior`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CommitBehavior {
    /// Clamps it into the range and, with a step, moves it to the nearest step. The default.
    #[default]
    Snap,
    /// Keeps it, rounded to the scale, and the field reports it.
    Validate,
}

/// Why a value breaks the rules, with what the message names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Breach {
    /// The rules leave no value at all.
    NoValues,
    Below(Decimal),
    Above(Decimal),
    OffStep(Decimal),
}

/// The bounds, grid and scale a value is checked and moved by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Rules {
    pub min: Option<Decimal>,
    pub max: Option<Decimal>,
    /// The step of the grid, counted from `min` (or 0); without one there is no grid and the
    /// arrows add 1.
    pub step: Option<Decimal>,
    pub scale: Option<u32>,
    pub rounding: Rounding,
}

impl Rules {
    /// Where the grid and an empty field's first step start: the minimum, or 0.
    fn origin(&self) -> Decimal {
        self.min.unwrap_or(Decimal::ZERO)
    }

    /// The step when it is above zero; a step that is not puts every value on the grid.
    fn grid_step(&self) -> Option<Decimal> {
        self.step.filter(|step| *step > Decimal::ZERO)
    }

    /// The bounds and grid of the values that fit the scale, on which a value snaps and steps:
    /// the grid's values with too many fraction digits left out, or the bounds moved inside the
    /// range onto the scale. `None` when no value is left (RC-NUMBER-FIELD-3.6).
    fn reachable(&self) -> Option<Self> {
        let mut range = *self;
        if let Some(scale) = self.scale {
            if let Some(step) = self.grid_step() {
                let (first, step) = first_multiple(self.origin(), step, scale)?;
                range.step = Some(step);
                // Without a minimum the grid counts from 0, which fits every scale.
                range.min = self.min.map(|_| first);
            } else {
                range.min = self.min.map(|min| min.round_up(scale));
                range.max = self.max.map(|max| -(-max).round_up(scale));
            }
        }
        match (range.min, range.max) {
            (Some(min), Some(max)) if min > max => None,
            _ => Some(range),
        }
    }

    pub fn clamp(&self, value: Decimal) -> Decimal {
        match (self.min, self.max) {
            (Some(min), _) if value < min => min,
            (_, Some(max)) if value > max => max,
            _ => value,
        }
    }

    /// How many grid steps `value` lies from the origin.
    fn count(&self, value: Decimal, step: Decimal, mode: StepRounding) -> Option<i128> {
        value.checked_sub(self.origin())?.steps_of(step, mode)
    }

    /// The grid value `count` steps from the origin.
    fn grid_value(&self, step: Decimal, count: i128) -> Option<Decimal> {
        self.origin().checked_add(step.times(count)?)
    }

    fn on_grid(&self, value: Decimal) -> bool {
        let Some(step) = self.grid_step() else {
            return true;
        };
        self.count(value, step, StepRounding::Trunc)
            .and_then(|count| self.grid_value(step, count))
            .is_none_or(|grid| grid == value)
    }

    /// A grid value moved back inside the bounds by whole steps.
    fn inside(&self, value: Decimal, step: Decimal) -> Decimal {
        let back = |bound: Decimal, mode| {
            self.count(bound, step, mode)
                .and_then(|count| self.grid_value(step, count))
                .unwrap_or(bound)
        };
        match (self.min, self.max) {
            (_, Some(max)) if value > max => back(max, StepRounding::Floor),
            (Some(min), _) if value < min => back(min, StepRounding::Ceil),
            _ => value,
        }
    }

    /// The nearest grid value within the bounds, half a step rounding away from the origin; a
    /// value past an end off the grid stops at the last grid value inside it.
    fn snap(&self, value: Decimal) -> Decimal {
        let clamped = self.clamp(value);
        let Some(step) = self.grid_step() else {
            return clamped;
        };
        self.count(clamped, step, StepRounding::Nearest)
            .and_then(|count| self.grid_value(step, count))
            .map_or(clamped, |grid| self.inside(grid, step))
    }

    /// The value a reader's decimal becomes: rounded to the scale, then snapped unless the
    /// behavior validates (RC-NUMBER-FIELD-3.2, 3.3).
    pub fn settle(&self, value: Decimal, behavior: CommitBehavior) -> Decimal {
        let rounded = self
            .scale
            .map_or(value, |scale| value.round(scale, self.rounding));
        match behavior {
            CommitBehavior::Validate => rounded,
            CommitBehavior::Snap => self
                .reachable()
                .map_or(rounded, |range| range.snap(rounded)),
        }
    }

    /// One step up (`up`) or down from `value`, within the bounds: on the grid, or by 1 without
    /// a step. An empty field starts at the origin. `None` when no value lies that way
    /// (RC-NUMBER-FIELD-3.5).
    pub fn step_from(&self, value: Option<Decimal>, up: bool) -> Option<Decimal> {
        let range = self.reachable()?;
        let Some(value) = value else {
            return Some(self.settle(range.origin(), CommitBehavior::Snap));
        };
        let one = if up { 1 } else { -1 };
        let next = if let Some(step) = range.grid_step() {
            let mode = if up {
                StepRounding::Floor
            } else {
                StepRounding::Ceil
            };
            let count = range.count(value, step, mode)?;
            range.inside(range.grid_value(step, count.checked_add(one)?)?, step)
        } else {
            let rounded = self.settle(value, CommitBehavior::Validate);
            range.clamp(rounded.checked_add(Decimal::from_scaled(one, 0))?)
        };
        // A value at or past the last value inside an end stays, rather than move the other way.
        (if up { next > value } else { next < value }).then_some(next)
    }

    /// One press up or down from `value`: by `increment` from where the value is, settled as a
    /// typed value would be, or without one [`Self::step_from`]. `None` when nothing moves that
    /// way (RC-NUMBER-FIELD-5.1).
    pub fn move_from(
        &self,
        value: Option<Decimal>,
        up: bool,
        increment: Option<Decimal>,
    ) -> Option<Decimal> {
        let (Some(from), Some(by)) = (value, increment.filter(|by| *by > Decimal::ZERO)) else {
            return self.step_from(value, up);
        };
        self.reachable()?;
        let next = self.settle(
            from.checked_add(if up { by } else { -by })?,
            CommitBehavior::Snap,
        );
        (if up { next > from } else { next < from }).then_some(next)
    }

    /// What `value` breaks: below or above the range, off the grid, or with more fraction digits
    /// than the scale (RC-NUMBER-FIELD-3.4); before all of these, that no value meets the rules
    /// (RC-NUMBER-FIELD-3.6).
    pub fn check(&self, value: Option<Decimal>) -> Option<Breach> {
        if self.reachable().is_none() {
            return Some(Breach::NoValues);
        }
        let value = value?;
        match (self.min, self.max) {
            (Some(min), _) if value < min => return Some(Breach::Below(min)),
            (_, Some(max)) if value > max => return Some(Breach::Above(max)),
            _ => {}
        }
        if let Some(scale) = self.scale
            && value.fraction_digits() > scale
        {
            return Some(Breach::OffStep(Decimal::from_scaled(1, scale)));
        }
        match self.grid_step() {
            Some(step) if !self.on_grid(value) => Some(Breach::OffStep(step)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(text: &str) -> Decimal {
        text.parse().unwrap()
    }

    fn rules(min: Option<&str>, max: Option<&str>, step: Option<&str>) -> Rules {
        Rules {
            min: min.map(d),
            max: max.map(d),
            step: step.map(d),
            ..Rules::default()
        }
    }

    // RC-NUMBER-FIELD-3.2: snapping clamps, then moves to the nearest step from the minimum.
    #[test]
    fn snaps_onto_the_grid_within_bounds() {
        let r = rules(Some("10"), Some("6005"), Some("10"));
        assert_eq!(r.settle(d("14"), CommitBehavior::Snap), d("10"));
        assert_eq!(r.settle(d("15"), CommitBehavior::Snap), d("20"));
        assert_eq!(r.settle(d("9000"), CommitBehavior::Snap), d("6000"));
        assert_eq!(r.settle(d("-3"), CommitBehavior::Snap), d("10"));
        assert_eq!(r.settle(d("9000"), CommitBehavior::Validate), d("9000"));
    }

    // RC-NUMBER-FIELD-3.2: a grid value past a bound comes back by whole steps to the nearest one
    // inside it.
    #[test]
    fn brings_a_grid_value_back_inside_the_bounds() {
        let r = rules(Some("5"), Some("10"), Some("2"));
        assert_eq!(r.inside(d("1"), d("2")), d("5"));
        assert_eq!(r.inside(d("13"), d("2")), d("9"));
        assert_eq!(r.inside(d("7"), d("2")), d("7"));
        // With an origin of its own the first step inside stands past the minimum.
        let r = rules(None, Some("10"), Some("4"));
        assert_eq!(r.inside(d("12"), d("4")), d("8"));
    }

    // RC-NUMBER-FIELD-3.3: the scale rounds before the grid.
    #[test]
    fn rounds_to_the_scale() {
        let r = Rules {
            scale: Some(2),
            ..Rules::default()
        };
        assert_eq!(r.settle(d("1.005"), CommitBehavior::Validate), d("1.01"));
    }

    // RC-NUMBER-FIELD-3.2, 3.3: the grid's values and the bounds that fit the scale.
    #[test]
    fn reads_onto_values_that_fit_the_scale() {
        let settle = |min, max, step, scale, value: &str| {
            let rules = Rules {
                scale: Some(scale),
                ..rules(min, max, step)
            };
            rules.settle(d(value), CommitBehavior::Snap).to_string()
        };
        assert_eq!(settle(None, None, Some("0.25"), 1, "0.7"), "0.5");
        assert_eq!(settle(None, None, Some("0.25"), 1, "-0.8"), "-1");
        // 0.1, 0.4, 0.7, 1, …: every tenth value is whole.
        assert_eq!(settle(Some("0.1"), None, Some("0.3"), 0, "2"), "1");
        assert_eq!(settle(Some("0.1"), None, Some("0.3"), 0, "3"), "4");
        assert_eq!(settle(Some("-0.5"), None, None, 0, "-7"), "0");
        assert_eq!(settle(None, Some("-0.25"), None, 1, "7"), "-0.3");
    }

    // RC-NUMBER-FIELD-3.5: steps are exact, stop at the ends and start empty fields at the origin.
    #[test]
    fn steps_exactly_and_stops_at_the_ends() {
        let r = rules(Some("0"), Some("0.3"), Some("0.1"));
        let mut value = d("0");
        for _ in 0..5 {
            value = r.step_from(Some(value), true).unwrap_or(value);
        }
        assert_eq!(value.to_string(), "0.3");
        assert_eq!(r.step_from(Some(d("0.15")), true), Some(d("0.2")));
        assert_eq!(r.step_from(Some(d("0.15")), false), Some(d("0.1")));
        assert_eq!(r.step_from(None, true), Some(d("0")));
        let free = rules(None, None, None);
        assert_eq!(free.step_from(Some(d("2.5")), false), Some(d("1.5")));
        let off_end = rules(Some("0"), Some("25"), Some("10"));
        assert_eq!(off_end.step_from(Some(d("20")), true), None);
        assert_eq!(off_end.step_from(Some(d("40")), true), None);
        assert_eq!(
            rules(None, Some("100"), None).step_from(Some(d("150")), true),
            None
        );
    }

    // RC-NUMBER-FIELD-3.4: what a value breaks, in order.
    #[test]
    fn checks_range_scale_and_step() {
        let r = Rules {
            scale: Some(1),
            ..rules(Some("10"), Some("100"), Some("5"))
        };
        assert_eq!(r.check(Some(d("5"))), Some(Breach::Below(d("10"))));
        assert_eq!(r.check(Some(d("101"))), Some(Breach::Above(d("100"))));
        assert_eq!(r.check(Some(d("12.25"))), Some(Breach::OffStep(d("0.1"))));
        assert_eq!(r.check(Some(d("12"))), Some(Breach::OffStep(d("5"))));
        assert_eq!(r.check(Some(d("15"))), None);
        let none = rules(Some("10"), Some("1"), None);
        assert_eq!(none.check(None), Some(Breach::NoValues));
        assert_eq!(none.settle(d("7"), CommitBehavior::Snap), d("7"));
        assert_eq!(none.step_from(Some(d("7")), true), None);
        assert_eq!(
            rules(None, None, Some("0.01")).check(Some(d("113620.68"))),
            None
        );
    }
}
