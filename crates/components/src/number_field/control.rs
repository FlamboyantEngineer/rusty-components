//! The control of a number field: its input and step buttons, the draft typed into it, and its
//! validation, all on the decimal the field shows.

use egui::{
    EventFilter, Id, Key, Modifiers, Rect, Response, Sense, Ui, WidgetInfo,
    accesskit::{Action, Role},
    pos2, vec2,
};
use rusty_theme::{Theme, Weight};

use super::decimal::{Decimal, DecimalError};
use super::expression::{NumberReader, read_number_expression};
use super::rules::{Breach, CommitBehavior, Rules};
use super::stepper::{self, StepButton, Stepper};
use super::text::{self, Format};
use super::unit::NumberUnit;
use crate::common::access::{self, Describe as _};
use crate::common::text_edit::{BareText, set_caret};
use crate::{
    field::{FrameState, Issue, Validation, Validity, set_control_frame},
    field_value::{FieldOptions, Saved},
    strings,
};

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
    own_committed: Option<Saved<Option<Decimal>>>,
    /// The value before the edit that is under way in a live field, which Escape puts back.
    before: Option<Saved<Option<Decimal>>>,
}

/// Reads text that spells no decimal; see [`super::NumberField::expression`].
type Expression<'a> = &'a dyn Fn(&str) -> Result<Decimal, String>;

/// How a field reads text that spells no decimal by itself.
#[derive(Clone, Copy)]
pub(super) enum Reader<'a> {
    /// By the caller's function.
    Caller(Expression<'a>),
    /// As a calculation with these units (RC-NUMBER-FIELD-9).
    Units(&'a [NumberUnit<'a>]),
}

/// What an emptied field stands for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum EmptyText {
    /// No value.
    None,
    /// This number.
    As(Decimal),
    /// Nothing the value can hold: the text is refused.
    Refused,
}

/// How the control's decimals relate to the caller's value.
pub(super) struct Link<'l> {
    /// The number shown for the value the caller's type takes for a number, `None` where it takes
    /// none.
    pub held: &'l dyn Fn(Decimal) -> Option<Decimal>,
    /// The smallest number the type holds, as shown.
    pub least: Option<Decimal>,
    /// The caller's value is no number and not an empty one either.
    pub unreadable: bool,
    /// The caller set another value during a live edit: the draft goes, whatever the value.
    pub discard: bool,
}

/// What the control did this frame.
pub(super) struct Drawn {
    pub response: Response,
    pub committed: bool,
    pub entered: bool,
    pub validation: Validation,
    pub dirty: bool,
    /// What the text reads as now.
    pub typed: Result<Option<Decimal>, DecimalError>,
    /// The text is being edited.
    pub editing: bool,
    /// Escape put the value from before a live edit back.
    pub restored: bool,
}

/// What a text spells, and what is wrong with it where that has words of its own.
type Parsed = (Result<Option<Decimal>, DecimalError>, Option<String>);

/// The input, the step buttons and the rules of a number field, on the decimal it shows.
pub(super) struct Control<'a> {
    pub options: FieldOptions,
    pub committed: Option<Saved<Option<Decimal>>>,
    pub rules: Rules,
    pub behavior: CommitBehavior,
    pub format: Format,
    pub reader: Option<Reader<'a>>,
    pub unit: NumberUnit<'a>,
    pub decimal_comma: bool,
    pub empty: EmptyText,
    pub live: bool,
    pub increment: Option<Decimal>,
    pub fine_increment: Option<Decimal>,
    pub show_stepper: bool,
    pub stepper: Stepper,
    pub start_adornment: Option<String>,
    pub end_adornment: Option<String>,
    pub placeholder: Option<String>,
    pub issues: Vec<Issue>,
}

