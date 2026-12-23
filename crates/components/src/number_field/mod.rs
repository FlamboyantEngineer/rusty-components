//! Number field (`specs/NUMBER-FIELD.md`): ui-components' `NumberField` with
//! `valueType="decimal"`, an exact decimal in a [`Field`], typed into a draft that becomes the
//! value on Enter, Tab or focus leaving, and stepped by the arrow keys and optional buttons.

mod decimal;
mod rules;
mod text;

use egui::{
    CursorIcon, EventFilter, Id, Key, Modifiers, Rect, Response, Sense, Stroke, TextEdit, Ui, Vec2,
    WidgetInfo, pos2,
    text::{CCursor, CCursorRange},
    text_edit::TextEditState,
    vec2,
};
use rusty_theme::{Size, Theme, Weight};

pub use decimal::{Decimal, DecimalError, Rounding};
pub use rules::CommitBehavior;

use crate::{
    Glyph,
    field::{
        Density, Field, FieldReport, FrameState, Issue, LabelLayout, Validation, Validity,
        control_frame_shapes,
    },
    strings,
};
use rules::{Breach, Rules};
use text::Format;

/// The input's text and whether the reader edited it since it last showed the value, kept in
/// egui memory under the field's id so the draft lives across frames.
#[derive(Clone, Debug, Default)]
struct Draft {
    text: String,
    edited: bool,
    /// The input had focus as the last frame ended.
    focused: bool,
    /// The value and text the draft last showed; another value replaces the draft.
    shown: Option<(Option<Decimal>, String)>,
    /// The committed value while the caller passes none (RC-NUMBER-FIELD-4.3).
    own_committed: Committed,
}

/// A committed value, given or kept.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Committed {
    /// The field keeps its own, starting at the value.
    #[default]
    Own,
    /// This one.
    Is(Option<Decimal>),
}

/// What [`NumberField::show`] returns.
#[derive(Debug)]
pub struct NumberFieldResponse {
    /// The input's response. `changed()` when the value changed this frame (`onChange`).
    pub response: Response,
    /// The field committed its value this frame (`onCommit`): Enter, a step or focus leaving
    /// the field, when the value differs from the committed value.
    pub committed: bool,
    /// Enter was pressed in the input on readable text, which a form reads as its implicit
    /// submission (RC-NUMBER-FIELD-2.1). The field has read the draft first.
    pub entered: bool,
    /// The field's validation: the draft's, the rules' and the caller's issues.
    pub validation: Validation,
    /// The value differs from the committed value.
    pub dirty: bool,
}

/// A field for an exact decimal, never a float: `9007199254740993` and `0.1 + 0.2` stay exact
/// (RC-NUMBER-FIELD-1). It holds `&mut Option<Decimal>`, `None` while empty.
///
/// The text being typed stays apart from the value until Enter, Tab or focus leaving reads it;
/// partial text such as `-` or `1.` stays in the input and reports `decimalUnreadable` meanwhile
/// (RC-NUMBER-FIELD-2). A value outside the bounds, step or scale snaps onto them when read, or
/// with [`CommitBehavior::Validate`] stays and reports (RC-NUMBER-FIELD-3).
///
/// A press elsewhere reads the draft as well, so a button drawn before the field acts on the
/// number typed. A release that reaches the same frame as its press comes too early for that:
/// read the values after drawing the fields where it matters.
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// use rusty_components::{Decimal, NumberField};
/// let mut value = Some(Decimal::from(250));
/// let edit = NumberField::new("Level", &mut value)
///     .min(10).max(6000).step(10)
///     .end_adornment("mV")
///     .show_stepper(true)
///     .show(ui);
/// if edit.committed {
///     // The reader pressed Enter, stepped or left the field with a new value.
/// }
/// # });
/// ```
#[must_use = "draw it with `.show(ui)`"]
pub struct NumberField<'a> {
    value: &'a mut Option<Decimal>,
    label: String,
    id_salt: Option<egui::IdSalt>,
    committed: Committed,
    rules: Rules,
    behavior: CommitBehavior,
    format: Format,
    show_stepper: bool,
    start_adornment: Option<String>,
    end_adornment: Option<String>,
    placeholder: Option<String>,
    description: Option<String>,
    help: crate::FieldHelp,
    issues: Vec<Issue>,
    required: bool,
    read_only: bool,
    enabled: bool,
    size: Size,
    layout: LabelLayout,
    density: Density,
    width: Option<f32>,
}

