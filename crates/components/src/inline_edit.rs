//! Inline edit: a value read in place that turns into its editor where it stands
//! (`specs/INLINE-EDIT.md`, after ui-components' `InlineEdit`).

use std::fmt;

use egui::{
    Event, IdSalt, ImeEvent, Key, Modifiers, Rect, Response, RichText, Role, Sense, Stroke,
    StrokeKind, Ui, UiBuilder, WidgetInfo, accesskit,
    text::{CCursor, CCursorRange},
    text_edit::TextEditState,
    vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::{
    Button, Glyph, InlineError, Variant,
    common::focus_visible,
    field::{FrameState, ValidationStatus},
    strings,
    text_field::{TextBox, text_box},
};

/// Where focus goes when the editor closes: back to the read view after Enter, the save button
/// or Escape, or left where it went when focus leaving closed it (RC-INLINE-EDIT-1.4).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum FocusReturn {
    #[default]
    Read,
    None,
}

/// What an inline edit keeps between frames.
#[derive(Clone, Debug, Default)]
struct Memory {
    /// Whether the editor is open, while the caller does not control it.
    editing: bool,
    /// Whether it was open last frame, to notice openings and closings from the caller.
    was_editing: bool,
    /// The value being edited.
    draft: String,
    /// A save reported and not yet seen through: the value it saves and where focus goes once
    /// it lands.
    awaiting: Option<(String, FocusReturn)>,
    /// A save asked for while one was pending, run once it lands (RC-INLINE-EDIT-1.6).
    queued: Option<FocusReturn>,
    /// Focus was inside the editor last frame.
    focus_within: bool,
    /// A pointer press started inside the editor and has not been released.
    pressing: bool,
    /// The editor's area last frame.
    editor_rect: Option<Rect>,
    composing: bool,
}

/// A value read in place that turns into its editor where it stands, as ui-components'
/// `InlineEdit` (RC-INLINE-EDIT-1): a press, Enter, Space or F2 on the read view opens a
/// one-line text editor; Enter or focus leaving it saves, and Escape cancels.
///
/// The caller owns the value and saves it: [`InlineEditResponse::save`] carries the value to
/// save. A caller that saves at once passes the new value next frame and the editor closes; one
/// that saves later passes [`InlineEdit::pending`] until it is done, and
/// [`InlineEdit::error`] when the save failed, which keeps the editor open.
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// # let mut title = String::from("Quarterly plan");
/// use rusty_components::InlineEdit;
/// let edit = InlineEdit::new("Title", &title).placeholder("Untitled").show(ui);
/// if let Some(saved) = edit.save {
///     title = saved;
/// }
/// # });
/// ```
#[must_use = "show it with `.show(ui)`"]
pub struct InlineEdit<'a> {
    label: String,
    value: &'a str,
    placeholder: Option<String>,
    show_actions: bool,
    pending: bool,
    error: Option<String>,
    enabled: bool,
    editing: Option<&'a mut bool>,
    default_editing: bool,
    width: Option<f32>,
    id_salt: Option<IdSalt>,
}

/// What [`InlineEdit::show`] reports.
pub struct InlineEditResponse {
    /// The read view's response, or the editor's text while it is open.
    pub response: Response,
    /// Whether the editor is open after this frame.
    pub editing: bool,
    /// The editor opened this frame (`onEditingChange(true)`).
    pub opened: bool,
    /// The editor closed this frame, saved or cancelled (`onEditingChange(false)`).
    pub closed: bool,
    /// Escape or the cancel button closed the editor without saving this frame.
    pub cancelled: bool,
    /// A changed value to save (`onSave`). The editor stays open until the caller passes it as
    /// the value, and while [`InlineEdit::pending`] holds.
    pub save: Option<String>,
}

impl fmt::Debug for InlineEditResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("InlineEditResponse")
            .field("editing", &self.editing)
            .field("opened", &self.opened)
            .field("closed", &self.closed)
            .field("cancelled", &self.cancelled)
            .field("save", &self.save)
            .finish_non_exhaustive()
    }
}

impl<'a> InlineEdit<'a> {
    /// An inline edit of the saved `value`, named `label`: the read view reads "Edit" and the
    /// label, and the label names the editor.
    pub fn new(label: impl Into<String>, value: &'a str) -> Self {
        Self {
            label: label.into(),
            value,
            placeholder: None,
            show_actions: false,
            pending: false,
            error: None,
            enabled: true,
            editing: None,
            default_editing: false,
            width: None,
            id_salt: None,
        }
    }

