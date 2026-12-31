//! Relative times: a timestamp read relative to now, with the absolute date in a tooltip
//! (`specs/RELATIVE-TIME.md`).

use egui::{CursorIcon, Response, Role, Sense, Shape, Stroke, Ui, Widget, WidgetInfo, pos2};
use rusty_theme::{Theme, Weight};

use crate::common::{part::str_part, setters};
use crate::date::two_digits;
use crate::{
    Date, TooltipExt as _,
    common::{focus_visible, galley, paint_focus_halo},
};

/// A parsed ISO 8601 value: a calendar date, or a date and time on the local clock or at an
/// exact instant.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Value {
    /// `YYYY-MM-DD`.
    Date(Date),
    /// A date and time: seconds since 1970 on the local wall clock, or at UTC when `offset` is
    /// given (the offset in seconds east of UTC).
    DateTime { seconds: i64, offset: Option<i64> },
}

/// `HH`, `HHMM` or `HH:MM` after an offset's sign, in seconds.
fn parse_offset(text: &str) -> Option<i64> {
    let (hours, minutes) = match text.len() {
        2 => (text, "00"),
        4 => text.split_at_checked(2)?,
        _ => text.split_once(':')?,
    };
    let (hours, minutes) = (two_digits::<i64>(hours)?, two_digits::<i64>(minutes)?);
    (hours <= 23 && minutes <= 59).then_some(hours * 3600 + minutes * 60)
}

/// `HH:MM`, `HH:MM:SS` or `HH:MM:SS.fff`, in whole seconds.
fn parse_clock(text: &str) -> Option<i64> {
    let mut parts = text.split(':');
    let hours = two_digits::<i64>(parts.next()?)?;
    let minutes = two_digits::<i64>(parts.next()?)?;
    let seconds = match parts.next() {
        Some(seconds) => {
            let (whole, fraction) = seconds.split_once('.').unwrap_or((seconds, "0"));
            if fraction.is_empty() || !fraction.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            two_digits(whole)?
        }
        None => 0,
    };
    (parts.next().is_none() && hours <= 23 && minutes <= 59 && seconds <= 59)
        .then_some(hours * 3600 + minutes * 60 + seconds)
}

fn parse(text: &str) -> Option<Value> {
    let text = text.trim();
    let (date, rest) = match text.split_once(['T', ' ']) {
        Some((date, rest)) => (date, Some(rest)),
        None => (text, None),
    };
    let date = Date::parse(date)?;
    let Some(rest) = rest else {
        return Some(Value::Date(date));
    };
    // A bracketed zone name is dropped; its offset must be given too.
    let (rest, zoned) = match rest.split_once('[') {
        Some((rest, _)) => (rest, true),
        None => (rest, false),
    };
    let (clock, offset) = if let Some(clock) = rest.strip_suffix(['Z', 'z']) {
        (clock, Some(0))
    } else if let Some(at) = rest.rfind(['+', '-']) {
        let (clock, zone) = rest.split_at(at);
        let sign = if zone.starts_with('-') { -1 } else { 1 };
        (clock, Some(sign * parse_offset(str_part(zone, 1..))?))
    } else if zoned {
        return None;
    } else {
        (rest, None)
    };
    let local = date.days() * 86_400 + parse_clock(clock)?;
    Some(Value::DateTime {
        seconds: offset.map_or(local, |offset| local - offset),
        offset,
    })
}

/// The seconds since 1970 an ISO 8601 date, or date and time, names; a value without an offset
/// reads on UTC. `None` when it does not parse.
pub(crate) fn instant_seconds(text: &str) -> Option<i64> {
    match parse(text)? {
        Value::Date(date) => Some(date.days() * 86_400),
        Value::DateTime { seconds, .. } => Some(seconds),
    }
}

/// `value` as a long date and time on UTC's clock, `December 1, 2026 at 5:56 PM`, or the long
/// date alone for a date; `None` for an unreadable value.
pub(crate) fn long_date_time(text: &str) -> Option<String> {
    let (seconds, timed) = match parse(text)? {
        Value::Date(date) => (date.days() * 86_400, false),
        Value::DateTime { seconds, .. } => (seconds, true),
    };
    let (year, month, day) = crate::date::Date::of_seconds(seconds).ymd();
    let date = format!("{} {day}, {year}", crate::date::month_name(month));
    Some(if timed {
        format!("{date} at {}", clock(seconds))
    } else {
        date
    })
}

/// Whether a value lies before, at or after now (`data-relation`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Relation {
    /// Before now.
    Past,
    /// Now, or today.
    Present,
    /// After now.
    Future,
}

