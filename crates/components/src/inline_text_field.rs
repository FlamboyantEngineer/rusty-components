//! Inline text field: a one-line draft of short text edited where it is read, such as a
//! caption (`specs/INLINE-TEXT-FIELD.md`, after ui-components' `InlineTextField`).

use std::fmt;

use crate::common::keys::{CommitKeys, CommitRule, commit_keys};
use egui::{
    Frame, IdSalt, Key, Margin, Modifiers, Response, Sense, Stroke, StrokeKind, TextEdit, Ui,
    Widget as _, vec2,
};
use rusty_theme::{Theme, Weight};

use crate::common::focus_visible;

/// How the last key settled the draft, so the blur that follows commits nothing twice
/// (RC-INLINE-TEXT-FIELD-1.2, 1.3).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Settled {
    #[default]
    Open,
    Committed(String),
    Discarded,
}

/// What an inline text field keeps between frames.
#[derive(Clone, Debug, Default)]
struct Draft {
    /// The `value` the draft started from.
    base: String,
    text: String,
    /// The text last committed from this draft.
    committed: Option<String>,
    settled: Settled,
    focused: bool,
    composing: bool,
}

/// A borderless one-line field for short text edited in place, as ui-components'
/// `InlineTextField` (RC-INLINE-TEXT-FIELD-1): always editable, it shows a frame on hover and
/// focus, keeps a draft of `value`, commits it on Enter and when focus leaves with a change, and
/// puts `value` back on Escape. It draws no label: name it with [`InlineTextField::new`]'s label.
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// # let mut caption = String::from("A caption");
/// use rusty_components::InlineTextField;
/// let edit = InlineTextField::new("Caption", &caption).show(ui);
/// if let Some(text) = edit.committed {
///     caption = text;
/// }
/// # });
/// ```
#[must_use = "show it with `.show(ui)`"]
pub struct InlineTextField<'a> {
    label: String,
    value: &'a str,
    placeholder: Option<String>,
    read_only: bool,
    width: Option<f32>,
    id_salt: Option<IdSalt>,
}

/// What [`InlineTextField::show`] reports.
#[derive(Debug)]
pub struct InlineTextFieldResponse {
    /// The text box's response.
    pub response: Response,
    /// The draft committed this frame (`onCommit`): every Enter, changed or not, and focus leaving
    /// a draft that differs from `value`.
    pub committed: Option<String>,
    /// Escape put the draft back to `value` this frame (`onCancel`).
    pub cancelled: bool,
    /// The draft differs from `value` (`data-dirty`).
    pub dirty: bool,
}

impl<'a> InlineTextField<'a> {
    /// A field named `label` holding a draft of the committed `value`.
    pub fn new(label: impl Into<String>, value: &'a str) -> Self {
        Self {
            label: label.into(),
            value,
            placeholder: None,
            read_only: false,
            width: None,
            id_salt: None,
        }
    }

    /// A hint shown while the field is empty.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// Shows the text without letting it change; nothing commits or cancels
    /// (RC-INLINE-TEXT-FIELD-1.6).
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// The width; the space available by default (`width: 100%`).
    pub fn width(mut self, width: f32) -> Self {
        self.width = crate::layout::bound(width);
        self
    }

    /// Names the draft's kept state; the label by default.
    pub fn id_salt(mut self, id_salt: impl std::hash::Hash + fmt::Debug) -> Self {
        self.id_salt = Some(IdSalt::new(id_salt));
        self
    }

