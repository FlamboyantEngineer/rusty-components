//! Message composer: a growing text box that sends a chat message on the host's chords, with a
//! banner, attachments, a row of controls, an edit mode, recall of earlier messages, a draft and
//! a pending state (`specs/MESSAGE-COMPOSER.md`, after ui-components' `MessageComposer`).

mod controls;
mod keys;

use std::hash::Hash;

use egui::{
    Event, Id, IdSalt, ImeEvent, Key, Layout, Margin, Rect, Response, Sense, Shape, Stroke,
    TextEdit, Ui, UiBuilder,
    text::{CCursor, CCursorRange},
    text_edit::TextEditState,
    vec2,
};
use rusty_theme::{Size, Theme, Weight};

pub use controls::{
    ComposerAction, ComposerControls, ComposerMenuEvent, ComposerMenuItem, ComposerMenuSection,
    ComposerOption, ComposerSelect, ComposerToggle,
};
pub use keys::ComposerShortcuts;

use crate::{
    Submission,
    field::{FrameState, ValidationStatus, control_frame_shapes},
    strings,
};
use controls::{ActionState, ControlEvents};
use keys::{Chord, Recall};

/// A closure drawing a slot of the composer: its banner or its attachments.
type Slot<'a> = Box<dyn FnOnce(&mut Ui) + 'a>;
/// A closure laying out a group of the composer's controls.
type Controls<'a> = Box<dyn FnMut(&mut Ui, &mut ComposerControls<'_>) + 'a>;

/// `.ui-message-composer { padding: 6px; gap: 4px }`.
const PADDING: f32 = 6.0;
const GAP: f32 = 4.0;
/// `.ui-message-composer__input { line-height: 1.25rem; padding: 4px 6px }`.
const LINE: f32 = 20.0;
const INPUT_PAD: Margin = Margin::symmetric(6, 4);
/// A sent message shows its busy state once the host takes this long (RC-MESSAGE-COMPOSER-3.9).
const BUSY_AFTER: f64 = 0.4;

/// Whether a sent message was a message or an edit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sent {
    Message,
    Edit,
}

/// A sent message waiting for the host's answer.
#[derive(Clone, Debug)]
struct Awaiting {
    text: String,
    owner: Option<String>,
    sent: Sent,
    since: f64,
}

/// What a composer keeps between frames.
#[derive(Clone, Debug)]
struct Memory {
    started: bool,
    /// The uncontrolled draft and the key it belongs to.
    draft: Option<String>,
    owner: Option<String>,
    /// The edit session: the host's key and the text being edited.
    edit_key: Option<u64>,
    edit_text: String,
    awaiting: Option<Awaiting>,
    text_focused: bool,
    composing: bool,
    recall: Recall,
    /// The row is compact, and how wide its content was when it became so
    /// (RC-MESSAGE-COMPOSER-6.4).
    compact: bool,
    compact_width: f32,
    end_width: f32,
    root: Rect,
    /// The host placed a "+" menu last frame.
    host_menu: bool,
}

impl Default for Memory {
    fn default() -> Self {
        Self {
            started: false,
            draft: None,
            owner: None,
            edit_key: None,
            edit_text: String::new(),
            awaiting: None,
            text_focused: false,
            composing: false,
            recall: Recall::default(),
            compact: false,
            compact_width: 0.0,
            end_width: 0.0,
            root: Rect::NOTHING,
            host_menu: false,
        }
    }
}

