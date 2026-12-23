//! Period field: a calendar month (`YYYY-MM`) or a year (`YYYY`) chosen from a page of twelve
//! periods (`specs/PERIOD-FIELD.md`, after ui-components' `PeriodField`).

use egui::{
    Id, Key, Modifiers, Order, Rect, Response, Sense, Shape, Ui, WidgetInfo, accesskit::Role, pos2,
    vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::{
    Button, Date, FieldReport, Glyph, Issue, Placement, PlacementAlign, Validation, Validity,
    Variant,
    common::{focus_visible, galley, paint_focus_halo},
    field::{FrameState, control_frame_shapes},
    field_value::{FieldOptions, field_option_setters},
    overlay::{Float, abandoned},
    picker::popup_frame,
    strings,
};

/// The first and last years a period may fall in.
const YEARS: (i64, i64) = (1, 9999);

/// The first period of the page holding `index`: a year's January, or a year that is a multiple
/// of twelve.
fn page_of(index: i64) -> i64 {
    index.div_euclid(12) * 12
}

/// Whether a period field chooses months or years.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PeriodGranularity {
    /// A calendar month, `YYYY-MM`.
    #[default]
    Month,
    /// A year, `YYYY`.
    Year,
}

impl PeriodGranularity {
    /// The period index of `year` and `month` (1 to 12): months count from year 0, years are
    /// themselves.
    fn index(self, year: i64, month: i64) -> i64 {
        match self {
            Self::Month => year * 12 + month - 1,
            Self::Year => year,
        }
    }

    fn year_of(self, index: i64) -> i64 {
        match self {
            Self::Month => index.div_euclid(12),
            Self::Year => index,
        }
    }

    fn in_years(self, index: i64) -> bool {
        (YEARS.0..=YEARS.1).contains(&self.year_of(index))
    }

    /// Reads a value in this granularity's form.
    fn parse(self, text: &str) -> Option<i64> {
        let digits = |part: &str, length: usize| {
            (part.len() == length && part.bytes().all(|byte| byte.is_ascii_digit()))
                .then(|| part.parse::<i64>().ok())
                .flatten()
        };
        let index = match self {
            Self::Month => {
                let (year, month) = text.split_once('-')?;
                let (year, month) = (digits(year, 4)?, digits(month, 2)?);
                if !(1..=12).contains(&month) {
                    return None;
                }
                self.index(year, month)
            }
            Self::Year => digits(text, 4)?,
        };
        self.in_years(index).then_some(index)
    }

    /// Reads a bound by its meaning: the value's form, or a longer date or date and time naming
    /// the month or year it falls in.
    fn parse_bound(self, text: &str) -> Option<i64> {
        let text = text.trim();
        self.parse(text)
            .or_else(|| {
                let day = text.get(..10).and_then(Date::parse)?;
                let (year, month, _) = day.ymd();
                Some(self.index(i64::from(year), i64::from(month)))
            })
            .or_else(|| match self {
                // A year field reads a month's year.
                Self::Year => Self::Month
                    .parse(text)
                    .map(|month| Self::Month.year_of(month)),
                Self::Month => None,
            })
    }

    fn write(self, index: i64) -> String {
        match self {
            Self::Month => format!(
                "{:04}-{:02}",
                index.div_euclid(12),
                index.rem_euclid(12) + 1
            ),
            Self::Year => format!("{index:04}"),
        }
    }

    /// `March 2026` or `2026`.
    fn full_name(self, index: i64) -> String {
        match self {
            Self::Month => format!(
                "{} {}",
                crate::date::month_name(index.rem_euclid(12) as u32 + 1),
                index.div_euclid(12)
            ),
            Self::Year => index.to_string(),
        }
    }

    /// `Mar` or `2026`.
    fn short_name(self, index: i64) -> String {
        match self {
            Self::Month => crate::date::month_name(index.rem_euclid(12) as u32 + 1)
                .get(..3)
                .unwrap_or_default()
                .to_owned(),
            Self::Year => index.to_string(),
        }
    }

