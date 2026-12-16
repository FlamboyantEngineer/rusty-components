//! Relative date field: a date, a date and time or a range of dates set from presets that read
//! relative to now (Today, In 3 days, Last 7 days), optionally from a calendar beside them
//! (`specs/RELATIVE-DATE-FIELD.md`, after ui-components' `RelativeDateField`).

use egui::{
    Id, IdSalt, Key, Modifiers, Rect, Response, Sense, Shape, Ui, Vec2, WidgetInfo,
    accesskit::Role, pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use super::{
    DateRange, DateTimeMode, PresetValue,
    calendar::{Calendar, same_day_in},
    clock_date,
    value::{parse, parse_bound},
};
use crate::{
    Date, Field, FieldReport, Glyph, Issue, LabelLayout, PickerOption, Placement, PlacementAlign,
    Relation, Validation, ValidationMode, Validity,
    common::galley,
    describe_relative_time,
    field::{FrameState, control_frame_shapes},
    picker::{Row, RowKey, list, step_key},
    strings,
};

/// A unit a relative preset counts in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DateUnit {
    /// Calendar days.
    Day,
    /// Weeks of seven days.
    Week,
    /// Calendar months; a day past the month's end falls on its last day.
    Month,
    /// Calendar years.
    Year,
}

impl DateUnit {
    fn name(self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::Week => "week",
            Self::Month => "month",
            Self::Year => "year",
        }
    }

    /// `date` moved by `amount` of this unit.
    fn add(self, date: Date, amount: i64) -> Date {
        match self {
            Self::Day => date.add_days(amount),
            Self::Week => date.add_days(amount * 7),
            Self::Month => same_day_in(date, date.month_start(amount)),
            Self::Year => same_day_in(date, date.month_start(amount * 12)),
        }
    }
}

type Computed<'a> = Box<dyn Fn(f64) -> Option<PresetValue> + 'a>;

enum PresetKind<'a> {
    Offset { amount: i64, unit: DateUnit },
    Computed(Computed<'a>),
}

/// A preset of a relative date field: a count of units from now, or a value computed from the
/// clock (RC-RELATIVE-DATE-FIELD-1.3, RC-RELATIVE-DATE-FIELD-2.2).
#[must_use]
pub struct RelativePreset<'a> {
    label: Option<String>,
    kind: PresetKind<'a>,
}

impl std::fmt::Debug for RelativePreset<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut out = formatter.debug_struct("RelativePreset");
        out.field("label", &self.label);
        if let PresetKind::Offset { amount, unit } = self.kind {
            out.field("amount", &amount).field("unit", &unit);
        }
        out.finish_non_exhaustive()
    }
}

impl<'a> RelativePreset<'a> {
    /// `amount` units from now, negative for the past: `new(1, DateUnit::Week)` is next week; for a
    /// range, `new(-7, DateUnit::Day)` is the last 7 days, today included.
    pub fn new(amount: i64, unit: DateUnit) -> Self {
        Self {
            label: None,
            kind: PresetKind::Offset { amount, unit },
        }
    }

    /// A preset named `label` whose value `value(now)` computes from the field's clock (seconds
    /// since 1970 on the wall clock), such as the end of the quarter; `None` names no value.
    pub fn computed(
        label: impl Into<String>,
        value: impl Fn(f64) -> Option<PresetValue> + 'a,
    ) -> Self {
        Self {
            label: Some(label.into()),
            kind: PresetKind::Computed(Box::new(value)),
        }
    }

    /// Lists the preset under `label` instead of the generated words.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// The preset's words: its label, or the relative words for its count.
    fn text(&self, range: bool) -> String {
        if let Some(label) = &self.label {
            return label.clone();
        }
        let PresetKind::Offset { amount, unit } = self.kind else {
            return String::new();
        };
        if range && amount != 0 {
            let count = count_of(amount.abs(), unit.name());
            return if amount < 0 {
                format!("Last {count}")
            } else {
                format!("Next {count}")
            };
        }
        relative_words(amount, unit)
    }

