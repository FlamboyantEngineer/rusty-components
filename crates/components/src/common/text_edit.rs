//! A text edit without a frame of its own, for a control that draws the frame around it, and the
//! caret and selection of a text edit, which egui keeps under its id.

use std::ops::Range;

use egui::{
    Align2, Color32, EventFilter, FontId, Frame, Id, Margin, Rect, TextBuffer, TextEdit, Ui, Vec2,
    text::{CCursor, CCursorRange},
    text_edit::{TextEditOutput, TextEditState},
};
use rusty_theme::Theme;

use super::{placeholder, reveal_focus_at, typing::before_edit};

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
        self.show_edit(ui, text, |text| {
            TextEdit::multiline(text).desired_rows(rows)
        })
    }

    fn show_edit(
        &self,
        ui: &mut Ui,
        text: &mut String,
        edit: impl for<'t> FnOnce(&'t mut dyn TextBuffer) -> TextEdit<'t>,
    ) -> TextEditOutput {
        before_edit(ui, self.id, text);
        let mut fixed;
        let mut edit = if self.locked {
            fixed = text.as_str();
            edit(&mut fixed)
        } else {
            edit(text)
        };
        edit = edit
            .id(self.id)
            .frame(Frame::NONE)
            .margin(self.margin)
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
        let mut output = edit.show(ui);
        if self.locked {
            // egui says a refused key changed its text, though nothing did.
            let response = &mut output.response.response;
            *response = crate::input_group::unchanged(response.clone());
        }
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

/// The selection of the text edit `id` in bytes of `text`; the end of the text without one.
pub(crate) fn selected_bytes(ui: &Ui, id: Id, text: &str) -> Range<usize> {
    let byte = |chars: usize| {
        text.char_indices()
            .nth(chars)
            .map_or(text.len(), |(at, _)| at)
    };
    TextEditState::load(ui.ctx(), id)
        .and_then(|state| state.cursor.char_range())
        .map_or(text.len()..text.len(), |range| {
            let [from, to] = range.sorted_cursors();
            byte(from.index.0)..byte(to.index.0)
        })
}
