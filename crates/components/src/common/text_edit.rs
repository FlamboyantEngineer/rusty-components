//! A text edit without a frame of its own, for a control that draws the frame around it, and the
//! caret and selection of a text edit, which egui keeps under its id.

use crate::common::part::str_part;
use std::ops::Range;

use egui::{
    Align2, Color32, EventFilter, FontId, Frame, Id, Margin, Rect, TextBuffer, TextEdit, Ui, Vec2,
    text::{CCursor, CCursorRange},
    text_edit::{TextEditOutput, TextEditState},
};
use rusty_theme::Theme;

use super::{placeholder, reveal_focus_at, typing::before_edit};

/// Shows `edit` as tall as its text, its rows or its `min_size`: egui's style asks for a medium
/// control's height for every text edit, whatever `min_size` it is given.
pub(crate) fn show_unfloored(ui: &mut Ui, edit: TextEdit<'_>) -> TextEditOutput {
    let floor = std::mem::take(&mut ui.spacing_mut().interact_size.y);
    let output = edit.show(ui);
    ui.spacing_mut().interact_size.y = floor;
    output
}

/// How a frameless text edit looks. It does what every edit needs around egui's: its placeholder
/// takes the typed text's line, its caret stays inside the text ([`before_edit`]) and taking focus
/// scrolls its control into view.
pub(crate) struct BareText<'f> {
    pub id: Id,
    pub font: &'f FontId,
    pub width: f32,
    /// The text's color; the style's without one.
    pub color: Option<Color32>,
    pub placeholder: Option<&'f str>,
    /// The placeholder's color; muted without one.
    pub placeholder_color: Option<Color32>,
    pub margin: Margin,
    pub min_size: Vec2,
    pub align: Option<Align2>,
    /// The keys egui leaves to it while it has focus.
    pub keys: Option<EventFilter>,
    /// Enter gives the focus away, as egui's single line does.
    pub leaves_on_enter: bool,
    pub enabled: bool,
    /// The text takes focus to be read and copied, and no edit.
    pub locked: bool,
    /// The control's box, scrolled into view when the text takes focus; without one the control
    /// sees to it.
    pub frame: Option<Rect>,
}

impl<'f> BareText<'f> {
    /// An edit named `id` that takes edits, `width` wide.
    pub(crate) fn new(id: Id, font: &'f FontId, width: f32) -> Self {
        Self {
            id,
            font,
            width,
            color: None,
            placeholder: None,
            placeholder_color: None,
            margin: Margin::ZERO,
            min_size: Vec2::ZERO,
            align: None,
            keys: None,
            leaves_on_enter: false,
            enabled: true,
            locked: false,
            frame: None,
        }
    }

    /// Shows one line of `text`.
    pub(crate) fn show(&self, ui: &mut Ui, text: &mut String) -> TextEditOutput {
        self.show_edit(ui, text, |text| {
            let edit = TextEdit::singleline(text);
            if self.leaves_on_enter {
                edit
            } else {
                edit.return_key(None)
            }
        })
    }

    /// Shows `text` as lines, `rows` of them at least.
    pub(crate) fn show_lines(&self, ui: &mut Ui, text: &mut String, rows: usize) -> TextEditOutput {
        let output = self.show_edit(ui, text, |text| {
            TextEdit::multiline(text).desired_rows(rows)
        });
        super::keys::note_lines(&output.response.response);
        output
    }