/// A message composer (RC-MESSAGE-COMPOSER-1): a text box that grows from
/// [`MessageComposer::min_rows`] to [`MessageComposer::max_rows`] rows, sent by Enter or Ctrl+Enter
/// (Shift+Enter breaks the line) or the send button, with a banner and attachments above it and a
/// row of controls below it.
///
/// The host owns the conversation: [`MessageComposerResponse::submitted`] carries a message to
/// send, and the host reports a send still running or refused with
/// [`MessageComposer::submission`] from the next frame on. A host that accepts at once reports
/// nothing and the draft empties.
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// use rusty_components::MessageComposer;
/// let composer = MessageComposer::new("chat").show(ui);
/// if let Some(text) = composer.submitted {
///     println!("sending {text}");
/// }
/// # });
/// ```
#[must_use = "show it with `.show(ui)`"]
pub struct MessageComposer<'a> {
    id_salt: IdSalt,
    value: Option<&'a mut String>,
    default_value: String,
    persist_key: Option<String>,
    label: Option<String>,
    placeholder: Option<String>,
    min_rows: usize,
    max_rows: usize,
    max_length: Option<usize>,
    shortcuts: ComposerShortcuts,
    pending: bool,
    stoppable: bool,
    allows_pending_submit: bool,
    allows_empty_submit: bool,
    submit_now: bool,
    submission: Submission,
    enabled: bool,
    edit: Option<(u64, String)>,
    edit_last: bool,
    history: &'a [String],
    accepts_files: bool,
    banner: Option<Slot<'a>>,
    attachments: Option<Slot<'a>>,
    start: Option<Controls<'a>>,
    end: Option<Controls<'a>>,
    menu_sections: Vec<ComposerMenuSection>,
    width: Option<f32>,
    touch: Option<bool>,
}

/// What a message composer reported this frame.
#[derive(Debug)]
pub struct MessageComposerResponse {
    /// The text box.
    pub response: Response,
    /// A message to send (`onSubmit`); the host answers with [`MessageComposer::submission`].
    pub submitted: Option<String>,
    /// A message to send at once, ahead of the host's queue (`onSubmitNow`,
    /// RC-MESSAGE-COMPOSER-3.10).
    pub submitted_now: Option<String>,
    /// The edited message to save (RC-MESSAGE-COMPOSER-3.3).
    pub saved: Option<String>,
    /// The edit was cancelled, by Cancel or Escape.
    pub cancelled: bool,
    /// Stop was pressed while a reply ran (`onStop`).
    pub stopped: bool,
    /// Up was pressed in the empty composer: edit the reader's last message (`onEditLast`).
    pub edit_last: bool,
    /// The attach button, or a menu item, asked for the host's file chooser (`onAttach`).
    pub attach: bool,
    /// Files dropped on the composer (`onAttach`).
    pub dropped: Vec<egui::DroppedFileHandle>,
    /// A "+" menu item the reader chose.
    pub menu: Option<ComposerMenuEvent>,
    /// The draft changed this frame.
    pub changed: bool,
    /// The draft after this frame.
    pub draft: String,
    /// The row of controls is compact.
    pub compact: bool,
}

impl<'a> MessageComposer<'a> {
    /// A composer identified by `id_salt`, with its own draft.
    pub fn new(id_salt: impl Hash + std::fmt::Debug) -> Self {
        Self {
            id_salt: IdSalt::new(id_salt),
            value: None,
            default_value: String::new(),
            persist_key: None,
            label: None,
            placeholder: None,
            min_rows: 1,
            max_rows: 8,
            max_length: None,
            shortcuts: ComposerShortcuts::default(),
            pending: false,
            stoppable: false,
            allows_pending_submit: false,
            allows_empty_submit: false,
            submit_now: false,
            submission: Submission::Idle,
            enabled: true,
            edit: None,
            edit_last: false,
            history: &[],
            accepts_files: false,
            banner: None,
            attachments: None,
            start: None,
            end: None,
            menu_sections: Vec::new(),
            width: None,
            touch: None,
        }
    }

    /// Controls the draft: the composer edits `value` and empties it once a message is sent.
    pub fn value(mut self, value: &'a mut String) -> Self {
        self.value = Some(value);
        self
    }

    /// The draft an uncontrolled composer starts with when nothing is stored.
    pub fn default_value(mut self, value: impl Into<String>) -> Self {
        self.default_value = value.into();
        self
    }

    /// Keeps the uncontrolled draft under `key` (one per conversation) as the reader writes, in
    /// egui's memory, persisted with the `persistence` feature (RC-MESSAGE-COMPOSER-3.6).
    pub fn persist_key(mut self, key: impl Into<String>) -> Self {
        self.persist_key = Some(key.into());
        self
    }

    /// The text box's name; "Message" by default.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// The text shown while the box is empty.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// The rows the box shows while short; 1 by default.
    pub fn min_rows(mut self, rows: usize) -> Self {
        self.min_rows = rows.max(1);
        self
    }

