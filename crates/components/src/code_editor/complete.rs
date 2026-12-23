//! The editor's completions (RC-CODE-EDITOR-4): the word before the caret, lookups in a
//! vocabulary or a source, the keys of the open list, insertion and snippet fields.

use std::ops::Range;

use egui::{Galley, Id, Key, Modifiers, Pos2, Rect, Ui, text::CCursor};

use super::{
    CodeEditor, Memory, apply_edit, byte_to_char, changed_range,
    edit::{edit, normalize_line_breaks},
    tools::{select, selection},
};
use crate::{Completion, CompletionList, completion_list::completion_option_id, match_completions};

/// What a completion source is asked (`completions` as a function).
#[derive(Clone, Copy, Debug)]
pub struct CompletionRequest<'s> {
    /// The source.
    pub value: &'s str,
    /// The caret, in bytes.
    pub caret: usize,
    /// The identifier-like word before the caret.
    pub query: &'s str,
    /// The reader asked (Ctrl+Space).
    pub explicit: bool,
}

/// A completion source's answer: the options, and the text they replace.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CompletionAnswer {
    /// The completions.
    pub options: Vec<Completion>,
    /// Where the replaced text starts, in bytes; the start of the word before the caret by
    /// default.
    pub from: Option<usize>,
    /// Where it ends; the caret by default.
    pub to: Option<usize>,
    /// Whether the options are matched against the text from `from` to the caret (the default).
    pub filter: bool,
}

impl CompletionAnswer {
    /// An answer of `options` that replace the word before the caret.
    pub fn new(options: Vec<Completion>) -> Self {
        Self {
            options,
            from: None,
            to: None,
            filter: true,
        }
    }

    /// The options replace the text from byte `from`.
    #[must_use]
    pub fn from(mut self, from: usize) -> Self {
        self.from = Some(from);
        self
    }

    /// The options replace the text up to byte `to`.
    #[must_use]
    pub fn to(mut self, to: usize) -> Self {
        self.to = Some(to);
        self
    }

    /// `false` shows the options as given, unmatched.
    #[must_use]
    pub fn filter(mut self, filter: bool) -> Self {
        self.filter = filter;
        self
    }
}