    /// The page's heading: its year, or its first and last years in range.
    fn heading(self, page: i64) -> String {
        match self {
            Self::Month => page.div_euclid(12).to_string(),
            Self::Year => {
                let first = page.max(YEARS.0);
                let last = (page + 11).min(YEARS.1);
                format!("{first} – {last}")
            }
        }
    }
}

/// What a period field reports.
#[derive(Debug)]
pub struct PeriodFieldResponse {
    /// The trigger.
    pub response: Response,
    /// Whether the value changed this pass; a pick or a clear commits at once.
    pub changed: bool,
    /// Whether the grid opened (`Some(true)`) or closed this pass.
    pub open_changed: Option<bool>,
    /// Whether the grid is open after this pass.
    pub open: bool,
    /// The field's validation, as its message line shows it.
    pub validation: Validation,
}

/// What a period field keeps between passes.
#[derive(Clone, Debug, Default)]
struct Memory {
    open: bool,
    page: i64,
    focus: i64,
    focus_now: bool,
    shown: bool,
}

/// A field that chooses a calendar month or a year from a grid of twelve (RC-PERIOD-FIELD-1).
#[must_use = "show it with `.show(ui)`"]
pub struct PeriodField<'a> {
    options: FieldOptions,
    value: &'a mut Option<String>,
    granularity: PeriodGranularity,
    placeholder: Option<String>,
    clearable: bool,
    min: Option<String>,
    max: Option<String>,
    now: Option<f64>,
    error: Option<String>,
}

impl<'a> PeriodField<'a> {
    fn new(
        label: impl Into<String>,
        value: &'a mut Option<String>,
        granularity: PeriodGranularity,
    ) -> Self {
        Self {
            options: FieldOptions::new(label.into()),
            value,
            granularity,
            placeholder: None,
            clearable: false,
            min: None,
            max: None,
            now: None,
            error: None,
        }
    }

    field_option_setters!(no_restore);

    /// A field named `label` choosing a `YYYY-MM` month in `value`.
    pub fn month(label: impl Into<String>, value: &'a mut Option<String>) -> Self {
        Self::new(label, value, PeriodGranularity::Month)
    }

    /// A field named `label` choosing a `YYYY` year in `value`.
    pub fn year(label: impl Into<String>, value: &'a mut Option<String>) -> Self {
        Self::new(label, value, PeriodGranularity::Year)
    }

    /// The trigger's text without a value; "Select an option" by default.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// Lets Delete or Backspace on the trigger clear the value.
    pub fn clearable(mut self, clearable: bool) -> Self {
        self.clearable = clearable;
        self
    }

    /// The earliest period: in the value's form, or a longer date naming its month or year.
    pub fn min_value(mut self, min: impl Into<String>) -> Self {
        self.min = Some(min.into());
        self
    }

    /// The latest period: in the value's form, or a longer date naming its month or year.
    pub fn max_value(mut self, max: impl Into<String>) -> Self {
        self.max = Some(max.into());
        self
    }

    /// The clock, in seconds since 1970 on the local wall clock: an empty field's grid opens on
    /// the current period.
    pub fn now(mut self, now: f64) -> Self {
        self.now = Some(now);
        self
    }

    /// Adds a caller's error message.
    pub fn error(mut self, message: Option<&str>) -> Self {
        self.error = message.map(str::to_owned);
        self
    }

    /// Draws the field.
    pub fn show(self, ui: &mut Ui) -> PeriodFieldResponse {
        let (field, salt) = self.options.field();
        let read_only = self.options.read_only;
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
        PeriodFieldResponse {
            response: outcome.response,
            changed: outcome.changed,
            open_changed: outcome.open_changed,
            open: outcome.open,
            validation: response.validation,
        }
    }

    fn bounds(&self) -> (Option<i64>, Option<i64>) {
        let read = |text: &Option<String>| {
            text.as_deref()
                .and_then(|text| self.granularity.parse_bound(text))
        };
        (read(&self.min), read(&self.max))
    }

