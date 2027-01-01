//! The keys a focused, editable code editor takes before its text area sees them
//! (RC-CODE-EDITOR-1.9, 6.1 to 6.4), in the order typed: the editor acts on its keys up to the
//! first event left for egui that edits the text or moves the caret, and leaves the rest to egui so
//! the text comes out in the order typed (after the editor of alumina-code, `indent.rs`).

use crate::common::{keys::take_exact, part::str_part};
use std::ops::Range;

use super::indent::{Edit, Level, backspace, close, indent, newline, outdent};
use egui::{Event, FocusDirection, Id, ImeEvent, Key, Modifiers, Ui};

use super::{Memory, apply_edit, edit};

/// How the editor treats its keys.
pub(crate) struct Options {
    pub multiline: bool,
    pub indent: Level,
    pub indent_with_tab: bool,
    pub auto_close_brackets: bool,
    pub submits: bool,
}

/// What the keys did.
#[derive(Default)]
pub(crate) struct Outcome {
    pub changed: bool,
    pub submitted: Option<String>,
}

/// A key the editor may take.
#[derive(Clone, Copy)]
enum Press {
    Enter,
    /// Ctrl+Enter or Cmd+Enter.
    CommandEnter,
    /// Tab, or Shift+Tab with `true`.
    Tab(bool),
    Backspace,
    Escape,
    Typed(char),
}

#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "egui's keys: only the named ones act here, and egui adds more"
)]
fn press(event: &Event) -> Option<Press> {
    match event {
        Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } => {
            let none = modifiers.matches_exact(Modifiers::NONE);
            match key {
                Key::Enter if none => Some(Press::Enter),
                Key::Enter if modifiers.matches_exact(Modifiers::COMMAND) => {
                    Some(Press::CommandEnter)
                }
                Key::Backspace if none => Some(Press::Backspace),
                Key::Tab if none => Some(Press::Tab(false)),
                Key::Tab if modifiers.matches_exact(Modifiers::SHIFT) => Some(Press::Tab(true)),
                Key::Escape if none => Some(Press::Escape),
                _ => None,
            }
        }
        Event::Text(text) => {
            let mut chars = text.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => Some(Press::Typed(c)),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Whether `event`, left for egui, edits the text or moves the caret.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "egui's input events: this reads only the ones it names, and egui adds more"
)]
fn egui_edits(event: &Event) -> bool {
    match event {
        Event::Text(_) | Event::Paste(_) | Event::Cut | Event::Ime(_) => true,
        Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } => {
            modifiers.ctrl
                || modifiers.command
                || modifiers.mac_cmd
                || matches!(
                    key,
                    Key::ArrowUp
                        | Key::ArrowDown
                        | Key::ArrowLeft
                        | Key::ArrowRight
                        | Key::Home
                        | Key::End
                        | Key::PageUp
                        | Key::PageDown
                        | Key::Backspace
                        | Key::Delete
                        | Key::Enter
                )
        }
        _ => false,
    }
}

/// Follows the input method through this frame's events, dropping an Enter that commits a
/// conversion. Answers whether this frame belongs to the input method (RC-CODE-EDITOR-6.1).
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "egui's input events: this reads only the ones it names, and egui adds more"
)]
fn input_method(events: &mut Vec<Event>, memory: &mut Memory) -> bool {
    let mut ime = false;
    let composing = &mut memory.composing;
    events.retain(|event| match event {
        Event::Ime(ImeEvent::Preedit { text, .. }) => {
            ime = true;
            *composing = !text.is_empty();
            true
        }
        Event::Ime(ImeEvent::Commit(_)) => {
            ime = true;
            *composing = false;
            true
        }
        Event::Text(_) => {
            *composing = false;
            true
        }
        Event::Key {
            key: Key::Enter,
            pressed: true,
            ..
        } => !*composing,
        _ => true,
    });
    ime || memory.composing
}

/// A page key: which way it goes and whether it takes the selection along.
#[derive(Clone, Copy)]
pub(crate) struct Page {
    pub down: bool,
    pub selects: bool,
}

/// Takes Page Up or Page Down, with Shift or without, which egui's text area leaves alone
/// (RC-CODE-EDITOR-6.7).
pub(crate) fn take_page(ui: &Ui, memory: &mut Memory) -> Option<Page> {
    if memory.composing {
        return None;
    }
    let page = ui.input_mut(|input| {
        [
            (Key::PageDown, true, Modifiers::NONE),
            (Key::PageUp, false, Modifiers::NONE),
            (Key::PageDown, true, Modifiers::SHIFT),
            (Key::PageUp, false, Modifiers::SHIFT),
        ]
        .into_iter()
        .find(|&(key, _, modifiers)| take_exact(input, modifiers, key))
        .map(|(_, down, modifiers)| Page {
            down,
            selects: modifiers.shift,
        })
    });
    memory.escaped &= page.is_none();
    page
}

