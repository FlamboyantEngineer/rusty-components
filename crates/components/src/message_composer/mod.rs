//! Message composer: a growing text box that sends a chat message on the host's chords, with a
//! banner, attachments, a row of controls, an edit mode, recall of earlier messages, a draft and
//! a pending state (`specs/MESSAGE-COMPOSER.md`, after ui-components' `MessageComposer`).

mod clipboard;
mod controls;
mod hooks;
mod insert;
mod keys;
mod message;
mod pasted_images;
mod web_paste;

use std::hash::Hash;
use std::sync::Arc;

use egui::{
    Event, Id, IdSalt, ImeEvent, Key, Layout, Margin, Modifiers, Rect, Response, Sense, Shape,
    Stroke, TextEdit, Ui, UiBuilder,
    text::{CCursor, CCursorRange},
    text_edit::TextEditState,
    vec2,
};
use rusty_theme::{Size, Theme, Weight};

pub use controls::{
    ComposerAction, ComposerControls, ComposerMenuEvent, ComposerMenuItem, ComposerMenuSection,
    ComposerOption, ComposerSelect, ComposerToggle,
};
pub use hooks::{ComposerPaste, ComposerTrigger, PasteAnswer, TriggerAnswer};
pub use insert::{ComposerInsertion, ComposerInsertions, InsertOutcome};
pub use keys::ComposerShortcuts;
pub use message::{ComposerMessage, MessageToken, TokenKind, TokenTrigger};

use crate::completion::set_caret;
use crate::{
    Announcer, Submission,
    field::{FrameState, ValidationStatus, frame_shapes},
    picker::{PickerAvatar, PickerOption},
    strings,
    token_text::{
        Token, TokenLook, byte_index, char_index, follow_tokens, pill_shapes, repair_announced,
        snap_caret, token_job,
    },
};
use controls::{ActionState, ControlEvents};
use hooks::PasteHook;
use insert::InsertGate;
use keys::{Chord, Recall};
use message::{label_matches, trigger_query};

pub(crate) type ClipboardFiles<'a> = Box<dyn FnMut() -> Vec<crate::ChatFile> + 'a>;

/// A person or a command the rich composer completes (`mentions`, `commands`,
/// RC-MESSAGE-COMPOSER-4.4).
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use]
pub struct ComposerSuggestion {
    /// The host's id, carried by the pill.
    pub id: String,
    /// The label the typed query matches, and the pill's text after its trigger.
    pub label: String,
    /// A note under the label.
    pub description: Option<String>,
    /// A person's initials, for their avatar.
    pub initials: Option<String>,
    /// The key that picks a person's avatar color.
    pub color_key: Option<String>,
    /// A command that runs when picked: the composer removes the typed trigger and query and
    /// reports it in [`MessageComposerResponse::ran`] instead of inserting a pill (`onRun`).
    pub runs: bool,
}

impl ComposerSuggestion {
    /// A suggestion with an id and a label.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            description: None,
            initials: None,
            color_key: None,
            runs: false,
        }
    }

    /// A note under the label.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Runs the command when picked instead of inserting its pill
    /// ([`MessageComposerResponse::ran`], `onRun`, RC-MESSAGE-COMPOSER-4.4).
    pub fn runs(mut self, runs: bool) -> Self {
        self.runs = runs;
        self
    }
}

/// What a request's conversation is matched against.
#[derive(Clone, Debug)]
enum InsertTarget {
    /// The composer's persist key.
    PersistKey,
    /// A chat's conversation.
    Conversation(Option<String>),
}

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

/// The messages kept for the pills an undo brings back: as many as egui's undo steps.
const PILLED: usize = 100;

/// What opens a completion list: `@` or `/`, or one of the host's triggers by index.
#[derive(Clone, Copy, Debug)]
enum Opener {
    BuiltIn(TokenKind),
    Host(usize),
}

/// Whether a sent message was a message or an edit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sent {
    Message,
    Edit,
}

/// A sent message waiting for the host's answer.
#[derive(Clone, Debug)]
struct Awaiting {
    text: ComposerMessage,
    owner: Option<String>,
    sent: Sent,
    since: f64,
}

/// What a composer keeps between frames.
#[derive(Clone, Debug)]
struct Memory {
    started: bool,
    /// The uncontrolled draft and the key it belongs to.
    draft: Option<ComposerMessage>,
    owner: Option<String>,
    /// The chat session the draft was written in ([`MessageComposer::session`]).
    session: u64,
    /// The messages with pills the reader edited, latest last, whose pills an undo brings back.
    pilled: Arc<Vec<ComposerMessage>>,
    /// The edit session: the host's key and the message being edited.
    edit_key: Option<u64>,
    edit_text: ComposerMessage,
    awaiting: Option<Awaiting>,
    text_focused: bool,
    paste_shortcut: clipboard::Shortcut,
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
    /// The selection last frame, to step the caret over pills in the direction it moved.
    selection: Option<CCursorRange>,
    /// The completion list's active suggestion, while it is open.
    active: Option<String>,
    /// Escape closed the list at this text and caret, until the next edit or caret move.
    dismissed: Option<(String, usize)>,
    /// Typing that came after a choice from the list, for the next pass.
    deferred: Vec<Event>,
    /// The open list shows only a message (loading, no results, failed): its keys still wait.
    list_message: bool,
    /// The selection last reported, in bytes.
    reported: Option<std::ops::Range<usize>>,
}

impl Default for Memory {
    fn default() -> Self {
        Self {
            started: false,
            draft: None,
            owner: None,
            session: 0,
            pilled: Arc::default(),
            edit_key: None,
            edit_text: ComposerMessage::default(),
            awaiting: None,
            text_focused: false,
            paste_shortcut: clipboard::Shortcut::Idle,
            composing: false,
            recall: Recall::default(),
            compact: false,
            compact_width: 0.0,
            end_width: 0.0,
            root: Rect::NOTHING,
            host_menu: false,
            selection: None,
            active: None,
            dismissed: None,
            deferred: Vec::new(),
            list_message: false,
            reported: None,
        }
    }
}

/// A message composer (RC-MESSAGE-COMPOSER-1): a text box that grows from
/// [`MessageComposer::min_rows`] to [`MessageComposer::max_rows`] rows, sent by Enter or Ctrl+Enter
/// (Shift+Enter breaks the line) or the send button, with a banner and attachments above it and a
/// row of controls below it. With [`MessageComposer::mentions`] or [`MessageComposer::commands`]
/// it is the rich composer: `@` and `/` complete people and commands into pills
/// (RC-MESSAGE-COMPOSER-4).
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
/// if let Some(message) = composer.submitted {
///     println!("sending {}", message.text);
/// }
/// # });
/// ```
#[must_use = "show it with `.show(ui)`"]
pub struct MessageComposer<'a> {
    id_salt: IdSalt,
    value: Option<&'a mut ComposerMessage>,
    default_value: ComposerMessage,
    persist_key: Option<String>,
    session: u64,
    takes_focus: bool,
    chat: bool,
    assistant: bool,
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
    edit: Option<(u64, ComposerMessage)>,
    edit_last: bool,
    history: &'a [ComposerMessage],
    mentions: &'a [ComposerSuggestion],
    commands: &'a [ComposerSuggestion],
    accepts_files: bool,
    clipboard_files: Option<ClipboardFiles<'a>>,
    banner: Option<Slot<'a>>,
    attachments: Option<Slot<'a>>,
    start: Option<Controls<'a>>,
    end: Option<Controls<'a>>,
    menu_sections: Vec<ComposerMenuSection>,
    width: Option<f32>,
    touch: Option<bool>,
    insertions: Option<&'a mut ComposerInsertions>,
    input_id: Option<Id>,
    paste: Option<PasteHook<'a>>,
    triggers: Vec<ComposerTrigger<'a>>,
    /// The conversation insertions are matched against, when not the persist key (a chat's).
    insert_target: InsertTarget,
}