    /// Draws the field.
    pub fn show(self, ui: &mut Ui) -> InlineTextFieldResponse {
        let theme = Theme::of(ui);
        let salt = self
            .id_salt
            .unwrap_or_else(|| IdSalt::new(("inline-text-field", &self.label)));
        let id = ui.make_persistent_id(salt);
        let memory_id = id.with("draft");
        let mut draft: Draft = crate::common::memory::recall_settled(ui.ctx(), memory_id)
            .unwrap_or_else(|| Draft {
                base: self.value.to_owned(),
                text: self.value.to_owned(),
                ..Draft::default()
            });
        // A new value replaces an unchanged draft, or one still holding what it committed
        // (RC-INLINE-TEXT-FIELD-1.4).
        if draft.base != self.value {
            let edited = draft.text != draft.base && Some(&draft.text) != draft.committed.as_ref();
            if !edited {
                self.value.clone_into(&mut draft.text);
            }
            self.value.clone_into(&mut draft.base);
        }

        // Enter and Escape, read before the text edit; an input method's own Enter is left alone.
        let CommitKeys { enter, escape } = commit_keys(
            ui,
            draft.focused && !self.read_only,
            &mut draft.composing,
            CommitRule::default(),
        );
        // The keys are the field's: a host reading them after it sees nothing
        // (RC-INLINE-TEXT-FIELD-1.5). With nothing to put back, Escape goes on to what holds the
        // field.
        let reverts = escape && draft.text != self.value;
        if enter || reverts {
            ui.input_mut(|input| {
                input.consume_key(Modifiers::NONE, Key::Enter);
                input.consume_key(Modifiers::NONE, Key::Escape);
            });
        }

        // `.ui-inline-text-field { padding: 2px 4px; border: 1px solid transparent }`.
        let font = theme.font(theme.tokens.font_size_md, Weight::Regular);
        let width = self.width.unwrap_or_else(|| ui.available_width());
        let line = crate::common::edit_line(ui, &font);
        crate::common::typing::before_edit(ui, id, &draft.text);
        let before = draft.text.clone();
        let mut edit_text = draft.text.clone();
        let hint = self
            .placeholder
            .as_ref()
            .map(|text| crate::common::placeholder(ui, text, &font, theme.muted()));
        let background = ui.painter().add(egui::Shape::Noop);
        let mut edit = |text: &mut dyn egui::TextBuffer| {
            let mut edit = TextEdit::singleline(text)
                .id(id)
                .interactive(ui.is_enabled())
                .frame(Frame::NONE)
                .margin(Margin::symmetric(5, 3))
                .font(font.clone())
                .text_color(theme.text())
                .desired_width(width - 10.0)
                .min_size(vec2(width, line + 6.0))
                .return_key(None);
            if let Some(hint) = &hint {
                edit = edit.hint_text(hint.clone());
            }
            edit.ui(ui)
        };
        let mut response = if self.read_only {
            edit(&mut before.as_str())
        } else {
            edit(&mut edit_text)
        };

        crate::common::leave_on_press(&response, response.rect);
        let mut committed = None;
        let mut cancelled = false;
        if edit_text != before {
            draft.text = edit_text;
            draft.settled = Settled::Open;
            response.mark_changed();
        }
        if enter {
            draft.settled = Settled::Committed(draft.text.clone());
            draft.committed = Some(draft.text.clone());
            committed = Some(draft.text.clone());
            ui.memory_mut(|memory| memory.request_focus(id));
        } else if escape {
            draft.settled = Settled::Discarded;
            cancelled = true;
            if reverts {
                self.value.clone_into(&mut draft.text);
                response.mark_changed();
                // egui drops focus on Escape; the field keeps it, as an input does.
                ui.memory_mut(|memory| memory.request_focus(id));
            }
        }
        // Leaving commits a changed draft that no key has settled. A text assistive technology
        // sets has no focus to leave later: it commits at once.
        let focused = response.has_focus() || enter || reverts;
        let set = draft.text != before && !focused && !draft.focused;
        if (draft.focused && !focused || set) && !self.read_only {
            let settled = match &draft.settled {
                Settled::Discarded => true,
                Settled::Committed(text) => *text == draft.text,
                Settled::Open => false,
            };
            if !settled && draft.text != self.value {
                draft.committed = Some(draft.text.clone());
                committed = Some(draft.text.clone());
            }
        }
        if !focused {
            draft.settled = Settled::Open;
        }
        draft.focused = focused;
        crate::common::typing::leave_text(ui.ctx(), id, &draft.text);
        let dirty = draft.text != self.value;

        let rect = response.rect;
        let hovered = response.hovered() || ui.rect_contains_pointer(rect);
        let border = if dirty {
            Some(theme.tokens.dirty.color())
        } else if focus_visible(&response) && response.has_focus() {
            Some(theme.focus())
        } else if hovered && !self.read_only {
            Some(theme.border())
        } else {
            None
        };
        let corner = rusty_theme::radius(theme.tokens.radius_sm);
        let mut shapes = Vec::new();
        if focus_visible(&response) && response.has_focus() {
            // `outline: var(--ref-focus-ring-thin)`.
            shapes.push(egui::Shape::rect_stroke(
                rect.expand(1.0),
                corner,
                Stroke::new(1.0, theme.focus()),
                StrokeKind::Inside,
            ));
        }
        if let Some(border) = border {
            shapes.push(egui::Shape::rect_stroke(
                rect,
                corner,
                Stroke::new(1.0, border),
                StrokeKind::Inside,
            ));
        }
        ui.painter().set(background, egui::Shape::Vec(shapes));
        let _ = ui.interact(rect, id.with("hover"), Sense::hover());
        let label = self.label;
        let read_only = self.read_only;
        ui.ctx().accesskit_node_builder(id, |node| {
            node.set_label(label);
            if read_only {
                node.set_read_only();
            }
        });
        if enter || escape || committed.is_some() {
            ui.ctx().request_repaint();
        }
        // Nothing to come back to: the field would start the same (RC-FIELD-6.6).
        let settled = !draft.focused && !draft.composing && !dirty && draft.base == draft.text;
        crate::common::memory::keep_settled(ui.ctx(), memory_id, draft, settled);
        InlineTextFieldResponse {
            response,
            committed,
            cancelled,
            dirty,
        }
    }
}