    fn show_edit(
        &self,
        ui: &mut Ui,
        text: &mut String,
        edit: impl for<'t> FnOnce(&'t mut dyn TextBuffer) -> TextEdit<'t>,
    ) -> TextEditOutput {
        let before = before_edit(ui, self.id, text);
        let mut fixed;
        let mut edit = if self.locked {
            fixed = text.as_str();
            edit(&mut fixed)
        } else {
            edit(text)
        };
        edit = edit
            .id(self.id)
            // egui takes `margin` only from an edit without a frame of its own.
            .frame(Frame::NONE.inner_margin(self.margin))
            .font(self.font.clone())
            .desired_width(self.width)
            .min_size(self.min_size)
            .interactive(self.enabled);
        if let Some(color) = self.color {
            edit = edit.text_color(color);
        }
        if let Some(align) = self.align {
            edit = edit.align(align);
        }
        if let Some(keys) = self.keys {
            edit = edit.event_filter(keys);
        }
        if let Some(text) = self.placeholder {
            let color = self
                .placeholder_color
                .unwrap_or_else(|| Theme::of(ui).muted());
            edit = edit.hint_text(placeholder(ui, text, self.font, color));
        }
        let mut output = show_unfloored(ui, edit);
        before.settle(&mut output.response.response, text);
        if let Some(frame) = self.frame {
            reveal_focus_at(&output.response.response, frame);
        }
        output
    }
}

/// Selects the characters `chars` of the text edit `id`: its caret goes to their end.
pub(crate) fn select_chars(ui: &Ui, id: Id, chars: Range<usize>) {
    let mut state = TextEditState::load(ui.ctx(), id).unwrap_or_default();
    state.cursor.set_char_range(Some(CCursorRange::two(
        CCursor::new(chars.start),
        CCursor::new(chars.end),
    )));
    state.store(ui.ctx(), id);
}

/// Selects the whole `text` of the text edit `id`, so that typing replaces it.
pub(crate) fn select_all(ui: &Ui, id: Id, text: &str) {
    select_chars(ui, id, 0..text.chars().count());
}

/// Puts the caret of the text edit `id` after `at` characters.
pub(crate) fn set_caret(ui: &Ui, id: Id, at: usize) {
    select_chars(ui, id, at..at);
}

/// The byte offset of char `index` in `text`; past the end, its length.
pub(crate) fn char_to_byte(text: &str, index: usize) -> usize {
    text.char_indices()
        .nth(index)
        .map_or(text.len(), |(at, _)| at)
}

/// The chars `range` selects, in bytes of `text`, counted from its start once.
pub(crate) fn byte_range(text: &str, range: &egui::text::CCursorRange) -> Range<usize> {
    let [start, end] = range.sorted_cursors();
    let from = char_to_byte(text, start.index.0);
    let rest = str_part(text, from..);
    from..from + char_to_byte(rest, end.index.0 - start.index.0)
}

/// The char index of byte `at` in `text`; of the character it lies in when it is inside one, so an
/// offset into the text of a moment ago never ends the application (RC-CODE-EDITOR-1.11).
pub(crate) fn byte_to_char(text: &str, at: usize) -> usize {
    str_part(text, ..text.floor_char_boundary(at))
        .chars()
        .count()
}

/// The selection of the text edit `id` in bytes of `text`; the end of the text without one.
pub(crate) fn selected_bytes(ui: &Ui, id: Id, text: &str) -> Range<usize> {
    TextEditState::load(ui.ctx(), id)
        .and_then(|state| state.cursor.char_range())
        .map_or(text.len()..text.len(), |range| byte_range(text, &range))
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-CODE-EDITOR-1.11: an offset inside a character counts as the character's start.
    #[test]
    fn an_offset_inside_a_character_is_its_start() {
        assert_eq!(byte_to_char("aé日", 2), 1);
        assert_eq!(byte_to_char("aé日", 5), 2);
        assert_eq!(byte_to_char("aé日", 99), 3);
    }

    #[test]
    fn a_selection_is_the_same_place_in_bytes() {
        use egui::text::{CCursor, CCursorRange};
        let range = |from, to| {
            let range = CCursorRange::two(CCursor::new(from), CCursor::new(to));
            byte_range("aé日b", &range)
        };
        assert_eq!(range(1, 3), 1..6);
        assert_eq!(range(3, 1), 1..6);
        assert_eq!(range(2, 2), 3..3);
        assert_eq!(range(3, 99), 6..7);
    }
}