    /// The rows it grows to before it scrolls; 8 by default.
    pub fn max_rows(mut self, rows: usize) -> Self {
        self.max_rows = rows.max(1);
        self
    }

    /// The most characters the box holds.
    pub fn max_length(mut self, length: usize) -> Self {
        self.max_length = Some(length);
        self
    }

    /// The chords that send, queue and send now.
    pub fn shortcuts(mut self, shortcuts: ComposerShortcuts) -> Self {
        self.shortcuts = shortcuts;
        self
    }

    /// A reply is on its way: the composer sends nothing (unless
    /// [`MessageComposer::allows_pending_submit`]) and its button becomes Stop with
    /// [`MessageComposer::stoppable`], or a spinner (RC-MESSAGE-COMPOSER-1.3).
    pub fn pending(mut self, pending: bool) -> Self {
        self.pending = pending;
        self
    }

    /// While pending, the button is Stop and reports
    /// [`MessageComposerResponse::stopped`] (`onStop`).
    pub fn stoppable(mut self, stoppable: bool) -> Self {
        self.stoppable = stoppable;
        self
    }

    /// While pending, Enter and the button still send, for a host that queues the message
    /// (RC-MESSAGE-COMPOSER-3.8).
    pub fn allows_pending_submit(mut self, allows: bool) -> Self {
        self.allows_pending_submit = allows;
        self
    }

    /// A blank message can be sent, as when attachments carry it.
    pub fn allows_empty_submit(mut self, allows: bool) -> Self {
        self.allows_empty_submit = allows;
        self
    }

    /// While pending, Ctrl+Enter sends at once through
    /// [`MessageComposerResponse::submitted_now`] (`onSubmitNow`, RC-MESSAGE-COMPOSER-3.10).
    pub fn submit_now(mut self, submit_now: bool) -> Self {
        self.submit_now = submit_now;
        self
    }

    /// Where the last sent message stands, as the host reports it the frames after sending
    /// (RC-MESSAGE-COMPOSER-3.9).
    pub fn submission(mut self, submission: Submission) -> Self {
        self.submission = submission;
        self
    }

    /// Whether the composer can be used (RC-MESSAGE-COMPOSER-1.4).
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Edits a message (RC-MESSAGE-COMPOSER-3.3): the box shows `text` in place of the draft,
    /// with Save and Cancel; a new `key` starts again from its text.
    pub fn edit(mut self, key: impl Hash, text: impl Into<String>) -> Self {
        use std::hash::Hasher as _;
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        key.hash(&mut hasher);
        self.edit = Some((hasher.finish(), text.into()));
        self
    }

    /// Up in the empty composer reports [`MessageComposerResponse::edit_last`]
    /// (`onEditLast`, RC-MESSAGE-COMPOSER-3.4).
    pub fn edit_last(mut self, edit_last: bool) -> Self {
        self.edit_last = edit_last;
        self
    }

    /// The reader's earlier messages, oldest first, which Up and Down recall
    /// (RC-MESSAGE-COMPOSER-3.5).
    pub fn history(mut self, history: &'a [String]) -> Self {
        self.history = history;
        self
    }

    /// The host takes files: the attach button shows and dropped files are reported
    /// (`onAttach`, RC-MESSAGE-COMPOSER-3.2).
    pub fn accepts_files(mut self, accepts: bool) -> Self {
        self.accepts_files = accepts;
        self
    }

    /// The line above everything else: the message being replied to or edited
    /// (RC-MESSAGE-COMPOSER-3.1).
    pub fn banner(mut self, banner: impl FnOnce(&mut Ui) + 'a) -> Self {
        self.banner = Some(Box::new(banner));
        self
    }

    /// The message's attachments, above the text (RC-MESSAGE-COMPOSER-1.5).
    pub fn attachments(mut self, attachments: impl FnOnce(&mut Ui) + 'a) -> Self {
        self.attachments = Some(Box::new(attachments));
        self
    }

