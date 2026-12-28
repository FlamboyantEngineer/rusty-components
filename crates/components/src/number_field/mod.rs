//! Number field (`specs/NUMBER-FIELD.md`): ui-components' `NumberField` with
//! `valueType="decimal"`, an exact decimal in a [`Field`], typed into a draft that becomes the
//! value on Enter, Tab or focus leaving, and stepped by the arrow keys and optional buttons.

mod decimal;
mod rules;
mod stepper;
pub(crate) mod text;

use egui::{
    EventFilter, Id, Key, Modifiers, Rect, Response, Sense, Ui, WidgetInfo,
    accesskit::{Action, Role},
    pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

pub use decimal::{Decimal, DecimalError, Rounding};
pub use rules::CommitBehavior;
pub use stepper::Stepper;

use crate::common::text_edit::{BareText, set_caret};
use crate::common::{
    access::{self, Describe as _},
    setters,
};
use crate::{
    field::{
        Density, Field, FieldReport, FrameState, Issue, LabelLayout, Validation, Validity,
        control_frame_shapes,
    },
    strings,
};
use rules::{Breach, Rules};
use stepper::StepButton;
use text::Format;

/// The most steps taken for one frame's requests of assistive technology.
const MOST_STEPS: u64 = 100;

/// The input's text and whether the reader edited it since it last showed the value, kept in
/// egui memory under the field's id so the draft lives across frames.
#[derive(Clone, Debug, Default)]
struct Draft {
    text: String,
    edited: bool,
    /// The text could not be read when Enter or leaving asked for it, and is still as it was then.
    refused: bool,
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
    /// The value the field takes when its text is read as it stands now, so a caller can judge a
    /// number while it is typed (RC-NUMBER-FIELD-2.8). An error while the text spells no decimal.
    pub typed: Result<Option<Decimal>, DecimalError>,
}

/// Reads text that spells no decimal; see [`NumberField::expression`].
type Expression<'a> = &'a dyn Fn(&str) -> Result<Decimal, String>;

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
    expression: Option<Expression<'a>>,
    increment: Option<Decimal>,
    fine_increment: Option<Decimal>,
    show_stepper: bool,
    stepper: Stepper,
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
            expression: None,
            increment: None,
            fine_increment: None,
            show_stepper: false,
            stepper: Stepper::default(),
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

    setters! {
        /// Names the field's state, which keeps the draft; the label names it by default.
        id_salt(id_salt: impl egui::AsIdSalt) = Some(egui::IdSalt::new(id_salt));
        /// The committed value (`committedValue`), which the field is dirty against. Without it the
        /// field keeps its own, starting at the value and moving on each commit.
        committed_value(committed: Option<Decimal>) => committed = Committed::Is(committed);
        /// The smallest value (`minValue`), also the origin of the step grid.
        min(min: impl Into<Decimal>) => rules.min = Some(min.into());
        /// The largest value (`maxValue`).
        max(max: impl Into<Decimal>) => rules.max = Some(max.into());
        /// The step of the arrow keys and buttons, and the grid values lie on, counted from the
        /// minimum or 0. Without one, values only keep within the bounds and the arrows add 1.
        step(step: impl Into<Decimal>) => rules.step = Some(step.into());
        /// The fraction digits the value keeps at most (`scale`); typed and stepped values round to
        /// it by the [`Rounding`].
        scale(scale: u32) => rules.scale = Some(scale);
        /// How a value with more fraction digits than the scale rounds (`roundingMode`).
        rounding(rounding: Rounding) => rules.rounding = rounding;
        /// What reading the draft does with a value outside the rules (`commitBehavior`).
        commit_behavior(behavior: CommitBehavior) => behavior = behavior;
        /// Groups the whole part by threes (`formatOptions.useGrouping`, on by default).
        grouping(grouping: bool) => format.grouping = grouping;
        /// The fraction digits shown at least, padded with zeros
        /// (`formatOptions.minimumFractionDigits`).
        min_fraction_digits(digits: u32) => format.min_fraction_digits = digits;
        /// Draws the decrement and increment buttons (`showStepper`); the arrow keys step without
        /// them.
        show_stepper(show: bool) = show;
        /// What the step buttons draw and which side steps up; minus and plus by default
        /// (RC-NUMBER-FIELD-5.4).
        stepper(stepper: Stepper) = stepper;
        /// How far one press of an arrow key or a step button moves the value, apart from the
        /// grid of [`Self::step`]: the value moves from where it is, and typed values settle as
        /// they would without it. The step buttons then say how far they go in a tooltip
        /// (RC-NUMBER-FIELD-5.1).
        increment(increment: impl Into<Decimal>) = Some(increment.into());
        /// How far one press moves the value while Shift is held (RC-NUMBER-FIELD-5.2). Without
        /// one, Shift changes nothing.
        fine_increment(increment: impl Into<Decimal>) = Some(increment.into());
        /// Reads typed text that spells no decimal, such as `2in + 3mm`, where the caller works out
        /// the number or says what is wrong (RC-NUMBER-FIELD-6). The field then shows the number, as
        /// after typing it.
        expression(read: &'a dyn Fn(&str) -> Result<Decimal, String>) = Some(read);
        /// Literal text before the number, inside the frame (`startAdornment`).
        start_adornment(text: impl Into<String>) = Some(text.into());
        /// Literal text after the number at the frame's edge, such as a unit (`endAdornment`). The
        /// field reads it as nothing: units stay the caller's.
        end_adornment(text: impl Into<String>) = Some(text.into());
        /// Text shown while the input is empty.
        placeholder(text: impl Into<String>) = Some(text.into());
        /// Help under the control.
        description(text: impl Into<String>) = Some(text.into());
        /// Help for the control, inline under it unless [`Self::help_button`] puts it in a help
        /// button's tooltip (RC-FIELD-1.7).
        help(help: impl Into<String>) => help.text = Some(help.into());
        /// Shows the help from a help button after the control; off by default (RC-FIELD-1.7).
        help_button(show: bool) => help.button = show;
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

    setters! {
        /// Requires a value: an empty field reports `valueRequired`.
        required(required: bool) = required;
        /// Keeps the value readable and selectable but refuses edits and steps.
        read_only(read_only: bool) = read_only;
        /// Disables the field: dimmed, unfocusable, refusing edits and steps. The draft is kept.
        enabled(enabled: bool) = enabled;
        /// The control size.
        size(size: Size) = size;
        /// Where the label sits.
        label_layout(layout: LabelLayout) => layout = layout;
        /// How much room the field keeps for its message.
        density(density: Density) = density;
        /// The field's width; 280 by default, as ui-components' `.ui-field`.
        width(width: f32) = crate::layout::bound(width);
    }

    /// Draws the field.
    pub fn show(mut self, ui: &mut Ui) -> NumberFieldResponse {
        self.read_only |= crate::form::read_only(ui);
        let mut field = Field::new(self.label.clone())
            .enabled(self.enabled)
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
            .unwrap_or_else(|| crate::common::memory::own_salt(ui, &self.label));
        field
            .show(ui, salt, |ui, context| {
                let (out, actual) = self.control(ui, context.id, context.control_id);
                let report = FieldReport::of(
                    context.control_id,
                    out.validation.clone(),
                    self.read_only,
                    actual,
                );
                (out, report)
            })
            .inner
    }

    /// The number that `text` spells, by itself or as the caller's expression, and what the caller
    /// says is wrong with it.
    fn read(&self, text: &str) -> (Result<Option<Decimal>, DecimalError>, Option<String>) {
        match (text::read(text), self.expression) {
            (Err(error), Some(read)) => match read(text) {
                Ok(value) => (Ok(Some(value)), None),
                Err(problem) => (Err(error), Some(problem)),
            },
            (parsed, _) => (parsed, None),
        }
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
            && crate::common::press::pressed_on(
                ui.ctx(),
                ui.layer_id(),
                &[decrement_rect, increment_rect],
            ) == Some(true);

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
        // `.ui-number-field[data-disabled] .ui-number-field__group { color: var(--ref-muted) }`.
        let text_color = if ui.is_enabled() {
            theme.text()
        } else {
            theme.muted()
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
        let fine_held = ui.input(|input| input.modifiers.shift);
        let increment = self.fine_increment.filter(|_| fine_held).or(self.increment);

        // A slot for the frame under the input and buttons, filled once this frame's state is
        // known.
        let frame_slot = ui.painter().add(egui::Shape::Noop);
        adornment(ui, &start, true);
        let own_units = self.is_typing_expression(&draft);
        if !own_units {
            adornment(ui, &end, false);
        }

        // `.ui-number-field__input { padding: 0 8px }`, the text centred in the frame.
        let text_rect = Rect::from_center_size(
            input_rect.center(),
            vec2((input_rect.width() - 16.0).max(0.0), group.height()),
        );
        let before = draft.text.clone();
        // Shown read-only, the text offers assistive technology no edit (RC-NUMBER-FIELD-4.4).
        let look = BareText {
            color: Some(text_color),
            placeholder: self.placeholder.as_deref(),
            keys: Some(EventFilter {
                horizontal_arrows: true,
                vertical_arrows: true,
                escape: true,
                tab: false,
            }),
            enabled: editable || self.read_only && ui.is_enabled(),
            locked: self.read_only,
            min_size: text_rect.size(),
            align: Some(egui::Align2::LEFT_CENTER),
            frame: Some(group),
            ..BareText::new(control_id, &font, text_rect.width())
        };
        // In a child of its own: the field's cursor stays under the frame.
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(text_rect));
        let mut response = look.show(&mut child, &mut draft.text).response.response;
        let (parsed, problem) = if draft.edited || draft.text != before {
            self.read(&draft.text)
        } else {
            (Ok(*self.value), None)
        };
        if draft.text != before {
            draft.edited = true;
            draft.refused = false;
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
        draft.refused |= parsed.is_err() && [enter, submit, left].contains(&true);
        if enter {
            crate::form::request_submit(ui);
        }

        // Assistive technology sets a number, or steps, with or without focus
        // (RC-NUMBER-FIELD-2.7).
        let asked = if editable {
            access::asked_steps(&response)
        } else {
            0
        };
        if editable
            && let Some(number) = access::asked_number(&response)
            && let Ok(number) = number.to_string().parse::<Decimal>()
        {
            changed |= self.settle_draft(&mut draft, Some(number));
            commit(*self.value, &mut draft, &mut out_committed);
        }

        // Steps the decimal the input shows, or the value while its text spells none.
        let shown = parsed.unwrap_or(*self.value);
        let (rules, format) = (self.rules, self.format);
        // Where no step is left the draft and its issue stay (RC-NUMBER-FIELD-3.5).
        let mut step = |up: bool, draft: &mut Draft, value: &mut Option<Decimal>| {
            let from = if draft.edited { shown } else { *value };
            let next = Some(rules.move_from(from, up, increment)?);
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
        let asked = (0..asked.unsigned_abs().min(MOST_STEPS)).map(|_| asked > 0);
        let stepped = step_key
            .into_iter()
            .chain(asked)
            .map_while(|up| step(up, &mut draft, self.value))
            .last();
        if let Some(next) = stepped {
            commit(Some(next), &mut draft, &mut out_committed);
        }
        if self.show_stepper {
            let start_up = self.stepper.start_steps_up();
            for (rect, up, at_start) in [
                (decrement_rect, start_up, true),
                (increment_rect, !start_up, false),
            ] {
                let name = self.stepper.name(&self.label, up);
                let active = editable && rules.move_from(shown, up, increment).is_some();
                // Out of the tab order, as a spinbutton's buttons are.
                let sense = crate::common::mark_sense(active);
                let button = ui.interact(rect, id.with(("step", up)), sense);
                button.describe(&|| WidgetInfo::labeled(Role::Button, active, &name));
                let look = StepButton {
                    glyph: self.stepper.glyph(up),
                    at_start,
                    active,
                    size: self.size,
                };
                look.paint(ui, &theme, &button, rect);
                let button = match self.increment.filter(|_| active) {
                    Some(by) => {
                        let unit = end.as_deref().unwrap_or_default();
                        let hint = stepper::hint(&name, up, by, self.fine_increment, unit, format);
                        crate::tooltip::tooltip(button, hint)
                    }
                    None => button,
                };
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
        let told = if draft.edited { shown } else { *self.value };
        access::accesskit_node(ui.ctx(), control_id, &mut |node| {
            node.set_role(Role::SpinButton);
            describe_number(node, told, &rules, editable);
        });
        let committed = committed_of(&draft);
        let dirty = editable && *self.value != committed;
        let typed = self.typed(&draft, parsed);

        let focused = ui.memory(|memory| memory.has_focus(control_id));
        // The form around the field says when its validation shows (RC-FORM-1.4).
        let shown = crate::field_value::validation_shown(ui, id, None, changed, focused);
        let (validation, actual) =
            crate::form::split(shown, self.validate(&draft, parsed, problem, focused));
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
        // The unit goes or comes back in the next frame.
        if self.is_typing_expression(&draft) != own_units {
            ui.ctx().request_repaint();
        }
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
            typed,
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

    /// What the value becomes when the draft is read as it stands.
    fn typed(
        &self,
        draft: &Draft,
        parsed: Result<Option<Decimal>, DecimalError>,
    ) -> Result<Option<Decimal>, DecimalError> {
        if !draft.edited {
            return Ok(*self.value);
        }
        parsed.map(|typed| typed.map(|value| self.rules.settle(value, self.behavior)))
    }

    /// Whether the text is an expression that says its own units, so that the field's unit makes
    /// place (RC-NUMBER-FIELD-6.3).
    fn is_typing_expression(&self, draft: &Draft) -> bool {
        self.expression.is_some() && draft.edited
    }

    /// The draft's issue, then the value's breach of the rules, then the caller's issues
    /// (RC-NUMBER-FIELD-3.4).
    fn validate(
        &self,
        draft: &Draft,
        parsed: Result<Option<Decimal>, DecimalError>,
        problem: Option<String>,
        focused: bool,
    ) -> Validation {
        let mut issues = Vec::new();
        let breach = self.rules.check(*self.value);
        // An unfinished expression is not wrong yet (RC-NUMBER-FIELD-6.2).
        let unfinished = self.is_typing_expression(draft) && focused && !draft.refused;
        if parsed.is_err() && !unfinished && breach != Some(Breach::NoValues) {
            let problem = problem.unwrap_or_else(|| strings::DECIMAL_UNREADABLE.to_owned());
            issues.push(Issue::error(problem).with_validity(Validity::BadInput));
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

/// The number, bounds and step assistive technology reads beside the text, which stays exact, and
/// the steps it may ask for (RC-NUMBER-FIELD-2.7).
fn describe_number(
    node: &mut egui::accesskit::Node,
    value: Option<Decimal>,
    rules: &Rules,
    editable: bool,
) {
    let told = |value: Decimal| Some(value.to_f64()).filter(|n| n.is_finite());
    if let Some(value) = value.and_then(told) {
        node.set_numeric_value(value);
    }
    if let Some(min) = rules.min.and_then(told) {
        node.set_min_numeric_value(min);
    }
    if let Some(max) = rules.max.and_then(told) {
        node.set_max_numeric_value(max);
    }
    if let Some(step) = rules.step.and_then(told) {
        node.set_numeric_value_step(step);
    }
    if editable {
        node.add_action(Action::Increment);
        node.add_action(Action::Decrement);
    }
}

/// Puts the caret after `text`, which the field wrote in place of what was typed, as a browser
/// does when an input's value is set (RC-NUMBER-FIELD-2.6).
fn caret_to_end(ui: &Ui, control_id: Id, text: &str) {
    set_caret(ui, control_id, text.chars().count());
}