/// What a message composer reported this frame.
#[derive(Debug)]
pub struct MessageComposerResponse {
    /// The text box.
    pub response: Response,
    /// A message to send (`onSubmit`); the host answers with [`MessageComposer::submission`].
    pub submitted: Option<ComposerMessage>,
    /// A message to send at once, ahead of the host's queue (`onSubmitNow`,
    /// RC-MESSAGE-COMPOSER-3.10).
    pub submitted_now: Option<ComposerMessage>,
    /// The edited message to save (RC-MESSAGE-COMPOSER-3.3).
    pub saved: Option<ComposerMessage>,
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
    /// Files pasted into the draft, including bitmaps with [`egui::ColorImage`] data.
    pub pasted_files: Vec<crate::ChatFile>,
    /// A "+" menu item the reader chose.
    pub menu: Option<ComposerMenuEvent>,
    /// A command that runs ([`ComposerSuggestion::runs`]) was picked from the `/` list, by id.
    pub ran: Option<String>,
    /// The draft changed this frame.
    pub changed: bool,
    /// The draft after this frame.
    pub draft: ComposerMessage,
    /// What the text box shows after this frame: the message being edited, else the draft.
    pub(crate) shown: ComposerMessage,
    /// The selection, or the caret as an empty range, in bytes of the shown message's text,
    /// when it moved this frame, by the reader or an edit (`onSelectionChange`,
    /// RC-MESSAGE-COMPOSER-4.11).
    pub selection_changed: Option<std::ops::Range<usize>>,
    /// The row of controls is compact.
    pub compact: bool,
    /// What became of each [`ComposerInsertion`] taken this frame, by request id, in order
    /// (RC-MESSAGE-COMPOSER-4.10).
    pub insertions: Vec<(u64, InsertOutcome)>,
}

impl<'a> MessageComposer<'a> {
    /// A composer identified by `id_salt`, with its own draft.
    pub fn new(id_salt: impl Hash + std::fmt::Debug) -> Self {
        Self {
            id_salt: IdSalt::new(id_salt),
            value: None,
            default_value: ComposerMessage::default(),
            persist_key: None,
            session: 0,
            takes_focus: false,
            chat: false,
            assistant: false,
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
            mentions: &[],
            commands: &[],
            accepts_files: false,
            clipboard_files: None,
            banner: None,
            attachments: None,
            start: None,
            end: None,
            menu_sections: Vec::new(),
            width: None,
            touch: None,
            insertions: None,
            input_id: None,
            paste: None,
            triggers: Vec::new(),
            insert_target: InsertTarget::PersistKey,
        }
    }

    /// Controls the draft: the composer edits `value` and empties it once a message is sent.
    pub fn value(mut self, value: &'a mut ComposerMessage) -> Self {
        self.value = Some(value);
        self
    }

