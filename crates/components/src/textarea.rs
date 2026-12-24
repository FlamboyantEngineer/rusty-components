//! Textarea: a plain framed multiline input (`specs/TEXTAREA.md`, after ui-components'
//! `Textarea`).

use std::fmt;

use egui::{IdSalt, Response, Ui, Widget};
use rusty_theme::Size;

use crate::{
    common::setters,
    field::FrameState,
    text_field::{TextBox, plain_text_box},
};

/// A framed multiline input without a label, description or message, as ui-components'
/// `Textarea` (RC-TEXTAREA-1): Enter inserts a line break. Name it from a label beside it with
/// [`Textarea::label`]; a labelled, validated value is a [`crate::TextField`] with
/// `multiline(true)`.
#[must_use = "add it with `ui.add(textarea)`"]
pub struct Textarea<'a> {
    value: &'a mut String,
    label: Option<String>,
    placeholder: Option<String>,
    rows: usize,
    max_rows: Option<usize>,
    size: Size,
    width: Option<f32>,
    invalid: bool,
    read_only: bool,
    enabled: bool,
    mono: bool,
    id_salt: Option<IdSalt>,
}

impl<'a> Textarea<'a> {
    /// A textarea editing `value`, two rows tall as a native one is.
    pub fn new(value: &'a mut String) -> Self {
        Self {
            value,
            label: None,
            placeholder: None,
            rows: 2,
            max_rows: None,
            size: Size::Md,
            width: None,
            invalid: false,
            read_only: false,
            enabled: true,
            mono: false,
            id_salt: None,
        }
    }

    setters! {
        /// The name assistive technology reads for the textarea.
        label(label: impl Into<String>) = Some(label.into());
        /// Muted text shown while the textarea is empty.
        placeholder(placeholder: impl Into<String>) = Some(placeholder.into());
    }

    /// The rows it shows at least (`rows`), and the most it grows to before it scrolls.
    pub fn rows(mut self, rows: usize, max_rows: Option<usize>) -> Self {
        self.rows = rows.max(1);
        self.max_rows = max_rows;
        self
    }

    /// The type size.
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// The width; the space available by default.
    pub fn width(mut self, width: f32) -> Self {
        self.width = crate::layout::bound(width);
        self
    }

    setters! {
        /// Draws the border in the danger color and marks the textarea invalid.
        invalid(invalid: bool) = invalid;
        /// Keeps the text selectable and copyable but refuses edits.
        read_only(read_only: bool) = read_only;
        /// Sets the text in the monospace face, as code.
        monospace(mono: bool) => mono = mono;
        /// Disables the textarea. `ui.add_enabled` does the same.
        enabled(enabled: bool) = enabled;
    }

    /// Names the textarea's kept state (caret, selection, scroll); its label, else its place, by
    /// default.
    pub fn id_salt(mut self, id_salt: impl std::hash::Hash + fmt::Debug) -> Self {
        self.id_salt = Some(IdSalt::new(id_salt));
        self
    }
}

impl Widget for Textarea<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let control_id = match (self.id_salt, &self.label) {
            (Some(salt), _) => ui.make_persistent_id(salt),
            (None, Some(label)) => ui.make_persistent_id(("textarea", label)),
            (None, None) => ui.next_auto_id(),
        };
        let frame = FrameState {
            disabled: !(self.enabled && ui.is_enabled()),
            ..FrameState::default()
        };
        let options = TextBox {
            size: self.size,
            placeholder: self.placeholder.as_deref(),
            multiline: true,
            min_rows: self.rows,
            max_rows: self.max_rows,
            read_only: self.read_only,
            mono: self.mono,
            ..TextBox::new(control_id, frame)
        };
        plain_text_box(
            ui,
            self.value,
            self.width,
            options,
            self.label.as_deref(),
            self.invalid,
        )
    }
}