    /// The controls at the start of the row (RC-MESSAGE-COMPOSER-6.2).
    pub fn start_controls(
        mut self,
        controls: impl FnMut(&mut Ui, &mut ComposerControls<'_>) + 'a,
    ) -> Self {
        self.start = Some(Box::new(controls));
        self
    }

    /// The controls at the end of the row, before the send button unless they place it
    /// (RC-MESSAGE-COMPOSER-6.2, 6.3).
    pub fn end_controls(
        mut self,
        controls: impl FnMut(&mut Ui, &mut ComposerControls<'_>) + 'a,
    ) -> Self {
        self.end = Some(Box::new(controls));
        self
    }

    /// Sections added to every "+" menu among the controls, or held by a "+" of the composer's
    /// own, first in the row, when the host places none (RC-MESSAGE-COMPOSER-5.6).
    pub fn menu_sections(mut self, sections: Vec<ComposerMenuSection>) -> Self {
        self.menu_sections = sections;
        self
    }

    /// The composer's width; the space left by default.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Whether the device has a touch screen, where a bare Enter breaks the line
    /// (RC-MESSAGE-COMPOSER-1.7); by default on Android and iOS.
    pub fn touch(mut self, touch: bool) -> Self {
        self.touch = Some(touch);
        self
    }

    /// Shows the composer.
    #[allow(clippy::too_many_lines)]
    pub fn show(mut self, ui: &mut Ui) -> MessageComposerResponse {
        let id = ui.make_persistent_id(self.id_salt);
        let control_id = id.with("text");
        let memory_id = id.with("memory");
        let mut memory: Memory = ui.data(|d| d.get_temp(memory_id)).unwrap_or_default();
        let enabled = self.enabled && ui.is_enabled();
        let theme = Theme::of(ui);
        let now = ui.input(|i| i.time);
        let touch = self.touch.unwrap_or_else(|| {
            matches!(
                ui.ctx().os(),
                egui::os::OperatingSystem::Android | egui::os::OperatingSystem::IOS
            )
        });

        // The draft and its owner (RC-MESSAGE-COMPOSER-3.6).
        if memory.owner != self.persist_key || !memory.started {
            memory.draft = None;
            memory.recall = Recall::default();
            memory.owner.clone_from(&self.persist_key);
        }
        let mut draft = match self.value.as_deref() {
            Some(value) => value.clone(),
            None => memory.draft.take().unwrap_or_else(|| {
                load_draft(ui, id, self.persist_key.as_deref())
                    .unwrap_or_else(|| self.default_value.clone())
            }),
        };
        memory.started = true;

        // The edit session (RC-MESSAGE-COMPOSER-3.3).
        match &self.edit {
            Some((key, text)) if memory.edit_key != Some(*key) => {
                memory.edit_key = Some(*key);
                memory.edit_text.clone_from(text);
                set_caret(ui, control_id, text, text.len());
            }
            Some(_) => {}
            None => memory.edit_key = None,
        }
        let editing = memory.edit_key.is_some();

        // The host's answer to the last sent message (RC-MESSAGE-COMPOSER-3.9).
        if let Some(awaiting) = memory.awaiting.clone() {
            match self.submission {
                Submission::Pending => {}
                Submission::Failed => memory.awaiting = None,
                Submission::Idle => {
                    memory.awaiting = None;
                    if awaiting.sent == Sent::Message {
                        if awaiting.owner == self.persist_key {
                            if draft == awaiting.text {
                                draft.clear();
                            }
                        } else if self.value.is_none()
                            && load_draft(ui, id, awaiting.owner.as_deref()).as_deref()
                                == Some(awaiting.text.as_str())
                        {
                            store_draft(ui, id, awaiting.owner.as_deref(), "");
                        }
                    }
                }
            }
        }
        let submitting = memory.awaiting.is_some();
        let busy = memory
            .awaiting
            .as_ref()
            .is_some_and(|a| now - a.since >= BUSY_AFTER);
        if submitting && !busy {
            ui.ctx().request_repaint_after_secs(BUSY_AFTER as f32);
        }
        let draft_before = draft.clone();
        let edit_before = memory.edit_text.clone();
        let replying = self.pending && !editing;

        // Keys, read against last frame's focus: egui drops focus on Escape before the frame.
        let mut chord = None;
        let mut escape = false;
        let mut arrow = None;
        if memory.text_focused && enabled {
            let shown_text = if editing { &memory.edit_text } else { &draft };
            let recalling = memory
                .recall
                .shown
                .as_ref()
                .is_some_and(|(_, t)| t == shown_text);
            let arrows_free = !editing
                && (shown_text.is_empty() || recalling)
                && (self.edit_last || !self.history.is_empty());
            let mut taken = Vec::new();
            ui.input(|input| {
                for event in &input.events {
                    match event {
                        Event::Ime(ImeEvent::Preedit { text, .. }) => {
                            memory.composing = !text.is_empty();
                        }
                        Event::Ime(ImeEvent::Commit(_)) => memory.composing = false,
                        Event::Key {
                            key,
                            pressed: true,
                            modifiers,
                            ..
                        } if !memory.composing => {
                            if let Some(hit) =
                                self.shortcuts.chord(*key, *modifiers, replying, touch)
                            {
                                let hit = if editing { Chord::Send } else { hit };
                                chord.get_or_insert(hit);
                                taken.push((*key, *modifiers));
                            } else if *key == Key::Escape && editing {
                                escape = true;
                                taken.push((*key, *modifiers));
                            } else if matches!(key, Key::ArrowUp | Key::ArrowDown)
                                && modifiers.is_none()
                                && arrows_free
                            {
                                arrow = Some(*key == Key::ArrowUp);
                                taken.push((*key, *modifiers));
                            }
                        }
                        _ => {}
                    }
                }
            });
            if !taken.is_empty() {
                ui.input_mut(|input| {
                    input.events.retain(|event| {
                        !matches!(event, Event::Key { key, pressed: true, modifiers, .. }
                            if taken.contains(&(*key, *modifiers)))
                    });
                });
            }
            if escape {
                ui.memory_mut(|m| m.request_focus(control_id));
            }
        }
        let mut edit_last = false;
        if let Some(up) = arrow {
            if up && self.edit_last && draft.is_empty() {
                edit_last = true;
            } else if !self.edit_last
                && let Some(text) = memory.recall.step(self.history, &draft, up)
            {
                draft = text;
                set_caret(ui, control_id, &draft, draft.len());
            }
        }

        // The frame and what it holds.
        let width = self.width.unwrap_or_else(|| ui.available_width());
        let top_left = ui.cursor().min;
        let frame_slot = ui.painter().add(Shape::Noop);
        let inner_rect = Rect::from_min_size(
            top_left + vec2(PADDING + 1.0, PADDING + 1.0),
            vec2(width - 2.0 * (PADDING + 1.0), f32::INFINITY),
        );
        let mut inner = ui.new_child(
            UiBuilder::new()
                .max_rect(inner_rect)
                .layout(Layout::top_down(egui::Align::Min)),
        );
        inner.spacing_mut().item_spacing = vec2(GAP, GAP);
        if let Some(banner) = self.banner.take() {
            banner_row(&mut inner, &theme, banner);
        }
        if let Some(attachments) = self.attachments.take() {
            inner.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(GAP, GAP);
                attachments(ui);
            });
        }

        // The text box (RC-MESSAGE-COMPOSER-1.1).
        let font = theme.control_font(Size::Md, Weight::Regular);
        let label = self
            .label
            .clone()
            .unwrap_or_else(|| strings::MESSAGE.to_owned());
        let placeholder = self.placeholder.clone().unwrap_or_default();
        let input = {
            let text: &mut String = if editing {
                &mut memory.edit_text
            } else {
                &mut draft
            };
            let max_height = LINE * self.max_rows as f32 + INPUT_PAD.sum().y;
            let min_rows = self.min_rows;
            let max_length = self.max_length;
            inner
                .add_enabled_ui(enabled, |ui| {
                    ui.style_mut().spacing.text_edit_width = inner_rect.width();
                    egui::ScrollArea::vertical()
                        .id_salt(control_id.with("scroll"))
                        .auto_shrink([false, true])
                        .max_height(max_height)
                        .show(ui, |ui| {
                            let mut edit = TextEdit::multiline(text)
                                .id(control_id)
                                .frame(egui::Frame::NONE)
                                .margin(INPUT_PAD)
                                .font(font.clone())
                                .text_color(if enabled { theme.text() } else { theme.muted() })
                                .desired_rows(min_rows)
                                .desired_width(f32::INFINITY)
                                .hint_text(
                                    egui::RichText::new(&placeholder)
                                        .font(font.clone())
                                        .color(theme.muted()),
                                );
                            if let Some(limit) = max_length {
                                edit = edit.char_limit(limit);
                            }
                            edit.show(ui).response.response
                        })
                        .inner
                })
                .inner
        };
        let text_focused = input.has_focus();
        {
            let label = label.clone();
            ui.ctx().accesskit_node_builder(control_id, |node| {
                node.set_label(label);
                if !enabled {
                    node.set_disabled();
                }
            });
        }

        // The row of controls (RC-MESSAGE-COMPOSER-1.5, 6).
        let has_text = {
            let shown = if editing { &memory.edit_text } else { &draft };
            !shown.trim().is_empty()
        };
        let can_send = enabled
            && !submitting
            && (has_text || self.allows_empty_submit)
            && (editing || !self.pending || self.allows_pending_submit);
        let stop = !editing
            && self.pending
            && self.stoppable
            && !(self.allows_pending_submit && (has_text || submitting));
        let action = ActionState {
            editing,
            stop,
            spinner: !editing && self.pending && !self.stoppable && !self.allows_pending_submit,
            can_send,
            busy,
            chord: self
                .shortcuts
                .advertised(replying, touch)
                .map(|s| ui.ctx().format_shortcut(&s)),
        };
        let own_menu = !self.menu_sections.is_empty() && !memory.host_menu;
        let mut controls = ComposerControls {
            compact: memory.compact,
            enabled,
            accepts_files: self.accepts_files,
            own_sections: &self.menu_sections,
            root: memory.root,
            action,
            events: ControlEvents::default(),
            placed_send: false,
            placed_menu: false,
        };
        let row_height = Size::Sm.control_height(theme.tokens);
        let (row, _) =
            inner.allocate_exact_size(vec2(inner_rect.width(), row_height), Sense::hover());
        let mut start_ui = inner.new_child(
            UiBuilder::new()
                .max_rect(row)
                .layout(Layout::left_to_right(egui::Align::Center)),
        );
        start_ui.spacing_mut().item_spacing = vec2(GAP, 0.0);
        if own_menu {
            controls.menu(&mut start_ui, &[]);
            controls.placed_menu = false;
        }
        if let Some(start) = self.start.as_mut() {
            start(&mut start_ui, &mut controls);
        }
        let start_width = start_ui.min_rect().width();
        let end_left = (row.right() - memory.end_width).max(row.left());
        let mut end_ui = inner.new_child(
            UiBuilder::new()
                .max_rect(Rect::from_min_max(egui::pos2(end_left, row.top()), row.max))
                .layout(Layout::left_to_right(egui::Align::Center)),
        );
        end_ui.spacing_mut().item_spacing = vec2(GAP, 0.0);
        if let Some(end) = self.end.as_mut() {
            end(&mut end_ui, &mut controls);
        }
        if !controls.placed_send {
            controls.send(&mut end_ui);
        }
        let end_width = end_ui.min_rect().width();
        if (end_width - memory.end_width).abs() > 0.5 {
            memory.end_width = end_width;
            ui.ctx().request_repaint();
        }
        memory.host_menu = controls.placed_menu;
        let content_width = start_width + GAP + end_width;
        if !memory.compact && content_width > row.width() + 0.5 {
            memory.compact = true;
            memory.compact_width = content_width;
            ui.ctx().request_discard("message composer turns compact");
        } else if memory.compact && row.width() >= memory.compact_width {
            memory.compact = false;
            ui.ctx().request_discard("message composer leaves compact");
        }
        let events = controls.events;

        // Files dragged over and dropped on the composer (RC-MESSAGE-COMPOSER-3.2).
        let root = Rect::from_min_max(
            top_left,
            egui::pos2(
                top_left.x + width,
                inner.min_rect().bottom() + PADDING + 1.0,
            ),
        );
        let pointer_in = ui
            .input(|i| i.pointer.latest_pos())
            .is_none_or(|pos| root.contains(pos));
        let takes_files = self.accepts_files && enabled;
        let drop_target =
            takes_files && pointer_in && ui.input(|i| !i.raw.hovered_files.is_empty());
        let dropped = if takes_files && pointer_in {
            ui.input(|i| i.raw.dropped_files.clone())
        } else {
            Vec::new()
        };
        ui.allocate_rect(root, Sense::hover());
        memory.root = root;

        // The frame: the field's, accented while editing, dashed while files hover.
        let mut shapes = control_frame_shapes(
            root,
            &theme,
            FrameState {
                focused: text_focused,
                status: ValidationStatus::Valid,
                disabled: !enabled,
                ..FrameState::default()
            },
        );
        let corner = rusty_theme::radius(theme.tokens.radius);
        if drop_target {
            shapes.push(Shape::rect_filled(
                root.shrink(1.0),
                corner,
                theme.tint(theme.focus(), theme.tokens.tint_subtle),
            ));
            shapes.extend(Shape::dashed_line(
                &rect_outline(root.shrink(0.5)),
                Stroke::new(1.0, theme.focus()),
                4.0,
                3.0,
            ));
        } else if editing && !text_focused {
            shapes.push(Shape::rect_stroke(
                root,
                corner,
                Stroke::new(1.0, theme.accent()),
                egui::StrokeKind::Inside,
            ));
        }
        ui.painter().set(frame_slot, Shape::Vec(shapes));

        // Insertions from the controls (RC-MESSAGE-COMPOSER-3.7, 5.3).
        let mut attach = events.attach;
        let insert = events.emoji.clone().or(match &events.action {
            Some(ComposerAction::InsertText(text)) => Some(text.clone()),
            _ => None,
        });
        if let Some(text) = insert.filter(|_| enabled) {
            let target = if editing {
                &mut memory.edit_text
            } else {
                &mut draft
            };
            insert_text(ui, control_id, target, &text, self.max_length);
            ui.memory_mut(|m| m.request_focus(control_id));
        }
        match &events.action {
            Some(ComposerAction::AttachFiles) => attach = true,
            Some(ComposerAction::FocusInput) => ui.memory_mut(|m| m.request_focus(control_id)),
            _ => {}
        }

        // Sending (RC-MESSAGE-COMPOSER-1.2, 3.8 to 3.10).
        let mut submitted = None;
        let mut submitted_now = None;
        let mut saved = None;
        let mut cancelled = escape || events.cancel;
        let pressed = events.send;
        let send = match chord {
            Some(Chord::Send) => true,
            Some(Chord::Queue) => self.allows_pending_submit,
            Some(Chord::SendNow) => !self.submit_now && self.allows_pending_submit,
            None => pressed,
        };
        let has_text = {
            let shown = if editing { &memory.edit_text } else { &draft };
            !shown.trim().is_empty()
        };
        let sendable = enabled && !submitting && (has_text || self.allows_empty_submit);
        if chord == Some(Chord::SendNow) && self.submit_now && sendable && !editing {
            submitted_now = Some(draft.clone());
            memory.awaiting = Some(Awaiting {
                text: draft.clone(),
                owner: self.persist_key.clone(),
                sent: Sent::Message,
                since: now,
            });
        } else if send && sendable {
            if editing {
                saved = Some(memory.edit_text.clone());
                memory.awaiting = Some(Awaiting {
                    text: memory.edit_text.clone(),
                    owner: self.persist_key.clone(),
                    sent: Sent::Edit,
                    since: now,
                });
            } else if !self.pending || self.allows_pending_submit {
                submitted = Some(draft.clone());
                memory.awaiting = Some(Awaiting {
                    text: draft.clone(),
                    owner: self.persist_key.clone(),
                    sent: Sent::Message,
                    since: now,
                });
                memory.recall = Recall::default();
            }
        }
        if pressed {
            ui.memory_mut(|m| m.request_focus(control_id));
        }
        if cancelled && !editing {
            cancelled = false;
        }

        // Recall ends at the reader's first change.
        if draft != draft_before {
            memory.recall.edited(&draft);
        }
        if memory.edit_text != edit_before {
            memory.recall = Recall::default();
        }
        memory.text_focused = ui.memory(|m| m.has_focus(control_id));

        let changed = draft != draft_before;
        if let Some(value) = self.value {
            value.clone_from(&draft);
        } else {
            if changed {
                store_draft(ui, id, self.persist_key.as_deref(), &draft);
            }
            memory.draft = Some(draft.clone());
        }
        if changed {
            ui.ctx().request_repaint();
        }
        ui.data_mut(|d| d.insert_temp(memory_id, memory.clone()));
        MessageComposerResponse {
            response: input,
            submitted,
            submitted_now,
            saved,
            cancelled,
            stopped: events.stop,
            edit_last,
            attach,
            dropped,
            menu: events.menu,
            changed,
            draft,
            compact: memory.compact,
        }
    }
}