    /// Shown in the read view while the value is empty.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// Draws save and cancel buttons after the editor (RC-INLINE-EDIT-1.5).
    pub fn show_actions(mut self, show_actions: bool) -> Self {
        self.show_actions = show_actions;
        self
    }

    /// A save is running: the editor stays open and editable, cancels are ignored, and a save
    /// asked for meanwhile waits for it (RC-INLINE-EDIT-1.4).
    pub fn pending(mut self, pending: bool) -> Self {
        self.pending = pending;
        self
    }

    /// Why the last save failed, shown after the open editor, which stays open; `None` once the
    /// next save starts. [`strings::SAVE_FAILED`] is the message for a failure without one.
    pub fn error(mut self, error: Option<&str>) -> Self {
        self.error = error.map(str::to_owned);
        self
    }

    /// Keeps the value read only: the read view does not open the editor, and an open editor
    /// keeps its draft but saves nothing until enabled (RC-INLINE-EDIT-1.6).
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Whether the editor is open, controlled by the caller (`isEditing`): the inline edit sets
    /// it as it opens and closes.
    pub fn editing(mut self, editing: &'a mut bool) -> Self {
        self.editing = Some(editing);
        self
    }

    /// Whether the editor is open at first, while the caller does not control it.
    pub fn default_editing(mut self, editing: bool) -> Self {
        self.default_editing = editing;
        self
    }

    /// The width of the editor; the space available by default.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Names the kept state; the label by default.
    pub fn id_salt(mut self, id_salt: impl std::hash::Hash + fmt::Debug) -> Self {
        self.id_salt = Some(IdSalt::new(id_salt));
        self
    }

    /// Draws the read view or the editor.
    pub fn show(self, ui: &mut Ui) -> InlineEditResponse {
        // One scope, whichever view shows, so the widgets after it keep their ids as the editor
        // opens and closes.
        ui.scope(|ui| self.show_inside(ui)).inner
    }

    fn show_inside(mut self, ui: &mut Ui) -> InlineEditResponse {
        let salt = self
            .id_salt
            .take()
            .unwrap_or_else(|| IdSalt::new(("inline-edit", &self.label)));
        let id = ui.make_persistent_id(salt);
        let memory_id = id.with("state");
        let enabled = self.enabled && ui.is_enabled();
        let mut memory: Memory =
            ui.data(|data| data.get_temp(memory_id))
                .unwrap_or_else(|| Memory {
                    editing: self.default_editing,
                    was_editing: self.default_editing,
                    draft: self.value.to_owned(),
                    ..Memory::default()
                });
        let mut editing = self.editing.as_deref().copied().unwrap_or(memory.editing);
        let mut opened = false;
        // The caller opened or closed it: each opening starts again from the saved value
        // (RC-INLINE-EDIT-1.2). An editor open as it first shows takes no focus.
        if editing != memory.was_editing {
            self.value.clone_into(&mut memory.draft);
            memory.awaiting = None;
            memory.queued = None;
            if editing {
                opened = true;
                focus_editor(ui, id, &memory.draft);
            }
        }

        let mut outcome = Outcome::default();
        if editing {
            outcome = self.editor(ui, id, &mut memory, enabled);
        } else {
            let read = self.read_view(ui, id, enabled);
            if read.open {
                self.value.clone_into(&mut memory.draft);
                memory.awaiting = None;
                memory.queued = None;
                memory.focus_within = true;
                focus_editor(ui, id, &memory.draft);
                opened = true;
            }
            outcome.response = Some(read.response);
        }

        let mut closed = false;
        if opened {
            editing = true;
        }
        if let Some(focus_return) = outcome.close {
            editing = false;
            closed = true;
            memory.awaiting = None;
            memory.queued = None;
            memory.focus_within = false;
            memory.pressing = false;
            if focus_return == FocusReturn::Read {
                ui.memory_mut(|memory| memory.request_focus(id.with("read")));
            }
            ui.ctx().request_repaint();
        }
        if opened || closed || outcome.save.is_some() {
            ui.ctx().request_repaint();
        }
        memory.editing = editing;
        memory.was_editing = editing;
        if let Some(controlled) = self.editing.as_deref_mut() {
            *controlled = editing;
        }
        ui.data_mut(|data| data.insert_temp(memory_id, memory));
        InlineEditResponse {
            response: outcome
                .response
                .unwrap_or_else(|| ui.interact(Rect::NOTHING, id, Sense::hover())),
            editing,
            opened: opened && !closed,
            closed: closed && !opened,
            cancelled: outcome.cancelled,
            save: outcome.save,
        }
    }

