//! Date time field: a date, a time, a date and time or a range of dates, typed into segments or
//! picked in a calendar, held as ISO 8601 texts (`specs/DATE-TIME-FIELD.md`).

mod calendar;
#[cfg(feature = "data-views")]
pub(crate) use calendar::{day_name, month_heading};
mod multi;
mod relative;
mod segments;
mod value;

use egui::{
    Event, FocusDirection, Id, ImeEvent, Key, Rect, Response, Sense, Shape, Ui, Vec2, WidgetInfo,
    accesskit::{Action, Role},
    pos2, vec2,
};
use rusty_theme::{Theme, Weight};

pub use multi::{MultiDateField, MultiDateFieldResponse};
pub use relative::{DateUnit, RelativeDateField, RelativeDateFieldResponse, RelativePreset};
pub use value::{DateRange, DateTimeMode, Granularity, HourCycle};

use self::{
    segments::{Fill, Kind, Part, Piece, kinds, pieces},
    value::{Moment, Time, display, parse, parse_bound, write},
};
use crate::{
    Date, FieldReport, Glyph, Issue, Validation,
    ascii_digits::to_ascii_digit,
    common::{focus_visible, galley, paint_focus_halo},
    field::{FrameState, control_frame_shapes},
    field_value::{FieldOptions, field_option_setters},
    overlay::abandoned,
    strings,
};

/// A preset the calendar offers: a label and a value in the field's form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DatePreset {
    /// The button's text.
    pub label: String,
    /// The value it sets: one text, or a range's two.
    pub value: PresetValue,
}

/// A preset's value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PresetValue {
    /// A value of a single mode.
    Single(String),
    /// A value of a range mode.
    Range(DateRange),
}

impl DatePreset {
    /// A preset of a single value.
    pub fn new(label: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            value: PresetValue::Single(value.into()),
        }
    }

    /// A preset of a range.
    pub fn range(
        label: impl Into<String>,
        start: impl Into<String>,
        end: impl Into<String>,
    ) -> Self {
        Self {
            label: label.into(),
            value: PresetValue::Range(DateRange::new(start, end)),
        }
    }
}

/// What a date time field holds.
#[derive(Debug)]
enum Value<'a> {
    Single(&'a mut Option<String>),
    Range(&'a mut Option<DateRange>),
}

impl Value<'_> {
    /// The value as one text, for comparing and remembering; empty for no value.
    fn key(&self) -> String {
        match self {
            Self::Single(value) => (*value).clone().unwrap_or_default(),
            Self::Range(value) => value
                .as_ref()
                .map(|range| format!("{}\u{0}{}", range.start, range.end))
                .unwrap_or_default(),
        }
    }
}

/// What a date time field reports.
#[derive(Debug)]
pub struct DateTimeFieldResponse {
    /// The first segment.
    pub response: Response,
    /// Whether the value changed this pass.
    pub changed: bool,
    /// Whether the value was committed this pass: Enter, focus leaving the field, or a pick.
    pub committed: bool,
    /// Whether the calendar opened (`Some(true)`) or closed this pass.
    pub open_changed: Option<bool>,
    /// Whether the calendar is open after this pass.
    pub open: bool,
    /// The field's validation, as its message line shows it.
    pub validation: Validation,
}

/// What a date time field keeps between passes.
#[derive(Clone, Debug, Default)]
struct Memory {
    parts: [Part; 2],
    /// The digits typed into a segment so far: part, segment, digits.
    typed: Option<(usize, Kind, String)>,
    /// The segment that had focus last pass.
    focused: Option<(usize, Kind)>,
    /// The value the segments show.
    synced: Option<String>,
    unreadable: bool,
    committed: Option<String>,
    shown: bool,
    had_focus: bool,
    /// The time segment focused last, which the step buttons step.
    last_time: Option<(usize, Kind)>,
    open: bool,
    view: Option<Date>,
    focus_day: Option<Date>,
    focus_day_now: bool,
    /// A range's first picked day while the second is chosen.
    anchor: Option<Date>,
}

type Unavailable<'a> = Box<dyn Fn(Date) -> bool + 'a>;

/// The days within a range that are asked for on every pass, about two centuries of them
/// (RC-DATE-TIME-FIELD-3.1).
const MAX_CHECKED_DAYS: i64 = 200 * 366;

/// A field that edits a date, a time, a date and time or a range of dates (RC-DATE-TIME-FIELD-1
/// to RC-DATE-TIME-FIELD-5).
#[must_use = "show it with `.show(ui)`"]
pub struct DateTimeField<'a> {
    options: FieldOptions,
    value: Value<'a>,
    mode: DateTimeMode,
    granularity: Granularity,
    hour_cycle: HourCycle,
    min: Option<String>,
    max: Option<String>,
    /// `min` and `max` read once per pass, as the calendar tests thousands of days a frame.
    bounds: std::cell::OnceCell<[Option<Moment>; 2]>,
    unavailable: Option<Unavailable<'a>>,
    presets: Vec<DatePreset>,
    now: Option<f64>,
    committed: Option<String>,
    error: Option<String>,
}

impl<'a> DateTimeField<'a> {
    fn new(label: impl Into<String>, value: Value<'a>, mode: DateTimeMode) -> Self {
        Self {
            options: FieldOptions::new(label.into()),
            value,
            mode,
            granularity: Granularity::Minute,
            hour_cycle: HourCycle::H12,
            min: None,
            max: None,
            bounds: std::cell::OnceCell::new(),
            unavailable: None,
            presets: Vec::new(),
            now: None,
            committed: None,
            error: None,
        }
    }

    field_option_setters!(no_restore);

