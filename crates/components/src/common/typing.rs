//! What a text field does around egui's text edit, in the order a browser handles keys: one kind
//! of key at a time ([`settle_typing`]), and a caret inside the text shown ([`before_edit`]).

use egui::{
    Context, Event, Id, ImeEvent, Key, Response, Ui,
    text::{CCursor, CCursorRange},
    text_edit::TextEditState,
};
use unicode_normalization::char::is_combining_mark;

use super::{keys::has_or_had_focus, memory};

/// A field's typing between passes: whether an input method composes in it, and the keys that wait
/// for the next pass.
#[derive(Clone, Debug, Default)]
struct Typing {
    composing: bool,
    waiting: Vec<Event>,
    /// The pass that put `waiting` aside, so a second look in that pass does not bring it back.
    pass: u64,
}

/// How an event counts when one pass brings several.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Turn {
    /// It changes the text: any number of these are one turn.
    Edit,
    /// The field reads it against the text: Enter, or a move among suggestions. Repeats of one
    /// key are one turn.
    Command(Key),
    /// It moves the caret, which matters only to a text egui miscounts.
    Caret(Key),
}

#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "egui's keys: only the named ones act here, and egui adds more"
)]
fn turn(event: &Event) -> Option<Turn> {
    match event {
        Event::Text(_) | Event::Paste(_) | Event::Cut | Event::Ime(ImeEvent::Commit(_)) => {
            Some(Turn::Edit)
        }
        Event::Key {
            key, pressed: true, ..
        } => match key {
            Key::Backspace | Key::Delete => Some(Turn::Edit),
            Key::Enter | Key::ArrowUp | Key::ArrowDown => Some(Turn::Command(*key)),
            Key::ArrowLeft | Key::ArrowRight | Key::Home | Key::End => Some(Turn::Caret(*key)),
            _ => None,
        },
        _ => None,
    }
}

/// Whether the event is typing, which waits together with the key it follows.
fn is_typing(event: &Event) -> bool {
    matches!(
        event,
        Event::Text(_)
            | Event::Key { .. }
            | Event::Paste(_)
            | Event::Copy
            | Event::Cut
            | Event::Ime(_)
    )
}

/// Takes the keys pressed while an input method composes out of `events`: they choose and confirm
/// its candidates.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "egui's input events: this reads only the ones it names, and egui adds more"
)]
fn hold_composition(events: &mut Vec<Event>, composing: &mut bool) {
    events.retain(|event| match event {
        Event::Ime(ImeEvent::Preedit { text, .. }) => {
            *composing = !text.is_empty();
            true
        }
        Event::Ime(ImeEvent::Commit(_)) => {
            *composing = false;
            true
        }
        Event::Key {
            key:
                Key::Enter
                | Key::Escape
                | Key::Tab
                | Key::ArrowUp
                | Key::ArrowDown
                | Key::ArrowLeft
                | Key::ArrowRight,
            pressed: true,
            ..
        } => !*composing,
        _ => true,
    });
}

/// Leaves the first turn in `events` and returns the typing after it. With `carets`, a caret move
/// is a turn too.
fn split_turn(events: &mut Vec<Event>, carets: bool) -> Vec<Event> {
    let turns =
        |event: &Event| turn(event).filter(|turn| carets || !matches!(turn, Turn::Caret(_)));
    let mut first = None;
    let cut = events.iter().position(|event| match (turns(event), first) {
        (Some(turn), None) => {
            first = Some(turn);
            false
        }
        (Some(turn), Some(first)) => turn != first || carets && first != Turn::Edit,
        (None, _) => false,
    });
    let Some(cut) = cut else {
        return Vec::new();
    };
    let rest = events.split_off(cut);
    let (waiting, others) = rest.into_iter().partition(is_typing);
    events.extend(others);
    waiting
}

fn typing_id(id: Id) -> Id {
    id.with("rusty-components/typing")
}

/// What [`take_turn`] sorts out of this pass's keys.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Sort {
    /// Only the keys of a composition.
    Composition,
    /// Those, and the turns after the first.
    Turns,
    /// Only the turns after the first, a caret move being one too.
    Carets,
}