    /// The read view: a button named "Edit" and the label and showing the value, that opens the
    /// editor (RC-INLINE-EDIT-1.1).
    fn read_view(&self, ui: &mut Ui, id: egui::Id, enabled: bool) -> ReadView {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let read_id = id.with("read");
        let empty = self.value.trim().is_empty();
        // `.ui-inline-edit__read { min-height: control-md; padding: 0 8px; gap: 6px }`.
        let pad = 8.0;
        let gap = 6.0;
        let icon = tokens.icon_size_sm;
        let height = Size::Md.control_height(tokens);
        let font = theme.font(tokens.font_size_md, Weight::Regular);
        let shown = if empty {
            self.placeholder.clone().unwrap_or_default()
        } else {
            self.value.to_owned()
        };
        let text = if empty {
            RichText::new(&shown).italics().color(theme.muted())
        } else {
            RichText::new(&shown).color(theme.text())
        };
        let max_text = (ui.available_width() - pad * 2.0 - gap - icon).max(0.0);
        let text_galley = {
            let job = egui::WidgetText::from(text.font(font)).into_layout_job(
                ui.style(),
                egui::FontSelection::Default,
                egui::Align::Min,
            );
            let mut job = (*job).clone();
            job.wrap.max_width = max_text;
            ui.fonts_mut(|fonts| fonts.layout_job(job))
        };
        let icon_width = if enabled { gap + icon } else { 0.0 };
        let size = vec2(
            pad * 2.0 + text_galley.size().x + icon_width,
            (text_galley.size().y + 8.0).max(height),
        );
        let sense = if enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        let response = ui.interact(rect, read_id, sense);
        let f2 = response.has_focus()
            && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::F2));
        let open = enabled && (response.clicked() || f2);
        let name = format!("{} {shown}", strings::edit_value(&self.label));
        response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, &name));

        let corner = rusty_theme::radius(tokens.radius);
        let painter = ui.painter();
        let hovered = enabled && response.hovered();
        if enabled && response.is_pointer_button_down_on() {
            painter.rect_filled(rect, corner, theme.pressed());
        } else if hovered {
            // `background: color-mix(in srgb, var(--ref-hover), transparent 40%)`.
            painter.rect_filled(rect, corner, theme.hover().gamma_multiply(0.6));
        }
        let keyboard_focus = focus_visible(&response) && response.has_focus();
        if keyboard_focus {
            // `border-color: var(--ref-focus); outline: var(--ref-focus-ring-thin)`.
            painter.rect_stroke(
                rect,
                corner,
                Stroke::new(1.0, theme.focus()),
                StrokeKind::Inside,
            );
            painter.rect_stroke(
                rect.expand(1.0),
                corner,
                Stroke::new(1.0, theme.focus()),
                StrokeKind::Inside,
            );
        }
        let text_pos = egui::pos2(
            rect.min.x + pad,
            rect.center().y - text_galley.size().y / 2.0,
        );
        painter.galley(text_pos, text_galley.clone(), theme.text());
        // The pencil shows on hover and keyboard focus only, fading in and out over
        // `--ref-duration-fast` (`.ui-inline-edit__icon { transition: opacity }`, RC-INLINE-EDIT-1.7).
        let pencil = crate::motion::toggle(
            ui.ctx(),
            response.id.with("pencil"),
            enabled && (hovered || keyboard_focus),
            theme.tokens.duration_fast,
            crate::motion::Ease::Ease,
        );
        if pencil > 0.0 {
            let at = Rect::from_center_size(
                egui::pos2(
                    text_pos.x + text_galley.size().x + gap + icon / 2.0,
                    rect.center().y,
                ),
                vec2(icon, icon),
            );
            Glyph::PencilSquare.paint(painter, at, theme.muted().gamma_multiply(pencil));
        }
        if enabled && response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
        }
        ReadView { response, open }
    }

    /// The open editor: a one-line text box named by the label, the save and cancel buttons and
    /// the failure or saving message (RC-INLINE-EDIT-1.3 to 1.6).
    fn editor(&self, ui: &mut Ui, id: egui::Id, memory: &mut Memory, enabled: bool) -> Outcome {
        let theme = Theme::of(ui);
        let control_id = id.with("control");
        let save_id = id.with("save");
        let cancel_id = id.with("cancel");
        let had_focus = memory.focus_within;
        let pending = self.pending;

        // A failed save ends its wait and keeps the editor open with the draft.
        if self.error.is_some() {
            memory.awaiting = None;
            memory.queued = None;
        }

        // Enter and Escape, read before the text box sees them, against last frame's focus:
        // egui drops focus on Escape before the frame starts.
        let text_focused_before = ui.memory(|m| m.has_focus(control_id)) || had_focus;
        let mut enter = false;
        let mut escape = false;
        if text_focused_before {
            ui.input(|input| {
                for event in &input.events {
                    match event {
                        Event::Ime(ImeEvent::Preedit { text, .. }) => {
                            memory.composing = !text.is_empty();
                        }
                        Event::Ime(ImeEvent::Commit(_)) => memory.composing = false,
                        Event::Key {
                            key: Key::Enter,
                            pressed: true,
                            modifiers,
                            ..
                        } if !memory.composing && modifiers.is_none() => enter = true,
                        Event::Key {
                            key: Key::Escape,
                            pressed: true,
                            ..
                        } if !memory.composing => escape = true,
                        _ => {}
                    }
                }
            });
        }
        // An Enter on the save or cancel button is the button's own press.
        let on_button = ui.memory(|m| m.has_focus(save_id) || m.has_focus(cancel_id));
        if on_button {
            enter = false;
        }
        if enter || escape {
            ui.input_mut(|input| {
                if enter {
                    input.consume_key(Modifiers::NONE, Key::Enter);
                }
                if escape {
                    input.consume_key(Modifiers::NONE, Key::Escape);
                }
            });
        }

        // A press inside the editor decides for itself once released (RC-INLINE-EDIT-1.4).
        let (pressed_now, down) =
            ui.input(|input| (input.pointer.any_pressed(), input.pointer.any_down()));
        if pressed_now {
            let inside = ui
                .input(|input| input.pointer.interact_pos())
                .is_some_and(|pos| memory.editor_rect.is_some_and(|rect| rect.contains(pos)));
            memory.pressing = inside;
        }

        // `.ui-inline-edit__editor { gap: 4px 6px }`, `.ui-inline-edit__actions { gap: 4px;
        // padding-block-start: 2px }`.
        let width = self.width.unwrap_or_else(|| ui.available_width());
        let button = Size::Sm.control_height(theme.tokens);
        let actions_width = if self.show_actions {
            button * 2.0 + 4.0 + 6.0
        } else {
            0.0
        };
        let top_left = ui.cursor().min;
        let mut draft = memory.draft.clone();
        let invalid = self.error.is_some();
        let text = text_box(
            ui,
            &mut draft,
            (width - actions_width).max(48.0),
            &TextBox {
                control_id,
                size: Size::Md,
                placeholder: None,
                masked: false,
                multiline: false,
                min_rows: 1,
                max_rows: None,
                autosize: false,
                read_only: false,
                ring_on_focus: true,
                highlight: None,
                mono: false,
                tokens: None,
                frame: FrameState {
                    focused: false,
                    dirty: false,
                    status: if invalid {
                        ValidationStatus::Invalid
                    } else {
                        ValidationStatus::Valid
                    },
                    read_only: false,
                    disabled: !enabled,
                },
            },
            None,
            None,
        );
        let label = self.label.clone();
        ui.ctx().accesskit_node_builder(control_id, |node| {
            node.set_label(label);
            if invalid {
                node.set_invalid(accesskit::Invalid::True);
            }
            if pending {
                node.set_busy();
            }
        });
        if enabled && draft != memory.draft {
            memory.draft = draft;
        }

        let mut save_clicked = false;
        let mut cancel_clicked = false;
        let mut save_focused = false;
        let mut cancel_focused = false;
        if self.show_actions {
            let rect = Rect::from_min_size(
                egui::pos2(top_left.x + width - actions_width + 6.0, top_left.y + 2.0),
                vec2(actions_width - 6.0, button),
            );
            let mut child = ui.new_child(
                UiBuilder::new()
                    .max_rect(rect)
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            child.spacing_mut().item_spacing = vec2(4.0, 0.0);
            let save = child
                .push_id(save_id, |ui| {
                    ui.add(
                        Button::icon(Glyph::Check, strings::SAVE)
                            .variant(Variant::Secondary)
                            .size(Size::Sm)
                            .pending(pending)
                            .enabled(enabled),
                    )
                })
                .inner;
            let cancel = child
                .push_id(cancel_id, |ui| {
                    ui.add(
                        Button::icon(Glyph::XMark, strings::CANCEL)
                            .variant(Variant::Secondary)
                            .size(Size::Sm)
                            .enabled(!pending),
                    )
                })
                .inner;
            save_clicked = save.clicked();
            cancel_clicked = cancel.clicked();
            save_focused = save.has_focus();
            cancel_focused = cancel.has_focus();
        }

        // The message after the editor: why the save failed, or that it is saving.
        let message_top = top_left.y + text.rect.height().max(button + 2.0) + 4.0;
        let mut bottom = message_top - 4.0;
        if self.error.is_some() || pending {
            let rect = Rect::from_min_size(
                egui::pos2(top_left.x, message_top),
                vec2(width, f32::INFINITY),
            );
            let mut child = ui.new_child(
                UiBuilder::new()
                    .max_rect(rect)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            if let Some(error) = &self.error {
                let _ = InlineError::new(error.clone()).show(&mut child);
            } else {
                let _ = InlineError::new(strings::SAVING)
                    .pending(true)
                    .show(&mut child);
            }
            bottom = child.min_rect().max.y;
        }
        let editor_rect = Rect::from_min_max(top_left, egui::pos2(top_left.x + width, bottom));
        ui.allocate_rect(editor_rect, Sense::hover());
        memory.editor_rect = Some(editor_rect);

        let focus_within = text.has_focus() || save_focused || cancel_focused;
        let mut outcome = Outcome {
            response: Some(text),
            ..Outcome::default()
        };

        // What closes or saves, in order: Escape and cancel, then Enter and save, then focus
        // leaving once no press is running.
        if (escape || cancel_clicked) && !pending {
            outcome.close = Some(FocusReturn::Read);
            outcome.cancelled = true;
        } else if escape {
            // Cancels are ignored while saving; focus stays in the editor.
            ui.memory_mut(|m| m.request_focus(control_id));
        } else if enter || save_clicked {
            self.commit(memory, enabled, FocusReturn::Read, &mut outcome);
            if outcome.close.is_none() {
                ui.memory_mut(|m| m.request_focus(control_id));
            }
        } else {
            let pressing = memory.pressing && down;
            if !down {
                memory.pressing = false;
            }
            let left = had_focus && !focus_within && !pressing;
            if left {
                self.commit(memory, enabled, FocusReturn::None, &mut outcome);
            }
        }
        memory.focus_within = focus_within || (memory.pressing && down);

        // A save the caller has seen through closes the editor, or runs the save queued behind
        // it (RC-INLINE-EDIT-1.4).
        if outcome.close.is_none()
            && outcome.save.is_none()
            && !pending
            && let Some((awaited, focus_return)) = memory.awaiting.clone()
            && awaited == self.value
        {
            memory.awaiting = None;
            if let Some(queued) = memory.queued.take() {
                if memory.draft != awaited && enabled {
                    self.commit(memory, enabled, queued, &mut outcome);
                } else if memory.draft == awaited {
                    outcome.close = Some(queued);
                }
            } else if memory.draft == awaited {
                outcome.close = Some(focus_return);
            }
        }
        outcome
    }

    /// Saves the value being edited: an unchanged one only closes the editor; a save asked for
    /// while another waits runs once it lands; a disabled editor saves nothing.
    fn commit(&self, memory: &mut Memory, enabled: bool, focus: FocusReturn, out: &mut Outcome) {
        if !enabled {
            return;
        }
        if self.pending || memory.awaiting.is_some() {
            memory.queued = Some(focus);
            return;
        }
        if memory.draft == self.value {
            out.close = Some(focus);
        } else {
            memory.awaiting = Some((memory.draft.clone(), focus));
            out.save = Some(memory.draft.clone());
        }
    }
}

/// What the read view reports.
struct ReadView {
    response: Response,
    open: bool,
}

/// What a frame of the inline edit decided.
#[derive(Default)]
struct Outcome {
    response: Option<Response>,
    close: Option<FocusReturn>,
    cancelled: bool,
    save: Option<String>,
}

/// Moves focus into the editor's text and selects it (RC-INLINE-EDIT-1.2).
fn focus_editor(ui: &Ui, id: egui::Id, draft: &str) {
    let control_id = id.with("control");
    ui.memory_mut(|memory| memory.request_focus(control_id));
    let mut state = TextEditState::load(ui.ctx(), control_id).unwrap_or_default();
    state.cursor.set_char_range(Some(CCursorRange::two(
        CCursor::new(0),
        CCursor::new(draft.chars().count()),
    )));
    state.store(ui.ctx(), control_id);
}