    /// A field named `label` editing a `YYYY-MM-DD` date in `value`.
    pub fn date(label: impl Into<String>, value: &'a mut Option<String>) -> Self {
        Self::new(label, Value::Single(value), DateTimeMode::Date)
    }

    /// A field editing an `HH:mm` time.
    pub fn time(label: impl Into<String>, value: &'a mut Option<String>) -> Self {
        Self::new(label, Value::Single(value), DateTimeMode::Time)
    }

    /// A field editing a floating `YYYY-MM-DDTHH:mm` date and time.
    pub fn date_time(label: impl Into<String>, value: &'a mut Option<String>) -> Self {
        Self::new(label, Value::Single(value), DateTimeMode::DateTime)
    }

    /// A field editing a range of dates.
    pub fn date_range(label: impl Into<String>, value: &'a mut Option<DateRange>) -> Self {
        Self::new(label, Value::Range(value), DateTimeMode::DateRange)
    }

    /// Sets the smallest time segment (RC-DATE-TIME-FIELD-4.1).
    pub fn granularity(mut self, granularity: Granularity) -> Self {
        self.granularity = granularity;
        self
    }

    /// Sets how the hours read (RC-DATE-TIME-FIELD-4.1).
    pub fn hour_cycle(mut self, cycle: HourCycle) -> Self {
        self.hour_cycle = cycle;
        self
    }

    /// Sets the earliest value, read by its meaning (RC-DATE-TIME-FIELD-1.4).
    pub fn min_value(mut self, min: impl Into<String>) -> Self {
        self.min = Some(min.into());
        self
    }

    /// Sets the latest value, read by its meaning (RC-DATE-TIME-FIELD-1.4).
    pub fn max_value(mut self, max: impl Into<String>) -> Self {
        self.max = Some(max.into());
        self
    }

    /// Refuses the dates `unavailable` reports, such as weekends (RC-DATE-TIME-FIELD-3.1). It is
    /// asked for a range's two ends and for the days between them, up to 200 years from the
    /// start, on every pass, so keep it cheap.
    pub fn unavailable(mut self, unavailable: impl Fn(Date) -> bool + 'a) -> Self {
        self.unavailable = Some(Box::new(unavailable));
        self
    }

    /// Offers `presets` before the calendar (RC-DATE-TIME-FIELD-3.2).
    pub fn presets(mut self, presets: impl IntoIterator<Item = DatePreset>) -> Self {
        self.presets = presets.into_iter().collect();
        self
    }

    /// The clock, in seconds since 1970 on the local wall clock: marks today in the calendar and
    /// enables the Today and Now actions (RC-DATE-TIME-FIELD-2.2).
    pub fn now(mut self, now: f64) -> Self {
        self.now = Some(now);
        self
    }

    /// The committed value, which marks the field dirty while the value differs.
    pub fn committed(mut self, committed: Option<String>) -> Self {
        self.committed = Some(committed.unwrap_or_default());
        self
    }

    /// Adds a caller's error message.
    pub fn error(mut self, message: Option<&str>) -> Self {
        self.error = message.map(str::to_owned);
        self
    }
}

/// What the control decided, for the field's response.
struct Outcome {
    response: Response,
    changed: bool,
    committed: bool,
    open_changed: Option<bool>,
    open: bool,
}

/// The day of a wall clock reading in seconds since 1970.
fn clock_date(now: f64) -> Date {
    Date::from_days((now.floor() as i64).div_euclid(86_400))
}

/// The moment the clock reads, at the field's granularity.
fn clock(now: f64, granularity: Granularity) -> Moment {
    let seconds = now.floor() as i64;
    let date = Date::from_days(seconds.div_euclid(86_400));
    let of_day = seconds.rem_euclid(86_400) as u32;
    cut(
        Moment {
            date: Some(date),
            time: Some(Time {
                hour: of_day / 3600,
                minute: of_day / 60 % 60,
                second: of_day % 60,
            }),
        },
        granularity,
    )
}

/// `moment` without the parts finer than `granularity`, as the field writes it.
fn cut(moment: Moment, granularity: Granularity) -> Moment {
    let time = moment.time.map(|time| Time {
        hour: time.hour,
        minute: if granularity == Granularity::Hour {
            0
        } else {
            time.minute
        },
        second: if granularity == Granularity::Second {
            time.second
        } else {
            0
        },
    });
    Moment { time, ..moment }
}