/// What [`describe_relative_time`] says about a value.
#[derive(Clone, Debug, PartialEq)]
pub struct RelativeDescription {
    /// The words: relative (`5 minutes ago`, `Yesterday`) or the absolute text.
    pub text: String,
    /// The absolute text: `Dec 14, 2026` or `Dec 14, 2026, 9:30 AM`.
    pub absolute: String,
    /// Whether `text` reads relative to now.
    pub relative: bool,
    /// Before, at or after now.
    pub relation: Relation,
    /// Seconds until the words may read differently, for a repaint.
    pub next_change: f64,
}

/// The local wall-clock time `seconds` (since 1970) as `9:30 AM`.
fn clock(seconds: i64) -> String {
    crate::date::format_time((seconds.rem_euclid(86_400) / 60) as u32)
}

/// `3 days`, `1 week`.
pub(crate) fn count_of(count: impl std::fmt::Display, singular: &str) -> String {
    crate::strings::counted(count, singular, &format!("{singular}s"))
}

/// Just past the moment the words change, in seconds: a coming moment's count falls once less
/// than its edge is left.
const PAST_THE_EDGE: f64 = 0.001;

/// Seconds until an instant `away` seconds from now, coming when `future`, leaves the span of
/// distances from `nearest` up to `farthest` that its words stand for.
fn until_change(away: f64, future: bool, nearest: f64, farthest: f64) -> f64 {
    if future {
        away - nearest + PAST_THE_EDGE
    } else {
        farthest - away
    }
}

/// The clock a reader's days and times are read on.
#[derive(Clone, Debug)]
pub(crate) enum Clock {
    /// The same number of seconds east of UTC at every instant.
    Fixed(i64),
    /// A time zone, whose offset is asked for each instant: summer and winter time differ.
    #[cfg(any(feature = "conversation", feature = "data-views"))]
    Zone(jiff::tz::TimeZone),
}

impl Clock {
    /// Its seconds east of UTC at `instant` (seconds since 1970, UTC).
    pub(crate) fn offset_at(&self, instant: i64) -> i64 {
        match self {
            Self::Fixed(offset) => {
                let _ = instant;
                *offset
            }
            #[cfg(any(feature = "conversation", feature = "data-views"))]
            Self::Zone(zone) => jiff::Timestamp::from_second(instant)
                .map_or(0, |at| i64::from(zone.to_offset(at).seconds())),
        }
    }

    /// The instant the clock shows `local`, in seconds since 1970 on its face.
    pub(crate) fn instant_of(&self, local: i64) -> i64 {
        // The offset at the reading taken as UTC is right but near a change, which the second
        // look settles.
        let near = local.saturating_sub(self.offset_at(local));
        local.saturating_sub(self.offset_at(near))
    }
}

/// Reads `value` relative to `now` (seconds since 1970, UTC) on a clock `utc_offset` seconds
/// east of UTC, in English words: within an hour in whole minutes (`Now` under a minute), within
/// a day in rounded hours, within `fallback_after_days` calendar days in days (`Today`,
/// `Yesterday`, `In 3 days`), farther as the absolute date. `None` for an unreadable value
/// (RC-RELATIVE-TIME-1.2, RC-RELATIVE-TIME-1.3).
///
/// The offset counts for every instant, so in a place with summer time a value from the other
/// half of the year reads an hour off; [`describe_relative_time_in`] takes the time zone.
pub fn describe_relative_time(
    value: &str,
    now: f64,
    utc_offset: i64,
    fallback_after_days: i64,
) -> Option<RelativeDescription> {
    describe_on(value, now, &Clock::Fixed(utc_offset), fallback_after_days)
}

/// [`describe_relative_time`] on the clock of `time_zone`, which gives each instant its own
/// offset (RC-RELATIVE-TIME-1.1).
#[cfg(any(feature = "conversation", feature = "data-views"))]
pub fn describe_relative_time_in(
    value: &str,
    now: f64,
    time_zone: &jiff::tz::TimeZone,
    fallback_after_days: i64,
) -> Option<RelativeDescription> {
    describe_on(
        value,
        now,
        &Clock::Zone(time_zone.clone()),
        fallback_after_days,
    )
}