    /// The value the preset stands for at `now`.
    fn resolve(&self, now: f64, mode: DateTimeMode) -> Option<PresetValue> {
        let (amount, unit) = match &self.kind {
            PresetKind::Computed(value) => return value(now),
            PresetKind::Offset { amount, unit } => (*amount, *unit),
        };
        let today = clock_date(now);
        Some(match mode {
            DateTimeMode::DateRange => {
                let (start, end) = match amount {
                    0 => (today, today),
                    _ if amount < 0 => (unit.add(today, amount).add_days(1), today),
                    _ => (today, unit.add(today, amount).add_days(-1)),
                };
                PresetValue::Range(DateRange::new(start.to_string(), end.to_string()))
            }
            DateTimeMode::DateTime => {
                PresetValue::Single(with_time_of(unit.add(today, amount), now))
            }
            _ => PresetValue::Single(unit.add(today, amount).to_string()),
        })
    }
}

/// `3 days`, `1 week`.
fn count_of(count: i64, unit: &str) -> String {
    if count == 1 {
        format!("1 {unit}")
    } else {
        format!("{count} {unit}s")
    }
}

/// English relative words with a capital, as `Intl.RelativeTimeFormat` with `numeric: 'auto'`
/// writes them: `Today`, `Tomorrow`, `Next week`, `In 3 days`, `2 months ago`.
fn relative_words(amount: i64, unit: DateUnit) -> String {
    match (amount, unit) {
        (0, DateUnit::Day) => "Today".to_owned(),
        (1, DateUnit::Day) => "Tomorrow".to_owned(),
        (-1, DateUnit::Day) => "Yesterday".to_owned(),
        (0, _) => format!("This {}", unit.name()),
        (1, _) => format!("Next {}", unit.name()),
        (-1, _) => format!("Last {}", unit.name()),
        _ if amount > 0 => format!("In {}", count_of(amount, unit.name())),
        _ => format!("{} ago", count_of(-amount, unit.name())),
    }
}

/// `date` at the wall clock's time of day, to the minute: `YYYY-MM-DDTHH:mm`.
fn with_time_of(date: Date, now: f64) -> String {
    let minutes = (now.floor() as i64).rem_euclid(86_400) / 60;
    format!("{date}T{:02}:{:02}", minutes / 60, minutes % 60)
}

/// What a relative date field holds.
enum Value<'a> {
    Single(&'a mut Option<String>),
    Range(&'a mut Option<DateRange>),
}

/// What a relative date field reports.
#[derive(Debug)]
pub struct RelativeDateFieldResponse {
    /// The trigger.
    pub response: Response,
    /// Whether a pick changed the value this pass; a pick commits at once.
    pub changed: bool,
    /// Whether the presets opened (`Some(true)`) or closed this pass.
    pub open_changed: Option<bool>,
    /// Whether the presets are open after this pass.
    pub open: bool,
    /// Where the value lies against now (`data-relation`), while it is readable.
    pub relation: Option<Relation>,
    /// The field's validation, as its message line shows it.
    pub validation: Validation,
}

/// What a relative date field keeps between passes.
#[derive(Clone, Debug, Default)]
struct Memory {
    open: bool,
    highlight: Option<RowKey>,
    list: Option<Rect>,
    view: Option<Date>,
    focus_day: Option<Date>,
    focus_day_now: bool,
    /// A range's first picked day while the second is chosen.
    anchor: Option<Date>,
    shown: bool,
}

/// A field that sets a date, a date and time or a range of dates from presets read relative to
/// now, and optionally from a calendar beside them (RC-RELATIVE-DATE-FIELD-1,
/// RC-RELATIVE-DATE-FIELD-2).
#[must_use = "show it with `.show(ui)`"]
pub struct RelativeDateField<'a> {
    id_salt: IdSalt,
    label: String,
    value: Value<'a>,
    mode: DateTimeMode,
    presets: Option<Vec<RelativePreset<'a>>>,
    show_calendar: bool,
    fallback_after_days: i64,
    placeholder: Option<String>,
    description: Option<String>,
    help: crate::FieldHelp,
    layout: LabelLayout,
    required: bool,
    size: Size,
    width: Option<f32>,
    enabled: bool,
    read_only: bool,
    min: Option<String>,
    max: Option<String>,
    now: Option<f64>,
    error: Option<String>,
    validation_mode: Option<ValidationMode>,
}

