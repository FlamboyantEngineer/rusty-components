//! Masked text field: a text field with a fixed token mask (`specs/MASKED-TEXT-FIELD.md`, after
//! ui-components' `MaskedTextField`).

use egui::{
    Event, Id, ImeEvent, Key, Modifiers, Ui,
    text::{CCursor, CCursorRange},
    text_edit::TextEditState,
};

use crate::{
    Issue, TextField, TextFieldResponse, Validity,
    common::typing::leave_text,
    field_value::{FieldOptions, TextCheck, field_option_setters},
    strings,
    text_mask::{MaskEdit, MaskToken, TextMask, default_mask_tokens},
};

/// What a masked field keeps between frames.
#[derive(Clone, Default)]
struct Memory {
    /// The text control's id, which the text field derives.
    control: Option<Id>,
    /// A paste too long for the mask was refused; the field says so until its next edit.
    refused: bool,
    /// The text while an input method composes in it, not yet read by the mask.
    composed: Option<String>,
}

/// A text field with a fixed token mask, such as `(999) 999-9999` or `AAA-9999`, as
/// ui-components' `MaskedTextField` (RC-MASKED-TEXT-FIELD-1). Its value is the raw characters the
/// slots hold, never the separators; the text shows them formatted, each literal written once a
/// slot after it is filled. Typing and pasting keep only what each slot accepts, and Backspace or
/// Delete next to a separator removes the nearest character past it.
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// # let mut phone = String::new();
/// use rusty_components::MaskedTextField;
/// let edit = MaskedTextField::new("Phone", &mut phone, "(999) 999-9999").show(ui);
/// if let Some(digits) = edit.committed {
///     // Save the ten digits.
/// }
/// # });
/// ```
#[must_use = "show it with `.show(ui)`"]
pub struct MaskedTextField<'a> {
    options: FieldOptions,
    value: &'a mut String,
    committed: Option<&'a str>,
    pattern: String,
    tokens: Vec<(char, MaskToken)>,
    placeholder: Option<String>,
    validate: Option<TextCheck<'a>>,
}

impl<'a> MaskedTextField<'a> {
    /// A field named `label` editing the raw characters `value` through `mask`: `9` takes a digit,
    /// `a` a letter, `A` a letter in upper case and `*` a letter or a digit; every other character
    /// is a literal, and `\` makes the next one literal.
    pub fn new(label: impl Into<String>, value: &'a mut String, mask: impl Into<String>) -> Self {
        Self {
            options: FieldOptions::new(label.into()),
            value,
            committed: None,
            pattern: mask.into(),
            tokens: default_mask_tokens(),
            placeholder: None,
            validate: None,
        }
    }

    field_option_setters!();

    /// The committed raw value, which the caller controls: the field is dirty while the value
    /// differs from it, and Escape and restore put it back.
    pub fn committed(mut self, committed: &'a str) -> Self {
        self.committed = Some(committed);
        self
    }

    /// A token the mask reads, in place of a default one with the same character.
    pub fn token(mut self, key: char, token: MaskToken) -> Self {
        self.tokens.retain(|(existing, _)| *existing != key);
        self.tokens.push((key, token));
        self
    }

    /// The hint while empty; the mask with `_` in each slot by default.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// The caller's check of the raw value, after the mask's own.
    pub fn validate(mut self, validate: impl Fn(&str) -> Vec<Issue> + 'a) -> Self {
        self.validate = Some(Box::new(validate));
        self
    }