    /// The draft an uncontrolled composer starts with when nothing is stored.
    pub fn default_value(mut self, value: impl Into<ComposerMessage>) -> Self {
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

    /// Draws the composer as a chat's (`.ui-chat__composer`): one box rounded to `radius_xl` with
    /// 8px padding, its buttons round and the "+" and attach buttons outlined.
    pub(crate) fn chat_style(mut self) -> Self {
        self.chat = true;
        self
    }

    /// The chat session the composer writes in: another one starts afresh, and a draft without a
    /// `persist_key` ends with its session (RC-CHAT-1.2).
    pub(crate) fn session(mut self, session: u64) -> Self {
        self.session = session;
        self
    }

    /// Whether the text box takes focus in this frame, and keeps it while a menu that asked for
    /// it hands focus back to its button (RC-CHAT-2.4).
    pub(crate) fn takes_focus(mut self, takes: bool) -> Self {
        self.takes_focus = takes;
        self
    }

    /// In an assistant chat: a model picker it places defaults to the submenus menu style
    /// (RC-CHAT-MODEL-PICKER-5.1).
    pub(crate) fn assistant_preset(mut self, assistant: bool) -> Self {
        self.assistant = assistant;
        self
    }

    /// Whether the composer can be used (RC-MESSAGE-COMPOSER-1.4).
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Edits a message (RC-MESSAGE-COMPOSER-3.3): the box shows `text` in place of the draft,
    /// with Save and Cancel; a new `key` starts again from its text.
    pub fn edit(mut self, key: impl Hash, text: impl Into<ComposerMessage>) -> Self {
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
    pub fn history(mut self, history: &'a [ComposerMessage]) -> Self {
        self.history = history;
        self
    }

    /// People `@` completes into mention pills (RC-MESSAGE-COMPOSER-4.4).
    pub fn mentions(mut self, mentions: &'a [ComposerSuggestion]) -> Self {
        self.mentions = mentions;
        self
    }

    /// Commands `/` completes into command pills, sent for the host to act on
    /// (RC-MESSAGE-COMPOSER-4.4).
    pub fn commands(mut self, commands: &'a [ComposerSuggestion]) -> Self {
        self.commands = commands;
        self
    }

    /// The host takes files: the attach button shows and dropped files are reported
    /// (`onAttach`, RC-MESSAGE-COMPOSER-3.2).
    pub fn accepts_files(mut self, accepts: bool) -> Self {
        self.accepts_files = accepts;
        self
    }

    /// Reads the host's clipboard file list on paste (RC-MESSAGE-COMPOSER-3.11).
    /// Return an empty list for plain text so [`Self::on_paste`] and the text box can handle it.
    /// With [`Self::accepts_files`], the focused draft reports pasted files in
    /// [`MessageComposerResponse::pasted_files`]. Image events need no reader and supply
    /// `pasted.png` with [`egui::ColorImage`] pixels in [`crate::ChatFile::data`].
    pub fn clipboard_files(mut self, read: impl FnMut() -> Vec<crate::ChatFile> + 'a) -> Self {
        self.clipboard_files = Some(Box::new(read));
        self
    }

    /// The chat already owns boxed callbacks, which the composer can use directly.
    pub(crate) fn paste_hooks(
        mut self,
        files: Option<ClipboardFiles<'a>>,
        text: Option<PasteHook<'a>>,
    ) -> Self {
        self.clipboard_files = files;
        self.paste = text;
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

    /// Pills that controls outside the composer ask to insert (RC-MESSAGE-COMPOSER-4.10): each
    /// time it is shown the composer takes every waiting request, in order, and inserts its
    /// tokens at the caret (where the caret was when the text box lost focus, else at the end),
    /// each followed by a space, then focuses the text box with the caret after them. A request
    /// for a conversation other than [`MessageComposer::persist_key`], or while the composer is
    /// disabled, editing or waiting for the host to accept a sent message, changes nothing. The
    /// outcomes are in [`MessageComposerResponse::insertions`].
    pub fn insertions(mut self, insertions: &'a mut ComposerInsertions) -> Self {
        self.insertions = Some(insertions);
        self
    }

    /// Matches insertions against `conversation` rather than the persist key.
    pub(crate) fn insert_target(mut self, conversation: Option<String>) -> Self {
        self.insert_target = InsertTarget::Conversation(conversation);
        self
    }

    /// The text box's id, apart from the composer's own (`inputId`, RC-MESSAGE-COMPOSER-4.11): a
    /// control outside the composer focuses it with `ctx.memory_mut(|m| m.request_focus(id))`.
    pub fn input_id(mut self, id: Id) -> Self {
        self.input_id = Some(id);
        self
    }

    /// Sees pasted text first, with the range it replaces, and answers whether the composer
    /// pastes it, refuses it or pastes a fragment in its place (`onPaste`,
    /// RC-MESSAGE-COMPOSER-4.12).
    pub fn on_paste(mut self, paste: impl FnMut(&ComposerPaste) -> PasteAnswer + 'a) -> Self {
        self.paste = Some(Box::new(paste));
        self
    }

    /// Adds one of the host's own vocabularies, opened by its character (`triggers`,
    /// RC-MESSAGE-COMPOSER-4.13); one whose character is `@` or `/` takes the place of
    /// [`MessageComposer::mentions`] or [`MessageComposer::commands`].
    pub fn trigger(mut self, trigger: ComposerTrigger<'a>) -> Self {
        self.triggers.push(trigger);
        self
    }

    /// Shows the composer.
    pub fn show(self, ui: &mut Ui) -> MessageComposerResponse {
        crate::common::upright(ui, |ui| self.show_upright(ui))
    }

    /// [`Self::show`] in a layout that runs down from the top left.
    fn show_upright(mut self, ui: &mut Ui) -> MessageComposerResponse {
        crate::install_color_emoji(ui.ctx());
        let ids = self.ids(ui);
        self.keep_focus(ui, &ids);
        let mut memory: Memory = ui.data(|d| d.get_temp(ids.memory)).unwrap_or_default();
        let enabled = self.enabled && ui.is_enabled();
        let now = ui.input(|i| i.time);
        let touch = self.touch.unwrap_or_else(|| {
            matches!(
                ui.ctx().os(),
                egui::os::OperatingSystem::Android | egui::os::OperatingSystem::IOS
            )
        });
        let (marks, openers) = self.openers();
        let announcer = Announcer::new(ids.id.with("status"));

        let mut draft = self.take_draft(ui, &ids, &mut memory);
        self.follow_edit_session(ui, ids.control, &mut memory);
        let editing = memory.edit_key.is_some();
        self.follow_answer(ui, ids.id, &mut memory, &mut draft);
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
        // What the box shows: the message being edited, else the draft.
        let mut message = if editing {
            memory.edit_text.clone()
        } else {
            draft.clone()
        };

        // Keys, read against last frame's focus: egui drops focus on Escape before the frame.
        crate::common::replay_typing(ui, &mut memory.deferred);
        if !memory.text_focused {
            // Focus left in the middle of a composition, whose end then goes unseen.
            memory.composing = false;
        }
        if self.accepts_files {
            web_paste::install(ui.ctx());
        }
        let pasted_files = if self.accepts_files
            && enabled
            && !editing
            && !submitting
            && ui.memory(|m| m.has_focus(ids.control))
        {
            memory
                .paste_shortcut
                .take(ui, self.clipboard_files.as_mut())
        } else {
            memory.paste_shortcut = clipboard::Shortcut::Idle;
            Vec::new()
        };
        let keys = if memory.text_focused && enabled {
            let rules = KeyRules {
                list_open: memory.active.is_some() || memory.list_message,
                replying,
                touch,
                editing,
                marks,
                arrows_free: self.arrows_free(&memory, &message, editing),
            };
            self.read_keys(
                ui,
                ids.control,
                &mut memory,
                &mut message,
                (&rules, submitting),
            )
        } else {
            Keys::default()
        };
        let edit_last = self.recall(ui, ids.control, &mut memory, &mut message, keys.arrow);
        if let Some(marker) = keys.wrap {
            wrap_selection(ui, ids.control, &mut message, marker);
        }
        let insertions = self.take_insertions(
            ui,
            &ids,
            &mut memory,
            &mut message,
            InsertGate {
                enabled,
                editing,
                submitting,
            },
        );

        // The frame and what it holds.
        let theme = Theme::of(ui);
        let frame = self.frame(ui);
        let frame_slot = ui.painter().add(Shape::Noop);
        let mut inner = ui.new_child(
            UiBuilder::new()
                .max_rect(frame.inner)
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

        // The text box (RC-MESSAGE-COMPOSER-1.1, 4.2): pills laid out by `token_text`.
        let list_open = memory.active.is_some() || memory.list_message;
        let text_before = message.text.clone();
        let pills = pill_tokens(&message);
        let mut text = message.text.clone();
        let input = self.text_box(
            &mut inner,
            ids.control,
            (enabled, list_open),
            (&pills, &text_before),
            &mut text,
        );
        crate::common::reveal_focus(&input);
        let text_focused = input.has_focus();
        let pills = follow_text_edit(
            ui,
            (ids.control, announcer),
            &mut memory,
            &mut message,
            (&text_before, &mut text, pills),
        );
        let (selection_changed, caret) =
            follow_selection(ui, ids.control, &mut memory, &message, &pills);
        let ran = self.complete(
            ui,
            &ids,
            (&mut memory, &mut message),
            &Completing {
                caret,
                active: text_focused && enabled,
                enabled,
                keys: keys.list,
                anchor: input.rect,
                openers: &openers,
            },
        );

        // The row of controls (RC-MESSAGE-COMPOSER-1.5, 6).
        let action =
            self.action_state(ui, &message, (editing, submitting, busy), (replying, touch));
        let events = self.controls_row(ui, &mut inner, &mut memory, frame.inner, action);
        announcer.show(&mut inner);

        // Files dragged over and dropped on the composer (RC-MESSAGE-COMPOSER-3.2).
        let root = Rect::from_min_max(
            frame.top_left,
            egui::pos2(
                frame.top_left.x + frame.width,
                inner.min_rect().bottom() + frame.padding + 1.0,
            ),
        );
        let takes_files = self.accepts_files
            && enabled
            && crate::common::file_drop::is_file_target(ui, ids.id.with("files"), root);
        let drop_target = takes_files && ui.input(|i| !i.raw.hovered_files.is_empty());
        let dropped = if takes_files {
            ui.input(|i| i.raw.dropped_files.clone())
        } else {
            Vec::new()
        };
        ui.allocate_rect(root, Sense::hover());
        memory.root = root;
        self.paint_frame(
            ui,
            (frame_slot, root),
            (text_focused, drop_target),
            (editing, enabled),
        );

        let attach = control_insertions(
            ui,
            &ids,
            &mut message,
            &events,
            (enabled, marks, self.max_length),
        );
        let sent = self.send(
            ui,
            ids.control,
            &mut memory,
            &message,
            (keys.chord, events.send, (editing, submitting, enabled), now),
        );
        let cancelled = editing && (keys.escape || events.cancel);

        // Back to the draft or the edit; recall ends at the reader's first change.
        if editing {
            memory.edit_text = message;
            if memory.edit_text != edit_before {
                memory.recall = Recall::default();
            }
        } else {
            draft = message;
            if draft != draft_before {
                memory.recall.edited(&draft);
            }
        }
        memory.text_focused = ui.memory(|m| m.has_focus(ids.control));

        let changed = draft != draft_before;
        if let Some(value) = self.value {
            value.clone_from(&draft);
        } else {
            if changed {
                store_draft(ui, ids.id, self.persist_key.as_deref(), &draft);
            }
            memory.draft = Some(draft.clone());
        }
        if changed || memory.edit_text != edit_before {
            ui.ctx().request_repaint();
        }
        ui.data_mut(|d| d.insert_temp(ids.memory, memory.clone()));
        let shown = if editing {
            memory.edit_text.clone()
        } else {
            draft.clone()
        };
        MessageComposerResponse {
            response: input,
            shown,
            submitted: sent.submitted,
            submitted_now: sent.submitted_now,
            saved: sent.saved,
            cancelled,
            stopped: events.stop,
            edit_last,
            attach: attach || events.attach,
            dropped,
            pasted_files,
            menu: events.menu,
            ran,
            changed,
            draft,
            compact: memory.compact,
            insertions,
            selection_changed,
        }
    }

    /// The ids this pass goes by.
    fn ids(&self, ui: &Ui) -> Ids {
        let id = ui.make_persistent_id(self.id_salt);
        Ids {
            id,
            control: self.input_id.unwrap_or_else(|| id.with("text")),
            list: id.with("list"),
            memory: id.with("memory"),
            refocus: id.with("refocus"),
            pass: ui.ctx().cumulative_pass_nr(),
        }
    }

    /// After a control inserted text, the input keeps focus for two more passes: the emoji
    /// picker's popover hands focus back to its button as it closes.
    fn keep_focus(&self, ui: &Ui, ids: &Ids) {
        if self.takes_focus && self.enabled && ui.is_enabled() {
            ids.hold_focus(ui);
            ui.ctx().request_repaint();
        }
        if ui
            .data(|d| d.get_temp::<u64>(ids.refocus))
            .is_some_and(|until| ids.pass <= until)
            && ui.memory(egui::Memory::focused) != Some(ids.control)
        {
            ui.memory_mut(|m| m.request_focus(ids.control));
        }
    }

    /// Whether pills are offered, and what opens a list: the host's triggers, and `@` and `/`
    /// unless a trigger takes them.
    fn openers(&self) -> (bool, Vec<(char, bool, Opener)>) {
        let mut kinds = Vec::new();
        if !self.mentions.is_empty() {
            kinds.push(TokenKind::Mention);
        }
        if !self.commands.is_empty() {
            kinds.push(TokenKind::Command);
        }
        let mut openers: Vec<(char, bool, Opener)> = Vec::new();
        for (character, kind) in [('@', TokenKind::Mention), ('/', TokenKind::Command)] {
            if kinds.contains(&kind) && !self.triggers.iter().any(|t| t.character == character) {
                openers.push((character, true, Opener::BuiltIn(kind)));
            }
        }
        for (index, trigger) in self.triggers.iter().enumerate() {
            openers.push((
                trigger.character,
                trigger.allows_spaces,
                Opener::Host(index),
            ));
        }
        (!kinds.is_empty(), openers)
    }

    /// The draft and its owner (RC-MESSAGE-COMPOSER-3.6).
    fn take_draft(&self, ui: &Ui, ids: &Ids, memory: &mut Memory) -> ComposerMessage {
        let new_session = memory.started && memory.session != self.session;
        memory.session = self.session;
        if new_session && self.persist_key.is_none() {
            // A draft without a key of its own ends with its session.
            store_draft(ui, ids.id, None, &ComposerMessage::default());
            memory.awaiting = None;
        }
        let new_owner = memory.owner != self.persist_key || !memory.started || new_session;
        if new_owner {
            memory.pilled = Arc::default();
            memory.draft = None;
            memory.recall = Recall::default();
            memory.owner.clone_from(&self.persist_key);
        }
        let draft = match self.value.as_deref() {
            Some(value) => value.clone().sanitized(),
            None => memory.draft.take().unwrap_or_else(|| {
                load_draft(ui, ids.id, self.persist_key.as_deref())
                    .unwrap_or_else(|| self.default_value.clone())
                    .sanitized()
            }),
        };
        memory.started = true;
        if new_owner {
            // Another conversation's caret means nothing here: insertions go at the end until the
            // reader places one (RC-MESSAGE-COMPOSER-4.10).
            set_caret(ui, ids.control, &draft.text, draft.text.len());
            memory.selection = None;
        }
        draft
    }

    /// The edit session (RC-MESSAGE-COMPOSER-3.3).
    fn follow_edit_session(&self, ui: &Ui, control_id: Id, memory: &mut Memory) {
        match &self.edit {
            Some((key, message)) if memory.edit_key != Some(*key) => {
                memory.edit_key = Some(*key);
                memory.pilled = Arc::default();
                memory.edit_text = message.clone().sanitized();
                set_caret(ui, control_id, &message.text, message.text.len());
            }
            Some(_) => {}
            None => memory.edit_key = None,
        }
    }

    /// The host's answer to the last sent message (RC-MESSAGE-COMPOSER-3.9).
    fn follow_answer(&self, ui: &Ui, id: Id, memory: &mut Memory, draft: &mut ComposerMessage) {
        let Some(awaiting) = memory.awaiting.clone() else {
            return;
        };
        match self.submission {
            Submission::Pending => {}
            Submission::Failed => memory.awaiting = None,
            Submission::Idle => {
                memory.awaiting = None;
                if awaiting.sent == Sent::Message {
                    self.clear_sent(ui, id, &awaiting, draft);
                }
            }
        }
    }

    /// Empties the draft a sent message came from, if it still holds that message.
    fn clear_sent(&self, ui: &Ui, id: Id, awaiting: &Awaiting, draft: &mut ComposerMessage) {
        if awaiting.owner == self.persist_key {
            if *draft == awaiting.text {
                draft.clear();
            }
        } else if self.value.is_none()
            && load_draft(ui, id, awaiting.owner.as_deref()).as_ref() == Some(&awaiting.text)
        {
            store_draft(
                ui,
                id,
                awaiting.owner.as_deref(),
                &ComposerMessage::default(),
            );
        }
    }

    /// Whether Up and Down recall earlier messages: in an empty composer, or one showing what
    /// they recalled.
    fn arrows_free(&self, memory: &Memory, message: &ComposerMessage, editing: bool) -> bool {
        let recalling = memory
            .recall
            .shown
            .as_ref()
            .is_some_and(|(_, shown)| shown == message);
        !editing
            && (message.is_empty() || recalling)
            && (self.edit_last || !self.history.is_empty())
    }

    /// Reads the keys the composer takes from this pass's events, and the pasted text the host
    /// sees first.
    fn read_keys(
        &mut self,
        ui: &Ui,
        control_id: Id,
        memory: &mut Memory,
        message: &mut ComposerMessage,
        (rules, submitting): (&KeyRules, bool),
    ) -> Keys {
        let mut keys = Keys::default();
        let mut taken = Vec::new();
        let mut choice_at = None;
        let shortcuts = &self.shortcuts;
        ui.input(|input| {
            for (index, event) in input.events.iter().enumerate() {
                if choice_at.is_some() {
                    // What follows the choice waits for the next pass.
                    break;
                }
                if let Some(pressed) = composing_key(event, &mut memory.composing)
                    && rules.take(shortcuts, pressed, &mut keys)
                {
                    if keys.list.choose {
                        choice_at = Some(index);
                    }
                    taken.push(pressed);
                }
            }
        });
        if let Some(index) = choice_at {
            memory.deferred = crate::common::defer_typing_after(ui, index);
            if !memory.deferred.is_empty() {
                ui.ctx().request_repaint();
            }
        }
        if !taken.is_empty() {
            ui.input_mut(|input| {
                input.events.retain(|event| {
                    !matches!(event, Event::Key { key, pressed: true, modifiers, .. }
                        if taken.contains(&(*key, *modifiers)))
                });
            });
        }
        if keys.escape || keys.list.dismiss {
            ui.memory_mut(|m| m.request_focus(control_id));
        }
        // The host sees pasted text first (RC-MESSAGE-COMPOSER-4.12).
        if let Some(hook) = self.paste.as_mut()
            && !rules.editing
            && !submitting
            && paste_through(ui, control_id, message, hook)
        {
            memory.selection = None;
        }
        keys
    }

    /// Up in the empty composer edits the last message, else Up and Down recall earlier ones.
    /// Returns whether the last message is to be edited.
    fn recall(
        &self,
        ui: &Ui,
        control_id: Id,
        memory: &mut Memory,
        message: &mut ComposerMessage,
        arrow: Option<bool>,
    ) -> bool {
        let Some(up) = arrow else {
            return false;
        };
        if up && self.edit_last && message.is_empty() {
            return true;
        }
        if !self.edit_last
            && let Some(recalled) = memory.recall.step(self.history, message, up)
        {
            *message = recalled.sanitized();
            set_caret(ui, control_id, &message.text, message.text.len());
        }
        false
    }

    /// Pills from outside the composer, each request once, in order (RC-MESSAGE-COMPOSER-4.10).
    fn take_insertions(
        &mut self,
        ui: &Ui,
        ids: &Ids,
        memory: &mut Memory,
        message: &mut ComposerMessage,
        gate: InsertGate,
    ) -> Vec<(u64, InsertOutcome)> {
        let mut insertions = Vec::new();
        let Some(queue) = self.insertions.as_deref_mut() else {
            return insertions;
        };
        let shown = match &self.insert_target {
            InsertTarget::PersistKey => self.persist_key.clone(),
            InsertTarget::Conversation(conversation) => conversation.clone(),
        };
        let mut inserted = false;
        for request in queue.take() {
            let outcome = gate.refusal(&request, shown.as_deref()).unwrap_or_else(|| {
                for token in request.tokens {
                    insert_pill(ui, ids.control, message, token, true);
                }
                inserted = true;
                InsertOutcome::Inserted
            });
            insertions.push((request.id, outcome));
        }
        if inserted {
            memory.selection = None;
            memory.dismissed = None;
            ui.memory_mut(|m| m.request_focus(ids.control));
            // The control that asked may take focus back as its click ends.
            ids.hold_focus(ui);
        }
        insertions
    }

    /// Where the composer's frame starts, how wide it is, and the room inside it.
    fn frame(&self, ui: &Ui) -> Frame {
        let width = self.width.unwrap_or_else(|| ui.available_width());
        let top_left = ui.cursor().min;
        // In a chat `.ui-chat__composer.ui-message-composer { padding: 8px }`.
        let padding = if self.chat { 8.0 } else { PADDING };
        let inner = Rect::from_min_size(
            top_left + vec2(padding + 1.0, padding + 1.0),
            vec2((width - 2.0 * (padding + 1.0)).max(0.0), f32::INFINITY),
        );
        Frame {
            top_left,
            width,
            padding,
            inner,
        }
    }

    /// The text box, its pills laid out and drawn by `token_text` (RC-MESSAGE-COMPOSER-1.1,
    /// 4.2).
    fn text_box(
        &self,
        inner: &mut Ui,
        control_id: Id,
        (enabled, list_open): (bool, bool),
        (pills, read): (&[Token], &str),
        text: &mut String,
    ) -> Response {
        let theme = Theme::of(inner);
        let font = theme.control_font(Size::Md, Weight::Regular);
        let color = if enabled { theme.text() } else { theme.muted() };
        let look = TokenLook::new(&theme, &font, color);
        let look = &look;
        let placeholder = self.placeholder.clone().unwrap_or_default();
        let max_height = LINE * self.max_rows as f32 + INPUT_PAD.sum().y;
        let min_rows = self.min_rows;
        let max_length = self.max_length;
        // An edit of this frame leaves the text the pills were read from behind.
        inner
            .add_enabled_ui(enabled, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt(control_id.with("scroll"))
                    .auto_shrink([false, true])
                    .max_height(max_height)
                    .show(ui, |ui| {
                        let mut layouter =
                            |ui: &Ui, buffer: &dyn egui::TextBuffer, wrap_width: f32| {
                                let measure = |font: &egui::FontId, c: char| {
                                    ui.fonts_mut(|fonts| fonts.glyph_width(font, c))
                                };
                                let current = follow_tokens(pills, read, buffer.as_str());
                                let mut job = token_job(buffer.as_str(), &current, look, &measure);
                                job.wrap.max_width = wrap_width;
                                ui.fonts_mut(|fonts| fonts.layout_job(job))
                            };
                        let behind = ui.painter().add(Shape::Noop);
                        let hint =
                            crate::common::placeholder(ui, &placeholder, &font, theme.muted());
                        crate::common::typing::before_edit(ui, control_id, text);
                        let mut edit = TextEdit::multiline(text)
                            .id(control_id)
                            .frame(egui::Frame::NONE)
                            .margin(INPUT_PAD)
                            .font(font.clone())
                            .text_color(color)
                            .desired_rows(min_rows)
                            .desired_width(f32::INFINITY)
                            .hint_text(hint);
                        if !pills.is_empty() {
                            edit = edit.layouter(&mut layouter);
                        }
                        if list_open {
                            // Tab chooses from the open list rather than leaving.
                            edit = edit.lock_focus(true);
                        }
                        if let Some(limit) = max_length {
                            edit = edit.char_limit(limit);
                        }
                        let output = edit.show(ui);
                        if !pills.is_empty() {
                            let shown = output.galley.job.text.as_str();
                            let shapes = pill_shapes(
                                &output.galley,
                                output.galley_pos,
                                shown,
                                &follow_tokens(pills, read, shown),
                                look,
                            );
                            ui.painter().set(behind, Shape::Vec(shapes));
                        }
                        output.response.response
                    })
                    .inner
            })
            .inner
    }

    /// Mention and command completions (RC-MESSAGE-COMPOSER-4.4). Returns the command picked
    /// that runs, by id.
    fn complete(
        &mut self,
        ui: &Ui,
        ids: &Ids,
        (memory, message): (&mut Memory, &mut ComposerMessage),
        completing: &Completing<'_>,
    ) -> Option<String> {
        crate::completion::hold_dismissal(
            &mut memory.dismissed,
            completing.keys.dismiss,
            &message.text,
            completing.caret,
        );
        let characters: Vec<(char, bool)> = completing
            .openers
            .iter()
            .map(|(c, s, _)| (*c, *s))
            .collect();
        let query = completing
            .caret
            .filter(|_| {
                completing.active && memory.dismissed.is_none() && !completing.openers.is_empty()
            })
            .and_then(|caret| trigger_query(message, caret, &characters).map(|q| (q, caret)));
        let listed = query.and_then(|((at, opener, query), caret)| {
            let &(_, _, opener) = completing.openers.get(opener)?;
            let (kind, answer) = self.answer(opener, &query);
            Some(self.show_list(
                ui,
                ids,
                memory,
                completing,
                (opener, kind, answer?),
                (at, caret),
            ))
        });
        memory.list_message = listed.as_ref().is_some_and(|listed| listed.message);
        let label = self
            .label
            .clone()
            .unwrap_or_else(|| strings::MESSAGE.to_owned());
        let active_row = listed.as_ref().and_then(|listed| listed.active_row);
        let list_shown = listed.is_some();
        crate::completion::describe(
            ui.ctx(),
            ids.control,
            label,
            !completing.openers.is_empty(),
            list_shown,
            active_row,
            completing.enabled,
        );
        if !list_shown {
            memory.active = None;
            if completing.keys.choose {
                // The list closed before its key arrived: the Enter breaks the line.
                let at = completing.caret.unwrap_or(message.text.len());
                message.replace(at, at, "\n");
                set_caret(ui, ids.control, &message.text, at + 1);
            }
        }
        let (at, caret, token, runs) = listed.and_then(|listed| listed.chosen)?;
        let mut ran = None;
        let after = if runs {
            message.replace(at, caret, "");
            ran = Some(token.id);
            at
        } else {
            message.insert_token(at, caret, token)
        };
        set_caret(ui, ids.control, &message.text, after);
        memory.active = None;
        memory.selection = None;
        ui.memory_mut(|m| m.request_focus(ids.control));
        ran
    }

    /// What an opener's list offers for `query`, and the kind of pill it makes. `None` keeps
    /// the list closed.
    fn answer(&mut self, opener: Opener, query: &str) -> (TokenKind, Option<TriggerAnswer>) {
        match opener {
            Opener::BuiltIn(kind) => {
                let source = if kind == TokenKind::Command {
                    self.commands
                } else {
                    self.mentions
                };
                let found: Vec<ComposerSuggestion> = source
                    .iter()
                    .filter(|s| label_matches(&s.label, query))
                    .cloned()
                    .collect();
                // A built-in list with nothing to offer stays closed.
                let answer = (!found.is_empty()).then_some(TriggerAnswer::Ready(found));
                (kind, answer)
            }
            Opener::Host(index) => {
                let answer = self
                    .triggers
                    .get_mut(index)
                    .map(|trigger| (trigger.completions)(query));
                // A spaced query nobody matches stops the search.
                let closes = matches!(&answer, Some(TriggerAnswer::Ready(found))
                    if found.is_empty() && query.contains(' '));
                (TokenKind::Trigger, answer.filter(|_| !closes))
            }
        }
    }

    /// Shows the open list of an answer, and what was chosen from it.
    fn show_list(
        &self,
        ui: &Ui,
        ids: &Ids,
        memory: &mut Memory,
        completing: &Completing<'_>,
        (opener, kind, answer): (Opener, TokenKind, TriggerAnswer),
        (at, caret): (usize, usize),
    ) -> Listed {
        let (found, message) = match answer {
            TriggerAnswer::Ready(found) if found.is_empty() => (found, Some(strings::NO_RESULTS)),
            TriggerAnswer::Ready(found) => (found, None),
            TriggerAnswer::Loading => (Vec::new(), Some(strings::LOADING)),
            TriggerAnswer::Failed => (Vec::new(), Some(strings::ACTION_FAILED)),
        };
        let list_label = match opener {
            Opener::Host(index) => self
                .triggers
                .get(index)
                .and_then(|trigger| trigger.label.as_deref()),
            Opener::BuiltIn(_) => None,
        }
        .unwrap_or(strings::SUGGESTIONS);
        let options: Vec<PickerOption> = found.iter().map(|s| suggestion_option(s, kind)).collect();
        let anchor = if memory.root.is_finite() {
            memory.root
        } else {
            completing.anchor
        };
        let shown = crate::completion::suggestions(
            ui,
            ids.control,
            ids.list,
            anchor,
            &options,
            message,
            list_label,
            &mut memory.active,
            completing.keys,
        );
        let chosen = shown
            .picked
            .and_then(|key| found.iter().find(|s| s.id == key))
            .and_then(|found| {
                let token = self.token(opener, found)?;
                Some((at, caret, token, found.runs))
            });
        Listed {
            message: found.is_empty(),
            active_row: shown.active_row,
            chosen,
        }
    }

    /// The pill a suggestion becomes.
    fn token(&self, opener: Opener, found: &ComposerSuggestion) -> Option<MessageToken> {
        match opener {
            Opener::Host(index) => self.triggers.get(index).map(|trigger| {
                MessageToken::from_trigger(&trigger.id, trigger.character, &found.id, &found.label)
            }),
            Opener::BuiltIn(kind) => Some(MessageToken::new(kind, &found.id, &found.label)),
        }
    }

    /// What the send button shows and whether it acts.
    fn action_state(
        &self,
        ui: &Ui,
        message: &ComposerMessage,
        (editing, submitting, busy): (bool, bool, bool),
        (replying, touch): (bool, bool),
    ) -> ActionState {
        let enabled = self.enabled && ui.is_enabled();
        let has_text = !message.is_blank();
        let can_send = enabled
            && !submitting
            && (has_text || self.allows_empty_submit)
            && (editing || !self.pending || self.allows_pending_submit);
        let stop = !editing
            && self.pending
            && self.stoppable
            && !(self.allows_pending_submit && (has_text || submitting));
        ActionState {
            editing,
            stop,
            spinner: !editing && self.pending && !self.stoppable && !self.allows_pending_submit,
            can_send,
            busy,
            chord: self
                .shortcuts
                .advertised(replying, touch)
                .map(|s| ui.ctx().format_shortcut(&s)),
        }
    }

    /// The row of controls (RC-MESSAGE-COMPOSER-1.5, 6): the host's start and end groups, the
    /// "+" menu and the send button, compact when they do not fit.
    fn controls_row(
        &mut self,
        ui: &Ui,
        inner: &mut Ui,
        memory: &mut Memory,
        inner_rect: Rect,
        action: ActionState,
    ) -> ControlEvents {
        let theme = Theme::of(ui);
        let own_menu = !self.menu_sections.is_empty() && !memory.host_menu;
        let mut controls = ComposerControls {
            chat: self.chat,
            assistant: self.assistant,
            compact: memory.compact,
            enabled: self.enabled && ui.is_enabled(),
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
            let first = memory.end_width <= 0.0;
            memory.end_width = end_width;
            crate::common::lay_out_again(ui.ctx(), first, "a message composer's end controls");
        }
        memory.host_menu = controls.placed_menu;
        follow_compact(ui, memory, start_width + GAP + end_width, row.width());
        controls.events
    }

    /// The frame: the field's, accented while editing, dashed while files hover. In a chat the
    /// composer is one rounded box (`border-radius: var(--ref-radius-xl)`).
    fn paint_frame(
        &self,
        ui: &Ui,
        (slot, root): (egui::layers::ShapeIdx, Rect),
        (text_focused, drop_target): (bool, bool),
        (editing, enabled): (bool, bool),
    ) {
        let theme = Theme::of(ui);
        let corner = rusty_theme::radius(if self.chat {
            theme.tokens.radius_xl
        } else {
            theme.tokens.radius
        });
        let mut shapes = frame_shapes(
            root,
            corner,
            &theme,
            FrameState {
                focused: text_focused,
                status: ValidationStatus::Valid,
                disabled: !enabled,
                ..FrameState::default()
            },
        );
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
        ui.painter().set(slot, Shape::Vec(shapes));
    }

    /// Sending (RC-MESSAGE-COMPOSER-1.2, 3.8 to 3.10, 4.8).
    fn send(
        &self,
        ui: &Ui,
        control_id: Id,
        memory: &mut Memory,
        message: &ComposerMessage,
        (chord, pressed, (editing, submitting, enabled), now): (
            Option<Chord>,
            bool,
            (bool, bool, bool),
            f64,
        ),
    ) -> Sends {
        let mut sends = Sends::default();
        let send = match chord {
            Some(Chord::Send) => true,
            Some(Chord::Queue) => self.allows_pending_submit,
            Some(Chord::SendNow) => !self.submit_now && self.allows_pending_submit,
            None => pressed,
        };
        let sendable = enabled && !submitting && (!message.is_blank() || self.allows_empty_submit);
        let awaiting = |sent| Awaiting {
            text: message.clone(),
            owner: self.persist_key.clone(),
            sent,
            since: now,
        };
        if chord == Some(Chord::SendNow) && self.submit_now && sendable && !editing {
            sends.submitted_now = Some(message.clone());
            memory.awaiting = Some(awaiting(Sent::Message));
        } else if send && sendable {
            if editing {
                sends.saved = Some(message.clone());
                memory.awaiting = Some(awaiting(Sent::Edit));
            } else if !self.pending || self.allows_pending_submit {
                sends.submitted = Some(message.clone());
                memory.awaiting = Some(awaiting(Sent::Message));
                memory.recall = Recall::default();
            }
        }
        if pressed {
            ui.memory_mut(|m| m.request_focus(control_id));
        }
        sends
    }
}

/// The ids a composer's pass goes by.
#[derive(Clone, Copy)]
struct Ids {
    id: Id,
    control: Id,
    list: Id,
    memory: Id,
    refocus: Id,
    /// This pass's number, which the input's held focus counts from.
    pass: u64,
}

impl Ids {
    /// Keeps focus in the input for two more passes.
    fn hold_focus(&self, ui: &Ui) {
        ui.data_mut(|d| d.insert_temp(self.refocus, self.pass + 2));
    }
}

/// Where the composer's frame starts, how wide it is, and the room inside it.
struct Frame {
    top_left: egui::Pos2,
    width: f32,
    padding: f32,
    inner: Rect,
}

/// The keys the composer took this pass.
#[derive(Default)]
struct Keys {
    chord: Option<Chord>,
    escape: bool,
    /// Up (`true`) or Down, for recall.
    arrow: Option<bool>,
    list: crate::completion::ListKeys,
    /// The Markdown marker to wrap the selection in.
    wrap: Option<&'static str>,
}

/// What decides which keys the composer takes.
struct KeyRules {
    list_open: bool,
    replying: bool,
    touch: bool,
    editing: bool,
    /// Pills are offered, and with them Markdown as typed.
    marks: bool,
    arrows_free: bool,
}

impl KeyRules {
    /// Takes a pressed key into `keys`. Returns whether the composer took it.
    fn take(
        &self,
        shortcuts: &ComposerShortcuts,
        (key, modifiers): (Key, Modifiers),
        keys: &mut Keys,
    ) -> bool {
        let bare = modifiers.is_none();
        if self.list_key(key, bare, &mut keys.list) {
            return true;
        }
        if let Some(hit) = shortcuts.chord(key, modifiers, self.replying, self.touch) {
            let hit = if self.editing { Chord::Send } else { hit };
            keys.chord.get_or_insert(hit);
        } else if key == Key::Escape && self.editing {
            keys.escape = true;
        } else if matches!(key, Key::ArrowUp | Key::ArrowDown) && bare && self.arrows_free {
            keys.arrow = Some(key == Key::ArrowUp);
        } else if self.marks
            && modifiers.matches_exact(Modifiers::COMMAND)
            && matches!(key, Key::B | Key::I)
        {
            // Markdown as typed (RC-MESSAGE-COMPOSER-4.6).
            keys.wrap = Some(if key == Key::B { "**" } else { "_" });
        } else {
            return false;
        }
        true
    }

    /// The open list's keys, which come first (RC-MESSAGE-COMPOSER-4.4).
    fn list_key(&self, key: Key, bare: bool, list: &mut crate::completion::ListKeys) -> bool {
        if !self.list_open {
            return false;
        }
        if bare && matches!(key, Key::Enter | Key::Tab) {
            list.choose = true;
        } else if bare && key == Key::ArrowDown {
            list.step = 1;
        } else if bare && key == Key::ArrowUp {
            list.step = -1;
        } else if key == Key::Escape {
            list.dismiss = true;
        } else {
            return false;
        }
        true
    }
}

/// What the completions of a pass go by.
struct Completing<'o> {
    caret: Option<usize>,
    /// The text box has focus in an enabled composer.
    active: bool,
    enabled: bool,
    keys: crate::completion::ListKeys,
    /// The text box's rect, where the list opens before the composer's frame is known.
    anchor: Rect,
    openers: &'o [(char, bool, Opener)],
}

/// An open completion list.
struct Listed {
    /// It shows only a message: loading, no results or failed.
    message: bool,
    active_row: Option<Id>,
    /// What was chosen: the trigger's start, the caret, the pill and whether it runs.
    chosen: Option<(usize, usize, MessageToken, bool)>,
}

/// The messages sent this pass.
#[derive(Default)]
struct Sends {
    submitted: Option<ComposerMessage>,
    submitted_now: Option<ComposerMessage>,
    saved: Option<ComposerMessage>,
}

/// The key a key event presses, unless an input method is composing; follows the composition.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "egui's input events: this reads only the ones it names, and egui adds more"
)]
fn composing_key(event: &Event, composing: &mut bool) -> Option<(Key, Modifiers)> {
    match event {
        Event::Ime(ImeEvent::Preedit { text, .. }) => {
            *composing = !text.is_empty();
            None
        }
        Event::Ime(ImeEvent::Commit(_)) => {
            *composing = false;
            None
        }
        Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } if !*composing => Some((*key, *modifiers)),
        _ => None,
    }
}