impl Control<'_> {
    /// The number that `text` spells, by itself or as an expression, and what is wrong with it.
    fn read(&self, text: &str, link: &Link<'_>) -> Parsed {
        let parsed = match (text::read_with(text, self.decimal_comma), self.reader) {
            (Ok(None), _) => return self.read_empty(),
            (Err(error), Some(Reader::Caller(read))) => match read(text) {
                Ok(number) => (Ok(Some(number)), None),
                Err(problem) => (Err(error), Some(problem)),
            },
            (Err(error), Some(Reader::Units(units))) => {
                let reader = NumberReader {
                    units,
                    unit: self.unit,
                    decimal_comma: self.decimal_comma,
                };
                match read_number_expression(text, reader) {
                    Ok(number) => (Ok(Some(number)), None),
                    Err(problem) => (Err(error), Some(problem.to_string())),
                }
            }
            (parsed, _) => (parsed, None),
        };
        match parsed {
            // The value's type ends before this number does.
            (Ok(Some(number)), _) if (link.held)(self.settled(number)).is_none() => {
                let least = link.least.filter(|least| number < *least);
                let problem = least.map_or_else(
                    || strings::NUMBER_TOO_LONG.to_owned(),
                    |least| strings::range_underflow(&text::write(least, self.format)),
                );
                (Err(DecimalError::TooLong), Some(problem))
            }
            parsed => parsed,
        }
    }

    /// What an emptied field stands for (RC-NUMBER-FIELD-7.4).
    fn read_empty(&self) -> Parsed {
        match self.empty {
            EmptyText::None => (Ok(None), None),
            EmptyText::As(number) => (Ok(Some(number)), None),
            EmptyText::Refused => (
                Err(DecimalError::Unreadable),
                Some(strings::VALUE_REQUIRED.to_owned()),
            ),
        }
    }

    /// The number the rules make of a typed one.
    fn settled(&self, number: Decimal) -> Decimal {
        self.rules.settle(number, self.behavior)
    }

    /// The number the field shows once a typed one is its value: settled by the rules, then held
    /// by the value's type.
    fn taken(&self, number: Decimal, link: &Link<'_>) -> Decimal {
        let settled = self.settled(number);
        (link.held)(settled).unwrap_or(settled)
    }

    fn write(&self, value: Option<Decimal>) -> String {
        value
            .map(|value| text::write(value, self.format))
            .unwrap_or_default()
    }

    /// The input between its adornments and step buttons, with the typing, committing and
    /// stepping of the draft; and the validation its value has while its form still hides it.
    pub fn draw(
        &mut self,
        ui: &mut Ui,
        value: &mut Option<Decimal>,
        link: &Link<'_>,
        (id, control_id): (Id, Id),
    ) -> (Drawn, Option<Validation>) {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let editable = ui.is_enabled() && !self.options.read_only;
        let draft_id = id.with("draft");
        let mut draft: Draft = crate::form::kept(ui, draft_id).unwrap_or_default();
        let given = self.committed;
        // A value that changed while no edit was under way (another record, a late load) is the
        // committed one from then on (RC-NUMBER-FIELD-4.3).
        let idle = !draft.focused && !ui.memory(|memory| memory.has_focus(control_id));
        if idle || draft.own_committed.is_none() {
            draft.own_committed = Some(Saved(*value));
        }
        let committed_of = |draft: &Draft| given.or(draft.own_committed).and_then(|saved| saved.0);
        let committed = committed_of(&draft);
        self.follow_value(ui, control_id, &mut draft, *value, link.discard);

        let height = self.options.size.control_height(tokens);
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
        let font = theme.control_font(self.options.size, Weight::Regular);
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
            enabled: editable || self.options.read_only && ui.is_enabled(),
            locked: self.options.read_only,
            min_size: text_rect.size(),
            align: Some(egui::Align2::LEFT_CENTER),
            frame: Some(group),
            ..BareText::new(control_id, &font, text_rect.width())
        };
        // In a child of its own: the field's cursor stays under the frame.
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(text_rect));
        let mut response = look.show(&mut child, &mut draft.text).response.response;
        let start = draft.before.map_or(*value, |before| before.0);
        let (parsed, problem) = self.read_draft(&mut draft, &before, (*value, start), link);
        let mut changed = self.take_live(&mut draft, &before, (value, start), parsed, link);
        let typed_text = draft.text.clone();
        if press_on_stepper && focused_before {
            ui.memory_mut(|memory| memory.request_focus(control_id));
        }
        crate::common::leave_on_press(&response, group);

        let mut out_committed = false;
        // `commit()`: reports a value that differs from the committed value, and keeps it as the
        // committed value unless the caller passes one (RC-NUMBER-FIELD-4.3).
        let commit = |value: Option<Decimal>, draft: &mut Draft, committed_now: &mut bool| {
            if value != committed {
                *committed_now = true;
                draft.own_committed = Some(Saved(value));
            }
        };

        // Escape puts the value's text back and keeps focus (RC-NUMBER-FIELD-2.3).
        let restored = escape && draft.before.is_some();
        if escape {
            let back = draft.before.map_or(*value, |before| before.0);
            changed |= self.settle_draft(&mut draft, value, back);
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
                let next = self.kept(typed, start, link);
                changed |= self.settle_draft(&mut draft, value, next);
            }
            commit(*value, &mut draft, &mut out_committed);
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
            && let Ok(number) = Decimal::try_from(number)
            && (link.held)(self.settled(number)).is_some()
        {
            let next = Some(self.taken(number, link));
            changed |= self.settle_draft(&mut draft, value, next);
            commit(*value, &mut draft, &mut out_committed);
        }

        // Steps the decimal the input shows, or the value while its text spells none.
        let shown = parsed.unwrap_or(*value);
        let (rules, format) = (self.rules, self.format);
        // Where no step is left the draft and its issue stay (RC-NUMBER-FIELD-3.5).
        let mut step = |up: bool, draft: &mut Draft, value: &mut Option<Decimal>| {
            let from = if draft.edited { shown } else { *value };
            let next = rules.move_from(from, up, increment)?;
            // Where the type of the value has no other number that way, nothing moves.
            let next = Some((link.held)(next)?);
            if next == from {
                return None;
            }
            if next != *value {
                *value = next;
                changed = true;
            }
            draft.text = next
                .map(|next| text::write(next, format))
                .unwrap_or_default();
            draft.edited = false;
            draft.before = None;
            next
        };
        let asked = (0..asked.unsigned_abs().min(MOST_STEPS)).map(|_| asked > 0);
        let stepped = step_key
            .into_iter()
            .chain(asked)
            .map_while(|up| step(up, &mut draft, value))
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
                let name = self.stepper.name(&self.options.label, up);
                // Active where a press moves: past the type's own ends nothing does.
                let active = editable
                    && rules
                        .move_from(shown, up, increment)
                        .and_then(|next| (link.held)(next))
                        .is_some_and(|next| Some(next) != shown);
                // Out of the tab order, as a spinbutton's buttons are.
                let sense = crate::common::mark_sense(active);
                let button = ui.interact(rect, id.with(("step", up)), sense);
                button.describe(&|| WidgetInfo::labeled(Role::Button, active, &name));
                let look = StepButton {
                    glyph: self.stepper.glyph(up),
                    at_start,
                    active,
                    size: self.options.size,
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
                    if let Some(next) = step(up, &mut draft, value) {
                        commit(Some(next), &mut draft, &mut out_committed);
                    }
                    ui.memory_mut(|memory| memory.request_focus(control_id));
                }
            }
        }

        if draft.text != typed_text {
            caret_to_end(ui, control_id, &draft.text);
        }
        let told = if draft.edited { shown } else { *value };
        access::accesskit_node(ui.ctx(), control_id, &mut |node| {
            node.set_role(Role::SpinButton);
            describe_number(node, told, &rules, link.least, editable);
        });
        let committed = committed_of(&draft);
        let dirty = editable && *value != committed;
        let typed = self.typed(&draft, (*value, start), parsed, link);

        let focused = ui.memory(|memory| memory.has_focus(control_id));
        // The form around the field says when its validation shows (RC-FORM-1.4).
        let shown = crate::field_value::validation_shown(ui, id, None, changed, focused);
        let (validation, actual) = crate::form::split(
            shown,
            self.validate(&draft, *value, (parsed, problem), focused, link),
        );
        set_control_frame(
            ui,
            &theme,
            frame_slot,
            group,
            FrameState {
                focused,
                dirty,
                status: validation.status,
                read_only: self.options.read_only,
                disabled: !ui.is_enabled(),
            },
        );
        // The unit goes or comes back in the next frame.
        if self.is_typing_expression(&draft) != own_units {
            ui.ctx().request_repaint();
        }
        draft.shown = Some((*value, self.write(*value)));
        draft.focused = focused;
        // Nothing to come back to: the field would start the same (RC-FIELD-6.6).
        let settled = !draft.edited && !focused && draft.own_committed == Some(Saved(*value));
        let draft_edited = draft.edited;
        crate::common::memory::keep_settled(ui.ctx(), draft_id, draft, settled);
        if changed {
            response.mark_changed();
        }
        let out = Drawn {
            response,
            committed: out_committed,
            entered: enter && parsed.is_ok(),
            validation,
            dirty,
            typed,
            editing: draft_edited,
            restored,
        };
        (out, actual)
    }

    /// A value set from outside the input replaces the text (RC-NUMBER-FIELD-2.4).
    fn follow_value(
        &self,
        ui: &Ui,
        control_id: Id,
        draft: &mut Draft,
        value: Option<Decimal>,
        discard: bool,
    ) {
        let formatted = self.write(value);
        if discard || draft.shown.as_ref() != Some(&(value, formatted.clone())) {
            if draft.text != formatted {
                caret_to_end(ui, control_id, &formatted);
            }
            draft.text.clone_from(&formatted);
            draft.edited = false;
            draft.before = None;
            draft.shown = Some((value, formatted));
        }
    }

    /// The value a typed number makes: the one from the `start` of the edit where it is that, with
    /// all its digits, else what the rules and the type make of it.
    fn kept(
        &self,
        typed: Option<Decimal>,
        start: Option<Decimal>,
        link: &Link<'_>,
    ) -> Option<Decimal> {
        let taken = typed.map(|number| self.taken(number, link));
        let same = |a: Decimal, b: Decimal| self.format.rounded(a) == self.format.rounded(b);
        if typed == start
            && taken
                .zip(start)
                .is_some_and(|(taken, start)| same(taken, start))
        {
            start
        } else {
            taken
        }
    }

    /// What the draft reads as, after noting an edit of the text that was `before`: the value while
    /// it is not edited, and the one from the `start` of the edit where it is typed back as it was,
    /// with the digits the text does not show.
    fn read_draft(
        &self,
        draft: &mut Draft,
        before: &str,
        (value, start): (Option<Decimal>, Option<Decimal>),
        link: &Link<'_>,
    ) -> Parsed {
        if draft.text != before {
            draft.edited = true;
            draft.refused = false;
        }
        if !draft.edited {
            (Ok(value), None)
        } else if draft.text == self.write(start) {
            (Ok(start), None)
        } else {
            self.read(&draft.text, link)
        }
    }

    /// Takes the number of a live field while it is typed: says whether the value changed
    /// (RC-NUMBER-FIELD-10.1).
    fn take_live(
        &self,
        draft: &mut Draft,
        before: &str,
        (value, start): (&mut Option<Decimal>, Option<Decimal>),
        parsed: Result<Option<Decimal>, DecimalError>,
        link: &Link<'_>,
    ) -> bool {
        if !self.live || draft.text == before {
            return false;
        }
        draft.before.get_or_insert(Saved(start));
        let Ok(typed) = parsed else {
            return false;
        };
        let next = self.kept(typed, start, link);
        let changed = next != *value;
        *value = next;
        changed
    }

    /// Makes `next` the value and writes it in place of the draft: says whether the value changed.
    fn settle_draft(
        &self,
        draft: &mut Draft,
        value: &mut Option<Decimal>,
        next: Option<Decimal>,
    ) -> bool {
        let changed = next != *value;
        *value = next;
        draft.text = self.write(next);
        draft.edited = false;
        draft.before = None;
        changed
    }

    /// What the value becomes when the draft is read as it stands.
    fn typed(
        &self,
        draft: &Draft,
        (value, start): (Option<Decimal>, Option<Decimal>),
        parsed: Result<Option<Decimal>, DecimalError>,
        link: &Link<'_>,
    ) -> Result<Option<Decimal>, DecimalError> {
        if !draft.edited {
            return Ok(value);
        }
        parsed.map(|typed| self.kept(typed, start, link))
    }

    /// Whether the text is an expression that says its own units, so that the field's unit makes
    /// place (RC-NUMBER-FIELD-6.3).
    fn is_typing_expression(&self, draft: &Draft) -> bool {
        self.reader.is_some() && draft.edited
    }

    /// The draft's issue, then the value's breach of the rules, then the caller's issues
    /// (RC-NUMBER-FIELD-3.4).
    fn validate(
        &self,
        draft: &Draft,
        value: Option<Decimal>,
        (parsed, problem): Parsed,
        focused: bool,
        link: &Link<'_>,
    ) -> Validation {
        let mut issues = Vec::new();
        // What the reader sees is checked, without digits the format leaves out.
        let breach = self
            .rules
            .check(value.map(|value| self.format.rounded(value)));
        // An unfinished expression is not wrong yet (RC-NUMBER-FIELD-6.2), unless the caller
        // already counts on it (RC-NUMBER-FIELD-10.2).
        let unfinished =
            self.is_typing_expression(draft) && focused && !draft.refused && !self.live;
        if link.unreadable && !draft.edited {
            let unreadable = Issue::error(strings::DECIMAL_UNREADABLE);
            issues.push(unreadable.with_validity(Validity::BadInput));
        }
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
        let empty = value.is_none() && draft.text.trim().is_empty();
        Validation::decide(self.options.required, empty, issues, false)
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
    least: Option<Decimal>,
    editable: bool,
) {
    let told = |value: Decimal| Some(value.to_f64()).filter(|n| n.is_finite());
    if let Some(value) = value.and_then(told) {
        node.set_numeric_value(value);
    }
    // The least the type holds bounds it too, where the rules set none above it.
    if let Some(min) = rules.min.max(least).and_then(told) {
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