impl<'a> RelativeDateField<'a> {
    fn new(label: impl Into<String>, value: Value<'a>, mode: DateTimeMode) -> Self {
        let label = label.into();
        Self {
            id_salt: IdSalt::new(&label),
            label,
            value,
            mode,
            presets: None,
            show_calendar: false,
            fallback_after_days: 7,
            placeholder: None,
            description: None,
            help: crate::FieldHelp::default(),
            layout: LabelLayout::default(),
            required: false,
            size: Size::Md,
            width: None,
            enabled: true,
            read_only: false,
            min: None,
            max: None,
            now: None,
            error: None,
            validation_mode: None,
        }
    }

    /// A field named `label` setting a `YYYY-MM-DD` date in `value`.
    pub fn date(label: impl Into<String>, value: &'a mut Option<String>) -> Self {
        Self::new(label, Value::Single(value), DateTimeMode::Date)
    }

    /// A field named `label` setting a floating `YYYY-MM-DDTHH:mm` date and time in `value`.
    pub fn date_time(label: impl Into<String>, value: &'a mut Option<String>) -> Self {
        Self::new(label, Value::Single(value), DateTimeMode::DateTime)
    }

    /// A field named `label` setting a range of `YYYY-MM-DD` dates in `value`.
    pub fn date_range(label: impl Into<String>, value: &'a mut Option<DateRange>) -> Self {
        Self::new(label, Value::Range(value), DateTimeMode::DateRange)
    }

    /// Names the kept state; the label by default.
    pub fn id_salt(mut self, id_salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        self.id_salt = IdSalt::new(id_salt);
        self
    }

    /// The presets; by default today, tomorrow, yesterday, next week and last week, or for a
    /// range today, the last 7 days, the last 30 days and the next 7 days.
    pub fn presets(mut self, presets: impl IntoIterator<Item = RelativePreset<'a>>) -> Self {
        self.presets = Some(presets.into_iter().collect());
        self
    }

    /// Puts a calendar beside the presets (RC-RELATIVE-DATE-FIELD-2.1).
    pub fn show_calendar(mut self, show: bool) -> Self {
        self.show_calendar = show;
        self
    }

    /// How many days away a value still reads in days; farther it reads as its date. 7 by
    /// default.
    pub fn fallback_after_days(mut self, days: u32) -> Self {
        self.fallback_after_days = i64::from(days);
        self
    }

    /// The trigger's text without a value; "Select an option" by default.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// Help text under the control.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Help for the control, inline under it unless [`Self::help_button`] puts it in a help
    /// button's tooltip (RC-FIELD-1.7).
    pub fn help(mut self, help: impl Into<String>) -> Self {
        self.help.text = Some(help.into());
        self
    }

    /// Shows the help from a help button after the control; off by default (RC-FIELD-1.7).
    pub fn help_button(mut self, show: bool) -> Self {
        self.help.button = show;
        self
    }

    /// Where the label sits.
    pub fn label_layout(mut self, layout: LabelLayout) -> Self {
        self.layout = layout;
        self
    }

    /// Requires a value.
    pub fn required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    /// The control size.
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// The field's width.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Disables the trigger.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Keeps the trigger focusable but never opens the presets.
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// The earliest date (`YYYY-MM-DD`, or a date and time, which bounds by its day).
    pub fn min_value(mut self, min: impl Into<String>) -> Self {
        self.min = Some(min.into());
        self
    }

    /// The latest date (`YYYY-MM-DD`, or a date and time, which bounds by its day).
    pub fn max_value(mut self, max: impl Into<String>) -> Self {
        self.max = Some(max.into());
        self
    }

    /// The clock, in seconds since 1970 on the local wall clock. The trigger reads the value
    /// relative to it and the presets count from it; without one the trigger shows the date and
    /// the presets are disabled.
    pub fn now(mut self, now: f64) -> Self {
        self.now = Some(now);
        self
    }

    /// Adds a caller's error message.
    pub fn error(mut self, message: Option<&str>) -> Self {
        self.error = message.map(str::to_owned);
        self
    }

    /// Sets when validation shows.
    pub fn validation_mode(mut self, mode: ValidationMode) -> Self {
        self.validation_mode = Some(mode);
        self
    }

