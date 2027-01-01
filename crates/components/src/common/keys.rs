//! Enter and Escape as a field reads them: never while an input method composes, so the Enter
//! that confirms a composition is the input method's (RC-TEXT-FIELD-2.1).

use egui::{Context, Event, Id, ImeEvent, Key, Modifiers, Ui};

/// Whether Delete or Backspace was pressed this pass, which clears a closed trigger or removes the
/// item that has focus; the key is taken. As ui's `isRemovalKey`, a chord with Alt, Control or
/// Command (Alt+Backspace, Control+Delete) is left to the system and the application; Shift is
/// the control's.
pub(crate) fn removal_pressed(ui: &Ui) -> bool {
    ui.input_mut(|input| take_free(input, Key::Delete) || take_free(input, Key::Backspace))
}

/// [`removal_pressed`] with no modifier at all: Shift+Delete (cut) is left alone too, as a tab
/// does (RC-TABS-3.2).
pub(crate) fn plain_removal_pressed(ui: &Ui) -> bool {
    ui.input_mut(|input| {
        take_exact(input, Modifiers::NONE, Key::Delete)
            || take_exact(input, Modifiers::NONE, Key::Backspace)
    })
}

/// Takes the presses of `key` held with neither Alt, Control nor Command, whose chords the system
/// and the application keep (ui's `isFreeEditKey`); Shift is the control's. Gives whether there
/// was one.
pub(crate) fn take_free(input: &mut egui::InputState, key: Key) -> bool {
    let mut taken = false;
    input.events.retain(|event| {
        let hit = matches!(
            event,
            Event::Key { key: pressed, pressed: true, modifiers: held, .. }
                if *pressed == key && !held.alt && !held.ctrl && !held.command && !held.mac_cmd
        );
        taken |= hit;
        !hit
    });
    taken
}

/// Where the text of several lines that last had focus is kept.
fn lines_id() -> Id {
    Id::unique("rusty-components/focused-lines")
}

/// Notes that `response` is a text of several lines, so [`lines_focused`] knows it while it has
/// focus. Every such editor calls it as it draws.
pub(crate) fn note_lines(response: &egui::Response) {
    if response.has_focus() {
        super::memory::store(&response.ctx, lines_id(), response.id);
    }
}

/// Whether focus is in a text of several lines, where Control+Enter belongs to the text
/// (RC-DIALOG-6.1).
pub(crate) fn lines_focused(ctx: &Context) -> bool {
    let focused = ctx.memory(egui::Memory::focused);
    focused.is_some() && focused == super::memory::load(ctx, lines_id())
}

/// Where the text of one line that last had focus is kept.
fn line_id() -> Id {
    Id::unique("rusty-components/focused-line")
}

/// Notes that `response` is a text of one line that leaves Enter to what holds it.
pub(crate) fn note_line(response: &egui::Response) {
    if response.has_focus() {
        super::memory::store(&response.ctx, line_id(), response.id);
    }
}

/// Whether [`note_line`] noted `text`.
pub(crate) fn is_line(ctx: &Context, text: Id) -> bool {
    super::memory::load(ctx, line_id()) == Some(text)
}

/// The pass and layer in which a field took Enter for what holds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Entered(u64, egui::LayerId);

fn entered_id() -> Id {
    Id::unique("rusty-components/entered-field")
}

/// Notes that a single-line field drawn in `ui` took Enter to submit what holds it.
pub(crate) fn note_entered(ui: &Ui) {
    let entered = Entered(ui.ctx().cumulative_pass_nr(), ui.layer_id());
    super::memory::store(ui.ctx(), entered_id(), entered);
}

/// Whether a field in `layer` took Enter in this pass to submit what holds it.
pub(crate) fn entered(ctx: &Context, layer: egui::LayerId) -> bool {
    super::memory::load(ctx, entered_id()) == Some(Entered(ctx.cumulative_pass_nr(), layer))
}

/// Takes `key` from the input when it was pressed with exactly `modifiers`. egui's `consume_key`
/// lets extra Shift and Alt pass, so asking for the bare key first also takes Shift with it, and a
/// shortcut of the host's with Alt (RC-FOCUS-1.8).
pub(crate) fn take_exact(input: &mut egui::InputState, modifiers: Modifiers, key: Key) -> bool {
    let mut taken = false;
    input.events.retain(|event| {
        let hit = matches!(
            event,
            Event::Key { key: pressed, pressed: true, modifiers: held, .. }
                if *pressed == key && held.matches_exact(modifiers)
        );
        taken |= hit;
        !hit
    });
    taken
}

/// Takes Control+Enter or Command+Enter from the input, and gives whether it went down this pass:
/// held, the chord submits once and its repeats do nothing.
#[cfg(feature = "conversation")]
pub(crate) fn consume_submit(input: &mut egui::InputState) -> bool {
    let command = super::press::take(input, Modifiers::COMMAND, Key::Enter);
    super::press::take(input, Modifiers::CTRL, Key::Enter) || command
}

/// The keys that submit, as the platform writes them: `Ctrl+Enter`, with `⌘` on a Mac.
#[cfg(feature = "conversation")]
pub(crate) fn submit_label(ctx: &egui::Context) -> String {
    ctx.format_shortcut(&egui::KeyboardShortcut::new(Modifiers::COMMAND, Key::Enter))
}