/// A caller's completion source, called on each edit, caret move and Ctrl+Space.
pub type CodeCompletionSource<'a> = &'a dyn Fn(&CompletionRequest<'_>) -> Option<CompletionAnswer>;

/// Where the editor's completions come from.
#[derive(Clone, Copy, Default)]
pub(super) enum Completions<'a> {
    #[default]
    None,
    Vocabulary(&'a [Completion]),
    Source(CodeCompletionSource<'a>),
}

/// The open list: the options matched for a text and caret, and the text they replace.
#[derive(Clone, Debug)]
pub(super) struct Open {
    hash: u64,
    caret: usize,
    from: usize,
    to: usize,
    options: Vec<Completion>,
}

/// Snippet fields being stepped through (RC-CODE-EDITOR-4.8).
#[derive(Clone, Debug)]
pub(super) struct Snippet {
    fields: Vec<Range<usize>>,
    /// The field the caret is in; `fields.len()` for the end of the insertion.
    current: usize,
    end: usize,
    /// The source as the stepping last saw it, to tell an edit inside the field from others.
    before: String,
}

/// What the completions keep between frames.
#[derive(Clone, Debug, Default)]
pub(super) struct CompletionMemory {
    pub open: Option<Open>,
    pub active: usize,
    /// The list was drawn last frame: Enter and Tab may insert.
    pub shown: bool,
    /// The active option moved by key: the list scrolls to it.
    pub scroll: bool,
    /// The selection last frame, to notice a caret move.
    pub selection: Option<Range<usize>>,
    pub snippet: Option<Snippet>,
    /// Where the list was drawn.
    pub list_rect: Option<Rect>,
    /// The editor inserted an option this frame: the edit opens no list.
    pub inserted: bool,
}

/// The identifier-like word ending at `caret`: the run of letters, digits, `_`, `$` and `.`
/// before it, from its first letter, `_` or `$`. Answers where it starts.
pub(super) fn word_start(value: &str, caret: usize) -> usize {
    let before = value.get(..caret).unwrap_or_default();
    let run = before
        .char_indices()
        .rev()
        .take_while(|(_, c)| c.is_alphanumeric() || matches!(c, '_' | '$' | '.'))
        .last()
        .map_or(caret, |(at, _)| at);
    before
        .get(run..)
        .unwrap_or_default()
        .char_indices()
        .find(|(_, c)| c.is_alphabetic() || matches!(c, '_' | '$'))
        .map_or(caret, |(at, _)| run + at)
}

/// A snippet's text with its fields' defaults, and where each field sits in it: `${…}` holds a
/// field's default; a backslash quotes `$`, `}` or a backslash.
pub(super) fn parse_snippet(snippet: &str) -> (String, Vec<Range<usize>>) {
    let mut fields = Vec::new();
    let mut text = String::new();
    let mut field: Option<(usize, usize)> = None;
    let mut chars = snippet.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        if c == '\\'
            && let Some(&(_, quoted)) = chars.peek()
            && matches!(quoted, '\\' | '$' | '}')
        {
            text.push(quoted);
            chars.next();
            continue;
        }
        if field.is_none() && c == '$' && chars.peek().is_some_and(|(_, next)| *next == '{') {
            field = Some((text.len(), at));
            chars.next();
            continue;
        }
        if c == '}'
            && let Some((start, _)) = field.take()
        {
            fields.push(start..text.len());
            continue;
        }
        text.push(c);
    }
    if let Some((start, source)) = field {
        text.truncate(start);
        text.push_str(snippet.get(source..).unwrap_or_default());
    }
    (text, fields)
}

/// Indents every line of a multiline insertion after the first by `indentation`, moving its
/// fields along.
pub(super) fn indent_insertion(
    (text, fields): (String, Vec<Range<usize>>),
    indentation: &str,
) -> (String, Vec<Range<usize>>) {
    if indentation.is_empty() || !text.contains('\n') {
        return (text, fields);
    }
    let shift = |offset: usize| {
        offset + indentation.len() * text.get(..offset).unwrap_or_default().matches('\n').count()
    };
    let fields = fields
        .iter()
        .map(|field| shift(field.start)..shift(field.end))
        .collect();
    (text.replace('\n', &format!("\n{indentation}")), fields)
}

/// Keeps focus in the text area after the editor took a Tab, which egui would otherwise follow.
fn keep_focus(ui: &Ui) {
    ui.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
}

impl CodeEditor<'_> {
    /// Looks the completions up at `caret` (RC-CODE-EDITOR-4.1, 4.6): `after_edit` for an edit,
    /// `explicit` for Ctrl+Space; a bare caret move shows nothing for an empty word.
    fn look_up(&self, caret: usize, explicit: bool, after_edit: bool) -> Option<Open> {
        let value = self.value.as_str();
        let start = word_start(value, caret);
        let query = value.get(start..caret).unwrap_or_default();
        let (from, to, options) = match self.completions {
            Completions::None => return None,
            Completions::Vocabulary(vocabulary) => {
                if query.is_empty() && !explicit {
                    return None;
                }
                let options = match_completions(vocabulary, query)
                    .into_iter()
                    .cloned()
                    .collect();
                (start, caret, options)
            }
            Completions::Source(source) => {
                let answer = source(&CompletionRequest {
                    value,
                    caret,
                    query,
                    explicit,
                })?;
                // An offset inside a character takes the whole character.
                let from = value.floor_char_boundary(answer.from.unwrap_or(start).min(caret));
                let to = answer.to.unwrap_or(caret).clamp(caret, value.len());
                let to = value.ceil_char_boundary(to);
                let typed = value.get(from..caret).unwrap_or_default();
                let options = if !answer.filter {
                    answer.options
                } else if typed.is_empty() {
                    if !(explicit || after_edit) {
                        return None;
                    }
                    answer.options
                } else {
                    match_completions(&answer.options, typed)
                        .into_iter()
                        .cloned()
                        .collect()
                };
                (from, to, options)
            }
        };
        (!options.is_empty()).then(|| Open {
            hash: egui::util::hash(value),
            caret,
            from,
            to,
            options,
        })
    }

    /// Whether the editor has completions to offer.
    pub(super) fn completes(&self) -> bool {
        !matches!(self.completions, Completions::None)
    }

    /// The keys the completions take before the text area (RC-CODE-EDITOR-4.3, 4.8): snippet
    /// stepping, Ctrl+Space, the open list's arrows, Enter, Tab and Escape, and Tab revealing the
    /// list. Answers whether the source changed.
    pub(super) fn completion_keys(&mut self, ui: &Ui, text_id: Id, memory: &mut Memory) -> bool {
        let hash = egui::util::hash(self.value.as_str());
        let current = selection(ui, text_id, self.value);
        let open = memory
            .completion
            .open
            .as_ref()
            .is_some_and(|open| open.hash == hash && current == (open.caret..open.caret));
        if !open {
            memory.completion.open = None;
        }
        if ui.input(|input| input.key_pressed(Key::Escape)) {
            // RC-CODE-EDITOR-4.8: Escape ends the stepping.
            memory.completion.snippet = None;
        }
        if !open && self.step_snippet(ui, text_id, &current, memory) {
            return false;
        }
        if ui.input_mut(|input| input.consume_key(Modifiers::CTRL, Key::Space)) {
            // RC-CODE-EDITOR-4.2: Ctrl+Space opens the list whatever the word before the caret.
            memory.completion.open = self.look_up(current.end, true, false);
            memory.completion.active = 0;
            memory.completion.shown = false;
            return false;
        }
        if open {
            return self.open_list_keys(ui, text_id, memory);
        }
        // RC-CODE-EDITOR-4.3: without `indent_with_tab`, Tab shows the completions at the
        // caret without inserting; with nothing to show it moves focus as usual.
        let tab = ui.input(|input| {
            input.events.iter().any(|event| {
                matches!(event, egui::Event::Key { key: Key::Tab, pressed: true, modifiers, .. }
                    if modifiers.matches_exact(Modifiers::NONE))
            })
        });
        if tab && !self.indent_with_tab && current.is_empty() {
            let found = self.look_up(current.end, false, true);
            if found.is_some() {
                ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Tab));
                keep_focus(ui);
                memory.completion.open = found;
                memory.completion.active = 0;
                memory.completion.shown = false;
            }
        }
        false
    }

    /// The open list's keys: Down and Up arrows move the active option, wrapping; Enter or Tab
    /// insert it once the list is on screen; Escape closes the list until the next edit.
    fn open_list_keys(&mut self, ui: &Ui, text_id: Id, memory: &mut Memory) -> bool {
        let count = memory
            .completion
            .open
            .as_ref()
            .map_or(0, |open| open.options.len());
        let (down, up, enter, tab, escape) = ui.input_mut(|input| {
            (
                input.consume_key(Modifiers::NONE, Key::ArrowDown),
                input.consume_key(Modifiers::NONE, Key::ArrowUp),
                input.consume_key(Modifiers::NONE, Key::Enter),
                input.consume_key(Modifiers::NONE, Key::Tab),
                input.consume_key(Modifiers::NONE, Key::Escape),
            )
        });
        if tab {
            keep_focus(ui);
        }
        let choose = enter || tab;
        let completion = &mut memory.completion;
        if count > 0 && (down || up) {
            completion.active = if down {
                (completion.active + 1) % count
            } else {
                (completion.active + count - 1) % count
            };
            completion.scroll = true;
        }
        if escape {
            completion.open = None;
            return false;
        }
        if choose && completion.shown {
            let index = completion.active;
            return self.insert(ui, text_id, index, memory);
        }
        false
    }

    /// Inserts option `index` of the open list (RC-CODE-EDITOR-4.4, 4.8): its snippet or label in
    /// place of the text it completes, as one editor edit, then selects the first field or puts
    /// the caret after it, and closes the list.
    fn insert(&mut self, ui: &Ui, text_id: Id, index: usize, memory: &mut Memory) -> bool {
        let Some(open) = memory.completion.open.take() else {
            return false;
        };
        let Some(completion) = open.options.get(index) else {
            return false;
        };
        // RC-CODE-EDITOR-4.4: an answer for other text never edits this one.
        if open.hash != egui::util::hash(self.value.as_str()) {
            return false;
        }
        let (text, fields) = match &completion.insert_text {
            Some(snippet) => parse_snippet(&normalize_line_breaks(snippet)),
            None => (normalize_line_breaks(&completion.label), Vec::new()),
        };
        let line_start = self
            .value
            .get(..open.from)
            .unwrap_or_default()
            .rfind('\n')
            .map_or(0, |at| at + 1);
        let indentation: String = self
            .value
            .get(line_start..)
            .unwrap_or_default()
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .collect();
        let (text, fields) = indent_insertion((text, fields), &indentation);
        let from = open.from;
        let end = from + text.len();
        let fields: Vec<Range<usize>> = fields
            .into_iter()
            .map(|field| from + field.start..from + field.end)
            .collect();
        let selected = fields.first().cloned().unwrap_or(end..end);
        apply_edit(
            ui,
            text_id,
            self.value,
            &edit(open.from..open.to, text, selected),
        );
        memory.completion.snippet = (!fields.is_empty()).then(|| Snippet {
            fields,
            current: 0,
            end,
            before: self.value.clone(),
        });
        memory.completion.shown = false;
        memory.completion.inserted = true;
        true
    }

    /// Tab and Shift+Tab while the selection stays in the current snippet field: the next field,
    /// then the end of the insertion; the previous field. Answers whether it took the key.
    fn step_snippet(
        &self,
        ui: &Ui,
        text_id: Id,
        current: &Range<usize>,
        memory: &mut Memory,
    ) -> bool {
        let Some(snippet) = &mut memory.completion.snippet else {
            return false;
        };
        let field = snippet
            .fields
            .get(snippet.current)
            .cloned()
            .unwrap_or(snippet.end..snippet.end);
        let inside = current.start >= field.start && current.end <= field.end;
        let (forward, back) = ui.input(|input| {
            (
                input.key_pressed(Key::Tab) && input.modifiers.matches_exact(Modifiers::NONE),
                input.key_pressed(Key::Tab) && input.modifiers.matches_exact(Modifiers::SHIFT),
            )
        });
        if !(forward || back) {
            return false;
        }
        let last = snippet.fields.len();
        if !inside || (forward && snippet.current >= last) || (back && snippet.current == 0) {
            memory.completion.snippet = None;
            return false;
        }
        snippet.current = if forward {
            snippet.current + 1
        } else {
            snippet.current - 1
        };
        let target = snippet
            .fields
            .get(snippet.current)
            .cloned()
            .unwrap_or(snippet.end..snippet.end);
        select(ui, text_id, self.value, &target);
        ui.input_mut(|input| {
            input.consume_key(Modifiers::NONE, Key::Tab);
            input.consume_key(Modifiers::SHIFT, Key::Tab);
        });
        keep_focus(ui);
        true
    }

    /// After the text area: an edit or a caret move looks the completions up again, an edit
    /// outside the current snippet field ends the stepping, and the open list draws at the caret.
    /// Answers whether a press on the list inserted an option.
    pub(super) fn after_text_area(
        &mut self,
        ui: &Ui,
        id: Id,
        text_id: Id,
        (focused, edited): (bool, bool),
        (galley, galley_pos, selection): (&Galley, Pos2, Option<&Range<usize>>),
        memory: &mut Memory,
    ) -> bool {
        // RC-CODE-EDITOR-4.2: the text area autocompletes from a list.
        ui.ctx().accesskit_node_builder(text_id, |node| {
            node.set_auto_complete(egui::accesskit::AutoComplete::List);
            node.set_has_popup(egui::accesskit::HasPopup::Listbox);
        });
        self.follow_snippet(focused, memory);
        let inserted = std::mem::take(&mut memory.completion.inserted);
        let moved = memory.completion.selection.as_ref() != selection;
        let editable = self.enabled && !self.read_only;
        // A press on the list keeps the text area focused (RC-CODE-EDITOR-4.3).
        let on_list = memory.completion.open.is_some()
            && ui.input(|input| {
                (input.pointer.any_down() || input.pointer.any_released())
                    && input.pointer.interact_pos().is_some_and(|pos| {
                        memory
                            .completion
                            .list_rect
                            .is_some_and(|rect| rect.contains(pos))
                    })
            });
        if on_list && !focused {
            ui.memory_mut(|m| m.request_focus(text_id));
        }
        let focused = focused || on_list;
        if !on_list {
            memory.completion.selection = selection.cloned();
        }
        if !focused || !editable || memory.composing {
            memory.completion.open = None;
            memory.completion.shown = false;
            return false;
        }
        match selection {
            // An edit made while the pointer holds an option leaves the list to another text.
            _ if on_list => {
                let hash = egui::util::hash(self.value.as_str());
                memory.completion.open.take_if(|open| open.hash != hash);
            }
            Some(range) if range.is_empty() => {
                if (edited || moved) && !inserted {
                    let caret = range.start;
                    let keep_open = memory.completion.open.is_some();
                    memory.completion.open = self.look_up(caret, false, edited);
                    if !keep_open {
                        memory.completion.active = 0;
                        memory.completion.shown = false;
                    }
                }
            }
            _ => memory.completion.open = None,
        }
        let Some(open) = memory.completion.open.clone() else {
            memory.completion.shown = false;
            return false;
        };
        if memory.completion.active >= open.options.len() {
            memory.completion.active = 0;
        }
        let caret = galley
            .pos_from_cursor(CCursor::new(byte_to_char(self.value, open.caret)))
            .translate(galley_pos.to_vec2());
        let anchor = Rect::from_min_max(caret.min, caret.max + egui::vec2(1.0, 0.0));
        let anchor = crate::common::layer::on_screen(ui.ctx(), ui.layer_id(), anchor);
        let items: Vec<&Completion> = open.options.iter().collect();
        let list_id = id.with("completions");
        let shown = CompletionList::new(list_id, anchor, &items)
            .active(Some(memory.completion.active))
            .flip(self.flip_completions)
            .scroll_to_active(std::mem::take(&mut memory.completion.scroll))
            .show(ui.ctx());
        memory.completion.shown = shown.is_some();
        memory.completion.list_rect = shown.as_ref().map(|shown| shown.rect);
        let active = memory.completion.active;
        ui.ctx().accesskit_node_builder(text_id, |node| {
            node.set_active_descendant(completion_option_id(list_id, active).accesskit_id());
            node.push_controlled(list_id.accesskit_id());
        });
        let Some(shown) = shown else {
            return false;
        };
        if let Some(index) = shown.hovered {
            memory.completion.active = index;
        }
        if shown.pressed_inside {
            ui.memory_mut(|m| m.request_focus(text_id));
        }
        if let Some(index) = shown.action {
            ui.ctx().request_repaint();
            return self.insert(ui, text_id, index, memory);
        }
        false
    }

    /// Ends the snippet stepping on a change outside the current field, on losing focus or once
    /// the editor is locked; an edit inside the field moves the later fields along.
    fn follow_snippet(&self, focused: bool, memory: &mut Memory) {
        let editable = self.enabled && !self.read_only;
        let Some(snippet) = &mut memory.completion.snippet else {
            return;
        };
        if !focused || !editable {
            memory.completion.snippet = None;
            return;
        }
        if snippet.before == *self.value {
            return;
        }
        let (changed, old_end) = changed_range(&snippet.before, self.value);
        let Some(field) = snippet.fields.get(snippet.current).cloned() else {
            memory.completion.snippet = None;
            return;
        };
        if changed.start < field.start || old_end > field.end {
            memory.completion.snippet = None;
            return;
        }
        let shift = |at: usize| at + changed.end - old_end;
        let current = snippet.current;
        if let Some(edited) = snippet.fields.get_mut(current) {
            edited.end = shift(field.end);
        }
        for later in snippet.fields.get_mut(current + 1..).unwrap_or_default() {
            *later = shift(later.start)..shift(later.end);
        }
        snippet.end = shift(snippet.end);
        snippet.before.clone_from(self.value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_word_starts_at_a_letter() {
        assert_eq!(word_start("let total.su", 12), 4);
        assert_eq!(word_start("1.5ab", 5), 3);
        assert_eq!(word_start("a + ", 4), 4);
        assert_eq!(word_start("$el", 3), 0);
    }

    #[test]
    fn snippets_read_fields_and_quotes() {
        assert_eq!(
            parse_snippet("for (${item} of ${items}) {}"),
            ("for (item of items) {}".to_owned(), vec![5..9, 13..18])
        );
        assert_eq!(
            parse_snippet(r"\${x} \\ \}"),
            (r"${x} \ }".to_owned(), vec![])
        );
        assert_eq!(parse_snippet("a ${open"), ("a ${open".to_owned(), vec![]));
        assert_eq!(
            indent_insertion(("a\nx\ny".to_owned(), vec![2..3, 4..5]), "  "),
            ("a\n  x\n  y".to_owned(), vec![4..5, 8..9])
        );
    }
}
