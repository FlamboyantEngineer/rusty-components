//! Math field: a LaTeX source editor with a live preview below it (RC-MATH-PREVIEW-2).

use std::{fmt, ops::Range};

use egui::{
    Color32, CornerRadius, Event, Frame, Id, IdSalt, ImeEvent, Key, Margin, Modifiers, Rect,
    Response, Sense, Stroke, Ui, WidgetInfo, accesskit, accesskit::Role, vec2,
};
use rusty_theme::{Size, Theme};

use super::{DEFAULT_MATH_MAX_LENGTH, MathDisplay, MathPreview, MathRenderer, MathStatus};
use crate::{TextField, common::memory::recall, strings, text_field::TextFieldResponse};

/// What a math field did this frame.
pub struct MathFieldResponse {
    /// The editor's response: focus, hover, the pointer.
    pub response: Response,
    /// The source changed this frame: typed, pasted or restored.
    pub changed: bool,
    /// The source the field committed this frame, as focus left it or on submit, when it differed
    /// from the committed source.
    pub committed: Option<String>,
    /// Escape put the committed source back this frame.
    pub reverted: bool,
    /// The submit key submitted this source, changed or not (RC-MATH-PREVIEW-2.3).
    pub submitted: Option<String>,
    /// Escape cancelled the edit (RC-MATH-PREVIEW-2.3).
    pub cancelled: bool,
    /// Where the preview stands.
    pub status: MathStatus,
}

impl fmt::Debug for MathFieldResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MathFieldResponse")
            .field("changed", &self.changed)
            .field("committed", &self.committed)
            .field("reverted", &self.reverted)
            .field("submitted", &self.submitted)
            .field("cancelled", &self.cancelled)
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}

/// What a math field remembers between frames.
#[derive(Clone, Copy, Default)]
struct Kept {
    control: Option<Id>,
    composing: bool,
    focused_once: bool,
}

/// A field for LaTeX source with a live preview below it (RC-MATH-PREVIEW-2): the editor
/// highlights commands, braces, scripts and digits and keeps its text, caret and focus while the
/// preview typesets; a source that does not typeset says why. Leaving the field commits and
/// Escape restores the committed source, as for every text field. With [`Self::submits`] the
/// submit key (Enter inline, Ctrl or Cmd with Enter for display math) commits and submits; with
/// [`Self::cancels`] Escape always stops at the field and cancels, so the field can edit math in
/// place.
#[must_use = "show it with `.show(ui)`"]
pub struct MathField<'a> {
    label: String,
    value: &'a mut String,
    committed: Option<&'a str>,
    description: Option<String>,
    placeholder: Option<String>,
    display: MathDisplay,
    renderer: Option<MathRenderer<'a>>,
    max_length: usize,
    read_only: bool,
    enabled: bool,
    submits: bool,
    cancels: bool,
    auto_focus: bool,
    width: Option<f32>,
    id_salt: Option<IdSalt>,
}

impl<'a> MathField<'a> {
    /// A field named `label` editing the LaTeX source in `value`.
    pub fn new(label: impl Into<String>, value: &'a mut String) -> Self {
        Self {
            label: label.into(),
            value,
            committed: None,
            description: None,
            placeholder: None,
            display: MathDisplay::Inline,
            renderer: None,
            max_length: DEFAULT_MATH_MAX_LENGTH,
            read_only: false,
            enabled: true,
            submits: false,
            cancels: false,
            auto_focus: false,
            width: None,
            id_salt: None,
        }
    }

    /// The committed source, which the caller controls (RC-FIELD value contract).
    pub fn committed(mut self, committed: &'a str) -> Self {
        self.committed = Some(committed);
        self
    }

    /// Help text below the label.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Muted text shown while the source is empty.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// Previews the source inline (the default) or as display math, and sets the submit key.
    pub fn display(mut self, display: MathDisplay) -> Self {
        self.display = display;
        self
    }

    /// Typesets with `renderer` instead of the default LaTeX renderer.
    pub fn renderer(mut self, renderer: MathRenderer<'a>) -> Self {
        self.renderer = Some(renderer);
        self
    }

    /// The longest source previewed, in characters; 10000 by default.
    pub fn max_length(mut self, max_length: usize) -> Self {
        self.max_length = max_length;
        self
    }

    /// Keeps the source selectable but refuses edits.
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// Disables the field. `ui.add_enabled` does the same.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// The submit key commits and submits the source (`onSubmit`): inline math is then a
    /// one-line editor whose Enter submits; display math submits on Ctrl or Cmd with Enter.
    pub fn submits(mut self, submits: bool) -> Self {
        self.submits = submits;
        self
    }