/// Takes the editor's keys out of this frame's input and applies their edits to `text`.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "egui's input events: this reads only the ones it names, and egui adds more"
)]
pub(crate) fn take_keys(
    ui: &Ui,
    id: Id,
    text: &mut String,
    options: &Options,
    memory: &mut Memory,
) -> Outcome {
    let mut outcome = Outcome::default();
    if ui.input_mut(|input| input_method(&mut input.events, memory)) {
        return outcome;
    }
    let presses: Vec<(usize, Press)> = ui.input(|input| {
        let mut presses = Vec::new();
        for (at, event) in input.events.iter().enumerate() {
            match press(event) {
                Some(press) => presses.push((at, press)),
                None if egui_edits(event) => break,
                None => {}
            }
        }
        presses
    });
    // Any key but Escape and Tab ends what Escape started.
    let other_key = ui.input(|input| {
        input.events.iter().any(|event| match event {
            Event::Key {
                key, pressed: true, ..
            } => !matches!(key, Key::Escape | Key::Tab),
            Event::Text(_) | Event::Paste(_) => true,
            _ => false,
        })
    });
    if other_key {
        memory.escaped = false;
    }
    if presses.is_empty() && memory.closers.is_empty() {
        return outcome;
    }
    let mut sel = edit::selection(ui, id, text).unwrap_or(text.len()..text.len());
    forget_passed_closers(text, sel.start, memory);
    let unit = options.indent;
    let mut taken = 0;
    let mut tabbed = false;
    for (at, press) in presses {
        let found: Option<Edit> = match press {
            Press::Escape => {
                memory.escaped = true;
                continue;
            }
            Press::Enter if !options.multiline => {
                if options.submits {
                    outcome.submitted = Some(text.clone());
                }
                // Enter inserts no line break; without submission it reaches the caller.
                if options.submits {
                    ui.input_mut(|input| input.events.remove(at - taken));
                    taken += 1;
                }
                continue;
            }
            Press::Enter => Some(newline(text, sel.clone(), unit)),
            Press::CommandEnter => {
                if options.submits && options.multiline {
                    outcome.submitted = Some(text.clone());
                    ui.input_mut(|input| input.events.remove(at - taken));
                    taken += 1;
                    continue;
                }
                break;
            }
            Press::Tab(back) => {
                if !options.indent_with_tab || memory.escaped || !options.multiline {
                    // Tab moves focus as usual.
                    continue;
                }
                tabbed = true;
                if back {
                    outdent(text, sel.clone(), unit)
                } else {
                    indent(text, sel.clone(), unit)
                }
            }
            Press::Backspace => {
                let pair = options
                    .auto_close_brackets
                    .then(|| edit::delete_pair(text, sel.clone()))
                    .flatten();
                match pair.or_else(|| backspace(text, sel.clone(), unit)) {
                    Some(found) => Some(found),
                    None => break,
                }
            }
            Press::Typed(c) => match typed(text, sel.clone(), c, options, memory, unit) {
                Some(found) => Some(found),
                None => break,
            },
        };
        ui.input_mut(|input| input.events.remove(at - taken));
        taken += 1;
        if let Some(found) = found {
            track_closers(text, &found, press, memory);
            apply_edit(ui, id, text, &found);
            sel = found.selection.clone();
            outcome.changed = true;
        }
    }
    if tabbed {
        // The Tab was the editor's: focus stays.
        ui.memory_mut(|m| m.move_focus(FocusDirection::None));
    }
    outcome
}

/// A typed character's edit: stepping over a closer the editor inserted, a pair, or a closer that
/// takes a level off a blank indented line.
fn typed(
    text: &str,
    sel: Range<usize>,
    c: char,
    options: &Options,
    memory: &Memory,
    unit: Level,
) -> Option<Edit> {
    if options.auto_close_brackets && sel.is_empty() {
        let at = text.len() - sel.start;
        if memory.closers.contains(&at)
            && let Some(step) = edit::skip_closer(text, sel.start, c)
        {
            return Some(step);
        }
    }
    if options.auto_close_brackets
        && let Some(pair) = edit::insert_pair(text, sel.clone(), c)
    {
        return Some(pair);
    }
    if options.multiline && edit::is_closer(c) {
        return close(text, sel, c, unit);
    }
    None
}

/// Remembers the closer an inserted pair put after the caret, as its distance from the end.
fn track_closers(text: &str, found: &Edit, press: Press, memory: &mut Memory) {
    if let Press::Typed(c) = press
        && found.replace.is_empty()
        && found.with.chars().count() == 2
        && found.with.starts_with(c)
    {
        let closer_at = found.replace.start + c.len_utf8();
        let len_after = text.len() + found.with.len();
        memory.closers.push(len_after - closer_at);
    }
}

/// Forgets the closers the caret has moved past, or that are gone.
fn forget_passed_closers(text: &str, caret: usize, memory: &mut Memory) {
    memory.closers.retain(|&distance| {
        distance <= text.len() && {
            let at = text.len() - distance;
            caret <= at
                && str_part(text, at..)
                    .chars()
                    .next()
                    .is_some_and(|c| matches!(c, ')' | ']' | '}' | '"' | '\'' | '`'))
        }
    });
}