    /// Draws the field.
    pub fn show(self, ui: &mut Ui) -> RelativeDateFieldResponse {
        let mut field = Field::new(self.label.clone())
            .label_layout(self.layout)
            .required(self.required)
            .size(self.size);
        if let Some(description) = &self.description {
            field = field.description(description.clone());
        }
        field = field.with_help(&self.help);
        if let Some(width) = self.width {
            field = field.width(width);
        }
        let salt = self.id_salt;
        let read_only = self.read_only;
        let response = field.show(ui, salt, |ui, context| {
            let (outcome, validation, actual) = self.control(ui, context.id, context.control_id);
            let report = FieldReport {
                validation,
                note: None,
                control_id: Some(context.control_id),
                read_only,
                actual,
                focus_id: None,
            };
            (outcome, report)
        });
        let outcome = response.inner;
        RelativeDateFieldResponse {
            response: outcome.response,
            changed: outcome.changed,
            open_changed: outcome.open_changed,
            open: outcome.open,
            relation: outcome.relation,
            validation: response.validation,
        }
    }

    fn bound(&self, maximum: bool) -> Option<Date> {
        let text = if maximum { &self.max } else { &self.min };
        text.as_deref()
            .and_then(|text| parse_bound(text, DateTimeMode::Date, maximum))
            .and_then(|bound| bound.date)
    }

    /// The days of a value: one, or a range's two; `None` when the mode cannot read it.
    fn days_of(&self, value: &PresetValue) -> Option<Vec<Date>> {
        let day = |text: &str| match self.mode {
            DateTimeMode::DateTime => parse(text, DateTimeMode::DateTime)?.date,
            _ => Date::parse(text),
        };
        match (value, self.mode) {
            (PresetValue::Range(range), DateTimeMode::DateRange) => {
                Some(vec![day(&range.start)?, day(&range.end)?])
            }
            (PresetValue::Single(text), DateTimeMode::Date | DateTimeMode::DateTime) => {
                Some(vec![day(text)?])
            }
            _ => None,
        }
    }

    /// The bounds' issue with `days` (RC-RELATIVE-DATE-FIELD-2.4).
    fn bound_issue(&self, days: &[Date]) -> Option<Issue> {
        let (min, max) = (self.bound(false), self.bound(true));
        for day in days {
            if let Some(min) = min
                && *day < min
            {
                return Some(
                    Issue::error(strings::date_too_early(&min.medium()))
                        .with_validity(Validity::RangeUnderflow),
                );
            }
            if let Some(max) = max
                && *day > max
            {
                return Some(
                    Issue::error(strings::date_too_late(&max.medium()))
                        .with_validity(Validity::RangeOverflow),
                );
            }
        }
        if let [start, end] = days
            && end < start
        {
            return Some(
                Issue::error(strings::date_too_early(&start.medium()))
                    .with_validity(Validity::RangeUnderflow),
            );
        }
        None
    }

    fn current(&self) -> Option<PresetValue> {
        match &self.value {
            Value::Single(value) => (**value).clone().map(PresetValue::Single),
            Value::Range(value) => (**value).clone().map(PresetValue::Range),
        }
    }

    fn set(&mut self, value: PresetValue) -> bool {
        if self.current().as_ref() == Some(&value) {
            return false;
        }
        match (&mut self.value, value) {
            (Value::Single(slot), PresetValue::Single(text)) => **slot = Some(text),
            (Value::Range(slot), PresetValue::Range(range)) => **slot = Some(range),
            _ => return false,
        }
        true
    }

    /// The trigger's words and the absolute preview, with the relation.
    fn describe(&self, value: &PresetValue) -> Option<(String, String, Option<Relation>)> {
        self.days_of(value)?;
        let absolute = |text: &str| -> String {
            match self.mode {
                DateTimeMode::DateTime => self
                    .now
                    .and_then(|now| describe_relative_time(text, now, 0, 0))
                    .map_or_else(|| text.to_owned(), |described| described.absolute),
                _ => Date::parse(text).map_or_else(|| text.to_owned(), Date::medium),
            }
        };
        let words = |text: &str| -> (String, Option<Relation>) {
            match self
                .now
                .and_then(|now| describe_relative_time(text, now, 0, self.fallback_after_days))
            {
                Some(described) => (described.text, Some(described.relation)),
                None => (absolute(text), None),
            }
        };
        match value {
            PresetValue::Single(text) => {
                let (relative, relation) = words(text);
                Some((relative, absolute(text), relation))
            }
            PresetValue::Range(range) => {
                let (start, _) = words(&range.start);
                let (end, _) = words(&range.end);
                let relation = self.now.map(clock_date).and_then(|today| {
                    let (first, last) = (Date::parse(&range.start)?, Date::parse(&range.end)?);
                    Some(if last < today {
                        Relation::Past
                    } else if first > today {
                        Relation::Future
                    } else {
                        Relation::Present
                    })
                });
                Some((
                    format!("{start} – {end}"),
                    format!("{} – {}", absolute(&range.start), absolute(&range.end)),
                    relation,
                ))
            }
        }
    }