    /// Escape restores a changed source, cancels and goes no further (`onCancel`).
    pub fn cancels(mut self, cancels: bool) -> Self {
        self.cancels = cancels;
        self
    }

    /// Takes focus the first time it shows (`autoFocus`); otherwise it never takes it itself.
    pub fn auto_focus(mut self, auto_focus: bool) -> Self {
        self.auto_focus = auto_focus;
        self
    }

    /// The field's width; the space available by default.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Names the field's kept state; its label by default.
    pub fn id_salt(mut self, id_salt: impl std::hash::Hash + fmt::Debug) -> Self {
        self.id_salt = Some(IdSalt::new(id_salt));
        self
    }

    /// Shows the field.
    pub fn show(self, ui: &mut Ui) -> MathFieldResponse {
        let id = match &self.id_salt {
            Some(salt) => ui.make_persistent_id(("math-field", salt)),
            None => ui.make_persistent_id(("math-field", &self.label)),
        };
        let kept_id = id.with("kept");
        let mut kept: Kept = ui.data(|data| data.get_temp(kept_id)).unwrap_or_default();
        let theme = Theme::of(ui);
        let focused = kept
            .control
            .is_some_and(|control| ui.memory(|memory| memory.has_focus(control)));
        let locked = self.read_only || !self.enabled || !ui.is_enabled();

        // The submit and cancel keys, read before the editor sees them; a key that confirms an
        // input method candidate is the input method's.
        let mut submit = false;
        let mut escape = false;
        ui.input(|input| {
            for event in &input.events {
                match event {
                    Event::Ime(ImeEvent::Preedit { text, .. }) => kept.composing = !text.is_empty(),
                    Event::Ime(ImeEvent::Commit(_)) => kept.composing = false,
                    Event::Key {
                        key: Key::Escape,
                        pressed: true,
                        ..
                    } if !kept.composing => escape = true,
                    _ => {}
                }
            }
        });
        let submit_modifiers = match self.display {
            MathDisplay::Inline => Modifiers::NONE,
            MathDisplay::Display => Modifiers::COMMAND,
        };
        if self.submits && focused && !locked && !kept.composing {
            submit = ui.input_mut(|input| input.consume_key(submit_modifiers, Key::Enter));
        }

        let highlight_colors = (
            theme.accent_ink(),
            theme.muted(),
            theme.tokens.warning.color(),
        );
        let highlight = move |source: &str| latex_runs(source, highlight_colors);
        let mut status = MathStatus::Empty;
        let preview_id = id.with("preview");
        let display = self.display;
        let renderer = self.renderer;
        let max_length = self.max_length;
        let mut field = TextField::new(self.label.clone(), &mut *self.value)
            .multiline(!(self.submits && self.display == MathDisplay::Inline))
            .rows(2, Some(8))
            .size(Size::Sm)
            .read_only(self.read_only)
            .enabled(self.enabled)
            .id_salt(id);
        if let Some(committed) = self.committed {
            field = field.committed(committed);
        }
        if let Some(description) = &self.description {
            field = field.description(description.clone());
        }
        if let Some(placeholder) = &self.placeholder {
            field = field.placeholder(placeholder.clone());
        }
        if let Some(width) = self.width {
            field = field.width(width);
        }
        field.highlight = Some(&highlight);
        field.commit_now = submit;
        field.below = Some(Box::new(|ui: &mut Ui, source: &str| {
            status = preview(
                ui, &theme, preview_id, source, display, renderer, max_length,
            );
        }));
        let TextFieldResponse {
            response,
            changed,
            committed,
            reverted,
            ..
        } = field.show(ui);

        let control = response.id;
        let cancelled =
            self.cancels && escape && (focused || response.has_focus()) && !kept.composing;
        if cancelled {
            // Escape stops at the field: it keeps focus, as it does when it restores.
            ui.memory_mut(|memory| memory.request_focus(control));
            ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));
        }
        if self.auto_focus && !kept.focused_once {
            ui.memory_mut(|memory| memory.request_focus(control));
        }
        kept.focused_once = true;
        kept.control = Some(control);
        ui.data_mut(|data| data.insert_temp(kept_id, kept));
        MathFieldResponse {
            response,
            changed,
            committed,
            reverted,
            submitted: submit.then(|| self.value.clone()),
            cancelled,
            status,
        }
    }
}