/// An edit that cut into a pill takes the whole pill, announced (RC-MESSAGE-COMPOSER-4.3); the
/// pills follow the edit. Returns the pills after it.
fn follow_text_edit(
    ui: &Ui,
    (control_id, announcer): (Id, Announcer),
    memory: &mut Memory,
    message: &mut ComposerMessage,
    (text_before, text, pills): (&str, &mut String, Vec<Token>),
) -> Vec<Token> {
    if *text != text_before {
        if let Some(caret) = repair_announced(ui.ctx(), text_before, text, &pills, announcer) {
            set_caret(ui, control_id, text, caret);
        }
        if !message.tokens.is_empty() {
            let pilled = Arc::make_mut(&mut memory.pilled);
            if pilled.len() == PILLED {
                pilled.remove(0);
            }
            pilled.push(message.clone());
        }
        message.follow_edit(text);
        message.restore_pills(text_before, &memory.pilled);
    }
    // The pills follow an edit; unchanged text keeps last pass's.
    if message.text == text_before {
        pills
    } else {
        pill_tokens(message)
    }
}

/// The selection, its caret snapped over pills; returns the selection in bytes when it moved
/// since last reported, and the caret when the selection is empty.
fn follow_selection(
    ui: &Ui,
    control_id: Id,
    memory: &mut Memory,
    message: &ComposerMessage,
    pills: &[Token],
) -> (Option<std::ops::Range<usize>>, Option<usize>) {
    let selection = snap_caret(ui.ctx(), control_id, &message.text, pills, memory.selection);
    memory.selection = selection;
    let selection_changed = selection
        .map(|range| {
            let [a, b] = range.sorted_cursors();
            byte_index(&message.text, a.index.0)..byte_index(&message.text, b.index.0)
        })
        .filter(|range| memory.reported.as_ref() != Some(range));
    if let Some(range) = &selection_changed {
        memory.reported = Some(range.clone());
    }
    let caret = selection
        .filter(|range| range.primary.index == range.secondary.index)
        .map(|range| byte_index(&message.text, range.primary.index.0));
    (selection_changed, caret)
}