/// The banner line: `.ui-message-composer__banner`, tinted with the accent, small muted type.
fn banner_row(ui: &mut Ui, theme: &Theme, banner: Slot<'_>) {
    let tokens = theme.tokens;
    egui::Frame::new()
        // `padding: 4px 6px`.
        .inner_margin(Margin::symmetric(6, 4))
        .corner_radius(rusty_theme::radius(tokens.radius_sm))
        .fill(theme.tint(theme.accent(), tokens.tint_subtle))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                ui.style_mut().override_font_id =
                    Some(theme.font(tokens.font_size_sm, Weight::Regular));
                ui.visuals_mut().override_text_color = Some(theme.muted());
                banner(ui);
            });
        });
}

/// The closed outline of `rect`, for a dashed border.
fn rect_outline(rect: Rect) -> Vec<egui::Pos2> {
    vec![
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
        rect.left_top(),
    ]
}

/// Places the caret at byte `at`.
fn set_caret(ui: &Ui, control_id: Id, text: &str, at: usize) {
    let mut state = TextEditState::load(ui.ctx(), control_id).unwrap_or_default();
    let index = text[..at.min(text.len())].chars().count();
    state
        .cursor
        .set_char_range(Some(CCursorRange::one(CCursor::new(index))));
    state.store(ui.ctx(), control_id);
}