    /// The trigger, the preview, the open presets and calendar.
    #[allow(clippy::too_many_lines)]
    fn control(
        mut self,
        ui: &mut Ui,
        id: Id,
        trigger_id: Id,
    ) -> (Outcome, Validation, Option<Validation>) {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let memory_id = id.with("relative-date");
        let mut memory: Memory = ui.data(|data| data.get_temp(memory_id)).unwrap_or_default();
        let disabled = !self.enabled || !ui.is_enabled();
        let editable = !disabled && !self.read_only;
        let range = self.mode == DateTimeMode::DateRange;
        let mut open_changed = None;
        let set_open = |memory: &mut Memory, open: bool, open_changed: &mut Option<bool>| {
            if memory.open != open {
                memory.open = open;
                *open_changed = Some(open);
                memory.highlight = None;
                memory.anchor = None;
            }
        };
        if !editable && memory.open {
            set_open(&mut memory, false, &mut open_changed);
        }

        // The presets, each with its value now; a value the mode cannot read or the bounds
        // refuse disables it (RC-RELATIVE-DATE-FIELD-1.3, RC-RELATIVE-DATE-FIELD-2.4).
        let presets = self.presets.take().unwrap_or_else(|| {
            let defaults: &[(i64, DateUnit)] = if range {
                &[
                    (0, DateUnit::Day),
                    (-7, DateUnit::Day),
                    (-30, DateUnit::Day),
                    (7, DateUnit::Day),
                ]
            } else {
                &[
                    (0, DateUnit::Day),
                    (1, DateUnit::Day),
                    (-1, DateUnit::Day),
                    (1, DateUnit::Week),
                    (-1, DateUnit::Week),
                ]
            };
            defaults
                .iter()
                .map(|(amount, unit)| RelativePreset::new(*amount, *unit))
                .collect()
        });
        let resolved: Vec<Option<PresetValue>> = presets
            .iter()
            .map(|preset| {
                let value = preset.resolve(self.now?, self.mode)?;
                let days = self.days_of(&value)?;
                self.bound_issue(&days).is_none().then_some(value)
            })
            .collect();
        let options: Vec<PickerOption> = presets
            .iter()
            .zip(&resolved)
            .enumerate()
            .map(|(at, (preset, value))| {
                PickerOption::new(at.to_string(), preset.text(range)).disabled(value.is_none())
            })
            .collect();
        let rows: Vec<Row<'_>> = options.iter().map(Row::Option).collect();
        let navigable: Vec<Row<'_>> = rows
            .iter()
            .filter(|row| matches!(row, Row::Option(option) if !option.disabled))
            .cloned()
            .collect();

        // What the trigger reads (RC-RELATIVE-DATE-FIELD-1.2).
        let current = self.current();
        let described = current.as_ref().and_then(|value| self.describe(value));
        let placeholder = self
            .placeholder
            .clone()
            .unwrap_or_else(|| strings::SELECT_PLACEHOLDER.to_owned());
        let (shown, preview, relation) = match &described {
            Some((words, absolute, relation)) => (words.clone(), Some(absolute.clone()), *relation),
            None => (placeholder.clone(), None, None),
        };

        // Keys on the trigger: Down, Up, Enter and Space open; in the open list Down and Up move
        // and Enter or Space picks; Escape closes.
        let trigger_focused = ui.memory(|m| m.has_focus(trigger_id));
        let mut activate = None;
        let mut focus_trigger = false;
        if editable && trigger_focused {
            let (down, up, enter, space) = ui.input_mut(|input| {
                (
                    input.consume_key(Modifiers::NONE, Key::ArrowDown),
                    input.consume_key(Modifiers::NONE, Key::ArrowUp),
                    memory.open && input.consume_key(Modifiers::NONE, Key::Enter),
                    memory.open && input.consume_key(Modifiers::NONE, Key::Space),
                )
            });
            if down || up {
                if memory.open {
                    let step = if down { 1 } else { -1 };
                    memory.highlight = step_key(&navigable, memory.highlight.as_ref(), step)
                        .or(memory.highlight.take());
                } else {
                    set_open(&mut memory, true, &mut open_changed);
                }
            }
            if enter || space {
                activate.clone_from(&memory.highlight);
            }
        }
        if editable && memory.open && ui.input(|input| input.key_pressed(Key::Escape)) {
            set_open(&mut memory, false, &mut open_changed);
            focus_trigger = true;
        }

        // The trigger: the words, then the chevron; the absolute preview after it.
        let height = self.size.control_height(tokens);
        let font = theme.control_font(self.size, Weight::Regular);
        let widest = options
            .iter()
            .map(|option| option.label.as_str())
            .chain([placeholder.as_str(), shown.as_str()])
            .map(|text| galley(ui, text, font.clone()).size().x)
            .fold(0.0, f32::max);
        // `.ui-relative-date-field__trigger { padding: 0 8px; gap: 6px }`, a 16 px chevron and
        // the 1 px border on each side.
        let trigger_width = (widest + 8.0 + 6.0 + 16.0 + 8.0 + 2.0).min(ui.available_width());
        let top_left = ui.cursor().min;
        let trigger_rect = Rect::from_min_size(top_left, vec2(trigger_width, height));
        let frame_shape = ui.painter().add(Shape::Noop);
        let trigger = ui.interact(
            trigger_rect,
            trigger_id,
            if disabled {
                Sense::hover()
            } else {
                Sense::click()
            },
        );
        let label = self.label.clone();
        let named = format!("{shown} {label}");
        trigger.widget_info(|| {
            let mut info = WidgetInfo::labeled(Role::ComboBox, !disabled, &named);
            info.current_text_value = Some(shown.clone());
            info
        });
        if trigger.has_focus() {
            // The arrow keys belong to the trigger, not to egui's directional focus moves.
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    trigger_id,
                    egui::EventFilter {
                        vertical_arrows: true,
                        ..egui::EventFilter::default()
                    },
                );
            });
        }
        if trigger.clicked() && editable {
            let open = !memory.open;
            set_open(&mut memory, open, &mut open_changed);
        }
        if memory.open && open_changed == Some(true) {
            memory.highlight = step_key(&navigable, None, 1);
            // The calendar opens on the value's first day, else on today.
            let start = current
                .as_ref()
                .and_then(|value| self.days_of(value))
                .and_then(|days| days.first().copied())
                .or_else(|| self.now.map(clock_date))
                .or_else(|| self.bound(false))
                .unwrap_or_else(|| Date::new(2000, 1, 1).unwrap_or(Date::from_days(0)));
            memory.view = Some(start.month_start(0));
            memory.focus_day = Some(start);
        }

        // The open presets, and the calendar beside them.
        let mut pressed_inside = false;
        let mut changed = false;
        if memory.open {
            let shown_list = list::List {
                id: id.with("list"),
                anchor: trigger_rect,
                rows: &rows,
                size: self.size,
                selected: &[],
                multiple: false,
                label: &self.label,
                query: None,
                header: None,
                checkboxes: false,
                blocked: &[],
                tree: None,
            }
            .show(ui.ctx(), &mut memory.highlight, false);
            pressed_inside |= shown_list.pressed_inside;
            if shown_list.activated.is_some() {
                activate = shown_list.activated;
            }
            memory.list = Some(shown_list.rect);
            if self.show_calendar {
                let (min, max) = (self.bound(false), self.bound(true));
                let allowed = |date: Date| {
                    min.is_none_or(|min| date >= min) && max.is_none_or(|max| date <= max)
                };
                let selected = current
                    .as_ref()
                    .and_then(|value| self.days_of(value))
                    .and_then(|days| Some((*days.first()?, *days.last()?)));
                let far = (Date::from_days(-1_000_000), Date::from_days(1_000_000));
                let shown_calendar = Calendar {
                    id: id.with("calendar"),
                    anchor: shown_list.rect,
                    placement: Placement::END.align(PlacementAlign::Start),
                    label: &self.label,
                    view: memory.view.unwrap_or(Date::from_days(0)),
                    focus: memory.focus_day.unwrap_or(Date::from_days(0)),
                    focus_now: std::mem::take(&mut memory.focus_day_now),
                    selected: if memory.anchor.is_some() {
                        None
                    } else {
                        selected
                    },
                    range,
                    today: self.now.map(clock_date),
                    allowed: &allowed,
                    picking: memory.anchor.map(|anchor| (anchor, far.0, far.1)),
                    set: &[],
                    presets: &[],
                    actions: &[],
                }
                .show(ui.ctx());
                memory.view = Some(shown_calendar.view);
                memory.focus_day = Some(shown_calendar.focus);
                if shown_calendar.focus_next {
                    memory.focus_day_now = true;
                }
                pressed_inside |= shown_calendar.pressed_inside;
                if let Some(day) = shown_calendar.picked {
                    // A day commits a date, that day at the current time, or a range's end
                    // (RC-RELATIVE-DATE-FIELD-2.1).
                    let picked = match (range, memory.anchor.take()) {
                        (true, None) => {
                            memory.anchor = Some(day);
                            None
                        }
                        (true, Some(anchor)) => Some(PresetValue::Range(DateRange::new(
                            anchor.min(day).to_string(),
                            anchor.max(day).to_string(),
                        ))),
                        (false, _) => Some(PresetValue::Single(match self.mode {
                            DateTimeMode::DateTime => {
                                with_time_of(day, self.now.unwrap_or_default())
                            }
                            _ => day.to_string(),
                        })),
                    };
                    if let Some(value) = picked {
                        changed |= self.set(value);
                        set_open(&mut memory, false, &mut open_changed);
                        focus_trigger = true;
                    }
                }
            }
        } else {
            memory.list = None;
        }
        // A press outside the trigger and the popovers closes them.
        let pressed_outside = ui.input(|input| {
            input.pointer.any_pressed()
                && input
                    .pointer
                    .interact_pos()
                    .is_some_and(|pos| !trigger_rect.contains(pos))
        });
        if memory.open && pressed_outside && !pressed_inside && open_changed.is_none() {
            set_open(&mut memory, false, &mut open_changed);
        }

        // A pick resolves its preset now and commits it unless the bounds refuse it.
        if let Some(RowKey::Option(at)) = activate
            && let Ok(at) = at.parse::<usize>()
            && let Some(preset) = presets.get(at)
        {
            let value = self.now.and_then(|now| preset.resolve(now, self.mode));
            let accepted = value.filter(|value| {
                self.days_of(value)
                    .is_some_and(|days| self.bound_issue(&days).is_none())
            });
            if let Some(value) = accepted {
                changed |= self.set(value);
            }
            set_open(&mut memory, false, &mut open_changed);
            focus_trigger = true;
        }
        if focus_trigger {
            ui.memory_mut(|m| m.request_focus(trigger_id));
        }

        // Validation (RC-RELATIVE-DATE-FIELD-1.3, RC-RELATIVE-DATE-FIELD-2.4).
        let current = self.current();
        let mut issues: Vec<Issue> = Vec::new();
        if let Some(value) = &current {
            match self.days_of(value) {
                None => issues
                    .push(Issue::error(strings::DATE_UNREADABLE).with_validity(Validity::BadInput)),
                Some(days) => issues.extend(self.bound_issue(&days)),
            }
        }
        issues.extend(self.error.iter().map(Issue::error));
        let mode = crate::form::field_mode(ui, self.validation_mode);
        if crate::form::starts_showing(mode, changed, trigger.lost_focus()) {
            memory.shown = true;
        }
        let (validation, actual) = crate::form::split(
            crate::form::shows(ui, mode, memory.shown),
            Validation::decide(self.required, current.is_none(), issues, false),
        );

        // Painting.
        let focused =
            memory.open || (crate::common::focus_visible(&trigger) && trigger.has_focus());
        ui.painter().set(
            frame_shape,
            Shape::Vec(control_frame_shapes(
                trigger_rect,
                &theme,
                FrameState {
                    focused,
                    dirty: false,
                    status: validation.status,
                    read_only: self.read_only,
                    disabled,
                },
            )),
        );
        let painter = ui.painter();
        let center = trigger_rect.center().y;
        let chevron = Rect::from_center_size(
            pos2(trigger_rect.right() - 1.0 - 8.0 - 8.0, center),
            Vec2::splat(16.0),
        );
        Glyph::ChevronDown.paint(painter, chevron, theme.muted());
        let color = if described.is_none() || disabled {
            theme.muted()
        } else {
            theme.text()
        };
        let text = galley(ui, shown.as_str(), font);
        let clip = Rect::from_min_max(
            pos2(trigger_rect.left() + 9.0, trigger_rect.top()),
            pos2(chevron.left() - 6.0, trigger_rect.bottom()),
        );
        ui.painter().with_clip_rect(clip).galley(
            pos2(trigger_rect.left() + 9.0, center - text.size().y / 2.0),
            text,
            color,
        );
        let mut used = trigger_rect;
        // `.ui-relative-date-field__preview { color: muted; font-size: sm }`, 8 px after the
        // trigger.
        if let Some(preview) = &preview {
            let text = galley(
                ui,
                preview.as_str(),
                theme.font(tokens.font_size_sm, Weight::Regular),
            );
            let at = pos2(trigger_rect.right() + 8.0, center - text.size().y / 2.0);
            let rect = Rect::from_min_size(at, text.size());
            ui.painter().galley(at, text, theme.muted());
            let response = ui.interact(rect, id.with("preview"), Sense::hover());
            let preview = preview.clone();
            response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &preview));
            used = used.union(rect);
        }
        ui.allocate_rect(used, Sense::hover());
        let expanded = memory.open;
        ui.ctx().accesskit_node_builder(trigger_id, |node| {
            node.set_expanded(expanded);
        });
        let open = memory.open;
        ui.data_mut(|data| data.insert_temp(memory_id, memory));
        (
            Outcome {
                response: trigger,
                changed,
                open_changed,
                open,
                relation,
            },
            validation,
            actual,
        )
    }
}