/// The row turns compact when its content outgrows it, and back when it has room again
/// (RC-MESSAGE-COMPOSER-6.4).
fn follow_compact(ui: &Ui, memory: &mut Memory, content_width: f32, row_width: f32) {
    if !memory.compact && content_width > row_width + 0.5 {
        memory.compact = true;
        memory.compact_width = content_width;
        ui.ctx().request_discard("message composer turns compact");
    } else if memory.compact && row_width >= memory.compact_width {
        memory.compact = false;
        ui.ctx().request_discard("message composer leaves compact");
    }
}

/// Insertions from the controls (RC-MESSAGE-COMPOSER-3.7, 5.3). Returns whether an action asked
/// for the host's file chooser.
fn control_insertions(
    ui: &Ui,
    ids: &Ids,
    message: &mut ComposerMessage,
    events: &ControlEvents,
    (enabled, marks, max_length): (bool, bool, Option<usize>),
) -> bool {
    if enabled {
        let text = events.emoji.clone().or(match &events.action {
            Some(ComposerAction::InsertText(text)) => Some(text.clone()),
            Some(
                ComposerAction::Report
                | ComposerAction::InsertPill(_)
                | ComposerAction::AttachFiles
                | ComposerAction::FocusInput,
            )
            | None => None,
        });
        if let Some(text) = text {
            insert_text(ui, ids.control, message, &text, max_length);
            ui.memory_mut(|m| m.request_focus(ids.control));
            ids.hold_focus(ui);
        }
        if let Some(ComposerAction::InsertPill(token)) = &events.action {
            insert_pill(ui, ids.control, message, token.clone(), marks);
            // The menu hands focus back to its button as it closes.
            ui.memory_mut(|m| m.request_focus(ids.control));
            ids.hold_focus(ui);
        }
    }
    match &events.action {
        Some(ComposerAction::AttachFiles) => true,
        Some(ComposerAction::FocusInput) => {
            ui.memory_mut(|m| m.request_focus(ids.control));
            false
        }
        Some(
            ComposerAction::Report | ComposerAction::InsertText(_) | ComposerAction::InsertPill(_),
        )
        | None => false,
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

/// The pills of a message as `token_text` draws them: their whole text shown.
fn pill_tokens(message: &ComposerMessage) -> Vec<Token> {
    message
        .tokens
        .iter()
        .map(|t| Token {
            range: t.range.clone(),
            shown: vec![t.range.clone()],
            label: t.label.clone(),
            picture: None,
        })
        .collect()
}

/// A suggestion's row in the completion list: a person with their avatar, a command as `/label`.
fn suggestion_option(suggestion: &ComposerSuggestion, kind: TokenKind) -> PickerOption {
    let label = match kind {
        TokenKind::Command => format!("/{}", suggestion.label),
        TokenKind::Mention | TokenKind::Reference | TokenKind::Trigger => suggestion.label.clone(),
    };
    let mut option = PickerOption::new(suggestion.id.clone(), label);
    if let Some(description) = &suggestion.description {
        option = option.description(description.clone());
    }
    if kind == TokenKind::Mention {
        option.avatar = Some(PickerAvatar {
            name: suggestion.label.clone(),
            initials: suggestion.initials.clone(),
            color_key: suggestion.color_key.clone(),
            group: false,
        });
    }
    option
}

/// Hands this frame's pastes to the host's hook first, in place of the text box: a refused
/// paste goes, a fragment replaces the selection, and a plain one stays for the text box
/// (RC-MESSAGE-COMPOSER-4.12). Returns whether the message changed.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "egui's input events: this reads only the ones it names, and egui adds more"
)]
fn paste_through(
    ui: &Ui,
    control_id: Id,
    message: &mut ComposerMessage,
    hook: &mut PasteHook<'_>,
) -> bool {
    let pastes: Vec<String> = ui.input(|input| {
        input
            .events
            .iter()
            .filter_map(|event| match event {
                Event::Paste(text) => Some(text.clone()),
                _ => None,
            })
            .collect()
    });
    if pastes.is_empty() {
        return false;
    }
    let mut answers = Vec::new();
    let mut changed = false;
    for text in pastes {
        let (from, to) = selection_bytes(ui, control_id, &message.text);
        let answer = hook(&ComposerPaste {
            text,
            range: from..to,
        });
        if let PasteAnswer::Replace(fragment) = &answer {
            let end = message.replace_with(from, to, fragment);
            set_caret(ui, control_id, &message.text, end);
            changed = true;
        }
        answers.push(answer);
    }
    let mut answers = answers.into_iter();
    ui.input_mut(|input| {
        input.events.retain(|event| {
            !matches!(event, Event::Paste(_)) || matches!(answers.next(), Some(PasteAnswer::Plain))
        });
    });
    changed
}

