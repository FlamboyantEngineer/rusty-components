//! Multi date field: a set of independent calendar dates picked in an inline calendar, shown as
//! removable tags (`specs/MULTI-DATE-FIELD.md`, after ui-components' `MultiDateField`).

use std::collections::BTreeSet;

use egui::{Id, Response, Sense, Shape, Ui, accesskit::Role, vec2};
use rusty_theme::Theme;

use super::{
    calendar::Calendar,
    clock_date,
    value::{date_bound, display_date},
};
use crate::{
    Date, FieldReport, Issue, Tag, TagGroup, Validation, Validity,
    field::{FrameState, control_frame_shapes},
    field_value::{FieldOptions, field_option_setters},
    strings,
};

type Unavailable<'a> = Box<dyn Fn(Date) -> bool + 'a>;

/// What a multi date field reports.
#[derive(Debug)]
pub struct MultiDateFieldResponse {
    /// The calendar.
    pub response: Response,
    /// Whether the set changed this pass; every change commits (RC-MULTI-DATE-FIELD-1.3).
    pub changed: bool,
    /// The field's validation, as its message line shows it.
    pub validation: Validation,
}

/// What a multi date field keeps between passes.
#[derive(Clone, Debug, Default)]
struct Memory {
    view: Option<Date>,
    focus: Option<Date>,
    focus_now: bool,
    shown: bool,
    had_focus: bool,
}

/// A field that edits a set of `YYYY-MM-DD` dates in an inline calendar, the chosen dates shown
/// as removable tags (RC-MULTI-DATE-FIELD-1).
#[must_use = "show it with `.show(ui)`"]
pub struct MultiDateField<'a> {
    options: FieldOptions,
    value: &'a mut Vec<String>,
    min: Option<String>,
    max: Option<String>,
    unavailable: Option<Unavailable<'a>>,
    max_values: Option<usize>,
    hide_tags: bool,
    now: Option<f64>,
    error: Option<String>,
}

impl<'a> MultiDateField<'a> {
    /// A field named `label` editing the dates in `value` (`[]` when none).
    pub fn new(label: impl Into<String>, value: &'a mut Vec<String>) -> Self {
        Self {
            // The calendar's frame: seven 30 px days and 8 px padding on each side, 1 px border.
            options: FieldOptions {
                width: Some(7.0 * 30.0 + 2.0 * 9.0),
                ..FieldOptions::new(label.into())
            },
            value,
            min: None,
            max: None,
            unavailable: None,
            max_values: None,
            hide_tags: false,
            now: None,
            error: None,
        }
    }

    field_option_setters!(no_restore);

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

    /// Refuses days: the calendar does not pick them and a set holding one is invalid.
    pub fn unavailable(mut self, unavailable: impl Fn(Date) -> bool + 'a) -> Self {
        self.unavailable = Some(Box::new(unavailable));
        self
    }

    /// The most dates the set may hold: once it holds that many, a press can only remove.
    pub fn max_values(mut self, max_values: usize) -> Self {
        self.max_values = Some(max_values);
        self
    }

    /// Leaves the tags out.
    pub fn hide_tags(mut self, hide_tags: bool) -> Self {
        self.hide_tags = hide_tags;
        self
    }

    /// The clock, in seconds since 1970 on the local wall clock: marks today and opens an empty
    /// field's calendar on today's month.
    pub fn now(mut self, now: f64) -> Self {
        self.now = Some(now);
        self
    }

    /// Adds a caller's error message.
    pub fn error(mut self, message: Option<&str>) -> Self {
        self.error = message.map(str::to_owned);
        self
    }

    fn bound(&self, maximum: bool) -> Option<Date> {
        date_bound(
            if maximum { &self.max } else { &self.min }.as_deref(),
            maximum,
        )
    }

    /// The first reason the set is refused (RC-MULTI-DATE-FIELD-1.2, RC-MULTI-DATE-FIELD-1.4).
    fn issue(&self, dates: &[Date], unreadable: bool) -> Option<Issue> {
        if unreadable {
            return Some(Issue::error(strings::DATE_UNREADABLE).with_validity(Validity::BadInput));
        }
        let (min, max) = (self.bound(false), self.bound(true));
        for date in dates {
            if let Some(min) = min
                && *date < min
            {
                return Some(
                    Issue::error(strings::date_too_early(&display_date(min)))
                        .with_validity(Validity::RangeUnderflow),
                );
            }
            if let Some(max) = max
                && *date > max
            {
                return Some(
                    Issue::error(strings::date_too_late(&display_date(max)))
                        .with_validity(Validity::RangeOverflow),
                );
            }
        }
        if let Some(refuse) = &self.unavailable
            && dates.iter().any(|date| refuse(*date))
        {
            return Some(
                Issue::error(strings::DATE_UNAVAILABLE).with_validity(Validity::CustomError),
            );
        }
        if let Some(max_values) = self.max_values
            && dates.len() > max_values
        {
            return Some(
                Issue::error(strings::too_many_dates(max_values))
                    .with_validity(Validity::CustomError),
            );
        }
        None
    }

    /// Draws the field.
    pub fn show(self, ui: &mut Ui) -> MultiDateFieldResponse {
        let (field, salt) = self.options.field();
        let read_only = self.options.read_only;
        let response = field.show(ui, salt, |ui, context| {
            let (outcome, stop, validation, actual) = self.control(ui, context.id);
            let report = FieldReport {
                validation,
                note: None,
                // The calendar's days are named by themselves; the grid carries the label.
                control_id: None,
                read_only,
                actual,
                focus_id: Some(stop),
            };
            (outcome, report)
        });
        let (calendar, changed) = response.inner;
        MultiDateFieldResponse {
            response: calendar,
            changed,
            validation: response.validation,
        }
    }