struct Outcome {
    response: Response,
    changed: bool,
    open_changed: Option<bool>,
    open: bool,
    relation: Option<Relation>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> Date {
        Date::parse(text).unwrap_or(Date::from_days(0))
    }

    /// 5 March 2026, 9:30.
    fn now() -> f64 {
        (day("2026-03-05").days() * 86_400 + 9 * 3_600 + 30 * 60) as f64
    }

    #[test]
    fn preset_words() {
        assert_eq!(RelativePreset::new(0, DateUnit::Day).text(false), "Today");
        assert_eq!(
            RelativePreset::new(-1, DateUnit::Day).text(false),
            "Yesterday"
        );
        assert_eq!(
            RelativePreset::new(1, DateUnit::Week).text(false),
            "Next week"
        );
        assert_eq!(
            RelativePreset::new(3, DateUnit::Day).text(false),
            "In 3 days"
        );
        assert_eq!(
            RelativePreset::new(-2, DateUnit::Month).text(false),
            "2 months ago"
        );
        assert_eq!(
            RelativePreset::new(-7, DateUnit::Day).text(true),
            "Last 7 days"
        );
        assert_eq!(
            RelativePreset::new(2, DateUnit::Week).text(true),
            "Next 2 weeks"
        );
        assert_eq!(RelativePreset::new(0, DateUnit::Day).text(true), "Today");
        assert_eq!(
            RelativePreset::new(1, DateUnit::Day)
                .label("Soon")
                .text(false),
            "Soon"
        );
    }