impl DateTimeField<'_> {
    /// Draws the field.
    pub fn show(self, ui: &mut Ui) -> DateTimeFieldResponse {
        let (field, salt) = self.options.field();
        let response = field.show(ui, salt, |ui, context| {
            let read_only = self.options.read_only;
            let (outcome, validation, actual) = self.control(ui, context.id, context.control_id);
            let report = FieldReport {
                validation,
                note: None,
                // Each segment is named and described by the control itself.
                control_id: None,
                read_only,
                actual,
                // A form focuses the first segment.
                focus_id: Some(context.control_id),
            };
            (outcome, report)
        });
        let outcome = response.inner;
        DateTimeFieldResponse {
            response: outcome.response,
            changed: outcome.changed,
            committed: outcome.committed,
            open_changed: outcome.open_changed,
            open: outcome.open,
            validation: response.validation,
        }
    }

    fn bound(&self, maximum: bool) -> Option<Moment> {
        let read = |text: &Option<String>, maximum| {
            text.as_deref()
                .and_then(|text| parse_bound(text, self.mode, maximum))
        };
        let [min, max] = *self
            .bounds
            .get_or_init(|| [read(&self.min, false), read(&self.max, true)]);
        if maximum { max } else { min }
    }

    /// Whether a day can be picked: within the bounds' days and available.
    fn day_allowed(&self, date: Date) -> bool {
        self.day_bound(false).is_none_or(|min| date >= min)
            && self.day_bound(true).is_none_or(|max| date <= max)
            && self.unavailable.as_ref().is_none_or(|refuse| !refuse(date))
    }

    /// The last day a range from `anchor` can end on, later or earlier (RC-DATE-TIME-FIELD-4.3):
    /// the bound, or the day before an unavailable one. The days are asked for one by one only as
    /// far as the months beside the one on `view`, which is all the calendar can show next.
    fn reach(&self, anchor: Date, view: Date, later: bool) -> Date {
        let (first, last) = calendar::writable_days();
        let limit = self
            .day_bound(later)
            .unwrap_or(if later { last } else { first });
        let Some(refuse) = &self.unavailable else {
            return limit;
        };
        let (step, limit) = if later {
            (1, limit.min(view.max(anchor).month_start(2).add_days(7)))
        } else {
            (-1, limit.max(view.min(anchor).month_start(-1).add_days(-7)))
        };
        let mut edge = anchor;
        while (limit.days() - edge.days()) * step > 0 && !refuse(edge.add_days(step)) {
            edge = edge.add_days(step);
        }
        edge
    }

    /// The bounds' first or last day.
    fn day_bound(&self, maximum: bool) -> Option<Date> {
        self.bound(maximum).and_then(|bound| bound.date)
    }

    /// The minimum `min` as a message names it: the first whole step of the granularity the field
    /// accepts, or the bound as written when the day has none left (RC-DATE-TIME-FIELD-1.4).
    fn first_allowed(&self, min: Moment) -> String {
        let show = |moment: Moment| display(moment, self.granularity, self.hour_cycle);
        let step = match self.granularity {
            Granularity::Hour => 3600,
            Granularity::Minute => 60,
            Granularity::Second => 1,
        };
        let Some(time) = min.time else {
            return show(min);
        };
        let seconds = (time.hour * 60 + time.minute) * 60 + time.second;
        let target = seconds.div_ceil(step) * step;
        let next_day = target >= 86_400;
        if next_day && min.date.is_none() {
            return self.min.clone().unwrap_or_default();
        }
        let target = target % 86_400;
        show(Moment {
            date: min.date.map(|date| date.add_days(i64::from(next_day))),
            time: Some(Time {
                hour: target / 3600,
                minute: target / 60 % 60,
                second: target % 60,
            }),
        })
    }

    /// The field's own issue with `moments` (one value or a range's ends), if any
    /// (RC-DATE-TIME-FIELD-1.4, RC-DATE-TIME-FIELD-3.1).
    fn refusal(&self, moments: &[Moment]) -> Option<String> {
        let show = |moment: Moment| display(moment, self.granularity, self.hour_cycle);
        for moment in moments {
            if let Some(min) = self.bound(false)
                && *moment < min
            {
                return Some(strings::date_too_early(&self.first_allowed(min)));
            }
            if let Some(max) = self.bound(true)
                && *moment > max
            {
                return Some(strings::date_too_late(&show(max)));
            }
        }
        if let [start, end] = moments
            && end < start
        {
            return Some(strings::date_too_early(&show(*start)));
        }
        if let Some(refuse) = &self.unavailable {
            let mut ends = moments.iter().filter_map(|moment| moment.date);
            let within = match moments {
                [start, end] => start.date.zip(end.date),
                _ => None,
            };
            if ends.any(refuse)
                || within.is_some_and(|(start, end)| {
                    let days = (end.days() - start.days()).min(MAX_CHECKED_DAYS);
                    (1..days).any(|offset| refuse(start.add_days(offset)))
                })
            {
                return Some(strings::DATE_UNAVAILABLE.to_owned());
            }
        }
        None
    }

    /// The moments of a value text of this field.
    fn moments_of(&self, key: &str) -> Option<Vec<Moment>> {
        if key.is_empty() {
            return None;
        }
        match self.value {
            Value::Single(_) => parse(key, self.mode).map(|moment| vec![moment]),
            Value::Range(_) => {
                let (start, end) = key.split_once('\u{0}')?;
                Some(vec![parse(start, self.mode)?, parse(end, self.mode)?])
            }
        }
    }

    /// Writes `moments` into the value; returns whether it changed.
    fn set_value(&mut self, moments: Option<&[Moment]>) -> bool {
        let before = self.value.key();
        let (mode, granularity) = (self.mode, self.granularity);
        match (&mut self.value, moments) {
            (Value::Single(value), Some([moment])) => {
                **value = Some(write(*moment, mode, granularity));
            }
            (Value::Range(value), Some([start, end])) => {
                **value = Some(DateRange::new(
                    write(*start, mode, granularity),
                    write(*end, mode, granularity),
                ));
            }
            (Value::Single(value), _) => **value = None,
            (Value::Range(value), _) => **value = None,
        }
        self.value.key() != before
    }

    /// The segments, step buttons or calendar button, and the open calendar.
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "egui's input events: this reads only the ones it names, and egui adds more"
    )]
    fn control(
        mut self,
        ui: &mut Ui,
        id: Id,
        first_id: Id,
    ) -> (Outcome, Validation, Option<Validation>) {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let memory_id = id.with("date-time");
        let mut memory: Memory = crate::form::kept(ui, memory_id).unwrap_or_default();
        let editable = self.options.enabled && !self.options.read_only && ui.is_enabled();
        let disabled = !self.options.enabled || !ui.is_enabled();
        let cycle = self.hour_cycle;
        let pieces = pieces(self.mode, self.granularity, cycle);
        let kinds = kinds(&pieces);
        let range = matches!(self.value, Value::Range(_));
        let part_count = if range { 2 } else { 1 };
        let now = self.now.map(|now| clock(now, self.granularity));

        // The segments follow the value whenever it changes outside them (RC-DATE-TIME-FIELD-1.2).
        let key = self.value.key();
        if memory.synced.as_ref() != Some(&key) {
            let moments = self.moments_of(&key);
            memory.unreadable = !key.is_empty() && moments.is_none();
            memory.parts = Default::default();
            for (part, moment) in memory.parts.iter_mut().zip(moments.iter().flatten()) {
                *part = Part::of(*moment, cycle);
            }
            memory.typed = None;
            memory.synced = Some(key.clone());
        }
        let committed = self
            .committed
            .clone()
            .or_else(|| memory.committed.clone())
            .unwrap_or_else(|| key.clone());
        memory.committed.get_or_insert_with(|| key.clone());
        let mut open_changed = None;
        if memory.open && (!editable || crate::overlay::left_open(ui.ctx(), memory_id)) {
            memory.open = false;
            memory.anchor = None;
            open_changed = Some(false);
        }

        let height = self.options.size.control_height(tokens);
        let font = theme.control_font(self.options.size, Weight::Regular);
        let top_left = ui.cursor().min;
        let frame_shape = ui.painter().add(Shape::Noop);
        let center = top_left.y + height / 2.0;
        // `.ui-date-time-field__group { padding: 0 4px 0 8px; column-gap: 4px }`.
        let mut x = top_left.x + 8.0;
        let mut edited = false;
        let mut enter = false;
        let mut field_focus = false;
        let mut first_response = None;
        let order: Vec<(usize, Kind)> = (0..part_count)
            .flat_map(|part| kinds.iter().map(move |kind| (part, *kind)))
            .collect();
        let segment_id = |at: (usize, Kind)| {
            if order.first() == Some(&at) {
                first_id
            } else {
                id.with(("segment", at.0, at.1.name()))
            }
        };
        let focused_segment = |ui: &Ui| {
            let focused = ui.memory(egui::Memory::focused)?;
            order.iter().copied().find(|at| segment_id(*at) == focused)
        };
        let focused_at = focused_segment(ui);
        if focused_at != memory.focused {
            // A segment starts afresh whenever it takes focus (RC-DATE-TIME-FIELD-5.1).
            memory.typed = None;
            memory.focused = focused_at;
        }
        if editable && let Some(at) = focused_at {
            let typing = Typing {
                order: &order,
                cycle,
                now,
            };
            let typed = typing.read(ui, at, &mut memory);
            edited |= typed.edited;
            enter |= typed.enter;
            if typed.at != at {
                memory.focused = Some(typed.at);
                ui.memory_mut(|m| m.request_focus(segment_id(typed.at)));
            }
        }
        let mut segment_ids: Vec<Id> = Vec::new();
        for part in 0..part_count {
            if part == 1 {
                // `.ui-date-time-field__separator { padding: 0 4px }`, hidden from assistive
                // technology.
                let text = galley(ui, "–", font.clone());
                ui.painter().galley(
                    pos2(x + 4.0, center - text.size().y / 2.0),
                    text.clone(),
                    theme.muted(),
                );
                x += text.size().x + 8.0;
            }
            for piece in &pieces {
                let kind = match piece {
                    Piece::Literal(text) => {
                        let text = galley(ui, *text, font.clone());
                        let color = if disabled {
                            theme.muted()
                        } else {
                            theme.text()
                        };
                        ui.painter().galley(
                            pos2(x, center - text.size().y / 2.0),
                            text.clone(),
                            color,
                        );
                        x += text.size().x;
                        continue;
                    }
                    Piece::Segment(kind) => *kind,
                };
                let segment_id = segment_id((part, kind));
                segment_ids.push(segment_id);
                let typed = memory
                    .typed
                    .as_ref()
                    .filter(|(at, typed_kind, _)| *at == part && *typed_kind == kind)
                    .map(|(_, _, digits)| digits.as_str());
                let Some((text, placeholder)) = memory
                    .parts
                    .get(part)
                    .map(|shown| shown.text(kind, typed, cycle))
                else {
                    continue;
                };
                let shown = galley(ui, text.as_str(), font.clone());
                // `.ui-date-time-field__segment { padding: 0 1px }`.
                let rect = Rect::from_min_size(
                    pos2(x, center - shown.size().y / 2.0 - 1.0),
                    vec2(shown.size().x + 2.0, shown.size().y + 2.0),
                );
                x = rect.right();
                let sense = if self.options.enabled && ui.is_enabled() {
                    Sense::click()
                } else {
                    Sense::hover()
                };
                let response = ui.interact(rect, segment_id, sense);
                let mut name = format!("{}, ", kind.name());
                if range {
                    name.push_str(if part == 0 {
                        strings::START_DATE
                    } else {
                        strings::END_DATE
                    });
                    name.push_str(", ");
                }
                name.push_str(&self.options.label);
                let value_text = if placeholder { String::new() } else { text };
                crate::common::reveal_focus(&response);
                response.widget_info(|| {
                    let mut info = WidgetInfo::labeled(Role::SpinButton, editable, &name);
                    info.current_text_value = Some(value_text.clone());
                    info
                });
                if editable {
                    ui.ctx().accesskit_node_builder(segment_id, |node| {
                        node.add_action(Action::Increment);
                        node.add_action(Action::Decrement);
                    });
                    let steps = crate::common::access::asked_steps(&response);
                    if steps != 0 {
                        let fallback = now.map_or(0, |now| start_of(kind, now, cycle));
                        if let Some(shown) = memory.parts.get_mut(part) {
                            shown.step(kind, steps, cycle, fallback);
                        }
                        memory.typed = None;
                        edited = true;
                    }
                }
                if response.clicked() {
                    response.request_focus();
                }
                let focused = response.has_focus();
                field_focus |= focused;
                if focused && kind.is_time() {
                    memory.last_time = Some((part, kind));
                }
                if focused && editable {
                    crate::fit::ask_for_keyboard(ui, rect, egui::IMEPurpose::Normal);
                }
                // The wheel over a time segment steps it, one step a notch
                // (RC-DATE-TIME-FIELD-4.6).
                if editable && kind.is_time() && response.hovered() {
                    let notches: i64 = ui.input(|input| {
                        input
                            .events
                            .iter()
                            .filter_map(|event| match event {
                                Event::MouseWheel { delta, .. }
                                    if delta.y.abs() > delta.x.abs() =>
                                {
                                    Some(if delta.y > 0.0 { 1 } else { -1 })
                                }
                                _ => None,
                            })
                            .sum()
                    });
                    if notches != 0 {
                        let fallback = now.map_or(0, |now| start_of(kind, now, cycle));
                        if let Some(shown) = memory.parts.get_mut(part) {
                            shown.step(kind, notches, cycle, fallback);
                        }
                        ui.input_mut(|input| {
                            input.smooth_scroll_delta = Vec2::ZERO;
                        });
                        response.request_focus();
                        edited = true;
                    }
                }
                if ui.is_rect_visible(rect) {
                    let painter = ui.painter();
                    let keyed = focused && editable;
                    if keyed {
                        // `[data-focused] { background: var(--ref-accent) }`.
                        painter.rect_filled(
                            rect,
                            rusty_theme::radius(tokens.radius_xs),
                            theme.accent(),
                        );
                    }
                    let color = if keyed {
                        theme.on_fill()
                    } else if placeholder || disabled {
                        theme.muted()
                    } else {
                        theme.text()
                    };
                    painter.galley(rect.min + vec2(1.0, 1.0), shown, color);
                }
                if first_response.is_none() {
                    first_response = Some(response);
                }
            }
        }

        // The step buttons of a time, or the calendar button of a date.
        x += 4.0;
        let mut toggle_open = false;
        let mut button = None;
        if self.mode == DateTimeMode::Time {
            // `.ui-date-time-field__steps { margin-inline-start: 4px; padding-block: 1px }`,
            // 16 px wide steps, out of the tab order.
            let steps = Rect::from_min_size(pos2(x, top_left.y + 2.0), vec2(16.0, height - 4.0));
            for (later, glyph, name) in [
                (true, Glyph::ChevronUp, strings::TIME_LATER),
                (false, Glyph::ChevronDown, strings::TIME_EARLIER),
            ] {
                let rect = if later {
                    Rect::from_min_max(steps.min, pos2(steps.right(), steps.center().y))
                } else {
                    Rect::from_min_max(pos2(steps.left(), steps.center().y), steps.max)
                };
                let response = ui.interact(
                    rect,
                    id.with(("step", later)),
                    if editable {
                        Sense::CLICK
                    } else {
                        Sense::hover()
                    },
                );
                response.widget_info(|| WidgetInfo::labeled(Role::Button, editable, name));
                if response.clicked() {
                    let (part, kind) = memory.last_time.unwrap_or((0, Kind::Hour));
                    let fallback = now.map_or(0, |now| start_of(kind, now, cycle));
                    if let Some(shown) = memory.parts.get_mut(part) {
                        shown.step(kind, if later { 1 } else { -1 }, cycle, fallback);
                    }
                    edited = true;
                    if let Some(at) = memory.last_time {
                        ui.memory_mut(|m| m.request_focus(segment_id(at)));
                    }
                }
                if response.hovered() && editable {
                    ui.painter().rect_filled(
                        rect,
                        rusty_theme::radius(tokens.radius_xs),
                        theme.hover(),
                    );
                }
                let color = if editable {
                    theme.muted()
                } else {
                    theme.disabled(theme.muted())
                };
                glyph.paint(
                    ui.painter(),
                    Rect::from_center_size(rect.center(), Vec2::splat(tokens.icon_size_sm)),
                    color,
                );
            }
            x = steps.right() + 1.0;
        } else {
            // `.ui-date-time-field__button`: a control height less 6 px, square.
            let side = height - 6.0;
            let rect = Rect::from_min_size(pos2(x, center - side / 2.0), Vec2::splat(side));
            let response = ui.interact(
                rect,
                id.with("calendar-button"),
                if self.options.enabled && ui.is_enabled() {
                    Sense::click()
                } else {
                    Sense::hover()
                },
            );
            response.widget_info(|| WidgetInfo::labeled(Role::Button, editable, strings::CALENDAR));
            field_focus |= response.has_focus();
            if response.clicked() && editable {
                toggle_open = true;
            }
            if (response.hovered() || memory.open) && editable {
                ui.painter().rect_filled(
                    rect,
                    rusty_theme::radius(tokens.radius_sm),
                    theme.hover(),
                );
            }
            let color = if disabled {
                theme.muted()
            } else {
                theme.text()
            };
            Glyph::Calendar.paint(
                ui.painter(),
                Rect::from_center_size(rect.center(), Vec2::splat(tokens.icon_size_lg)),
                color,
            );
            if focus_visible(&response) {
                paint_focus_halo(
                    ui.painter(),
                    rect,
                    rusty_theme::radius(tokens.radius_sm),
                    &theme,
                );
            }
            button = Some(response);
            x = rect.right() + 4.0;
        }
        let frame_rect = Rect::from_min_max(top_left, pos2(x, top_left.y + height));

        // The value the segments make (RC-DATE-TIME-FIELD-1.3, RC-DATE-TIME-FIELD-5).
        let mut changed = false;
        let fills: Vec<Fill> = (0..part_count)
            .filter_map(|part| memory.parts.get(part))
            .map(|part| part.fill(&kinds, cycle))
            .collect();
        let complete: Option<Vec<Moment>> = fills
            .iter()
            .map(|fill| match fill {
                Fill::Complete(moment) => Some(*moment),
                Fill::Empty | Fill::Partial => None,
            })
            .collect();
        let all_empty = fills.iter().all(|fill| *fill == Fill::Empty);
        let incomplete = !all_empty && complete.is_none();
        if edited {
            if let Some(moments) = &complete {
                changed = self.set_value(Some(moments));
            } else if all_empty {
                changed = self.set_value(None);
            }
            if changed || complete.is_some() || all_empty {
                memory.unreadable = false;
            }
            memory.synced = Some(self.value.key());
        }

        // The calendar.
        let mut commit_now = false;
        let mut pressed_inside = false;
        let set_open = |memory: &mut Memory, open: bool, open_changed: &mut Option<bool>| {
            if memory.open != open {
                memory.open = open;
                *open_changed = Some(open);
                memory.anchor = None;
            }
        };
        if toggle_open {
            let open = !memory.open;
            set_open(&mut memory, open, &mut open_changed);
            if open {
                let chosen = memory.parts[0]
                    .fill(&kinds, cycle)
                    .moment()
                    .and_then(|moment| moment.date);
                let start = chosen
                    .or_else(|| now.and_then(|now| now.date))
                    .or_else(|| self.bound(false).and_then(|bound| bound.date))
                    .unwrap_or_else(|| Date::new(2000, 1, 1).unwrap_or(Date::from_days(0)));
                memory.view = Some(start.month_start(0));
                memory.focus_day = Some(start);
                memory.focus_day_now = true;
            }
        }
        if memory.open && ui.input(|input| input.key_pressed(Key::Escape)) {
            set_open(&mut memory, false, &mut open_changed);
            ui.memory_mut(|m| m.request_focus(id.with("calendar-button")));
        }
        if memory.open
            && let Some(button) = &button
        {
            let group = frame_rect.union(button.rect);
            let today = now.and_then(|now| now.date);
            let selected = match (&self.value, &complete) {
                (Value::Single(_), Some(moments)) => moments
                    .first()
                    .and_then(|moment| moment.date)
                    .map(|date| (date, date)),
                (Value::Range(_), Some(moments)) => moments
                    .first()
                    .and_then(|moment| moment.date)
                    .zip(moments.get(1).and_then(|moment| moment.date))
                    .map(|(start, end)| (start.min(end), start.max(end))),
                _ => None,
            };
            let picking = memory.anchor.map(|anchor| {
                let view = memory.view.unwrap_or(anchor);
                let reach = |later| self.reach(anchor, view, later);
                (anchor, reach(false), reach(true))
            });
            let preset_rows: Vec<(String, bool)> = self
                .presets
                .iter()
                .map(|preset| {
                    let accepted = self
                        .preset_moments(preset)
                        .is_some_and(|moments| self.refusal(&moments).is_none());
                    (preset.label.clone(), accepted)
                })
                .collect();
            let mut actions: Vec<(String, bool)> = Vec::new();
            let quick = match self.mode {
                DateTimeMode::Date => Some(strings::TODAY),
                DateTimeMode::DateTime => Some(strings::NOW),
                DateTimeMode::Time | DateTimeMode::DateRange => None,
            };
            let quick_moment = now.map(|now| match self.mode {
                DateTimeMode::Date => Moment {
                    date: now.date,
                    time: None,
                },
                DateTimeMode::Time | DateTimeMode::DateTime | DateTimeMode::DateRange => now,
            });
            if let (Some(label), Some(moment)) = (quick, quick_moment) {
                actions.push((label.to_owned(), self.refusal(&[moment]).is_none()));
            }
            if !self.options.required {
                actions.push((strings::CLEAR.to_owned(), !key.is_empty()));
            }
            let allowed = |date: Date| self.day_allowed(date);
            let shown = calendar::Calendar {
                id,
                anchor: group,
                placement: crate::Placement::BOTTOM.align(crate::PlacementAlign::Start),
                label: &self.options.label,
                view: memory.view.unwrap_or(Date::from_days(0)),
                focus: memory.focus_day.unwrap_or(Date::from_days(0)),
                focus_now: std::mem::take(&mut memory.focus_day_now),
                selected,
                range,
                today,
                bounds: (self.day_bound(false), self.day_bound(true)),
                disabled: false,
                allowed: &allowed,
                picking,
                set: &[],
                presets: &preset_rows,
                actions: &actions,
            }
            .show(ui.ctx());
            memory.view = Some(shown.view);
            memory.focus_day = Some(shown.focus);
            memory.focus_day_now = shown.focus_next;
            pressed_inside = shown.pressed_inside;
            field_focus |= shown.has_focus;
            if shown.focus_next {
                ui.ctx().request_repaint();
            }
            let mut picked: Option<Vec<Moment>> = None;
            if let Some(day) = shown.picked {
                match (&self.value, memory.anchor) {
                    (Value::Range(_), None) => memory.anchor = Some(day),
                    (Value::Range(_), Some(anchor)) => {
                        let at = |date: Date| Moment {
                            date: Some(date),
                            time: None,
                        };
                        picked = Some(vec![at(anchor.min(day)), at(anchor.max(day))]);
                        memory.anchor = None;
                    }
                    (Value::Single(_), _) => {
                        let time = self
                            .mode
                            .has_time()
                            .then(|| memory.parts[0].time_or_midnight(cycle));
                        picked = Some(vec![Moment {
                            date: Some(day),
                            time,
                        }]);
                    }
                }
            }
            if let Some(preset) = shown.preset.and_then(|at| self.presets.get(at)) {
                picked = self.preset_moments(preset);
            }
            let mut clear = false;
            if let Some((action, _)) = shown.action.and_then(|at| actions.get(at)) {
                if *action == strings::CLEAR {
                    clear = true;
                } else {
                    picked = quick_moment.map(|moment| vec![moment]);
                }
            }
            if let Some(moments) = picked.filter(|moments| self.refusal(moments).is_none()) {
                for (part, moment) in memory.parts.iter_mut().zip(&moments) {
                    *part = Part::of(*moment, cycle);
                }
                changed |= self.set_value(Some(&moments));
                commit_now = true;
            }
            if clear {
                memory.parts = Default::default();
                changed |= self.set_value(None);
                commit_now = true;
            }
            if commit_now {
                memory.synced = Some(self.value.key());
                memory.typed = None;
                memory.unreadable = false;
                set_open(&mut memory, false, &mut open_changed);
                ui.memory_mut(|m| m.request_focus(id.with("calendar-button")));
            }
        }
        let pressed_outside = ui.input(|input| {
            input.pointer.any_pressed()
                && input
                    .pointer
                    .interact_pos()
                    .is_some_and(|pos| !frame_rect.contains(pos))
        });
        if memory.open && pressed_outside && !pressed_inside && open_changed.is_none() {
            set_open(&mut memory, false, &mut open_changed);
        }

        // The keyboard moving on and the button scrolling away close it too (RC-OVERLAY-1.7).
        let own = ui.memory(|m| m.focused().filter(|_| field_focus));
        if memory.open
            && open_changed.is_none()
            && let Some(button) = &button
            && let Some(refocus) = abandoned(button, &[id.with("popover")], own.as_slice())
        {
            set_open(&mut memory, false, &mut open_changed);
            if refocus {
                button.request_focus();
            }
        }

        // Issues and commit: Enter, focus leaving the field, or a pick (RC-DATE-TIME-FIELD-1.3).
        let key = self.value.key();
        let mut own: Option<String> = None;
        if memory.unreadable {
            own = Some(strings::DATE_UNREADABLE.to_owned());
        } else if incomplete && !commit_now {
            own = Some(strings::DATE_INCOMPLETE.to_owned());
        } else if let Some(moments) = self.moments_of(&key) {
            own = self.refusal(&moments);
        }
        // The press that leaves commits, not the click it ends in (RC-FIELD-6.4).
        field_focus &= !crate::common::group_left_on_press(ui, field_focus, frame_rect);
        let left = memory.had_focus && !field_focus && !memory.open;
        memory.had_focus = field_focus || memory.open;
        if (enter || left)
            && !commit_now
            && let Some(moments) = &complete
        {
            // The segments show what was saved: February 31 becomes February 28
            // (RC-DATE-TIME-FIELD-5.3).
            for (part, moment) in memory.parts.iter_mut().zip(moments) {
                let corrected = Part::of(*moment, cycle);
                if *part != corrected {
                    *part = corrected;
                    ui.ctx().request_repaint();
                }
            }
        }
        let mut did_commit = false;
        if (enter || left || commit_now) && own.is_none() && memory.committed.as_ref() != Some(&key)
        {
            memory.committed = Some(key.clone());
            did_commit = true;
        }
        let mode = crate::form::field_mode(ui, self.options.validation_mode);
        if crate::form::starts_showing(mode, changed, left) {
            memory.shown = true;
        }
        let mut issues: Vec<Issue> = own.iter().map(Issue::error).collect();
        issues.extend(self.error.iter().map(Issue::error));
        let empty = key.is_empty() && !incomplete;
        let (validation, actual) = crate::form::split(
            crate::form::shows(ui, mode, memory.shown),
            Validation::decide(self.options.required, empty, issues, false),
        );

        // Every segment is described by the description and the message (RC-DATE-TIME-FIELD-1.1).
        let described: Vec<String> = self
            .options
            .description
            .iter()
            .chain(validation.message.as_ref())
            .cloned()
            .collect();
        let invalid = validation.is_invalid();
        for segment in segment_ids {
            let described = described.join(" ");
            let (required, read_only) = (self.options.required, self.options.read_only);
            ui.ctx().accesskit_node_builder(segment, |node| {
                if !described.is_empty() {
                    node.set_description(described);
                }
                if required {
                    node.set_required();
                }
                if invalid {
                    node.set_invalid(egui::accesskit::Invalid::True);
                }
                if read_only {
                    node.set_read_only();
                }
            });
        }
        let dirty = key != committed;
        ui.painter().set(
            frame_shape,
            Shape::Vec(control_frame_shapes(
                frame_rect,
                &theme,
                FrameState {
                    focused: field_focus || memory.open,
                    dirty,
                    status: validation.status,
                    read_only: self.options.read_only,
                    disabled,
                },
            )),
        );
        ui.allocate_rect(frame_rect, Sense::hover());
        let open = memory.open;
        if let Some(first) = &first_response {
            let expanded = open;
            ui.ctx()
                .accesskit_node_builder(first.id, |node| node.set_expanded(expanded));
        }
        crate::overlay::note_open(ui.ctx(), memory_id, memory.open);
        ui.data_mut(|data| data.insert_temp(memory_id, memory));
        let response =
            first_response.unwrap_or_else(|| ui.interact(frame_rect, id, Sense::hover()));
        (
            Outcome {
                response,
                changed,
                committed: did_commit,
                open_changed,
                open,
            },
            validation,
            actual,
        )
    }

    /// The moments a preset sets, written as a pick would be.
    fn preset_moments(&self, preset: &DatePreset) -> Option<Vec<Moment>> {
        let read = |text: &str| Some(cut(parse(text, self.mode)?, self.granularity));
        match (&preset.value, &self.value) {
            (PresetValue::Single(text), Value::Single(_)) => Some(vec![read(text)?]),
            (PresetValue::Range(range), Value::Range(_)) => {
                Some(vec![read(&range.start)?, read(&range.end)?])
            }
            _ => None,
        }
    }
}