    /// The framed calendar, then the tags; with the day that takes focus.
    #[allow(clippy::too_many_lines)]
    fn control(
        self,
        ui: &mut Ui,
        id: Id,
    ) -> ((Response, bool), Id, Validation, Option<Validation>) {
        let theme = Theme::of(ui);
        let memory_id = id.with("multi-date");
        let mut memory: Memory = ui.data(|data| data.get_temp(memory_id)).unwrap_or_default();
        let disabled = !self.options.enabled || !ui.is_enabled();
        let editable = !disabled && !self.options.read_only;

        // Each date once, earliest first; a text that is no date is reported, never kept.
        let mut unreadable = false;
        let set: BTreeSet<Date> = self
            .value
            .iter()
            .filter_map(|text| {
                let date = Date::parse(text);
                unreadable |= date.is_none();
                date
            })
            .collect();
        let dates: Vec<Date> = set.iter().copied().collect();
        let today = self.now.map(clock_date);
        let view = *memory.view.get_or_insert_with(|| {
            dates
                .first()
                .copied()
                .or(today)
                .unwrap_or_else(|| Date::new(2000, 1, 1).unwrap_or(Date::from_days(0)))
                .month_start(0)
        });
        let focus = *memory
            .focus
            .get_or_insert(dates.first().copied().unwrap_or(view));
        let full = self.max_values.is_some_and(|max| dates.len() >= max);
        let (min, max) = (self.bound(false), self.bound(true));
        let unavailable = self.unavailable.as_deref();
        // A read-only calendar draws its days as available but picks none.
        let allowed = |date: Date| {
            !disabled
                && min.is_none_or(|min| date >= min)
                && max.is_none_or(|max| date <= max)
                && unavailable.is_none_or(|refuse| !refuse(date))
                && (!full || set.contains(&date))
        };

        // `.ui-multi-date-field__calendar { padding: 8px; border: 1px solid field-border }`.
        let frame_slot = ui.painter().add(Shape::Noop);
        let top_left = ui.cursor().min;
        let inner = ui
            .scope_builder(
                egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(
                    top_left + vec2(9.0, 9.0),
                    vec2(7.0 * 30.0, f32::INFINITY),
                )),
                |ui| {
                    Calendar {
                        id,
                        anchor: egui::Rect::NOTHING,
                        placement: crate::Placement::BOTTOM,
                        label: &self.options.label,
                        view,
                        focus,
                        focus_now: std::mem::take(&mut memory.focus_now),
                        selected: None,
                        range: false,
                        today,
                        allowed: &allowed,
                        picking: None,
                        set: &dates,
                        presets: &[],
                        actions: &[],
                    }
                    .show_inline(ui)
                },
            )
            .inner;
        let frame = egui::Rect::from_min_max(top_left, inner.rect.max + vec2(9.0, 9.0));
        ui.allocate_rect(frame, Sense::hover());
        let response = ui.interact(frame, id.with("calendar"), Sense::hover());
        let label = self.options.label.clone();
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_role(Role::Grid);
            node.set_label(label);
            if disabled {
                node.set_disabled();
            }
            if self.options.read_only {
                node.set_read_only();
            }
        });
        memory.view = Some(inner.view);
        memory.focus = Some(inner.focus);
        if inner.focus_next {
            memory.focus_now = true;
        }

        let mut next = dates.clone();
        let mut changed = false;
        if let Some(day) = inner.picked
            && editable
        {
            if let Some(at) = next.iter().position(|date| *date == day) {
                next.remove(at);
            } else {
                next.push(day);
                next.sort();
            }
            changed = true;
        }

        if !self.hide_tags && !dates.is_empty() {
            ui.add_space(8.0);
            let tags: Vec<Tag> = dates
                .iter()
                .map(|date| Tag::new(date.to_string(), date.medium()))
                .collect();
            let mut selection = BTreeSet::new();
            let group = TagGroup::new(strings::selected_values(&self.options.label))
                .removable(editable)
                .enabled(!disabled)
                .id_salt(id.with("tags"))
                .show(ui, &tags, &mut selection);
            if !group.removed.is_empty() {
                next.retain(|date| !group.removed.contains(&date.to_string()));
                changed = true;
                if next.is_empty() {
                    // No tag is left: focus returns to the calendar's focused day.
                    memory.focus_now = true;
                }
            }
        }
        if changed {
            *self.value = next.iter().map(ToString::to_string).collect();
        }

        let has_focus = inner.has_focus || ui.memory(|m| m.focused().is_some_and(|f| f == id));
        let left = memory.had_focus && !has_focus;
        memory.had_focus = has_focus;
        let mode = crate::form::field_mode(ui, self.options.validation_mode);
        if crate::form::starts_showing(mode, changed, left) {
            memory.shown = true;
        }
        let current: Vec<Date> = if changed { next } else { dates };
        let unreadable = unreadable && !changed;
        let mut issues: Vec<Issue> = self.issue(&current, unreadable).into_iter().collect();
        issues.extend(self.error.iter().map(Issue::error));
        let (validation, actual) = crate::form::split(
            crate::form::shows(ui, mode, memory.shown),
            Validation::decide(
                self.options.required,
                current.is_empty() && !unreadable,
                issues,
                false,
            ),
        );
        ui.painter().set(
            frame_slot,
            control_frame_shapes(
                frame,
                &theme,
                FrameState {
                    focused: false,
                    dirty: false,
                    status: validation.status,
                    read_only: false,
                    disabled,
                },
            ),
        );
        ui.data_mut(|data| data.insert_temp(memory_id, memory));
        let stop = super::calendar::day_id(id, inner.focus);
        ((response, changed), stop, validation, actual)
    }
}