/// The preview group below the editor, and the visually hidden status that announces a source
/// that does not typeset.
fn preview(
    ui: &mut Ui,
    theme: &Theme,
    id: Id,
    source: &str,
    display: MathDisplay,
    renderer: Option<MathRenderer<'_>>,
    max_length: usize,
) -> MathStatus {
    let tokens = theme.tokens;
    // `.ui-math-field__preview { margin-top: 6px; padding: 8px 10px; border: 1px solid
    // var(--ref-border); border-radius: var(--ref-radius); min-height: 2.5em }`.
    ui.add_space(6.0);
    let min_height = tokens.font_size_md * 2.5 - 16.0 - 2.0;
    let inner = Frame::new()
        .inner_margin(Margin::symmetric(10, 8))
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(CornerRadius::from(tokens.radius))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(min_height);
            let mut preview = MathPreview::new(source)
                .display(display)
                .max_length(max_length)
                .id_salt(id);
            if let Some(renderer) = renderer {
                preview = preview.renderer(renderer);
            }
            preview.show(ui)
        });
    let group = ui.interact(inner.response.rect, id.with("group"), Sense::hover());
    group.widget_info(|| WidgetInfo::labeled(Role::Group, true, strings::MATH_PREVIEW));
    let shown = inner.inner;
    let problem = (shown.status == MathStatus::Invalid).then(|| {
        if super::is_math_too_long(source, max_length) {
            strings::math_too_long(max_length)
        } else {
            let reason = shown_reason(ui, id);
            format!("{}: {reason}", strings::MATH_INVALID)
        }
    });
    let status_id = id.with("status");
    let at = inner.response.rect.left_bottom();
    let status = ui.interact(
        Rect::from_min_size(at, vec2(1.0, 1.0)),
        status_id,
        Sense::hover(),
    );
    let text = problem.unwrap_or_default();
    status.widget_info(|| WidgetInfo::labeled(Role::Status, true, &text));
    ui.ctx().accesskit_node_builder(status_id, |node| {
        node.set_live(accesskit::Live::Polite);
    });
    shown.status
}

/// The renderer's reason the preview shows, read back from its kept state.
fn shown_reason(ui: &Ui, id: Id) -> String {
    recall::<super::Kept>(ui.ctx(), id.with("typeset"), 0)
        .and_then(|kept| match kept.outcome {
            Some(super::Outcome::Invalid { message, .. }) => Some(message),
            _ => None,
        })
        .unwrap_or_default()
}

/// Splits LaTeX into commands, braces, scripts and digits for highlighting, as ui-components'
/// math field does: commands in the keyword color, braces and brackets muted, digits in the
/// number color; scripts and plain text stay in the text color.
fn latex_runs(
    source: &str,
    (keyword, punctuation, number): (Color32, Color32, Color32),
) -> Vec<(Range<usize>, Color32)> {
    let bytes = source.as_bytes();
    let mut runs = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let start = at;
        match bytes[at] {
            b'\\' => {
                at += 1;
                if at < bytes.len() && bytes[at].is_ascii_alphabetic() {
                    while at < bytes.len() && bytes[at].is_ascii_alphabetic() {
                        at += 1;
                    }
                } else if let Some(c) = source[at..].chars().next() {
                    at += c.len_utf8();
                }
                runs.push((start..at, keyword));
            }
            b'{' | b'}' | b'[' | b']' => {
                at += 1;
                runs.push((start..at, punctuation));
            }
            b'0'..=b'9' => {
                while at < bytes.len() && bytes[at].is_ascii_digit() {
                    at += 1;
                }
                if at + 1 < bytes.len() && bytes[at] == b'.' && bytes[at + 1].is_ascii_digit() {
                    at += 1;
                    while at < bytes.len() && bytes[at].is_ascii_digit() {
                        at += 1;
                    }
                }
                runs.push((start..at, number));
            }
            _ => {
                at += source[at..].chars().next().map_or(1, char::len_utf8);
            }
        }
    }
    runs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlights_commands_braces_and_digits() {
        let colors = (Color32::RED, Color32::GRAY, Color32::BLUE);
        let runs = latex_runs("\\frac{12.5}{x_2}\\,", colors);
        assert_eq!(
            runs,
            [
                (0..5, Color32::RED),
                (5..6, Color32::GRAY),
                (6..10, Color32::BLUE),
                (10..11, Color32::GRAY),
                (11..12, Color32::GRAY),
                (14..15, Color32::BLUE),
                (15..16, Color32::GRAY),
                (16..18, Color32::RED),
            ]
        );
    }
}