/// What typing into the segments goes by.
struct Typing<'a> {
    order: &'a [(usize, Kind)],
    cycle: HourCycle,
    now: Option<Moment>,
}

/// What a pass's keys did.
struct Typed {
    /// The segment they ended in.
    at: (usize, Kind),
    edited: bool,
    enter: bool,
}

impl Typing<'_> {
    /// Applies the pass's text and keys to the segments, starting in the focused segment `at` and
    /// moving on as segments fill, and takes them from the input (RC-DATE-TIME-FIELD-5.1,
    /// RC-DATE-TIME-FIELD-5.2). What an input method commits or deletes counts as typed
    /// (RC-DATE-TIME-FIELD-5.4).
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "egui's input events: this reads only the ones it names, and egui adds more"
    )]
    fn read(&self, ui: &Ui, at: (usize, Kind), memory: &mut Memory) -> Typed {
        let mut events = Vec::new();
        ui.input_mut(|input| {
            input.events.retain(|event| {
                let ours = match event {
                    Event::Text(_)
                    | Event::Ime(ImeEvent::Commit(_) | ImeEvent::DeleteSurrounding { .. }) => true,
                    Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } => {
                        modifiers.is_none()
                            && matches!(
                                key,
                                Key::ArrowUp
                                    | Key::ArrowDown
                                    | Key::ArrowLeft
                                    | Key::ArrowRight
                                    | Key::Backspace
                                    | Key::Delete
                                    | Key::Enter
                            )
                    }
                    _ => false,
                };
                if ours {
                    events.push(event.clone());
                }
                !ours
            });
        });
        ui.memory_mut(|memory| memory.move_focus(FocusDirection::None));
        let mut digits = memory
            .typed
            .take()
            .filter(|(part, kind, _)| (*part, *kind) == at)
            .map(|(_, _, digits)| digits)
            .unwrap_or_default();
        let mut out = Typed {
            at,
            edited: false,
            enter: false,
        };
        for event in crate::fit::as_typed(&events) {
            match event {
                Event::Text(text) => {
                    for character in text.chars() {
                        self.character(character, memory, &mut digits, &mut out);
                    }
                }
                Event::Key { key, .. } => self.key(key, memory, &mut digits, &mut out),
                _ => {}
            }
        }
        if !digits.is_empty() {
            memory.typed = Some((out.at.0, out.at.1, digits));
        }
        out
    }

    fn character(
        &self,
        character: char,
        memory: &mut Memory,
        digits: &mut String,
        out: &mut Typed,
    ) {
        let (part, kind) = out.at;
        let Some(part) = memory.parts.get_mut(part) else {
            return;
        };
        let done = if kind == Kind::Period {
            if !part.type_period(character) {
                return;
            }
            true
        } else {
            // A digit of any script (`٣`, `３`).
            let digit = to_ascii_digit(character);
            if !digit.is_ascii_digit() {
                return;
            }
            part.type_digit(kind, digits, digit, self.cycle)
        };
        out.edited = true;
        if done {
            self.go(1, digits, out);
        }
    }

    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "egui's keys: only the named ones act here, and egui adds more"
    )]
    fn key(&self, key: Key, memory: &mut Memory, digits: &mut String, out: &mut Typed) {
        let (part, kind) = out.at;
        let Some(part) = memory.parts.get_mut(part) else {
            return;
        };
        match key {
            Key::ArrowUp | Key::ArrowDown => {
                let delta = if key == Key::ArrowUp { 1 } else { -1 };
                let start = self.now.map_or(0, |now| start_of(kind, now, self.cycle));
                part.step(kind, delta, self.cycle, start);
                digits.clear();
                out.edited = true;
            }
            Key::Backspace | Key::Delete if part.text(kind, Some(digits), self.cycle).1 => {
                self.go(-1, digits, out);
            }
            Key::Backspace | Key::Delete => {
                part.backspace(kind, digits, self.cycle);
                out.edited = true;
            }
            Key::ArrowLeft => self.go(-1, digits, out),
            Key::ArrowRight => self.go(1, digits, out),
            Key::Enter => out.enter = true,
            _ => {}
        }
    }

    /// Moves to the segment `step` places on, if there is one.
    fn go(&self, step: isize, digits: &mut String, out: &mut Typed) {
        if let Some(next) = next_of(self.order, out.at, step) {
            out.at = next;
            digits.clear();
        }
    }
}

impl Fill {
    fn moment(self) -> Option<Moment> {
        match self {
            Self::Complete(moment) => Some(moment),
            Self::Empty | Self::Partial => None,
        }
    }
}

/// What an empty segment steps to first: the clock's part.
fn start_of(kind: Kind, now: Moment, cycle: HourCycle) -> u32 {
    let mut part = Part::default();
    if let Some(date) = now.date {
        part.set_date(date);
    }
    if let Some(time) = now.time {
        part.set_time(time, cycle);
    }
    part.get(kind).unwrap_or(0)
}

/// The segment `step` places after `at` in `order`, not wrapping.
fn next_of(order: &[(usize, Kind)], at: (usize, Kind), step: isize) -> Option<(usize, Kind)> {
    let index = order.iter().position(|entry| *entry == at)?;
    order.get(index.checked_add_signed(step)?).copied()
}