    #[test]
    fn preset_values() {
        let single = |amount, unit| match RelativePreset::new(amount, unit)
            .resolve(now(), DateTimeMode::Date)
        {
            Some(PresetValue::Single(text)) => text,
            other => panic!("{other:?}"),
        };
        assert_eq!(single(1, DateUnit::Day), "2026-03-06");
        assert_eq!(single(-1, DateUnit::Week), "2026-02-26");
        assert_eq!(single(1, DateUnit::Month), "2026-04-05");
        assert_eq!(single(-1, DateUnit::Year), "2025-03-05");
        let range = |amount, unit| match RelativePreset::new(amount, unit)
            .resolve(now(), DateTimeMode::DateRange)
        {
            Some(PresetValue::Range(range)) => (range.start, range.end),
            other => panic!("{other:?}"),
        };
        assert_eq!(
            range(-7, DateUnit::Day),
            ("2026-02-27".into(), "2026-03-05".into())
        );
        assert_eq!(
            range(2, DateUnit::Week),
            ("2026-03-05".into(), "2026-03-18".into())
        );
        assert_eq!(
            range(0, DateUnit::Day),
            ("2026-03-05".into(), "2026-03-05".into())
        );
        assert_eq!(
            RelativePreset::new(1, DateUnit::Day).resolve(now(), DateTimeMode::DateTime),
            Some(PresetValue::Single("2026-03-06T09:30".into()))
        );
    }
}