/// The selection as byte offsets, sorted; the end of the text without one.
fn selection_bytes(ui: &Ui, control_id: Id, text: &str) -> (usize, usize) {
    let state = TextEditState::load(ui.ctx(), control_id).unwrap_or_default();
    state
        .cursor
        .char_range()
        .map_or((text.len(), text.len()), |range| {
            let [a, b] = range.sorted_cursors();
            (byte_index(text, a.index.0), byte_index(text, b.index.0))
        })
}

/// Selects bytes `from..to`.
fn set_selection(ui: &Ui, control_id: Id, text: &str, from: usize, to: usize) {
    let mut state = TextEditState::load(ui.ctx(), control_id).unwrap_or_default();
    state.cursor.set_char_range(Some(CCursorRange::two(
        CCursor::new(char_index(text, from)),
        CCursor::new(char_index(text, to)),
    )));
    state.store(ui.ctx(), control_id);
}

/// Inserts `insert` in place of the selection (at the end without one), as far as the length
/// limit allows in whole characters, and puts the caret after it; nothing changes when none fits.
fn insert_text(
    ui: &Ui,
    control_id: Id,
    message: &mut ComposerMessage,
    insert: &str,
    limit: Option<usize>,
) {
    let (from, to) = selection_bytes(ui, control_id, &message.text);
    let count = message.text.chars().count();
    let selected = message
        .text
        .get(from..to)
        .unwrap_or_default()
        .chars()
        .count();
    let room = limit.map_or(usize::MAX, |limit| limit.saturating_sub(count - selected));
    let fitting = crate::common::whole_prefix(insert, room);
    if fitting.is_empty() && !insert.is_empty() {
        return;
    }
    message.replace(from, to, fitting);
    set_caret(ui, control_id, &message.text, from + fitting.len());
}