fn take_turn(ctx: &Context, id: Id, sort: Sort) {
    let key = typing_id(id);
    let stored: Option<Typing> = memory::load(ctx, key);
    if !has_or_had_focus(ctx, id) {
        // What waited, and a composition, end when focus leaves (RC-FIELD-6.2).
        if stored.is_some() {
            ctx.data_mut(|data| data.remove::<Typing>(key));
        }
        return;
    }
    let known = stored.is_some();
    let mut typing = stored.unwrap_or_default();
    let pass = ctx.cumulative_pass_nr();
    let mut later = std::mem::take(&mut typing.waiting);
    ctx.input_mut(|input| {
        if typing.pass != pass {
            input.events.splice(0..0, std::mem::take(&mut later));
        }
        if sort != Sort::Carets {
            hold_composition(&mut input.events, &mut typing.composing);
        }
        if sort != Sort::Composition {
            typing.waiting = split_turn(&mut input.events, sort == Sort::Carets);
        }
    });
    typing.waiting.append(&mut later);
    typing.pass = pass;
    if !typing.waiting.is_empty() {
        ctx.request_repaint();
    }
    if typing.composing || !typing.waiting.is_empty() {
        memory::store(ctx, key, typing);
    } else if known {
        ctx.data_mut(|data| data.remove::<Typing>(key));
    }
}

/// Readies this pass's keys for a field that reads Enter or the arrows against the text of the
/// text edit `id`. A long frame brings several key presses at once; a browser handles each to its
/// end before the next, so letters and the Enter after them must not meet the same pass: the field
/// would act on the text before the letters. What comes after the first turn waits for the next
/// pass (RC-FIELD-6.1). Keys pressed while an input method composes are taken out: they are its own
/// (RC-FIELD-6.2). Call it before the field reads its keys, every pass.
pub(crate) fn settle_typing(ctx: &Context, id: Id) {
    take_turn(ctx, id, Sort::Turns);
}

/// [`settle_typing`] for a field that reads its keys after its text edit: only the keys of a
/// composition are taken out (RC-FIELD-6.2).
pub(crate) fn settle_composition(ctx: &Context, id: Id) {
    take_turn(ctx, id, Sort::Composition);
}

/// Whether egui may count other characters in `text` than it has: its layout draws a dotted circle
/// under a leading mark, and counts right-to-left clusters backwards.
fn miscounted(text: &str) -> bool {
    let right_to_left = |c| {
        matches!(c, '\u{0590}'..='\u{08FF}' | '\u{FB1D}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFF}')
            || matches!(c, '\u{10800}'..='\u{10FFF}' | '\u{1E800}'..='\u{1EFFF}')
    };
    let variation =
        |c| matches!(c, '\u{FE00}'..='\u{FE0F}' | '\u{E0100}'..='\u{E01EF}' | '\u{200D}');
    let marks = |c| is_combining_mark(c) || variation(c);
    !text.is_ascii()
        && (text.chars().any(right_to_left)
            || text
                .lines()
                .any(|line| line.chars().next().is_some_and(marks)))
}

/// The hash of the text a text edit last left.
#[derive(Clone, Copy, PartialEq)]
struct LeftText(u64);

/// Notes `text` as the text the field of the text edit `id` leaves this pass, after any change of
/// its own: another text before the next edit comes from outside, and the undo steps of this one
/// are not steps of that one (RC-FIELD-6.5).
pub(crate) fn leave_text(ctx: &Context, id: Id, text: &str) {
    let key = id.with("rusty-components/left-text");
    if has_or_had_focus(ctx, id) || memory::load::<LeftText>(ctx, key).is_some() {
        memory::store_if_changed(ctx, key, LeftText(egui::util::hash(text)));
    }
}

/// Forgets the undo steps of the text edit `id`.
pub(crate) fn forget_undo(ctx: &Context, id: Id) {
    if let Some(mut state) = TextEditState::load(ctx, id) {
        state.clear_undoer();
        state.store(ctx, id);
    }
}