/// [`describe_relative_time`] on any clock.
pub(crate) fn describe_on(
    value: &str,
    now: f64,
    reader: &Clock,
    fallback_after_days: i64,
) -> Option<RelativeDescription> {
    let value = parse(value)?;
    let now_second = now.floor() as i64;
    let now_local = now_second.saturating_add(reader.offset_at(now_second));
    let today = now_local.div_euclid(86_400);
    let (day, absolute, instant) = match value {
        Value::Date(date) => (date.days(), date.medium(), None),
        Value::DateTime { seconds, offset } => {
            // A value with an offset reads on the local day of its instant.
            let (local, utc) = if offset.is_some() {
                let local = seconds.saturating_add(reader.offset_at(seconds));
                (local, seconds)
            } else {
                (seconds, reader.instant_of(seconds))
            };
            let date = Date::of_seconds(local);
            (
                date.days(),
                format!("{}, {}", date.medium(), clock(local)),
                Some(utc),
            )
        }
    };
    let relation_of = |delta: f64| {
        if delta.abs() < 0.5 {
            Relation::Present
        } else if delta < 0.0 {
            Relation::Past
        } else {
            Relation::Future
        }
    };
    let phrase = |count: i64, name: &str, future: bool| {
        if future {
            format!("In {}", count_of(count, name))
        } else {
            format!("{} ago", count_of(count, name))
        }
    };
    let told = |text: String, relation: Relation, next_change: f64| {
        Some(RelativeDescription {
            text,
            absolute: absolute.clone(),
            relative: true,
            relation,
            next_change,
        })
    };
    if let Some(instant) = instant {
        let delta = instant as f64 - now;
        let away = delta.abs();
        let future = delta > 0.0;
        if away < 60.0 {
            // A coming moment stays Now until it is a minute past.
            return told("Now".to_owned(), Relation::Present, 60.0 + delta);
        }
        if away < 3600.0 {
            let minutes = (away / 60.0).floor() as i64;
            let from = minutes as f64 * 60.0;
            let next_change = until_change(away, future, from, from + 60.0);
            let words = phrase(minutes, "minute", future);
            return told(words, relation_of(delta), next_change);
        }
        let hours = (away / 3600.0).round() as i64;
        if hours < 24 {
            let nearest = ((hours as f64 - 0.5) * 3600.0).max(3600.0);
            let farthest = (hours as f64 + 0.5) * 3600.0;
            let next_change = until_change(away, future, nearest, farthest);
            return told(
                phrase(hours, "hour", future),
                relation_of(delta),
                next_change,
            );
        }
    }
    let days = day - today;
    let midnight = reader.instant_of((today + 1).saturating_mul(86_400));
    let until_midnight = midnight.saturating_sub(now_second) as f64;
    // A coming instant read in days, or as its date, reads in hours once it is near enough.
    let until_hours = instant
        .map(|instant| instant as f64 - now)
        .filter(|delta| *delta > 0.0)
        .map_or(f64::INFINITY, |delta| {
            until_change(delta, true, 23.5 * 3600.0, 0.0)
        });
    let next_change = until_midnight.min(until_hours);
    let relation = relation_of(days as f64);
    if days.abs() < fallback_after_days {
        let text = match days {
            0 => "Today".to_owned(),
            -1 => "Yesterday".to_owned(),
            1 => "Tomorrow".to_owned(),
            _ => phrase(days.abs(), "day", days > 0),
        };
        return told(text, relation, next_change);
    }
    Some(RelativeDescription {
        text: absolute.clone(),
        absolute,
        relative: false,
        relation,
        next_change,
    })
}

/// `text` with its first letter upper-cased, or lower-cased when `upper` is false.
pub(crate) fn recase(text: &str, upper: bool) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        let first: String = if upper {
            first.to_uppercase().collect()
        } else {
            first.to_lowercase().collect()
        };
        first + chars.as_str()
    })
}

/// A timestamp relative to now (`5 minutes ago`, `Yesterday`) that stays current, with the
/// absolute date in a tooltip; an unreadable value draws its placeholder (RC-RELATIVE-TIME-1).
#[must_use = "add it with `ui.add(relative_time)`"]
#[derive(Clone, Debug)]
pub struct RelativeTime {
    value: String,
    now: f64,
    clock: Clock,
    fallback_after_days: i64,
    placeholder: String,
    font_size: Option<f32>,
    capitalize: bool,
    tooltip: bool,
}

impl RelativeTime {
    /// `value` (an ISO 8601 date, or date and time) read relative to `now`, in seconds since
    /// 1970 (UTC), such as `SystemTime::now()` or the browser's `Date.now() / 1000`.
    pub fn new(value: impl Into<String>, now: f64) -> Self {
        Self {
            value: value.into(),
            now,
            clock: Clock::Fixed(0),
            fallback_after_days: 7,
            placeholder: String::new(),
            font_size: None,
            capitalize: true,
            tooltip: true,
        }
    }