    /// Draws the field.
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "egui's input events: this reads only the ones it names, and egui adds more"
    )]
    pub fn show(self, ui: &mut Ui) -> MaskedTextFieldResponse {
        let mask = TextMask::parse(&self.pattern, &self.tokens);
        let (_, salt) = self.options.field();
        let memory_id = ui.make_persistent_id(salt).with("mask");
        let mut memory: Memory = crate::form::kept(ui, memory_id).unwrap_or_default();
        let mut raw = mask.read_value(self.value);
        let mut caret = None;
        let mut changed = false;

        // Backspace and Delete next to literals remove the nearest slot character past them
        // (RC-MASKED-TEXT-FIELD-2.2), before the text edit sees the key.
        let composed = memory.composed.take();
        let editable = composed.is_none()
            && !self.options.read_only
            && self.options.enabled
            && ui.is_enabled();
        if let Some(control) = memory.control
            && editable
            && ui.memory(|m| m.has_focus(control))
            && let Some(at) = collapsed_caret(ui, control)
        {
            let mut text = mask.format(&raw);
            let mut at = at;
            // Repeats that one frame brings are deleted one after the other; the last is left to
            // the steps below, as a single press is.
            while let Some(key) = ui.input_mut(|input| take_repeated_deletion(&mut input.events)) {
                let (next, moved) = mask
                    .delete_across_literals(&text, at, key == Key::Delete)
                    .unwrap_or_else(|| mask.delete_at(&text, at, key == Key::Delete));
                changed |= next != raw;
                raw = next;
                text = mask.format(&raw);
                at = moved;
                caret = Some(at);
                memory.refused = false;
            }
            if caret.is_some() {
                set_caret(ui, control, at);
                leave_text(ui.ctx(), control, &text);
            }
            let keys = ui.input(|input| {
                input.events.iter().find_map(|event| match event {
                    Event::Key {
                        key: key @ (Key::Backspace | Key::Delete),
                        pressed: true,
                        modifiers,
                        ..
                    } if modifiers.is_none() => Some(*key),
                    _ => None,
                })
            });
            if let Some(key) = keys
                && let Some((next, at)) = mask.delete_across_literals(&text, at, key == Key::Delete)
            {
                ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
                changed |= next != raw;
                raw = next;
                caret = Some(at);
                memory.refused = false;
            }
        }

        let before = mask.format(&raw);
        // Text an input method is composing stands as it is until it ends: the input method
        // replaces it at each step, so the mask reads it once (RC-MASKED-TEXT-FIELD-2.3).
        let was_composing = composed.is_some();
        let mut text = composed.unwrap_or_else(|| before.clone());
        let pasted = ui.input(|input| input.events.iter().any(|e| matches!(e, Event::Paste(_))));
        let committed_text = self.committed.map(|committed| mask.format(committed));
        let check_mask = mask.clone();
        let validate = self.validate;
        let mut options = self.options;
        let description = options.description.take();
        options.id_salt = Some(egui::IdSalt::new(salt));
        let mut field = TextField::new(String::new(), &mut text)
            .with_options(options)
            .placeholder(self.placeholder.unwrap_or_else(|| mask.placeholder()))
            .validate(move |text| {
                let characters = check_mask.unmask(text);
                if !characters.is_empty() && !check_mask.is_complete(&characters) {
                    return vec![
                        Issue::error(strings::MASK_INCOMPLETE)
                            .with_validity(Validity::PatternMismatch),
                    ];
                }
                validate
                    .as_ref()
                    .map_or_else(Vec::new, |validate| validate(&characters))
            });
        // A refused paste says so in place of the description until the next edit.
        if memory.refused {
            field = field.description(strings::MASK_TOO_LONG);
        } else if let Some(description) = description {
            field = field.description(description);
        }
        if let Some(committed) = &committed_text {
            field = field.committed(committed);
        }
        let response = field.show(ui);
        let control = response.response.id;
        memory.control = Some(control);

        let last_composed = ui.input(|input| {
            input.events.iter().rev().find_map(|event| match event {
                Event::Ime(ImeEvent::Preedit { text, .. }) => Some(!text.is_empty()),
                Event::Ime(ImeEvent::Commit(_)) => Some(false),
                _ => None,
            })
        });
        let composing =
            last_composed.unwrap_or(was_composing) && ui.memory(|memory| memory.has_focus(control));
        if composing {
            memory.composed = Some(text);
        } else if response.changed || was_composing {
            let edit = MaskEdit::between(&before, &text);
            let overfilled = !edit.inserted.is_empty() && mask.overfills(&edit);
            if !response.reverted && (overfilled || mask.drops_kept(&edit)) {
                // Refused whole rather than cut (RC-MASKED-TEXT-FIELD-2.1).
                caret = Some(edit.before.chars().count() + edit.removed.chars().count());
                if overfilled && pasted {
                    memory.refused = true;
                }
            } else {
                let next = mask.unmask(&text);
                // The caret stays after the same accepted characters.
                let typed_caret = collapsed_caret(ui, control).unwrap_or(text.chars().count());
                let accepted_before: String = text.chars().take(typed_caret).collect();
                caret =
                    Some(mask.caret_after(&next, mask.unmask(&accepted_before).chars().count()));
                changed |= next != raw;
                raw = next;
                memory.refused = false;
            }
        }
        if let Some(at) = caret {
            set_caret(ui, control, at);
        }
        leave_text(ui.ctx(), control, &mask.format(&raw));
        let settled = !memory.refused && memory.composed.is_none();
        crate::common::memory::keep_settled(ui.ctx(), memory_id, memory.clone(), settled);

        // Only an edit or a commit writes: showing a value never changes it, though the mask reads
        // less than the value holds (RC-MASKED-TEXT-FIELD-1.2).
        if (changed || response.committed.is_some()) && *self.value != raw {
            self.value.clone_from(&raw);
        }
        // What the mask kept, which is not the text the field committed when focus left a
        // composition the mask refuses (RC-MASKED-TEXT-FIELD-2.3).
        let committed = response.committed.is_some().then(|| raw.clone());
        MaskedTextFieldResponse {
            complete: mask.is_complete(&raw),
            changed,
            committed,
            refused: memory.refused,
            text: response,
        }
    }
}