impl<'a> NumberField<'a> {
    /// A field named `label` holding `value`.
    pub fn new(label: impl Into<String>, value: &'a mut Option<Decimal>) -> Self {
        Self {
            value,
            label: label.into(),
            id_salt: None,
            committed: Committed::Own,
            rules: Rules::default(),
            behavior: CommitBehavior::default(),
            format: Format::default(),
            show_stepper: false,
            start_adornment: None,
            end_adornment: None,
            placeholder: None,
            description: None,
            help: crate::FieldHelp::default(),
            issues: Vec::new(),
            required: false,
            read_only: false,
            enabled: true,
            size: Size::default(),
            layout: LabelLayout::default(),
            density: Density::default(),
            width: None,
        }
    }

    /// Names the field's state, which keeps the draft; the label names it by default.
    pub fn id_salt(mut self, id_salt: impl egui::AsIdSalt) -> Self {
        self.id_salt = Some(egui::IdSalt::new(id_salt));
        self
    }

    /// The committed value (`committedValue`), which the field is dirty against. Without it the
    /// field keeps its own, starting at the value and moving on each commit.
    pub fn committed_value(mut self, committed: Option<Decimal>) -> Self {
        self.committed = Committed::Is(committed);
        self
    }

    /// The smallest value (`minValue`), also the origin of the step grid.
    pub fn min(mut self, min: impl Into<Decimal>) -> Self {
        self.rules.min = Some(min.into());
        self
    }

    /// The largest value (`maxValue`).
    pub fn max(mut self, max: impl Into<Decimal>) -> Self {
        self.rules.max = Some(max.into());
        self
    }

    /// The step of the arrow keys and buttons, and the grid values lie on, counted from the
    /// minimum or 0. Without one, values only keep within the bounds and the arrows add 1.
    pub fn step(mut self, step: impl Into<Decimal>) -> Self {
        self.rules.step = Some(step.into());
        self
    }

    /// The fraction digits the value keeps at most (`scale`); typed and stepped values round to
    /// it by the [`Rounding`].
    pub fn scale(mut self, scale: u32) -> Self {
        self.rules.scale = Some(scale);
        self
    }

    /// How a value with more fraction digits than the scale rounds (`roundingMode`).
    pub fn rounding(mut self, rounding: Rounding) -> Self {
        self.rules.rounding = rounding;
        self
    }

    /// What reading the draft does with a value outside the rules (`commitBehavior`).
    pub fn commit_behavior(mut self, behavior: CommitBehavior) -> Self {
        self.behavior = behavior;
        self
    }

    /// Groups the whole part by threes (`formatOptions.useGrouping`, on by default).
    pub fn grouping(mut self, grouping: bool) -> Self {
        self.format.grouping = grouping;
        self
    }

    /// The fraction digits shown at least, padded with zeros
    /// (`formatOptions.minimumFractionDigits`).
    pub fn min_fraction_digits(mut self, digits: u32) -> Self {
        self.format.min_fraction_digits = digits;
        self
    }

    /// Draws the decrement and increment buttons (`showStepper`); the arrow keys step without
    /// them.
    pub fn show_stepper(mut self, show: bool) -> Self {
        self.show_stepper = show;
        self
    }

    /// Literal text before the number, inside the frame (`startAdornment`).
    pub fn start_adornment(mut self, text: impl Into<String>) -> Self {
        self.start_adornment = Some(text.into());
        self
    }

    /// Literal text after the number at the frame's edge, such as a unit (`endAdornment`). The
    /// field reads it as nothing: units stay the caller's.
    pub fn end_adornment(mut self, text: impl Into<String>) -> Self {
        self.end_adornment = Some(text.into());
        self
    }