/// Inserts a pill after the selection (or the caret), a space before it after a word; in the
/// plain composer, its text (RC-MESSAGE-COMPOSER-4.10, 5.3).
fn insert_pill(
    ui: &Ui,
    control_id: Id,
    message: &mut ComposerMessage,
    token: MessageToken,
    rich: bool,
) {
    let (_, mut at) = selection_bytes(ui, control_id, &message.text);
    if message
        .text
        .get(..at)
        .unwrap_or_default()
        .ends_with(|c: char| !c.is_whitespace())
    {
        message.replace(at, at, " ");
        at += 1;
    }
    let after = if rich {
        message.insert_token(at, at, token)
    } else {
        let text = format!("{} ", token.text());
        message.replace(at, at, &text);
        at + text.len()
    };
    set_caret(ui, control_id, &message.text, after.min(message.text.len()));
}

/// Wraps the selection in `marker` (`**`, `_`), keeping it selected, or puts a pair around the
/// caret (RC-MESSAGE-COMPOSER-4.6).
fn wrap_selection(ui: &Ui, control_id: Id, message: &mut ComposerMessage, marker: &str) {
    let (from, to) = selection_bytes(ui, control_id, &message.text);
    message.replace(to, to, marker);
    message.replace(from, from, marker);
    set_selection(
        ui,
        control_id,
        &message.text,
        from + marker.len(),
        to + marker.len(),
    );
}