/// Takes the first of this frame's plain Backspace and Delete presses while another follows it with
/// no other typing before or between.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "egui's input events: this reads only the ones it names, and egui adds more"
)]
fn take_repeated_deletion(events: &mut Vec<Event>) -> Option<Key> {
    let deletion = |event: &Event| match event {
        Event::Key {
            key: key @ (Key::Backspace | Key::Delete),
            pressed: true,
            modifiers,
            ..
        } if modifiers.is_none() => Some(*key),
        _ => None,
    };
    let mut typing = events.iter().enumerate().filter(|(_, event)| {
        matches!(
            event,
            Event::Text(_) | Event::Paste(_) | Event::Cut | Event::Key { pressed: true, .. }
        )
    });
    let (at, first) = typing.next()?;
    let key = deletion(first)?;
    deletion(typing.next()?.1)?;
    events.remove(at);
    Some(key)
}

/// Puts the caret of the text edit `control` after `at` characters.
pub(crate) fn set_caret(ui: &Ui, control: Id, at: usize) {
    let mut state = TextEditState::load(ui.ctx(), control).unwrap_or_default();
    state
        .cursor
        .set_char_range(Some(CCursorRange::one(CCursor::new(at))));
    state.store(ui.ctx(), control);
}

/// The text control's caret, in characters, when nothing is selected.
fn collapsed_caret(ui: &Ui, control: Id) -> Option<usize> {
    let range = TextEditState::load(ui.ctx(), control)?
        .cursor
        .char_range()?;
    (range.primary.index == range.secondary.index).then_some(range.primary.index.0)
}

/// What [`MaskedTextField::show`] reports.
#[derive(Debug)]
pub struct MaskedTextFieldResponse {
    /// The text field's own report: focus, reverts, dirty state and validation.
    pub text: TextFieldResponse,
    /// The raw value changed this frame.
    pub changed: bool,
    /// The raw value the field committed this frame (`onCommit`).
    pub committed: Option<String>,
    /// Every slot holds a character.
    pub complete: bool,
    /// A paste too long for the mask was refused, and the field says so.
    pub refused: bool,
}