/// Keeps the stored caret of the text edit `id` inside `text`, called before each text edit shows.
/// egui stores the caret where its layout ends, which can be past the end of the text (see
/// [`miscounted`]), and then stops the program when a word is deleted or passed from there
/// (RC-FIELD-6.3). Drops the undo steps of a text replaced since [`leave_text`] (RC-FIELD-6.5).
/// Gives what the text was, for [`Before::settle`] once the edit has shown.
pub(crate) fn before_edit(ui: &Ui, id: Id, text: &str) -> Before {
    fit_caret(ui, id, text);
    let edits = ui.input(|input| {
        input.events.iter().any(|event| {
            matches!(
                event,
                Event::Text(_)
                    | Event::Paste(_)
                    | Event::Cut
                    | Event::Ime(_)
                    | Event::Key { pressed: true, .. }
                    | Event::AccessKitActionRequest(_)
            )
        })
    });
    Before(edits.then(|| egui::util::hash(text)))
}

/// A text before the edits of this pass, if one of its events may edit it.
#[derive(Clone, Copy)]
pub(crate) struct Before(Option<u64>);

impl Before {
    /// Takes the change off a `response` whose `text` is as it was: egui reports one for every
    /// editing key, Backspace in an empty box and Delete at the end too (RC-FIELD-3.5).
    pub(crate) fn settle(self, response: &mut Response, text: &str) {
        if response.changed() && self.0 == Some(egui::util::hash(text)) {
            response.flags.remove(egui::response::Flags::CHANGED);
        }
    }
}

fn fit_caret(ui: &Ui, id: Id, text: &str) {
    let ctx = ui.ctx();
    let left: Option<LeftText> = memory::load(ctx, id.with("rusty-components/left-text"));
    if left.is_some_and(|left| left != LeftText(egui::util::hash(text))) {
        forget_undo(ctx, id);
        leave_text(ctx, id, text);
    }
    if !has_or_had_focus(ctx, id) {
        return;
    }
    if miscounted(text) {
        // A caret move and the key after it, brought by one pass, would meet inside egui.
        take_turn(ctx, id, Sort::Carets);
    }
    let Some(mut state) = TextEditState::load(ctx, id) else {
        return;
    };
    let Some(range) = state.cursor.char_range() else {
        return;
    };
    let end = text.chars().count();
    if range.primary.index.0 <= end && range.secondary.index.0 <= end {
        return;
    }
    let inside = |mut cursor: CCursor| {
        cursor.index.0 = cursor.index.0.min(end);
        cursor
    };
    state.cursor.set_char_range(Some(CCursorRange::two(
        inside(range.secondary),
        inside(range.primary),
    )));
    state.store(ctx, id);
}

#[cfg(test)]
mod tests {
    use egui::Modifiers;

    use super::*;

    fn key(key: Key) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }
    }

    fn text(text: &str) -> Event {
        Event::Text(text.to_owned())
    }

    // RC-FIELD-6.1: letters are one turn, the Enter after them the next; what is not typing stays.
    #[test]
    fn a_turn_ends_where_the_kind_of_key_changes() {
        let mut events = vec![
            text("a"),
            text("b"),
            key(Key::Enter),
            Event::PointerGone,
            text("c"),
        ];
        let waiting = split_turn(&mut events, false);
        assert_eq!(events, [text("a"), text("b"), Event::PointerGone]);
        assert_eq!(waiting, [key(Key::Enter), text("c")]);
        let mut held = vec![key(Key::ArrowDown), key(Key::ArrowDown), key(Key::Enter)];
        assert_eq!(split_turn(&mut held, false), [key(Key::Enter)]);
        let mut letters = vec![text("a"), key(Key::ArrowLeft), text("b")];
        assert_eq!(split_turn(&mut letters.clone(), false), []);
        assert_eq!(split_turn(&mut letters, true).len(), 2);
    }

    // RC-FIELD-6.2: keys inside a composition are the input method's, the next ones the field's.
    #[test]
    fn keys_inside_a_composition_are_held() {
        let preedit = Event::Ime(ImeEvent::Preedit {
            text: "ka".to_owned(),
            active_range_chars: None,
        });
        let commit = Event::Ime(ImeEvent::Commit("か".to_owned()));
        let mut composing = false;
        let mut events = vec![preedit.clone(), key(Key::ArrowUp), key(Key::Enter)];
        hold_composition(&mut events, &mut composing);
        assert_eq!(events, [preedit]);
        assert!(composing);
        let mut events = vec![key(Key::Enter), commit.clone(), key(Key::Enter)];
        hold_composition(&mut events, &mut composing);
        assert_eq!(events, [commit, key(Key::Enter)]);
        assert!(!composing);
    }
}