/// Inserts `insert` in place of the selection (at the end without one), as far as the length
/// limit allows in whole characters, and puts the caret after it.
fn insert_text(ui: &Ui, control_id: Id, text: &mut String, insert: &str, limit: Option<usize>) {
    let state = TextEditState::load(ui.ctx(), control_id).unwrap_or_default();
    let count = text.chars().count();
    let (from, to) = state.cursor.char_range().map_or((count, count), |range| {
        let [a, b] = range.sorted_cursors();
        (a.index.0.min(count), b.index.0.min(count))
    });
    let room = limit.map_or(usize::MAX, |limit| {
        limit.saturating_sub(count - (to - from))
    });
    let insert: String = insert.chars().take(room).collect();
    let byte = |index: usize| {
        text.char_indices()
            .nth(index)
            .map_or(text.len(), |(i, _)| i)
    };
    let (start, end) = (byte(from), byte(to));
    text.replace_range(start..end, &insert);
    set_caret(ui, control_id, text, start + insert.len());
}

/// The stored draft under `key`.
fn load_draft(ui: &Ui, id: Id, key: Option<&str>) -> Option<String> {
    let key = id.with(("draft", key));
    #[cfg(feature = "persistence")]
    return ui.data_mut(|d| d.get_persisted::<String>(key));
    #[cfg(not(feature = "persistence"))]
    ui.data(|d| d.get_temp::<String>(key))
}

/// Stores the draft under `key`; an empty draft removes it.
fn store_draft(ui: &Ui, id: Id, key: Option<&str>, draft: &str) {
    let key = id.with(("draft", key));
    ui.data_mut(|d| {
        if draft.is_empty() {
            d.remove::<String>(key);
        } else {
            #[cfg(feature = "persistence")]
            d.insert_persisted(key, draft.to_owned());
            #[cfg(not(feature = "persistence"))]
            d.insert_temp(key, draft.to_owned());
        }
    });
}
