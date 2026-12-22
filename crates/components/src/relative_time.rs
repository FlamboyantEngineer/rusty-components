//! Relative times: a timestamp read relative to now, with the absolute date in a tooltip
//! (`specs/RELATIVE-TIME.md`).

use egui::{Response, Role, Sense, Ui, Widget, WidgetInfo};
use rusty_theme::{Theme, Weight};

use crate::{Date, TooltipExt as _, common::galley};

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
    let rest = rest.split('[').next().unwrap_or(rest);
    let (clock, offset) = if let Some(clock) = rest.strip_suffix(['Z', 'z']) {
        (clock, Some(0))
    } else if let Some(at) = rest.rfind(['+', '-']) {
        let (clock, zone) = rest.split_at(at);
        let sign = if zone.starts_with('-') { -1 } else { 1 };
        let digits: String = zone[1..].chars().filter(char::is_ascii_digit).collect();
        if digits.len() != 4 {
            return None;
        }
        let hours: i64 = digits[..2].parse().ok()?;
        let minutes: i64 = digits[2..].parse().ok()?;
        (clock, Some(sign * (hours * 3600 + minutes * 60)))
    } else {
        (rest, None)
    };
    let mut parts = clock.split(':');
    let hours: i64 = parts.next()?.parse().ok()?;
    let minutes: i64 = parts.next()?.parse().ok()?;
    let seconds: f64 = parts.next().map_or(Ok(0.0), str::parse).ok()?;
    if hours > 23 || minutes > 59 || !(0.0..61.0).contains(&seconds) {
        return None;
    }
    let local = date.days() * 86_400 + hours * 3600 + minutes * 60 + seconds.floor() as i64;
    Some(Value::DateTime {
        seconds: offset.map_or(local, |offset| local - offset),
        offset,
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
    let minutes = seconds.rem_euclid(86_400) / 60;
    let (hour, minute) = (minutes / 60, minutes % 60);
    let (twelve, half) = match hour {
        0 => (12, "AM"),
        1..=11 => (hour, "AM"),
        12 => (12, "PM"),
        _ => (hour - 12, "PM"),
    };
    format!("{twelve}:{minute:02} {half}")
}

fn unit(count: i64, singular: &str) -> String {
    if count == 1 {
        format!("1 {singular}")
    } else {
        format!("{count} {singular}s")
    }
}

/// Reads `value` relative to `now` (seconds since 1970, UTC) on a clock `utc_offset` seconds
/// east of UTC, in English words: within an hour in whole minutes (`Now` under a minute), within
/// a day in rounded hours, within `fallback_after_days` calendar days in days (`Today`,
/// `Yesterday`, `In 3 days`), farther as the absolute date. `None` for an unreadable value
/// (RC-RELATIVE-TIME-1.2, RC-RELATIVE-TIME-1.3).
pub fn describe_relative_time(
    value: &str,
    now: f64,
    utc_offset: i64,
    fallback_after_days: i64,
) -> Option<RelativeDescription> {
    let value = parse(value)?;
    let now_local = (now.floor() as i64).saturating_add(utc_offset);
    let today = now_local.div_euclid(86_400);
    let (day, absolute, instant) = match value {
        Value::Date(date) => (date.days(), date.medium(), None),
        Value::DateTime { seconds, offset } => {
            // A value with an offset reads on the local day of its instant.
            let local = if offset.is_some() {
                seconds.saturating_add(utc_offset)
            } else {
                seconds
            };
            let date = Date::from_days(local.div_euclid(86_400));
            let utc = local.saturating_sub(utc_offset);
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
            format!("In {}", unit(count, name))
        } else {
            format!("{} ago", unit(count, name))
        }
    };
    if let Some(instant) = instant {
        let delta = instant as f64 - now;
        let away = delta.abs();
        let future = delta > 0.0;
        if away < 60.0 {
            return Some(RelativeDescription {
                text: "Now".to_owned(),
                absolute,
                relative: true,
                relation: Relation::Present,
                next_change: 60.0 - away,
            });
        }
        if away < 3600.0 {
            let minutes = (away / 60.0).floor() as i64;
            return Some(RelativeDescription {
                text: phrase(minutes, "minute", future),
                absolute,
                relative: true,
                relation: relation_of(delta),
                next_change: 60.0 - away % 60.0,
            });
        }
        let hours = (away / 3600.0).round() as i64;
        if hours < 24 {
            return Some(RelativeDescription {
                text: phrase(hours, "hour", future),
                absolute,
                relative: true,
                relation: relation_of(delta),
                next_change: 60.0 - away % 60.0,
            });
        }
    }
    let days = day - today;
    let until_midnight = 86_400.0 - (now_local.rem_euclid(86_400)) as f64;
    let relation = relation_of(days as f64);
    if days.abs() < fallback_after_days {
        let text = match days {
            0 => "Today".to_owned(),
            -1 => "Yesterday".to_owned(),
            1 => "Tomorrow".to_owned(),
            _ => phrase(days.abs(), "day", days > 0),
        };
        return Some(RelativeDescription {
            text,
            absolute,
            relative: true,
            relation,
            next_change: until_midnight,
        });
    }
    Some(RelativeDescription {
        text: absolute.clone(),
        absolute,
        relative: false,
        relation,
        next_change: until_midnight,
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
    utc_offset: i64,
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
            utc_offset: 0,
            fallback_after_days: 7,
            placeholder: String::new(),
            font_size: None,
            capitalize: true,
            tooltip: true,
        }
    }

    /// The local clock's offset east of UTC, in minutes; UTC by default.
    pub fn utc_offset_minutes(mut self, minutes: i32) -> Self {
        self.utc_offset = i64::from(minutes) * 60;
        self
    }

    /// Calendar days within which the words read in days; 7 by default.
    pub fn fallback_after_days(mut self, days: u32) -> Self {
        self.fallback_after_days = i64::from(days);
        self
    }

    /// What a missing or unreadable value shows; nothing by default (RC-RELATIVE-TIME-1.4).
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    /// `true` (the default) upper-cases the first letter of relative words and the placeholder,
    /// as at the start of a label; `false` gives relative words their mid-sentence form
    /// (`yesterday`, `in 2 hours`). An absolute date is never re-cased (RC-RELATIVE-TIME-1.5).
    pub fn capitalize(mut self, capitalize: bool) -> Self {
        self.capitalize = capitalize;
        self
    }

    /// `false` drops the absolute-date tooltip, where a surrounding control already shows the
    /// time (RC-RELATIVE-TIME-3.2).
    pub fn show_tooltip(mut self, show: bool) -> Self {
        self.tooltip = show;
        self
    }

    /// The type size; the body size by default.
    pub fn font_size(mut self, size: f32) -> Self {
        self.font_size = Some(size).filter(|size| size.is_finite() && *size > 0.0);
        self
    }
}

impl Widget for RelativeTime {
    fn ui(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let font = theme.font(
            self.font_size.unwrap_or(theme.tokens.font_size),
            Weight::Regular,
        );
        let color = ui
            .visuals()
            .override_text_color
            .unwrap_or_else(|| theme.text());
        let description = describe_relative_time(
            &self.value,
            self.now,
            self.utc_offset,
            self.fallback_after_days,
        );
        let words = match &description {
            Some(description) if description.relative => recase(&description.text, self.capitalize),
            Some(description) => description.text.clone(),
            None if self.capitalize => recase(&self.placeholder, true),
            None => self.placeholder.clone(),
        };
        let text = galley(ui, words.as_str(), font);
        let (rect, response) = ui.allocate_exact_size(text.size(), Sense::hover());
        crate::common::access::widget_info(&response, &|| {
            WidgetInfo::labeled(Role::Label, true, &words)
        });
        ui.painter().galley(rect.min, text, color);
        let Some(description) = description.filter(|description| description.relative) else {
            return response;
        };
        // Keep the words current: ask for a frame when they may change.
        ui.ctx()
            .request_repaint_after_secs(description.next_change.max(1.0) as f32);
        crate::common::access::accesskit_node(ui.ctx(), response.id, &mut |node| {
            node.set_description(description.absolute.clone());
        });
        if self.tooltip {
            response.tooltip(description.absolute)
        } else {
            response
        }
    }
}