/// The stored draft under `key`: in egui's persisted memory only when the host named one
/// (RC-MESSAGE-COMPOSER-3.6).
fn load_draft(ui: &Ui, id: Id, key: Option<&str>) -> Option<ComposerMessage> {
    let persists = key.is_some();
    let key = id.with(("draft", key));
    #[cfg(feature = "persistence")]
    if persists {
        return ui.data_mut(|d| d.get_persisted::<ComposerMessage>(key));
    }
    #[cfg(not(feature = "persistence"))]
    let _ = persists;
    ui.data(|d| d.get_temp::<ComposerMessage>(key))
}

/// Stores the draft under `key`; an empty draft removes it.
fn store_draft(ui: &Ui, id: Id, key: Option<&str>, draft: &ComposerMessage) {
    let persists = key.is_some();
    let key = id.with(("draft", key));
    ui.data_mut(|d| {
        if draft.is_empty() {
            d.remove::<ComposerMessage>(key);
            return;
        }
        #[cfg(feature = "persistence")]
        if persists {
            d.insert_persisted(key, draft.clone());
            return;
        }
        #[cfg(not(feature = "persistence"))]
        let _ = persists;
        d.insert_temp(key, draft.clone());
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-MESSAGE-COMPOSER-1.1: an insertion past the length limit is cut to whole characters, and
    // changes nothing when none fits.
    #[test]
    fn an_insertion_fits_the_limit_in_whole_characters() {
        egui::__run_test_ui(|ui| {
            let id = Id::unique("message");
            let flag = "\u{1f1e9}\u{1f1ea}";
            let mut message = ComposerMessage {
                text: "abc".to_owned(),
                tokens: Vec::new(),
            };
            insert_text(ui, id, &mut message, flag, Some(4));
            assert_eq!(message.text, "abc");
            insert_text(ui, id, &mut message, &format!("d{flag}"), Some(5));
            assert_eq!(message.text, "abcd");
            insert_text(ui, id, &mut message, flag, Some(6));
            assert_eq!(message.text, format!("abcd{flag}"));
            set_selection(ui, id, &message.text, 0, 1);
            insert_text(ui, id, &mut message, "x", Some(3));
            assert_eq!(message.text, format!("abcd{flag}"));
        });
    }

    // RC-MESSAGE-COMPOSER-3.6: only a draft the host named a key for reaches egui's saved memory.
    #[cfg(feature = "persistence")]
    #[test]
    fn only_keyed_drafts_are_saved() {
        let draft = ComposerMessage::from("private words");
        for (key, saved) in [(None, false), (Some("trip"), true)] {
            egui::__run_test_ui(|ui| {
                let id = Id::unique("composer");
                store_draft(ui, id, key, &draft);
                assert_eq!(load_draft(ui, id, key).as_ref(), Some(&draft));
                let file = ui
                    .data(|d| serde_json::to_string(d))
                    .expect("the saved memory");
                assert_eq!(file.contains("private words"), saved, "{key:?}");
            });
        }
    }
}