    /// Text shown while the input is empty.
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        self.placeholder = Some(text.into());
        self
    }

    /// Help under the control.
    pub fn description(mut self, text: impl Into<String>) -> Self {
        self.description = Some(text.into());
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

    /// An issue of the caller's (its `validate` or an external error), shown after the field's
    /// own; an error makes the field invalid.
    pub fn issue(mut self, issue: Issue) -> Self {
        self.issues.push(issue);
        self
    }

    /// An error of the caller's, when there is one.
    pub fn error(self, message: Option<&str>) -> Self {
        match message {
            Some(message) => self.issue(Issue::error(message).with_validity(Validity::CustomError)),
            None => self,
        }
    }

    /// Requires a value: an empty field reports `valueRequired`.
    pub fn required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    /// Keeps the value readable and selectable but refuses edits and steps.
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// Disables the field: dimmed, unfocusable, refusing edits and steps. The draft is kept.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// The control size.
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// Where the label sits.
    pub fn label_layout(mut self, layout: LabelLayout) -> Self {
        self.layout = layout;
        self
    }

    /// How much room the field keeps for its message.
    pub fn density(mut self, density: Density) -> Self {
        self.density = density;
        self
    }

    /// The field's width; 280 by default, as ui-components' `.ui-field`.
    pub fn width(mut self, width: f32) -> Self {
        self.width = crate::layout::bound(width);
        self
    }

    /// Draws the field.
    pub fn show(self, ui: &mut Ui) -> NumberFieldResponse {
        let enabled = self.enabled && ui.is_enabled();
        ui.add_enabled_ui(enabled, |ui| self.show_enabled(ui)).inner
    }

    fn show_enabled(mut self, ui: &mut Ui) -> NumberFieldResponse {
        let mut field = Field::new(self.label.clone())
            .label_layout(self.layout)
            .required(self.required)
            .size(self.size)
            .density(self.density);
        if let Some(description) = self.description.take() {
            field = field.description(description);
        }
        field = field.with_help(&self.help);
        if let Some(width) = self.width {
            field = field.width(width);
        }
        let salt = self
            .id_salt
            .unwrap_or_else(|| egui::IdSalt::new(&self.label));
        field
            .show(ui, salt, |ui, context| {
                let (out, actual) = self.control(ui, context.id, context.control_id);
                let report = FieldReport {
                    validation: out.validation.clone(),
                    note: None,
                    control_id: Some(context.control_id),
                    read_only: self.read_only,
                    actual,
                    focus_id: None,
                };
                (out, report)
            })
            .inner
    }

    fn write(&self, value: Option<Decimal>) -> String {
        value
            .map(|value| text::write(value, self.format))
            .unwrap_or_default()
    }

    /// The input between its adornments and step buttons, with the typing, committing and
    /// stepping of the draft; and the validation its value has while its form still hides it.
    fn control(
        &mut self,
        ui: &mut Ui,
        id: Id,
        control_id: Id,
    ) -> (NumberFieldResponse, Option<Validation>) {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let editable = ui.is_enabled() && !self.read_only;
        let draft_id = id.with("draft");
        let mut draft: Draft = crate::form::kept(ui, draft_id).unwrap_or_default();
        let given = self.committed;
        // A value that changed while no edit was under way (another record, a late load) is the
        // committed one from then on (RC-NUMBER-FIELD-4.3).
        let idle = !draft.focused && !ui.memory(|memory| memory.has_focus(control_id));
        if idle || draft.own_committed == Committed::Own {
            draft.own_committed = Committed::Is(*self.value);
        }
        let committed_of = |draft: &Draft| match (given, draft.own_committed) {
            (Committed::Is(value), _) | (Committed::Own, Committed::Is(value)) => value,
            (Committed::Own, Committed::Own) => None,
        };
        let committed = committed_of(&draft);
        self.follow_value(ui, control_id, &mut draft);

        let height = self.size.control_height(tokens);
        let (group, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        // Square buttons inside the frame (`width: calc(var(--ref-control-height) - 2px)`).
        let button = height - 2.0;
        let inner = group.shrink(1.0);
        let decrement_rect = Rect::from_min_size(inner.min, vec2(button, inner.height()));
        let increment_rect = Rect::from_min_size(
            pos2(inner.max.x - button, inner.min.y),
            vec2(button, inner.height()),
        );
        let mut input_rect = inner;
        if self.show_stepper {
            input_rect.min.x = decrement_rect.max.x + 1.0;
            input_rect.max.x = increment_rect.min.x - 1.0;
        }

        // A press on a step button keeps focus in the input (RC-NUMBER-FIELD-2.5).
        crate::common::typing::settle_typing(ui.ctx(), control_id);
        let focused_before = ui.memory(|memory| memory.has_focus(control_id));
        let press_on_stepper = self.show_stepper
            && ui.input(|input| {
                input.pointer.any_pressed()
                    && input.pointer.interact_pos().is_some_and(|pos| {
                        decrement_rect.contains(pos) || increment_rect.contains(pos)
                    })
            });

        let FieldKeys {
            enter,
            submit,
            escape,
            step_key,
        } = if focused_before && editable {
            FieldKeys::take(ui, draft.edited)
        } else {
            FieldKeys::default()
        };

        // The adornments, in the number's type (`margin-inline: 8px`).
        let font = theme.control_font(self.size, Weight::Regular);
        let text_color = if ui.is_enabled() {
            theme.text()
        } else {
            theme.disabled(theme.text())
        };
        let mut adornment = |ui: &mut Ui, text: &Option<String>, start: bool| {
            let Some(text) = text else { return };
            let galley = crate::common::galley(ui, text.as_str(), font.clone());
            let width = galley.size().x + 8.0;
            let rect = if start {
                let rect = Rect::from_min_size(input_rect.min, vec2(width, input_rect.height()));
                input_rect.min.x = rect.max.x;
                rect
            } else {
                let rect = Rect::from_min_max(
                    pos2(input_rect.max.x - width, input_rect.min.y),
                    input_rect.max,
                );
                input_rect.max.x = rect.min.x;
                rect
            };
            let x = if start { rect.min.x + 8.0 } else { rect.min.x };
            let pos = pos2(x, rect.center().y - galley.size().y / 2.0);
            ui.painter().galley(pos, galley, text_color);
        };
        let (start, end) = (self.start_adornment.take(), self.end_adornment.take());

        // A slot for the frame under the input and buttons, filled once this frame's state is
        // known.
        let frame_slot = ui.painter().add(egui::Shape::Noop);
        adornment(ui, &start, true);
        adornment(ui, &end, false);

        // `.ui-number-field__input { padding: 0 8px }`, the text centred on the frame's line.
        let row_height = crate::common::edit_line(ui, &font);
        let text_rect = Rect::from_center_size(
            input_rect.center(),
            vec2((input_rect.width() - 16.0).max(0.0), row_height),
        );
        let before = draft.text.clone();
        crate::common::typing::before_edit(ui, control_id, &draft.text);
        // Shown read-only, the text offers assistive technology no edit (RC-NUMBER-FIELD-4.4).
        let mut shown_text = before.as_str();
        let mut edit = if self.read_only {
            TextEdit::singleline(&mut shown_text)
        } else {
            TextEdit::singleline(&mut draft.text)
        };
        edit = edit
            .id(control_id)
            .font(font.clone())
            .text_color(text_color)
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .desired_width(text_rect.width())
            .return_key(None)
            .interactive(editable || self.read_only && ui.is_enabled())
            .event_filter(EventFilter {
                horizontal_arrows: true,
                vertical_arrows: true,
                escape: true,
                tab: false,
            });
        if let Some(placeholder) = &self.placeholder {
            edit = edit.hint_text(crate::common::placeholder(
                ui,
                placeholder,
                &font,
                theme.muted(),
            ));
        }
        let mut response = ui.put(text_rect, edit);
        crate::common::reveal_focus_at(&response, group);
        if self.read_only {
            response = crate::input_group::unchanged(response);
        }
        let parsed = if draft.edited || draft.text != before {
            text::read(&draft.text)
        } else {
            Ok(*self.value)
        };
        if draft.text != before {
            draft.edited = true;
        }
        let typed_text = draft.text.clone();
        if press_on_stepper && focused_before {
            ui.memory_mut(|memory| memory.request_focus(control_id));
        }
        crate::common::leave_on_press(&response, group);

        let mut out_committed = false;
        let mut changed = false;
        // `commit()`: reports a value that differs from the committed value, and keeps it as the
        // committed value unless the caller passes one (RC-NUMBER-FIELD-4.3).
        let commit = |value: Option<Decimal>, draft: &mut Draft, committed_now: &mut bool| {
            if value != committed {
                *committed_now = true;
                draft.own_committed = Committed::Is(value);
            }
        };

        // Escape puts the value's text back and keeps focus (RC-NUMBER-FIELD-2.3).
        if escape {
            draft.text = self.write(*self.value);
            draft.edited = false;
        }

        // Reads the draft: Enter commits, focus leaving commits (RC-NUMBER-FIELD-2.1).
        // egui reports a lost focus for two frames; the second may show another value. A text
        // assistive technology sets has no focus to leave later: it is read at once.
        let set = draft.text != before && !response.has_focus();
        let left = (set || draft.focused && response.lost_focus()) && editable;
        if (enter || submit || left)
            && let Ok(typed) = parsed
        {
            if draft.edited {
                changed |= self.settle_draft(&mut draft, typed);
            }
            commit(*self.value, &mut draft, &mut out_committed);
        }
        if enter {
            crate::form::request_submit(ui);
        }

        // Steps the decimal the input shows, or the value while its text spells none.
        let shown = parsed.unwrap_or(*self.value);
        let (rules, format) = (self.rules, self.format);
        // Where no step is left the draft and its issue stay (RC-NUMBER-FIELD-3.5).
        let mut step = |up: bool, draft: &mut Draft, value: &mut Option<Decimal>| {
            let next = Some(rules.step_from(shown, up)?);
            if next != *value {
                *value = next;
                changed = true;
            }
            draft.text = next
                .map(|next| text::write(next, format))
                .unwrap_or_default();
            draft.edited = false;
            next
        };
        if let Some(up) = step_key
            && let Some(next) = step(up, &mut draft, self.value)
        {
            commit(Some(next), &mut draft, &mut out_committed);
        }
        if self.show_stepper {
            for (rect, up) in [(decrement_rect, false), (increment_rect, true)] {
                let name = if up {
                    strings::number_increase(&self.label)
                } else {
                    strings::number_decrease(&self.label)
                };
                let active = editable && rules.step_from(shown, up).is_some();
                // Out of the tab order, as a spinbutton's buttons are.
                let sense = if active { Sense::CLICK } else { Sense::hover() };
                let button = ui.interact(rect, id.with(("step", up)), sense);
                button.widget_info(|| WidgetInfo::labeled(egui::Role::Button, active, &name));
                paint_stepper(ui, &theme, &button, rect, up, active, self.size);
                if button.clicked() {
                    if let Some(next) = step(up, &mut draft, self.value) {
                        commit(Some(next), &mut draft, &mut out_committed);
                    }
                    ui.memory_mut(|memory| memory.request_focus(control_id));
                }
            }
        }

        if draft.text != typed_text {
            caret_to_end(ui, control_id, &draft.text);
        }
        let committed = committed_of(&draft);
        let dirty = editable && *self.value != committed;

        let focused = ui.memory(|memory| memory.has_focus(control_id));
        // The form around the field says when its validation shows (RC-FORM-1.4).
        let shown = crate::field_value::validation_shown(ui, id, None, changed, focused);
        let (validation, actual) = crate::form::split(shown, self.validate(&draft, parsed));
        let frame = control_frame_shapes(
            group,
            &theme,
            FrameState {
                focused,
                dirty,
                status: validation.status,
                read_only: self.read_only,
                disabled: !ui.is_enabled(),
            },
        );
        ui.painter().set(frame_slot, egui::Shape::Vec(frame));
        draft.shown = Some((*self.value, self.write(*self.value)));
        draft.focused = focused;
        // Nothing to come back to: the field would start the same (RC-FIELD-6.6).
        let settled =
            !draft.edited && !focused && draft.own_committed == Committed::Is(*self.value);
        crate::common::memory::keep_settled(ui.ctx(), draft_id, draft, settled);
        if changed {
            response.mark_changed();
        }
        let out = NumberFieldResponse {
            response,
            committed: out_committed,
            entered: enter && parsed.is_ok(),
            validation,
            dirty,
        };
        (out, actual)
    }

    /// A value set from outside the input replaces the text (RC-NUMBER-FIELD-2.4).
    fn follow_value(&self, ui: &Ui, control_id: Id, draft: &mut Draft) {
        let formatted = self.write(*self.value);
        if draft.shown.as_ref() != Some(&(*self.value, formatted.clone())) {
            if draft.text != formatted {
                caret_to_end(ui, control_id, &formatted);
            }
            draft.text.clone_from(&formatted);
            draft.edited = false;
            draft.shown = Some((*self.value, formatted));
        }
    }

    /// Takes the typed value, settled by the rules, and writes it back: says whether the value
    /// changed.
    fn settle_draft(&mut self, draft: &mut Draft, typed: Option<Decimal>) -> bool {
        let next = typed.map(|value| self.rules.settle(value, self.behavior));
        let changed = next != *self.value;
        *self.value = next;
        draft.text = self.write(next);
        draft.edited = false;
        changed
    }

    /// The draft's issue, then the value's breach of the rules, then the caller's issues
    /// (RC-NUMBER-FIELD-3.4).
    fn validate(&self, draft: &Draft, parsed: Result<Option<Decimal>, DecimalError>) -> Validation {
        let mut issues = Vec::new();
        let breach = self.rules.check(*self.value);
        if parsed.is_err() && breach != Some(Breach::NoValues) {
            issues
                .push(Issue::error(strings::DECIMAL_UNREADABLE).with_validity(Validity::BadInput));
        } else if let Some(breach) = breach {
            let bound = |value: Decimal| text::write(value, self.format);
            issues.push(match breach {
                Breach::NoValues => {
                    Issue::error(strings::DECIMAL_NO_VALUES).with_validity(Validity::CustomError)
                }
                Breach::Below(min) => Issue::error(strings::range_underflow(&bound(min)))
                    .with_validity(Validity::RangeUnderflow),
                Breach::Above(max) => Issue::error(strings::range_overflow(&bound(max)))
                    .with_validity(Validity::RangeOverflow),
                Breach::OffStep(step) => Issue::error(strings::step_mismatch(&bound(step)))
                    .with_validity(Validity::StepMismatch),
            });
        }
        issues.extend(self.issues.iter().cloned());
        let empty = self.value.is_none() && draft.text.trim().is_empty();
        Validation::decide(self.required, empty, issues, false)
    }
}

/// The keys the field takes before the input sees them.
#[derive(Default)]
struct FieldKeys {
    enter: bool,
    submit: bool,
    escape: bool,
    /// Arrow Up (`true`) or Arrow Down.
    step_key: Option<bool>,
}

impl FieldKeys {
    fn take(ui: &Ui, edited: bool) -> Self {
        ui.input_mut(|input| {
            let enter = input.consume_key(Modifiers::NONE, Key::Enter);
            Self {
                enter,
                // Control+Enter submits what holds the field: read the draft first, and leave
                // the key to the submit (RC-NUMBER-FIELD-2.1).
                submit: input.modifiers.command && input.key_pressed(Key::Enter),
                // With no draft to put back, the key goes on to what holds the field.
                escape: edited && input.consume_key(Modifiers::NONE, Key::Escape),
                step_key: if input.consume_key(Modifiers::NONE, Key::ArrowUp) {
                    Some(true)
                } else if input.consume_key(Modifiers::NONE, Key::ArrowDown) {
                    Some(false)
                } else {
                    None
                },
            }
        })
    }
}

/// Puts the caret after `text`, which the field wrote in place of what was typed, as a browser
/// does when an input's value is set (RC-NUMBER-FIELD-2.6).
fn caret_to_end(ui: &Ui, control_id: Id, text: &str) {
    let mut state = TextEditState::load(ui.ctx(), control_id).unwrap_or_default();
    let end = CCursor::new(text.chars().count());
    state.cursor.set_char_range(Some(CCursorRange::one(end)));
    state.store(ui.ctx(), control_id);
}

/// A step button: the surface fill, a border toward the input, hover and press fills, and the
/// plus or minus glyph at the field's icon size (`labs/reference/number-field.css`).
fn paint_stepper(
    ui: &Ui,
    theme: &Theme,
    response: &Response,
    rect: Rect,
    up: bool,
    active: bool,
    size: Size,
) {
    let painter = ui.painter();
    let fill = if response.is_pointer_button_down_on() {
        theme.pressed()
    } else if response.hovered() && active {
        theme.hover()
    } else {
        theme.surface()
    };
    let fill = if ui.is_enabled() {
        fill
    } else {
        theme.disabled(fill)
    };
    let corner = rusty_theme::radius(theme.tokens.radius - 1.0);
    let rounding = if up {
        egui::CornerRadius {
            nw: 0,
            sw: 0,
            ..corner
        }
    } else {
        egui::CornerRadius {
            ne: 0,
            se: 0,
            ..corner
        }
    };
    painter.rect_filled(rect, rounding, fill);
    // `border-inline-start/end: 1px solid var(--ref-border)`.
    let x = if up {
        rect.min.x - 0.5
    } else {
        rect.max.x + 0.5
    };
    painter.line_segment(
        [pos2(x, rect.min.y), pos2(x, rect.max.y)],
        Stroke::new(1.0, theme.border()),
    );
    // `--ref-number-field-icon`: sm for xs and sm fields, md for md, lg for lg.
    let icon = match size {
        Size::Xs | Size::Sm => theme.tokens.icon_size_sm,
        Size::Md => theme.tokens.icon_size_md,
        Size::Lg => theme.tokens.icon_size_lg,
    };
    let color = if active { theme.text() } else { theme.muted() };
    let color = if ui.is_enabled() {
        color
    } else {
        theme.disabled(color)
    };
    let glyph = if up { Glyph::Plus } else { Glyph::Minus };
    glyph.paint(
        painter,
        Rect::from_center_size(rect.center(), Vec2::splat(icon)),
        color,
    );
    if active && response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
}