    /// The local clock's offset east of UTC, in minutes; UTC by default. It is one offset for
    /// every value: [`RelativeTime::time_zone`] reads each in its own half of the year.
    pub fn utc_offset_minutes(mut self, minutes: i32) -> Self {
        self.clock = Clock::Fixed(i64::from(minutes) * 60);
        self
    }

    /// The clock another widget keeps for its time.
    pub(crate) fn on_clock(mut self, clock: Clock) -> Self {
        self.clock = clock;
        self
    }

    setters! {
        /// The reader's time zone, in place of a fixed offset, such as
        /// `jiff::tz::TimeZone::system()` (RC-RELATIVE-TIME-1.1).
        #[cfg(any(feature = "conversation", feature = "data-views"))]
        time_zone(time_zone: jiff::tz::TimeZone) => clock = Clock::Zone(time_zone);
        /// Calendar days within which the words read in days; 7 by default.
        fallback_after_days(days: u32) = i64::from(days);
        /// What a missing or unreadable value shows; nothing by default (RC-RELATIVE-TIME-1.4).
        placeholder(placeholder: impl Into<String>) = placeholder.into();
        /// `true` (the default) upper-cases the first letter of relative words and the placeholder,
        /// as at the start of a label; `false` gives relative words their mid-sentence form
        /// (`yesterday`, `in 2 hours`). An absolute date is never re-cased (RC-RELATIVE-TIME-1.5).
        capitalize(capitalize: bool) = capitalize;
        /// `false` drops the absolute-date tooltip, where a surrounding control already shows the
        /// time (RC-RELATIVE-TIME-3.2).
        show_tooltip(show: bool) => tooltip = show;
        /// The type size; the body size by default.
        font_size(size: f32) = Some(size).filter(|size| size.is_finite() && *size > 0.0);
    }
}

impl Widget for RelativeTime {
    fn ui(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let font = theme.font(
            self.font_size.unwrap_or(theme.tokens.font_size),
            Weight::Regular,
        );
        let description = describe_on(&self.value, self.now, &self.clock, self.fallback_after_days);
        let color = (ui.visuals().override_text_color).unwrap_or_else(|| {
            // `.ui-relative-time[data-empty] { color: var(--ref-muted) }`.
            if description.is_some() {
                theme.text()
            } else {
                theme.muted()
            }
        });
        let words = match &description {
            Some(description) if description.relative => recase(&description.text, self.capitalize),
            Some(description) => description.text.clone(),
            None if self.capitalize => recase(&self.placeholder, true),
            None => self.placeholder.clone(),
        };
        let text = galley(ui, words.as_str(), font);
        // Words with more to tell are a tab stop, so the keyboard reaches the date in the tooltip
        // (RC-RELATIVE-TIME-3.3).
        let tells = self.tooltip && description.as_ref().is_some_and(|told| told.relative);
        let sense = if tells {
            Sense::focusable_noninteractive()
        } else {
            Sense::hover()
        };
        let (rect, response) = ui.allocate_exact_size(text.size(), sense);
        crate::common::access::widget_info(&response, &|| {
            WidgetInfo::labeled(Role::Label, true, &words)
        });
        if tells {
            // `text-decoration: underline dotted var(--ref-muted); text-underline-offset: 3px`.
            let baseline = (text.rows.first())
                .and_then(|row| Some(row.pos.y + row.glyphs.first()?.pos.y))
                .unwrap_or(rect.height());
            let y = rect.top() + baseline + 3.5;
            ui.painter().extend(Shape::dashed_line(
                &[pos2(rect.left(), y), pos2(rect.right(), y)],
                Stroke::new(1.0, theme.muted()),
                1.0,
                2.0,
            ));
        }
        ui.painter().galley(rect.min, text, color);
        if focus_visible(&response) {
            let corner = rusty_theme::radius(theme.tokens.radius_xs);
            paint_focus_halo(ui.painter(), rect, corner, &theme);
        }
        let Some(description) = description else {
            return response;
        };
        // Keep the words current: ask for a frame when they may change. A date ahead turns into
        // words; one behind stays a date. Once a minute at least: a timer stands still while the
        // computer sleeps and knows nothing of a corrected clock (RC-RELATIVE-TIME-1.3).
        if description.relative || description.relation == Relation::Future {
            ui.ctx()
                .request_repaint_after_secs(description.next_change.clamp(1.0, 60.0) as f32);
        }
        if !description.relative {
            return response;
        }
        crate::common::access::describe_node(ui.ctx(), response.id, &description.absolute);
        if self.tooltip {
            response
                .on_hover_cursor(CursorIcon::Help)
                .tooltip(description.absolute)
        } else {
            response
        }
    }
}