    /// The trigger, and the open grid.
    fn control(
        self,
        ui: &mut Ui,
        id: Id,
        trigger_id: Id,
    ) -> (Outcome, Validation, Option<Validation>) {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let granularity = self.granularity;
        let memory_id = id.with("period");
        let mut memory: Memory = crate::form::kept(ui, memory_id).unwrap_or_default();
        let disabled = !self.options.enabled || !ui.is_enabled();
        let editable = !disabled && !self.options.read_only;
        let (min, max) = self.bounds();
        // The first and last periods offered.
        let (first, last) = (
            granularity.index(YEARS.0, 1),
            granularity.index(YEARS.1, 12),
        );
        let first = min.map_or(first, |min| min.max(first));
        let last = max.map_or(last, |max| max.min(last));
        let allowed = |index: i64| first <= index && index <= last;
        let chosen = self
            .value
            .as_deref()
            .and_then(|text| granularity.parse(text));
        let mut open_changed = None;
        let mut changed = false;
        let mut focus_trigger = false;
        if memory.open && (disabled || crate::overlay::left_open(ui.ctx(), memory_id)) {
            memory.open = false;
            open_changed = Some(false);
        }

        // The trigger: `.ui-period-field__trigger { width: 12em; padding: 0 8px }`.
        let height = self.options.size.control_height(tokens);
        let font = theme.control_font(self.options.size, Weight::Regular);
        let width = (12.0 * font.size).min(ui.available_width());
        let top_left = ui.cursor().min;
        let trigger_rect = Rect::from_min_size(top_left, vec2(width, height));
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
        let placeholder = self
            .placeholder
            .clone()
            .unwrap_or_else(|| strings::SELECT_PLACEHOLDER.to_owned());
        let (shown, placeholder_shown) = match (&*self.value, chosen) {
            (Some(_), Some(index)) => (granularity.full_name(index), false),
            (Some(text), None) => (text.clone(), false),
            (None, _) => (placeholder, true),
        };
        let label = self.options.label.clone();
        let current = shown.clone();
        trigger.widget_info(|| {
            let mut info = WidgetInfo::labeled(Role::Button, !disabled, &label);
            info.current_text_value = Some(current.clone());
            info
        });
        let open_grid = |memory: &mut Memory, open_changed: &mut Option<bool>| {
            // The page of the chosen period, else of the current one moved into the bounds,
            // else of a bound (RC-PERIOD-FIELD-1.2, RC-PERIOD-FIELD-1.3).
            let now = self.now.map(|now| {
                let day = Date::from_days((now.floor() as i64).div_euclid(86_400));
                let (year, month, _) = day.ymd();
                granularity.index(i64::from(year), i64::from(month))
            });
            let start = chosen
                .or_else(|| {
                    now.map(|now| {
                        let now = min.map_or(now, |min| now.max(min));
                        max.map_or(now, |max| now.min(max))
                    })
                })
                .or(min)
                .or(max)
                .unwrap_or_else(|| granularity.index(2000, 1));
            memory.page = page_of(start);
            memory.focus = chosen
                .filter(|chosen| page_of(*chosen) == memory.page)
                .unwrap_or_else(|| {
                    (memory.page..memory.page + 12)
                        .find(|index| allowed(*index))
                        .unwrap_or(memory.page)
                });
            memory.focus_now = true;
            memory.open = true;
            *open_changed = Some(true);
        };
        if trigger.clicked() && !disabled {
            if memory.open {
                memory.open = false;
                open_changed = Some(false);
            } else {
                open_grid(&mut memory, &mut open_changed);
            }
        }
        if trigger.has_focus() && !memory.open {
            let (open_key, clear_key) = ui.input_mut(|input| {
                (
                    input.consume_key(Modifiers::NONE, Key::ArrowDown),
                    input.consume_key(Modifiers::NONE, Key::Delete)
                        || input.consume_key(Modifiers::NONE, Key::Backspace),
                )
            });
            if open_key && !disabled {
                open_grid(&mut memory, &mut open_changed);
            }
            if clear_key && self.clearable && editable && self.value.is_some() {
                *self.value = None;
                changed = true;
            }
        }
        if memory.open && ui.input(|input| input.key_pressed(Key::Escape)) {
            memory.open = false;
            open_changed = Some(false);
            focus_trigger = true;
        }

        // The grid's popover.
        if memory.open {
            let float = Float {
                anchor: Some(crate::common::layer::on_screen(
                    ui.ctx(),
                    ui.layer_id(),
                    trigger_rect,
                )),
                placement: Placement::BOTTOM.align(PlacementAlign::Start),
                offset: 4.0,
                cross_offset: 0.0,
                flip: true,
                arrow: false,
                max_width: 640.0,
                min_width: 0.0,
                frame: popup_frame(&theme),
            };
            let mut picked = None;
            let mut moved = None;
            let page_before = memory.page;
            let ((), rect, _, _) =
                float.show(ui.ctx(), id.with("popover"), Order::Foreground, |ui| {
                    crate::overlay::describe(ui, Role::Dialog, &self.options.label);
                    // `.ui-period-field__dialog { padding: 8px }`, `.ui-period-field__picker
                    // { gap: 8px }`.
                    egui::Frame::new()
                        .inner_margin(egui::Margin::same(8))
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                            // `grid-template-columns: repeat(3, 64px); gap: 4px`.
                            let grid_width = 3.0 * 64.0 + 2.0 * 4.0;
                            ui.allocate_ui_with_layout(
                                vec2(grid_width, 28.0),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.set_width(grid_width);
                                    let page = memory.page;
                                    let previous_allowed = page > page_of(first);
                                    let next_allowed = page < page_of(last);
                                    let previous = ui.add(
                                        Button::icon(Glyph::ChevronLeft, strings::PREVIOUS)
                                            .variant(Variant::Ghost)
                                            .size(Size::Sm)
                                            .focusable_when_disabled(true)
                                            .enabled(previous_allowed),
                                    );
                                    let heading = granularity.heading(page);
                                    let text = galley(
                                        ui,
                                        heading.as_str(),
                                        theme.font(tokens.font_size_md, Weight::Strong),
                                    );
                                    let room = ui.available_width() - previous.rect.width();
                                    let (rect, response) = ui.allocate_exact_size(
                                        vec2(room.max(0.0), 28.0),
                                        Sense::hover(),
                                    );
                                    response.widget_info(|| {
                                        WidgetInfo::labeled(Role::Heading, true, &heading)
                                    });
                                    ui.painter().galley(
                                        rect.center() - text.size() / 2.0,
                                        text,
                                        theme.text(),
                                    );
                                    let next = ui.add(
                                        Button::icon(Glyph::ChevronRight, strings::NEXT)
                                            .variant(Variant::Ghost)
                                            .size(Size::Sm)
                                            .focusable_when_disabled(true)
                                            .enabled(next_allowed),
                                    );
                                    if previous.clicked() && previous_allowed {
                                        memory.page -= 12;
                                    }
                                    if next.clicked() && next_allowed {
                                        memory.page += 12;
                                    }
                                },
                            );
                            if memory.page != page_before {
                                memory.focus = (memory.page..memory.page + 12)
                                    .find(|index| allowed(*index))
                                    .unwrap_or(memory.page);
                            }
                            let (grid, _) = ui.allocate_exact_size(
                                vec2(grid_width, 4.0 * 32.0 + 3.0 * 4.0),
                                Sense::hover(),
                            );
                            let corner = rusty_theme::radius(tokens.radius_sm);
                            let cell_font = theme.control_font(Size::Md, Weight::Regular);
                            for slot in 0..12 {
                                let index = memory.page + slot;
                                if !granularity.in_years(index) {
                                    continue;
                                }
                                let rect = Rect::from_min_size(
                                    pos2(
                                        grid.left() + (slot % 3) as f32 * 68.0,
                                        grid.top() + (slot / 3) as f32 * 36.0,
                                    ),
                                    vec2(64.0, 32.0),
                                );
                                let enabled = allowed(index);
                                let sense = match (enabled, index == memory.focus) {
                                    (true, true) => Sense::click(),
                                    (true, false) => Sense::CLICK,
                                    // A chosen period beyond the bounds holds the focus, so the
                                    // keys lead back to them.
                                    (false, true) => {
                                        Sense::focusable_noninteractive() | Sense::hover()
                                    }
                                    (false, false) => Sense::hover(),
                                };
                                let response = ui.interact(rect, id.with(("period", index)), sense);
                                let selected = chosen == Some(index);
                                let name = granularity.full_name(index);
                                response.widget_info(|| {
                                    WidgetInfo::labeled(Role::ListBoxOption, enabled, &name)
                                });
                                ui.ctx().accesskit_node_builder(response.id, |node| {
                                    node.set_selected(selected);
                                });
                                if memory.focus_now && index == memory.focus {
                                    response.request_focus();
                                }
                                if response.clicked() && enabled {
                                    picked = Some(index);
                                }
                                if response.has_focus() {
                                    let step = ui.input_mut(|input| {
                                        let mut step = None;
                                        for (key, by) in [
                                            (Key::ArrowLeft, -1),
                                            (Key::ArrowRight, 1),
                                            (Key::ArrowUp, -3),
                                            (Key::ArrowDown, 3),
                                        ] {
                                            if input.consume_key(Modifiers::NONE, key) {
                                                // At a bound the focus stays; from beyond
                                                // them it moves to the nearest period.
                                                step = Some(if allowed(index + by) {
                                                    index + by
                                                } else if allowed(index) {
                                                    index
                                                } else {
                                                    index.min(last).max(first)
                                                });
                                            }
                                        }
                                        if input.consume_key(Modifiers::NONE, Key::Home) {
                                            step =
                                                Some(memory.page.max(first).min(memory.page + 11));
                                        }
                                        if input.consume_key(Modifiers::NONE, Key::End) {
                                            step =
                                                Some((memory.page + 11).min(last).max(memory.page));
                                        }
                                        step
                                    });
                                    if step.is_some() {
                                        moved = step;
                                    }
                                }
                                let painter = ui.painter();
                                if selected {
                                    painter.rect_filled(rect, corner, theme.accent());
                                } else if response.hovered() && enabled {
                                    painter.rect_filled(rect, corner, theme.hover());
                                }
                                let color = if selected {
                                    theme.on_fill()
                                } else if enabled {
                                    theme.text()
                                } else {
                                    theme.muted()
                                };
                                let text =
                                    galley(ui, granularity.short_name(index), cell_font.clone());
                                painter.galley(rect.center() - text.size() / 2.0, text, color);
                                if focus_visible(&response) && response.has_focus() {
                                    paint_focus_halo(painter, rect, corner, &theme);
                                }
                            }
                            let heading = granularity.heading(memory.page);
                            let grid_id = id.with("grid");
                            ui.ctx().accesskit_node_builder(grid_id, |node| {
                                node.set_role(Role::ListBox);
                                node.set_label(heading);
                            });
                        });
                });
            memory.focus_now = false;
            if let Some(next) = moved
                && granularity.in_years(next)
            {
                ui.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
                memory.focus = next;
                memory.page = page_of(next);
                memory.focus_now = true;
            }
            let pressed_outside = ui.input(|input| {
                input.pointer.any_pressed()
                    && input
                        .pointer
                        .interact_pos()
                        .is_some_and(|pos| !rect.contains(pos) && !trigger_rect.contains(pos))
            });
            if let Some(index) = picked {
                // A pick commits and closes; a read-only field picks nothing.
                if editable {
                    let text = granularity.write(index);
                    if self.value.as_deref() != Some(text.as_str()) {
                        *self.value = Some(text);
                        changed = true;
                    }
                }
                memory.open = false;
                open_changed = Some(false);
                focus_trigger = true;
            } else if pressed_outside && open_changed.is_none() {
                memory.open = false;
                open_changed = Some(false);
            } else if open_changed.is_none()
                && let Some(refocus) = abandoned(&trigger, &[id.with("popover")], &[trigger_id])
            {
                // The keyboard went on, or the trigger scrolled away (RC-OVERLAY-1.7).
                memory.open = false;
                open_changed = Some(false);
                focus_trigger = refocus;
            }
        }
        if focus_trigger {
            ui.memory_mut(|m| m.request_focus(trigger_id));
        }

        // Validation (RC-PERIOD-FIELD-1.1, RC-PERIOD-FIELD-1.3).
        let chosen = self
            .value
            .as_deref()
            .and_then(|text| granularity.parse(text));
        let mut issues = Vec::new();
        match (&*self.value, chosen) {
            (Some(_), None) => {
                issues
                    .push(Issue::error(strings::DATE_UNREADABLE).with_validity(Validity::BadInput));
            }
            (Some(_), Some(index)) => {
                if let Some(min) = min
                    && index < min
                {
                    issues.push(
                        Issue::error(strings::date_too_early(&granularity.full_name(min)))
                            .with_validity(Validity::RangeUnderflow),
                    );
                }
                if let Some(max) = max
                    && index > max
                {
                    issues.push(
                        Issue::error(strings::date_too_late(&granularity.full_name(max)))
                            .with_validity(Validity::RangeOverflow),
                    );
                }
            }
            (None, _) => {}
        }
        issues.extend(self.error.iter().map(Issue::error));
        let mode = crate::form::field_mode(ui, self.options.validation_mode);
        let left = trigger.lost_focus() || open_changed == Some(false);
        if crate::form::starts_showing(mode, changed, left) {
            memory.shown = true;
        }
        let (validation, actual) = crate::form::split(
            crate::form::shows(ui, mode, memory.shown),
            Validation::decide(self.options.required, self.value.is_none(), issues, false),
        );

        // Painting the trigger.
        let focused = memory.open || (focus_visible(&trigger) && trigger.has_focus());
        ui.painter().set(
            frame_shape,
            Shape::Vec(control_frame_shapes(
                trigger_rect,
                &theme,
                FrameState {
                    focused,
                    dirty: false,
                    status: validation.status,
                    read_only: self.options.read_only,
                    disabled,
                },
            )),
        );
        let color = if placeholder_shown || disabled {
            theme.muted()
        } else {
            theme.text()
        };
        let text = galley(ui, shown.as_str(), font);
        let clip = Rect::from_min_max(
            pos2(trigger_rect.left() + 9.0, trigger_rect.top()),
            pos2(trigger_rect.right() - 9.0, trigger_rect.bottom()),
        );
        ui.painter().with_clip_rect(clip).galley(
            pos2(
                trigger_rect.left() + 9.0,
                trigger_rect.center().y - text.size().y / 2.0,
            ),
            text,
            color,
        );
        ui.allocate_rect(trigger_rect, Sense::hover());
        let expanded = memory.open;
        ui.ctx().accesskit_node_builder(trigger_id, |node| {
            node.set_expanded(expanded);
        });
        let open = memory.open;
        crate::overlay::note_open(ui.ctx(), memory_id, memory.open);
        ui.data_mut(|data| data.insert_temp(memory_id, memory));
        (
            Outcome {
                response: trigger,
                changed,
                open_changed,
                open,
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
}

#[cfg(test)]
mod tests {
    use super::PeriodGranularity::{Month, Year};

    #[test]
    fn reads_and_writes_periods() {
        let march = Month.parse("2026-03");
        assert_eq!(march, Some(2026 * 12 + 2));
        assert_eq!(
            march.map(|index| Month.write(index)).as_deref(),
            Some("2026-03")
        );
        assert_eq!(
            march.map(|index| Month.full_name(index)).as_deref(),
            Some("March 2026")
        );
        assert_eq!(Month.parse("2026-13"), None);
        assert_eq!(Month.parse("2026-3"), None);
        assert_eq!(Month.parse("0000-05"), None);
        assert_eq!(Year.parse("2026"), Some(2026));
        assert_eq!(Year.write(5), "0005");
        assert_eq!(Year.parse("2026-03"), None);
        assert_eq!(
            Month.parse_bound("2026-04-20T10:00"),
            Month.parse("2026-04")
        );
        assert_eq!(Year.parse_bound("2026-04-20"), Some(2026));
        assert_eq!(Year.heading(2016), "2016 – 2027");
        assert_eq!(Year.heading(0), "1 – 11");
    }
}