/// Which presses of Enter and Escape a field takes. Fields differ, so each says its own rule.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct CommitRule {
    /// Enter counts only with no modifier held.
    pub(crate) plain_enter: bool,
    /// Enter counts only on the first press, not on key repeat.
    pub(crate) first_enter: bool,
    /// Enter counts only without Alt, Control or Command, whose chords the surface around keeps;
    /// Shift is left to the field (ui-components' `isFreeEditKey`).
    pub(crate) free_enter: bool,
    /// Escape counts only with no modifier held.
    pub(crate) plain_escape: bool,
}

/// The Enter and Escape a field took this pass.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct CommitKeys {
    pub(crate) enter: bool,
    pub(crate) escape: bool,
}

/// Whether `id` has focus, or had it when this pass began: egui takes focus away on Escape before
/// a field reads the key.
pub(crate) fn has_or_had_focus(ctx: &Context, id: Id) -> bool {
    ctx.memory(|memory| memory.has_focus(id) || memory.had_focus_last_frame(id))
}

/// Reads this pass's Enter and Escape by `rule`, outside an input method composition, and keeps
/// `composing` (the field's own memory of it) up to date with the composition events, in order.
///
/// `focused` is whether the field's text has focus, or had it last pass (egui drops it on Escape).
/// Without focus the field takes no key and composes nothing: an input method reports no end of a
/// composition that a press elsewhere cut off (RC-FIELD-6.2).
pub(crate) fn commit_keys(
    ctx: &Context,
    focused: bool,
    composing: &mut bool,
    rule: CommitRule,
) -> CommitKeys {
    if !focused {
        *composing = false;
        return CommitKeys::default();
    }
    ctx.input(|input| read_commit_keys(&input.events, composing, rule))
}

#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "egui's input events: this reads only the ones it names, and egui adds more"
)]
fn read_commit_keys(events: &[Event], composing: &mut bool, rule: CommitRule) -> CommitKeys {
    let mut keys = CommitKeys::default();
    for event in events {
        match event {
            Event::Ime(ImeEvent::Preedit { text, .. }) => *composing = !text.is_empty(),
            Event::Ime(ImeEvent::Commit(_)) => *composing = false,
            Event::Key {
                key: Key::Enter,
                pressed: true,
                repeat,
                modifiers,
                ..
            } if !*composing
                && (!rule.plain_enter || modifiers.is_none())
                && (!rule.first_enter || !*repeat)
                && (!rule.free_enter
                    || !(modifiers.alt || modifiers.ctrl || modifiers.command)) =>
            {
                keys.enter = true;
            }
            Event::Key {
                key: Key::Escape,
                pressed: true,
                modifiers,
                ..
            } if !*composing && (!rule.plain_escape || modifiers.is_none()) => {
                keys.escape = true;
            }
            _ => {}
        }
    }
    keys
}

#[cfg(test)]
mod tests {
    use egui::Modifiers;

    use super::*;

    fn key(key: Key, modifiers: Modifiers, repeat: bool) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat,
            modifiers,
        }
    }

    fn preedit(text: &str) -> Event {
        Event::Ime(ImeEvent::Preedit {
            text: text.to_owned(),
            active_range_chars: None,
        })
    }

    // RC-TEXT-FIELD-2.1: the Enter that confirms a composition is the input method's; the next
    // one, after the commit, is the field's.
    #[test]
    fn leaves_enter_inside_a_composition_to_the_input_method() {
        let mut composing = false;
        let rule = CommitRule::default();
        let events = [preedit("ka"), key(Key::Enter, Modifiers::NONE, false)];
        let keys = read_commit_keys(&events, &mut composing, rule);
        assert_eq!(keys, CommitKeys::default());
        assert!(composing);
        let events = [
            Event::Ime(ImeEvent::Commit("か".to_owned())),
            key(Key::Enter, Modifiers::NONE, false),
            key(Key::Escape, Modifiers::NONE, false),
        ];
        let keys = read_commit_keys(&events, &mut composing, rule);
        assert!(keys.enter && keys.escape);
        assert!(!composing);
    }

    #[test]
    fn applies_the_fields_rule() {
        let mut composing = false;
        let events = [
            key(Key::Enter, Modifiers::SHIFT, false),
            key(Key::Escape, Modifiers::SHIFT, false),
        ];
        let any = read_commit_keys(&events, &mut composing, CommitRule::default());
        assert!(any.enter && any.escape);
        let plain = CommitRule {
            plain_enter: true,
            plain_escape: true,
            ..CommitRule::default()
        };
        assert_eq!(
            read_commit_keys(&events, &mut composing, plain),
            CommitKeys::default()
        );
        let repeated = [key(Key::Enter, Modifiers::NONE, true)];
        let first = CommitRule {
            first_enter: true,
            ..CommitRule::default()
        };
        assert!(!read_commit_keys(&repeated, &mut composing, first).enter);
        assert!(read_commit_keys(&repeated, &mut composing, CommitRule::default()).enter);
        let free = CommitRule {
            free_enter: true,
            ..CommitRule::default()
        };
        for held in [Modifiers::CTRL, Modifiers::COMMAND, Modifiers::ALT] {
            let chord = [key(Key::Enter, held, false)];
            assert!(!read_commit_keys(&chord, &mut composing, free).enter);
        }
        let shifted = [key(Key::Enter, Modifiers::SHIFT, true)];
        assert!(read_commit_keys(&shifted, &mut composing, free).enter);
    }
}
