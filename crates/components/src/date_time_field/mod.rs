//! Date time field: a date, a time, a date and time or a range of dates, typed into segments or
//! picked in a calendar, held as ISO 8601 texts (`specs/DATE-TIME-FIELD.md`).

mod calendar;
pub(crate) use calendar::page_header;
#[cfg(feature = "data-views")]
pub(crate) use calendar::{day_name, month_heading};
mod multi;
mod relative;
mod segments;
mod value;

use std::sync::Arc;

use egui::{
    Event, FocusDirection, FontId, Galley, Id, ImeEvent, Key, Pos2, Rect, Response, Sense, Shape,
    Ui, Vec2, WidgetInfo,
    accesskit::{Action, HasPopup, Role},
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
use crate::common::access::Describe as _;
use crate::common::access::accesskit_node;
use crate::common::memory;
use crate::{
    Date, FieldReport, Glyph, Issue, Validation, Validity,
    ascii_digits::to_ascii_digit,
    common::{focus_visible, galley, paint_focus_halo, setters},
    field::{FrameState, control_frame_shapes},
    field_value::{self, FieldOptions, field_option_setters},
    overlay::left_popup,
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
    /// The value the segments show, and the clock they show it by.
    synced: Option<String>,
    cycle: HourCycle,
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

    setters! {
        /// Sets the smallest time segment (RC-DATE-TIME-FIELD-4.1).
        granularity(granularity: Granularity) = granularity;
        /// Sets how the hours read (RC-DATE-TIME-FIELD-4.1).
        hour_cycle(cycle: HourCycle) = cycle;
        /// Sets the earliest value, read by its meaning (RC-DATE-TIME-FIELD-1.4).
        min_value(min: impl Into<String>) => min = Some(min.into());
        /// Sets the latest value, read by its meaning (RC-DATE-TIME-FIELD-1.4).
        max_value(max: impl Into<String>) => max = Some(max.into());
        /// Refuses the dates `unavailable` reports, such as weekends (RC-DATE-TIME-FIELD-3.1). It is
        /// asked for a range's two ends and for the days between them, up to 200 years from the
        /// start, on every pass, so keep it cheap.
        unavailable(unavailable: impl Fn(Date) -> bool + 'a) = Some(Box::new(unavailable));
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
    Date::of_seconds(now.floor() as i64)
}

/// The moment the clock reads, at the field's granularity.
fn clock(now: f64, granularity: Granularity) -> Moment {
    let seconds = now.floor() as i64;
    let of_day = seconds.rem_euclid(86_400) as u32;
    cut(
        Moment {
            date: Some(Date::of_seconds(seconds)),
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
    pub fn show(mut self, ui: &mut Ui) -> DateTimeFieldResponse {
        let (field, salt) = self.options.field(ui);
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
            response: crate::common::marked(outcome.response, outcome.changed),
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
    fn refusal(&self, moments: &[Moment]) -> Option<Issue> {
        let show = |moment: Moment| display(moment, self.granularity, self.hour_cycle);
        let too_early = |bound: &str| {
            Issue::error(strings::date_too_early(bound)).with_validity(Validity::RangeUnderflow)
        };
        for moment in moments {
            if let Some(min) = self.bound(false)
                && *moment < min
            {
                return Some(too_early(&self.first_allowed(min)));
            }
            if let Some(max) = self.bound(true)
                && *moment > max
            {
                return Some(
                    Issue::error(strings::date_too_late(&show(max)))
                        .with_validity(Validity::RangeOverflow),
                );
            }
        }
        if let [start, end] = moments
            && end < start
        {
            return Some(too_early(&show(*start)));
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
                return Some(
                    Issue::error(strings::DATE_UNAVAILABLE).with_validity(Validity::CustomError),
                );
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
    fn control(
        mut self,
        ui: &mut Ui,
        id: Id,
        first_id: Id,
    ) -> (Outcome, Validation, Option<Validation>) {
        let theme = Theme::of(ui);
        let memory_id = id.with("date-time");
        let pass = self.pass(ui, id, first_id);
        let mut run = Run {
            memory: crate::form::kept(ui, memory_id).unwrap_or_default(),
            ..Run::default()
        };

        // The segments follow the value whenever it changes outside them (RC-DATE-TIME-FIELD-1.2).
        let key = self.value.key();
        // One that changes while no edit is under way (another record, a late load) is the
        // committed one from then on (RC-DATE-TIME-FIELD-1.3).
        if run.memory.synced.as_ref() != Some(&key) && !run.memory.had_focus {
            run.memory.committed = Some(key.clone());
        }
        self.sync(&mut run.memory, &key, pass.cycle);
        let committed = self
            .committed
            .clone()
            .or_else(|| run.memory.committed.clone())
            .unwrap_or_else(|| key.clone());
        run.memory.committed.get_or_insert_with(|| key.clone());
        if run.memory.open && (!pass.editable || crate::overlay::left_open(ui.ctx(), memory_id)) {
            run.memory.open = false;
            run.memory.anchor = None;
            run.open_changed = Some(false);
        }

        let row = Row {
            top_left: ui.cursor().min,
            height: self.options.size.control_height(theme.tokens),
            font: theme.control_font(self.options.size, Weight::Regular),
        };
        let frame_shape = ui.painter().add(Shape::Noop);
        pass.read_typing(ui, &mut run);
        let (x, segment_ids, first_response) = self.segments(ui, &pass, &mut run, &row);
        // The step buttons of a time, or the calendar button of a date.
        let (x, button) = if self.mode == DateTimeMode::Time {
            (pass.time_steps(ui, &mut run, &row, x + 4.0), None)
        } else {
            let (x, button) =
                pass.calendar_button(ui, &mut run, &row, (x + 4.0, &self.options.label));
            (x, Some(button))
        };
        let frame_rect = Rect::from_min_max(row.top_left, pos2(x, row.top_left.y + row.height));
        let filled = self.follow_segments(&pass, &mut run);
        self.follow_calendar(
            ui,
            &pass,
            &mut run,
            (frame_rect, button.as_ref()),
            (filled.complete.as_deref(), &key),
        );
        pass.close_on_leave(ui, &mut run, frame_rect, button.as_ref());
        let (validation, actual, did_commit) =
            self.settle(ui, &pass, &mut run, frame_rect, &filled);
        self.describe_segments(ui, segment_ids, &validation);

        let dirty = self.value.key() != committed;
        ui.painter().set(
            frame_shape,
            Shape::Vec(control_frame_shapes(
                frame_rect,
                &theme,
                FrameState {
                    focused: run.field_focus || run.memory.open,
                    dirty,
                    status: validation.status,
                    read_only: self.options.read_only,
                    disabled: pass.disabled,
                },
            )),
        );
        ui.allocate_rect(frame_rect, Sense::hover());
        let open = run.memory.open;
        if let Some(button) = &button {
            accesskit_node(ui.ctx(), button.id, &mut |node| {
                node.set_expanded(open);
                node.set_has_popup(HasPopup::Dialog);
            });
        }
        crate::overlay::note_open(ui.ctx(), memory_id, open);
        memory::store(ui.ctx(), memory_id, run.memory);
        let response =
            first_response.unwrap_or_else(|| ui.interact(frame_rect, id, Sense::hover()));
        (
            Outcome {
                response,
                changed: run.changed,
                committed: did_commit,
                open_changed: run.open_changed,
                open,
            },
            validation,
            actual,
        )
    }

    /// What this pass of the control goes by.
    fn pass(&self, ui: &Ui, id: Id, first_id: Id) -> Pass {
        let pieces = pieces(self.mode, self.granularity, self.hour_cycle);
        let kinds = kinds(&pieces);
        let range = matches!(self.value, Value::Range(_));
        let part_count = if range { 2 } else { 1 };
        let order = (0..part_count)
            .flat_map(|part| kinds.iter().map(move |kind| (part, *kind)))
            .collect();
        let enabled = self.options.enabled && ui.is_enabled();
        Pass {
            id,
            first_id,
            enabled,
            editable: enabled && !self.options.read_only,
            disabled: !enabled,
            cycle: self.hour_cycle,
            now: self.now.map(|now| clock(now, self.granularity)),
            pieces,
            kinds,
            range,
            part_count,
            order,
        }
    }

    /// Shows `key` in the segments when the value changed outside them (RC-DATE-TIME-FIELD-1.2),
    /// or the clock that reads its hours did.
    fn sync(&self, memory: &mut Memory, key: &str, cycle: HourCycle) {
        if memory.synced.as_deref() == Some(key) && memory.cycle == cycle {
            return;
        }
        let moments = self.moments_of(key);
        memory.unreadable = !key.is_empty() && moments.is_none();
        memory.parts = Default::default();
        for (part, moment) in memory.parts.iter_mut().zip(moments.iter().flatten()) {
            *part = Part::of(*moment, cycle);
        }
        memory.typed = None;
        memory.synced = Some(key.to_owned());
        memory.cycle = cycle;
    }

    /// Lays out and draws the segments and literals of each part.
    fn segments(
        &self,
        ui: &Ui,
        pass: &Pass,
        run: &mut Run,
        row: &Row,
    ) -> (f32, Vec<Id>, Option<Response>) {
        // `.ui-date-time-field__group { padding: 0 4px 0 8px; column-gap: 4px }`.
        let mut x = row.top_left.x + 8.0;
        let mut segment_ids = Vec::new();
        let mut first_response = None;
        for part in 0..pass.part_count {
            if part == 1 {
                x += paint_separator(ui, row, x);
            }
            for piece in &pass.pieces {
                let kind = match piece {
                    Piece::Literal(text) => {
                        x += paint_literal(ui, text, row, (x, pass.disabled));
                        continue;
                    }
                    Piece::Segment(kind) => *kind,
                };
                segment_ids.push(pass.segment_id((part, kind)));
                let Some(response) = self.segment(ui, pass, run, (part, kind), (row, x)) else {
                    continue;
                };
                x = response.rect.right();
                if first_response.is_none() {
                    first_response = Some(response);
                }
            }
        }
        (x, segment_ids, first_response)
    }

    /// One segment: a spin button that typing, the wheel and assistive steps move.
    fn segment(
        &self,
        ui: &Ui,
        pass: &Pass,
        run: &mut Run,
        (part, kind): (usize, Kind),
        (row, x): (&Row, f32),
    ) -> Option<Response> {
        let typed = run
            .memory
            .typed
            .as_ref()
            .filter(|(at, typed_kind, _)| *at == part && *typed_kind == kind)
            .map(|(_, _, digits)| digits.as_str());
        let (text, placeholder) = run
            .memory
            .parts
            .get(part)
            .map(|shown| shown.text(kind, typed, pass.cycle))?;
        let shown = galley(ui, text.as_str(), row.font.clone());
        // `.ui-date-time-field__segment { padding: 0 1px }`.
        let rect = Rect::from_min_size(
            pos2(x, row.center() - shown.size().y / 2.0 - 1.0),
            vec2(shown.size().x + 2.0, shown.size().y + 2.0),
        );
        let sense = crate::common::click_sense(pass.enabled);
        let response = ui.interact(rect, pass.segment_id((part, kind)), sense);
        let name = self.segment_name(pass.range, (part, kind));
        let value_text = if placeholder {
            strings::EMPTY_VALUE.to_owned()
        } else {
            text
        };
        let editable = pass.editable;
        crate::common::reveal_focus(&response);
        response.describe(&|| {
            let mut info = WidgetInfo::labeled(Role::SpinButton, pass.enabled, &name);
            info.current_text_value = Some(value_text.clone());
            info
        });
        if let Some(shown) = run.memory.parts.get(part) {
            let (now, min, max) = shown.reach(kind, pass.cycle);
            accesskit_node(ui.ctx(), response.id, &mut |node| {
                if let Some(now) = now {
                    node.set_numeric_value(now.into());
                }
                node.set_min_numeric_value(min.into());
                node.set_max_numeric_value(max.into());
                node.set_numeric_value_step(1.0);
            });
        }
        if editable {
            pass.assistive_steps(ui, run, &response, (part, kind));
        }
        if response.clicked() {
            response.request_focus();
        }
        let focused = response.has_focus();
        run.field_focus |= focused;
        if focused && kind.is_time() {
            run.memory.last_time = Some((part, kind));
        }
        if focused && editable {
            crate::fit::ask_for_keyboard(ui, rect, egui::IMEPurpose::Normal);
        }
        // The wheel over a time segment steps it, one step a notch (RC-DATE-TIME-FIELD-4.6).
        if editable && kind.is_time() && response.hovered() {
            pass.wheel_steps(ui, run, &response, (part, kind));
        }
        if ui.is_rect_visible(rect) {
            paint_segment(
                ui,
                rect,
                shown,
                (focused && editable, placeholder || pass.disabled),
            );
        }
        Some(response)
    }

    /// A segment's name: its kind, a range's end and the field's label.
    fn segment_name(&self, range: bool, (part, kind): (usize, Kind)) -> String {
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
        name
    }

    /// The value the segments make (RC-DATE-TIME-FIELD-1.3, RC-DATE-TIME-FIELD-5).
    fn follow_segments(&mut self, pass: &Pass, run: &mut Run) -> Made {
        let fills: Vec<Fill> = run
            .memory
            .parts
            .iter()
            .take(pass.part_count)
            .map(|part| part.fill(&pass.kinds, pass.cycle))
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
        if run.edited {
            if let Some(moments) = &complete {
                run.changed = self.set_value(Some(moments));
            } else if all_empty {
                run.changed = self.set_value(None);
            }
            if run.changed || complete.is_some() || all_empty {
                run.memory.unreadable = false;
            }
            run.memory.synced = Some(self.value.key());
        }
        Made {
            complete,
            incomplete,
        }
    }

    /// Opens, shows and closes the calendar, and takes what is picked in it.
    fn follow_calendar(
        &mut self,
        ui: &Ui,
        pass: &Pass,
        run: &mut Run,
        (frame_rect, button): (Rect, Option<&Response>),
        (complete, key): (Option<&[Moment]>, &str),
    ) {
        if run.toggle_open {
            self.toggle_calendar(pass, run);
        }
        if run.memory.open && ui.input(|input| input.key_pressed(Key::Escape)) {
            run.set_open(false);
            ui.memory_mut(|m| m.request_focus(pass.id.with("calendar-button")));
        }
        if !run.memory.open {
            return;
        }
        let Some(button) = button else {
            return;
        };
        let (presets, actions, quick) = self.calendar_choices(pass, key);
        let shown = {
            let allowed = |date: Date| self.day_allowed(date);
            calendar::Calendar {
                id: pass.id,
                anchor: crate::common::layer::on_screen(
                    &button.ctx,
                    button.layer_id,
                    frame_rect.union(button.rect),
                ),
                placement: crate::Placement::BOTTOM.align(crate::PlacementAlign::Start),
                label: &self.options.label,
                view: run.memory.view.unwrap_or(Date::from_days(0)),
                focus: run.memory.focus_day.unwrap_or(Date::from_days(0)),
                focus_now: std::mem::take(&mut run.memory.focus_day_now),
                selected: self.selected_days(complete),
                range: pass.range,
                today: pass.now.and_then(|now| now.date),
                bounds: (self.day_bound(false), self.day_bound(true)),
                disabled: false,
                allowed: &allowed,
                unavailable: self.unavailable.as_deref(),
                picking: self.picking(&run.memory),
                set: &[],
                presets: &presets,
                actions: &actions,
            }
            .show(ui.ctx())
        };
        run.memory.view = Some(shown.view);
        run.memory.focus_day = Some(shown.focus);
        run.memory.focus_day_now = shown.focus_next;
        run.pressed_inside = shown.pressed_inside;
        run.field_focus |= shown.has_focus;
        if shown.focus_next {
            ui.ctx().request_repaint();
        }
        self.calendar_pick(ui, pass, run, &shown, (&actions, quick));
    }

    /// Opens the calendar on the chosen day, today or the first allowed one, or closes it.
    fn toggle_calendar(&self, pass: &Pass, run: &mut Run) {
        let open = !run.memory.open;
        run.set_open(open);
        if !open {
            return;
        }
        let chosen = run.memory.parts[0]
            .fill(&pass.kinds, pass.cycle)
            .moment()
            .and_then(|moment| moment.date);
        let start = chosen
            .or_else(|| pass.now.and_then(|now| now.date))
            .or_else(|| self.bound(false).and_then(|bound| bound.date))
            .unwrap_or_else(|| Date::new(2000, 1, 1).unwrap_or(Date::from_days(0)));
        run.memory.view = Some(start.month_start(0));
        run.memory.focus_day = Some(start);
        run.memory.focus_day_now = true;
    }

    /// The days the calendar shows chosen: one day twice, or a range's ends in order.
    fn selected_days(&self, complete: Option<&[Moment]>) -> Option<(Date, Date)> {
        let moments = complete?;
        let first = moments.first().and_then(|moment| moment.date);
        match &self.value {
            Value::Single(_) => first.map(|date| (date, date)),
            Value::Range(_) => first
                .zip(moments.get(1).and_then(|moment| moment.date))
                .map(|(start, end)| (start.min(end), start.max(end))),
        }
    }

    /// While a range is being chosen: its first day and the span the other end can reach.
    fn picking(&self, memory: &Memory) -> Option<(Date, Date, Date)> {
        memory.anchor.map(|anchor| {
            let view = memory.view.unwrap_or(anchor);
            let reach = |later| self.reach(anchor, view, later);
            (anchor, reach(false), reach(true))
        })
    }

    /// The calendar's presets and actions, each with whether it can be taken, and the moment the
    /// quick action (Today or Now) sets.
    fn calendar_choices(&self, pass: &Pass, key: &str) -> Choices {
        let presets = self
            .presets
            .iter()
            .map(|preset| {
                let accepted = self
                    .preset_moments(preset)
                    .is_some_and(|moments| self.refusal(&moments).is_none());
                (preset.label.clone(), accepted)
            })
            .collect();
        let mut actions = Vec::new();
        let quick = match self.mode {
            DateTimeMode::Date => Some(strings::TODAY),
            DateTimeMode::DateTime => Some(strings::NOW),
            DateTimeMode::Time | DateTimeMode::DateRange => None,
        };
        let quick_moment = pass.now.map(|now| match self.mode {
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
        (presets, actions, quick_moment)
    }

    /// Takes the day, preset or action picked in the calendar, and closes it on a pick.
    fn calendar_pick(
        &mut self,
        ui: &Ui,
        pass: &Pass,
        run: &mut Run,
        shown: &calendar::Shown,
        (actions, quick): (&[(String, bool)], Option<Moment>),
    ) {
        let mut picked = shown
            .picked
            .and_then(|day| self.pick_day(pass, &mut run.memory, day));
        if let Some(preset) = shown.preset.and_then(|at| self.presets.get(at)) {
            picked = self.preset_moments(preset);
        }
        let mut clear = false;
        if let Some((action, _)) = shown.action.and_then(|at| actions.get(at)) {
            if *action == strings::CLEAR {
                clear = true;
            } else {
                picked = quick.map(|moment| vec![moment]);
            }
        }
        if let Some(moments) = picked.filter(|moments| self.refusal(moments).is_none()) {
            for (part, moment) in run.memory.parts.iter_mut().zip(&moments) {
                *part = Part::of(*moment, pass.cycle);
            }
            run.changed |= self.set_value(Some(&moments));
            run.commit_now = true;
        }
        if clear {
            run.memory.parts = Default::default();
            run.changed |= self.set_value(None);
            run.commit_now = true;
        }
        if run.commit_now {
            run.memory.synced = Some(self.value.key());
            run.memory.typed = None;
            run.memory.unreadable = false;
            run.set_open(false);
            ui.memory_mut(|m| m.request_focus(pass.id.with("calendar-button")));
        }
    }

    /// The moments a picked day sets: a range's first day only anchors it.
    fn pick_day(&self, pass: &Pass, memory: &mut Memory, day: Date) -> Option<Vec<Moment>> {
        let at = |date: Date| Moment {
            date: Some(date),
            time: None,
        };
        match (&self.value, memory.anchor) {
            (Value::Range(_), None) => {
                memory.anchor = Some(day);
                None
            }
            (Value::Range(_), Some(anchor)) => {
                memory.anchor = None;
                Some(vec![at(anchor.min(day)), at(anchor.max(day))])
            }
            (Value::Single(_), _) => {
                let time = self
                    .mode
                    .has_time()
                    .then(|| memory.parts[0].time_or_midnight(pass.cycle));
                Some(vec![Moment {
                    date: Some(day),
                    time,
                }])
            }
        }
    }

    /// Issues and commit: Enter, focus leaving the field, a pick or a step
    /// (RC-DATE-TIME-FIELD-1.3).
    fn settle(
        &self,
        ui: &Ui,
        pass: &Pass,
        run: &mut Run,
        frame_rect: Rect,
        filled: &Made,
    ) -> (Validation, Option<Validation>, bool) {
        let key = self.value.key();
        let own = self.own_issue(&run.memory, filled.incomplete && !run.commit_now, &key);
        // The press that leaves commits, not the click it ends in (RC-FIELD-6.4).
        run.field_focus &= !crate::common::group_left_on_press(ui, run.field_focus, frame_rect);
        let left = run.memory.had_focus && !run.field_focus && !run.memory.open;
        run.memory.had_focus = run.field_focus || run.memory.open;
        if (run.enter || left)
            && !run.commit_now
            && let Some(moments) = &filled.complete
        {
            correct_parts(ui, &mut run.memory, moments, pass.cycle);
        }
        // Locking the field takes its focus, which commits nothing (RC-FIELD-6.7).
        let did_commit = pass.editable
            && (run.enter || left || run.commit_now || run.stepped)
            && own.is_none()
            && run.memory.committed.as_ref() != Some(&key);
        let empty = key.is_empty() && !filled.incomplete;
        if did_commit {
            run.memory.committed = Some(key);
        }
        let (validation, actual) = field_value::settle(
            ui,
            &self.options,
            &mut run.memory.shown,
            (run.changed, left),
            empty,
            own.into_iter().collect(),
            self.error.as_ref(),
        );
        (validation, actual, did_commit)
    }

    /// The field's own issue: an unreadable value, unfinished segments or a refused value.
    fn own_issue(&self, memory: &Memory, incomplete: bool, key: &str) -> Option<Issue> {
        let unread = |message: &str| Issue::error(message).with_validity(Validity::BadInput);
        if memory.unreadable {
            Some(unread(strings::DATE_UNREADABLE))
        } else if incomplete {
            Some(unread(strings::DATE_INCOMPLETE))
        } else {
            self.moments_of(key)
                .and_then(|moments| self.refusal(&moments))
        }
    }

    /// Every segment is described by the description and the message (RC-DATE-TIME-FIELD-1.1).
    fn describe_segments(&self, ui: &Ui, segment_ids: Vec<Id>, validation: &Validation) {
        let described = self
            .options
            .description
            .iter()
            .chain(validation.message.as_ref())
            .cloned()
            .collect::<Vec<String>>()
            .join(" ");
        let invalid = validation.is_invalid();
        let (required, read_only) = (self.options.required, self.options.read_only);
        for segment in segment_ids {
            let described = described.clone();
            accesskit_node(ui.ctx(), segment, &mut |node| {
                if !described.is_empty() {
                    node.set_description(described.as_str());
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

/// What a pass of the control goes by.
struct Pass {
    id: Id,
    first_id: Id,
    /// Whether the field takes presses.
    enabled: bool,
    editable: bool,
    disabled: bool,
    cycle: HourCycle,
    now: Option<Moment>,
    pieces: Vec<Piece>,
    kinds: Vec<Kind>,
    range: bool,
    part_count: usize,
    /// Every segment in focus order: part, kind.
    order: Vec<(usize, Kind)>,
}

/// What a pass of the control found so far, and the memory it changes.
#[derive(Default)]
struct Run {
    memory: Memory,
    edited: bool,
    enter: bool,
    field_focus: bool,
    toggle_open: bool,
    open_changed: Option<bool>,
    changed: bool,
    commit_now: bool,
    /// The wheel, a step button or assistive technology stepped a segment, which commits at once
    /// (RC-DATE-TIME-FIELD-1.3).
    stepped: bool,
    pressed_inside: bool,
}

/// The control's row.
struct Row {
    top_left: Pos2,
    height: f32,
    font: FontId,
}

/// The value the segments make.
struct Made {
    complete: Option<Vec<Moment>>,
    incomplete: bool,
}

/// The calendar's presets and actions, each with whether it can be taken, and the quick
/// action's moment.
type Choices = (Vec<(String, bool)>, Vec<(String, bool)>, Option<Moment>);

impl Row {
    fn center(&self) -> f32 {
        self.top_left.y + self.height / 2.0
    }
}

impl Run {
    fn set_open(&mut self, open: bool) {
        if self.memory.open != open {
            self.memory.open = open;
            self.open_changed = Some(open);
            self.memory.anchor = None;
        }
    }
}

impl Pass {
    fn segment_id(&self, at: (usize, Kind)) -> Id {
        if self.order.first() == Some(&at) {
            self.first_id
        } else {
            self.id.with(("segment", at.0, at.1.name()))
        }
    }

    fn focused_segment(&self, ui: &Ui) -> Option<(usize, Kind)> {
        let focused = ui.memory(egui::Memory::focused)?;
        self.order
            .iter()
            .copied()
            .find(|at| self.segment_id(*at) == focused)
    }

    /// Reads the keys typed into the focused segment and moves focus where they lead.
    fn read_typing(&self, ui: &Ui, run: &mut Run) {
        let focused_at = self.focused_segment(ui);
        if focused_at != run.memory.focused {
            // A segment starts afresh whenever it takes focus (RC-DATE-TIME-FIELD-5.1).
            run.memory.typed = None;
            run.memory.focused = focused_at;
        }
        let Some(at) = focused_at.filter(|_| self.editable) else {
            return;
        };
        let typing = Typing {
            order: &self.order,
            cycle: self.cycle,
            now: self.now,
        };
        let typed = typing.read(ui, at, &mut run.memory);
        run.edited |= typed.edited;
        run.enter |= typed.enter;
        if typed.at != at {
            run.memory.focused = Some(typed.at);
            ui.memory_mut(|m| m.request_focus(self.segment_id(typed.at)));
        }
    }

    /// Steps a segment by `delta`, from the clock's reading when it is empty. The digits typed
    /// before it no longer count (RC-DATE-TIME-FIELD-5.1).
    fn step(&self, run: &mut Run, (part, kind): (usize, Kind), delta: i64) {
        let fallback = self.now.map_or(0, |now| start_of(kind, now, self.cycle));
        if let Some(shown) = run.memory.parts.get_mut(part) {
            shown.step(kind, delta, self.cycle, fallback);
        }
        run.memory.typed = None;
        run.edited = true;
    }

    /// Offers assistive technology the increment and decrement actions and a number to set, and
    /// takes them.
    fn assistive_steps(&self, ui: &Ui, run: &mut Run, response: &Response, at: (usize, Kind)) {
        accesskit_node(ui.ctx(), response.id, &mut |node| {
            node.add_action(Action::Increment);
            node.add_action(Action::Decrement);
            node.add_action(Action::SetValue);
        });
        // No focus leaves a field it never was in, so a date set from outside commits at once too.
        let commits = at.1.is_time() || !run.memory.had_focus && self.focused_segment(ui).is_none();
        if let Some(number) = crate::common::access::asked_number(response)
            && let Some(shown) = run.memory.parts.get_mut(at.0)
        {
            shown.set_number(at.1, number, self.cycle);
            run.memory.typed = None;
            run.edited = true;
            run.stepped |= commits;
        }
        let steps = crate::common::access::asked_steps(response);
        if steps != 0 {
            self.step(run, at, steps);
            run.stepped |= commits;
        }
    }

    /// Steps a time segment one step a wheel notch (RC-DATE-TIME-FIELD-4.6).
    fn wheel_steps(&self, ui: &Ui, run: &mut Run, response: &Response, at: (usize, Kind)) {
        let notches = wheel_notches(ui);
        if notches == 0 {
            return;
        }
        self.step(run, at, notches);
        run.stepped = true;
        ui.input_mut(|input| {
            input.smooth_scroll_delta = Vec2::ZERO;
        });
        response.request_focus();
    }

    /// The step buttons of a time, from `x`: `.ui-date-time-field__steps { margin-inline-start:
    /// 4px; padding-block: 1px }`, 16 px wide steps, out of the tab order.
    fn time_steps(&self, ui: &Ui, run: &mut Run, row: &Row, x: f32) -> f32 {
        let steps =
            Rect::from_min_size(pos2(x, row.top_left.y + 2.0), vec2(16.0, row.height - 4.0));
        for (later, glyph, name) in [
            (true, Glyph::ChevronUp, strings::TIME_LATER),
            (false, Glyph::ChevronDown, strings::TIME_EARLIER),
        ] {
            let rect = if later {
                Rect::from_min_max(steps.min, pos2(steps.right(), steps.center().y))
            } else {
                Rect::from_min_max(pos2(steps.left(), steps.center().y), steps.max)
            };
            let sense = crate::common::mark_sense(self.editable);
            let response = ui.interact(rect, self.id.with(("step", later)), sense);
            response.describe(&|| WidgetInfo::labeled(Role::Button, self.editable, name));
            if response.clicked() {
                let at = run.memory.last_time.unwrap_or((0, Kind::Hour));
                self.step(run, at, if later { 1 } else { -1 });
                run.stepped = true;
                if let Some(at) = run.memory.last_time {
                    ui.memory_mut(|m| m.request_focus(self.segment_id(at)));
                }
            }
            paint_step(ui, rect, glyph, (response.hovered(), self.editable));
        }
        steps.right() + 1.0
    }

    /// The calendar button of a date, from `x`: `.ui-date-time-field__button`, a control height
    /// less 6 px, square.
    fn calendar_button(
        &self,
        ui: &Ui,
        run: &mut Run,
        row: &Row,
        (x, label): (f32, &str),
    ) -> (f32, Response) {
        let theme = Theme::of(ui);
        let side = row.height - 6.0;
        let rect = Rect::from_min_size(pos2(x, row.center() - side / 2.0), Vec2::splat(side));
        let sense = crate::common::click_sense(self.editable);
        let response =
            crate::common::press::once(ui.interact(rect, self.id.with("calendar-button"), sense));
        response.describe(&|| {
            let name = format!("{}, {label}", strings::CALENDAR);
            WidgetInfo::labeled(Role::Button, self.editable, name)
        });
        run.field_focus |= response.has_focus();
        run.toggle_open = response.clicked();
        let radius = rusty_theme::radius(theme.tokens.radius_sm);
        if (response.hovered() || run.memory.open) && self.editable {
            ui.painter().rect_filled(rect, radius, theme.hover());
        }
        let color = if self.disabled {
            theme.muted()
        } else {
            theme.text()
        };
        Glyph::Calendar.paint(
            ui.painter(),
            Rect::from_center_size(rect.center(), Vec2::splat(theme.tokens.icon_size_lg)),
            color,
        );
        if focus_visible(&response) {
            paint_focus_halo(ui.painter(), rect, radius, &theme);
        }
        (rect.right() + 4.0, response)
    }

    /// Closes the calendar on a press outside the field, the keyboard moving on or the button
    /// scrolling away (RC-OVERLAY-1.7).
    fn close_on_leave(&self, ui: &Ui, run: &mut Run, frame_rect: Rect, button: Option<&Response>) {
        if !run.memory.open || run.open_changed.is_some() {
            return;
        }
        // Without a button the mode has no calendar any more.
        let Some(button) = button else {
            run.set_open(false);
            return;
        };
        let field_focus = run.field_focus;
        let own = ui.memory(|m| m.focused().filter(|_| field_focus));
        let popup = self.id.with("popover");
        let pressed = (run.pressed_inside, &[frame_rect][..]);
        if let Some(refocus) = left_popup(button, pressed, &[popup], own.as_slice()) {
            run.set_open(false);
            if refocus {
                button.request_focus();
            }
        }
    }
}

/// The separator between a range's parts: `.ui-date-time-field__separator { padding: 0 4px }`,
/// hidden from assistive technology. Returns the width it takes.
fn paint_separator(ui: &Ui, row: &Row, x: f32) -> f32 {
    let theme = Theme::of(ui);
    let text = galley(ui, "–", row.font.clone());
    let width = text.size().x;
    ui.painter().galley(
        pos2(x + 4.0, row.center() - text.size().y / 2.0),
        text,
        theme.muted(),
    );
    width + 8.0
}

/// A literal between segments, at `x`. Returns its width.
fn paint_literal(ui: &Ui, text: &'static str, row: &Row, (x, disabled): (f32, bool)) -> f32 {
    let theme = Theme::of(ui);
    let text = galley(ui, text, row.font.clone());
    let width = text.size().x;
    let color = if disabled {
        theme.muted()
    } else {
        theme.text()
    };
    ui.painter()
        .galley(pos2(x, row.center() - text.size().y / 2.0), text, color);
    width
}

/// A segment's text, on the accent while the keyboard is in it.
fn paint_segment(ui: &Ui, rect: Rect, shown: Arc<Galley>, (keyed, muted): (bool, bool)) {
    let theme = Theme::of(ui);
    let painter = ui.painter();
    if keyed {
        // `[data-focused] { background: var(--ref-accent) }`.
        painter.rect_filled(
            rect,
            rusty_theme::radius(theme.tokens.radius_xs),
            theme.accent(),
        );
    }
    let color = if keyed {
        theme.on_fill()
    } else if muted {
        theme.muted()
    } else {
        theme.text()
    };
    painter.galley(rect.min + vec2(1.0, 1.0), shown, color);
}

/// A step button's glyph, on the hover fill while hovered.
fn paint_step(ui: &Ui, rect: Rect, glyph: Glyph, (hovered, editable): (bool, bool)) {
    let theme = Theme::of(ui);
    if hovered && editable {
        ui.painter().rect_filled(
            rect,
            rusty_theme::radius(theme.tokens.radius_xs),
            theme.hover(),
        );
    }
    let color = theme.faded(theme.muted(), editable);
    glyph.paint(
        ui.painter(),
        Rect::from_center_size(rect.center(), Vec2::splat(theme.tokens.icon_size_sm)),
        color,
    );
}

/// The wheel's notches this pass, up positive, counting only mostly vertical turns.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "egui's input events: this reads only the ones it names, and egui adds more"
)]
fn wheel_notches(ui: &Ui) -> i64 {
    ui.input(|input| {
        input
            .events
            .iter()
            .filter_map(|event| match event {
                Event::MouseWheel { delta, .. } if delta.y.abs() > delta.x.abs() => {
                    Some(if delta.y > 0.0 { 1 } else { -1 })
                }
                _ => None,
            })
            .sum()
    })
}

/// The segments show what was saved: February 31 becomes February 28 (RC-DATE-TIME-FIELD-5.3).
fn correct_parts(ui: &Ui, memory: &mut Memory, moments: &[Moment], cycle: HourCycle) {
    for (part, moment) in memory.parts.iter_mut().zip(moments) {
        let corrected = Part::of(*moment, cycle);
        if *part != corrected {
            *part = corrected;
            ui.ctx().request_repaint();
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
