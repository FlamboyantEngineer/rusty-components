//! Message composer: a growing text box that sends a chat message on the host's chords, with a
//! banner, attachments, a row of controls, an edit mode, recall of earlier messages, a draft and
//! a pending state (`specs/MESSAGE-COMPOSER.md`, after ui-components' `MessageComposer`).

mod clipboard;
mod controls;
mod file_pastes;
mod hooks;
mod insert;
mod keys;
mod message;
mod pasted_images;
mod web_links;
mod web_paste;

use std::hash::Hash;
use std::ops::Range;
use std::sync::Arc;

use egui::{
    Event, Id, IdSalt, Key, Layout, Margin, Modifiers, Rect, Response, Sense, Shape, Stroke,
    TextEdit, Ui, UiBuilder, style::ScrollAnimation, text::CCursorRange, vec2,
};
use rusty_theme::{Size, Theme, Weight};

pub use controls::{
    ComposerAction, ComposerControls, ComposerMenuEvent, ComposerMenuItem, ComposerMenuSection,
    ComposerOption, ComposerSelect, ComposerToggle,
};
pub use file_pastes::{PastedElsewhere, paste_files};
pub use hooks::{ComposerPaste, ComposerTrigger, PasteAnswer, TriggerAnswer};
pub use insert::{ComposerInsertion, ComposerInsertions, InsertOutcome};
pub use keys::ComposerShortcuts;
pub use message::{ComposerMessage, MessageToken, TokenKind, TokenTrigger};

use crate::common::memory;
use crate::common::part::str_part;
use crate::common::text_edit::{byte_range, char_to_byte, selected_bytes};
use crate::common::{dashed_rect, setters};
use crate::completion::{Answer, composing_key, set_caret, set_selection};
use crate::composer_drafts;
use crate::{
    Announcer, Submission,
    field::{FrameState, ValidationStatus, frame_shapes},
    picker::{PickerAvatar, PickerOption},
    strings,
    token_text::{
        Token, TokenLook, edit_caret, follow_tokens, pill_shapes, repair_announced, snap_caret,
        token_job,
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

    setters! {
        /// A note under the label.
        description(description: impl Into<String>) = Some(description.into());
        /// Runs the command when picked instead of inserting its pill
        /// ([`MessageComposerResponse::ran`], `onRun`, RC-MESSAGE-COMPOSER-4.4).
        runs(runs: bool) = runs;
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
#[derive(Clone, Debug, Default)]
struct Memory {
    started: bool,
    /// The text box's id last frame.
    control: Option<Id>,
    /// The last frame added lines to the text: the caret comes into view.
    grown: bool,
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
    /// The row is compact (RC-MESSAGE-COMPOSER-6.4).
    compact: bool,
    /// The row's width at full size as it turned compact, until the compact row is measured.
    turned_at: Option<f32>,
    /// What the host's own controls left out without a word when the row turned compact.
    unreported: f32,
    end_width: f32,
    /// Where the composer was drawn last frame.
    root: Option<Rect>,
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

impl Memory {
    /// Turns the row compact when its content is wider than `room`, and back once the content at
    /// full size fits (RC-MESSAGE-COMPOSER-6.4); answers whether it turned. The content was drawn
    /// `shown` wide, the end group `end_saved` of the `saved` between its full and compact forms.
    fn follow_row(&mut self, shown: f32, saved: f32, end_saved: f32, room: f32) -> bool {
        if !self.compact {
            if shown <= room + 0.5 {
                return false;
            }
            self.compact = true;
            self.turned_at = Some(shown);
            self.end_width -= end_saved;
            return true;
        }
        // What the row lacks of its full width beyond what the controls told is a control of the
        // host's that shortened itself.
        if let Some(full) = self.turned_at.take() {
            self.unreported = (full - shown - saved).max(0.0);
        }
        if shown + saved + self.unreported > room {
            return false;
        }
        self.compact = false;
        self.unreported = 0.0;
        self.end_width += end_saved;
        true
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
    pastes_original_files: bool,
    file_target: Option<String>,
    web_links: bool,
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
    /// Files pasted into the draft of another conversation, which the composer showed when they
    /// were pasted ([`MessageComposer::pastes_original_files`], RC-MESSAGE-COMPOSER-3.13).
    pub pasted_elsewhere: Option<PastedElsewhere>,
    /// The web address of the draft the reader opened from the composer
    /// ([`MessageComposer::web_links`], RC-MESSAGE-COMPOSER-4.16).
    pub opened_link: Option<String>,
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
            pastes_original_files: false,
            file_target: None,
            web_links: false,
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

    setters! {
        /// Controls the draft: the composer edits `value` and empties it once a message is sent.
        value(value: &'a mut ComposerMessage) = Some(value);
        /// The draft an uncontrolled composer starts with when nothing is stored.
        default_value(value: impl Into<ComposerMessage>) = value.into();
        /// Keeps the uncontrolled draft under `key` (one per conversation) as the reader writes, in
        /// egui's memory, persisted with the `persistence` feature (RC-MESSAGE-COMPOSER-3.6).
        persist_key(key: impl Into<String>) = Some(key.into());
        /// The text box's name; "Message" by default.
        label(label: impl Into<String>) = Some(label.into());
        /// The text shown while the box is empty.
        placeholder(placeholder: impl Into<String>) = Some(placeholder.into());
        /// The rows the box shows while short; 1 by default.
        min_rows(rows: usize) = rows.max(1);
        /// The rows it grows to before it scrolls; 8 by default.
        max_rows(rows: usize) = rows.max(1);
        /// The most characters the box holds.
        max_length(length: usize) = Some(length);
        /// The chords that send, queue and send now.
        shortcuts(shortcuts: ComposerShortcuts) = shortcuts;
        /// A reply is on its way: the composer sends nothing (unless
        /// [`MessageComposer::allows_pending_submit`]) and its button becomes Stop with
        /// [`MessageComposer::stoppable`], or a spinner (RC-MESSAGE-COMPOSER-1.3).
        pending(pending: bool) = pending;
        /// While pending, the button is Stop and reports
        /// [`MessageComposerResponse::stopped`] (`onStop`).
        stoppable(stoppable: bool) = stoppable;
        /// While pending, Enter and the button still send, for a host that queues the message
        /// (RC-MESSAGE-COMPOSER-3.8).
        allows_pending_submit(allows: bool) = allows;
        /// A blank message can be sent, as when attachments carry it.
        allows_empty_submit(allows: bool) = allows;
        /// While pending, Ctrl+Enter sends at once through
        /// [`MessageComposerResponse::submitted_now`] (`onSubmitNow`, RC-MESSAGE-COMPOSER-3.10).
        submit_now(submit_now: bool) = submit_now;
        /// Where the last sent message stands, as the host reports it the frames after sending
        /// (RC-MESSAGE-COMPOSER-3.9).
        submission(submission: Submission) = submission;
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
        self.edit = Some((crate::common::hash_of(key), text.into()));
        self
    }

    setters! {
        /// Up in the empty composer reports [`MessageComposerResponse::edit_last`]
        /// (`onEditLast`, RC-MESSAGE-COMPOSER-3.4).
        edit_last(edit_last: bool) = edit_last;
        /// The reader's earlier messages, oldest first, which Up and Down recall
        /// (RC-MESSAGE-COMPOSER-3.5).
        history(history: &'a [ComposerMessage]) = history;
        /// People `@` completes into mention pills (RC-MESSAGE-COMPOSER-4.4).
        mentions(mentions: &'a [ComposerSuggestion]) = mentions;
        /// Commands `/` completes into command pills, sent for the host to act on
        /// (RC-MESSAGE-COMPOSER-4.4).
        commands(commands: &'a [ComposerSuggestion]) = commands;
        /// The host takes files: the attach button shows and dropped files are reported
        /// (`onAttach`, RC-MESSAGE-COMPOSER-3.2).
        accepts_files(accepts: bool) = accepts;
        /// Reads the host's clipboard file list on paste (RC-MESSAGE-COMPOSER-3.11).
        /// Return an empty list for plain text so [`Self::on_paste`] and the text box can handle it.
        /// With [`Self::accepts_files`], the focused draft reports pasted files in
        /// [`MessageComposerResponse::pasted_files`]. Image events need no reader and supply
        /// `pasted.png` with [`egui::ColorImage`] pixels in [`crate::ChatFile::data`].
        clipboard_files(read: impl FnMut() -> Vec<crate::ChatFile> + 'a) = Some(Box::new(read));
        /// In a web page, reports pasted files as the browser gave them, in place of decoded
        /// pictures (RC-MESSAGE-COMPOSER-3.13): any kind of file with its name, media type and
        /// size, in order, its [`crate::ChatFile::data`] the page's own `web_sys::File`. Files win
        /// over text pasted with them. Off by default; without [`Self::accepts_files`] nothing is
        /// taken. Elsewhere it changes nothing but what [`paste_files`] may hand in.
        pastes_original_files(originals: bool) = originals;
        /// Makes web addresses links (RC-MESSAGE-COMPOSER-4.15, 4.16): pasted ones become reference
        /// pills, a sent message has one over each address, and a button after the start controls
        /// opens those of the draft. Off by default.
        web_links(web_links: bool) = web_links;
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

    setters! {
        /// The line above everything else: the message being replied to or edited
        /// (RC-MESSAGE-COMPOSER-3.1).
        banner(banner: impl FnOnce(&mut Ui) + 'a) = Some(Box::new(banner));
        /// The message's attachments, above the text (RC-MESSAGE-COMPOSER-1.5).
        attachments(attachments: impl FnOnce(&mut Ui) + 'a) = Some(Box::new(attachments));
        /// The controls at the start of the row (RC-MESSAGE-COMPOSER-6.2).
        start_controls(controls: impl FnMut(&mut Ui, &mut ComposerControls<'_>) + 'a)
            => start = Some(Box::new(controls));
        /// The controls at the end of the row, before the send button unless they place it
        /// (RC-MESSAGE-COMPOSER-6.2, 6.3).
        end_controls(controls: impl FnMut(&mut Ui, &mut ComposerControls<'_>) + 'a)
            => end = Some(Box::new(controls));
        /// Sections added to every "+" menu among the controls, or held by a "+" of the composer's
        /// own, first in the row, when the host places none (RC-MESSAGE-COMPOSER-5.6).
        menu_sections(sections: Vec<ComposerMenuSection>) = sections;
        /// The composer's width; the space left by default.
        width(width: f32) = crate::layout::bound(width);
        /// Whether the device has a touch screen, where a bare Enter breaks the line
        /// (RC-MESSAGE-COMPOSER-1.7); by default on Android and iOS.
        touch(touch: bool) = Some(touch);
        /// Pills that controls outside the composer ask to insert (RC-MESSAGE-COMPOSER-4.10): each
        /// time it is shown the composer takes every waiting request, in order, and inserts its
        /// tokens at the caret (where the caret was when the text box lost focus, else at the end),
        /// each followed by a space, then focuses the text box with the caret after them. A request
        /// for a conversation other than [`MessageComposer::persist_key`], or while the composer is
        /// disabled, editing or waiting for the host to accept a sent message, changes nothing. The
        /// outcomes are in [`MessageComposerResponse::insertions`].
        insertions(insertions: &'a mut ComposerInsertions) = Some(insertions);
    }

    /// The conversation whose draft shows, which pasted files stay with, in place of the persist
    /// key (RC-MESSAGE-COMPOSER-3.13).
    pub(crate) fn file_target(mut self, conversation: Option<String>) -> Self {
        self.file_target = conversation;
        self
    }

    /// Matches insertions against `conversation` rather than the persist key.
    pub(crate) fn insert_target(mut self, conversation: Option<String>) -> Self {
        self.insert_target = InsertTarget::Conversation(conversation);
        self
    }

    setters! {
        /// The text box's id, apart from the composer's own (`inputId`, RC-MESSAGE-COMPOSER-4.11): a
        /// control outside the composer focuses it with `ctx.memory_mut(|m| m.request_focus(id))`.
        input_id(id: Id) = Some(id);
        /// Sees pasted text first, with the range it replaces, and answers whether the composer
        /// pastes it, refuses it or pastes a fragment in its place (`onPaste`,
        /// RC-MESSAGE-COMPOSER-4.12).
        on_paste(paste: impl FnMut(&ComposerPaste) -> PasteAnswer + 'a)
            => paste = Some(Box::new(paste));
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
        let mut memory: Memory = memory::load(ui.ctx(), ids.memory).unwrap_or_default();
        // A host names the text box after its conversation: as a new one gets its name, the box
        // stays the one the reader types in (RC-MESSAGE-COMPOSER-1.9).
        let before = memory.control.replace(ids.control);
        if before.is_some_and(|before| {
            before != ids.control && ui.memory(|memory| memory.has_focus(before))
        }) {
            ui.memory_mut(|memory| memory.request_focus(ids.control));
        }
        self.keep_focus(ui, &ids);
        let enabled = self.enabled && ui.is_enabled() && !crate::form::read_only(ui);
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
        let pass = Pass {
            ids,
            enabled,
            editing,
            submitting,
            busy,
            replying: self.pending && !editing,
            touch,
            marks,
            now,
        };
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
        let (pasted_files, pasted_elsewhere) = self.take_file_pastes(ui, &pass, pasted_files);
        let keys = if memory.text_focused && enabled {
            let rules = KeyRules {
                pass,
                list_open: memory.active.is_some() || memory.list_message,
                arrows_free: self.arrows_free(&memory, &message, editing),
            };
            self.read_keys(ui, &mut memory, &mut message, &rules)
        } else {
            Keys::default()
        };
        let edit_last = self.recall(ui, ids.control, &mut memory, &mut message, keys.arrow);
        if let Some(marker) = keys.wrap {
            wrap_selection(ui, ids.control, &mut message, marker);
        }
        let insertions = self.take_insertions(ui, &pass, &mut memory, &mut message);

        // The frame and what it holds.
        let theme = Theme::of(ui);
        let frame = self.frame(ui);
        let frame_slot = ui.painter().add(Shape::Noop);
        let mut inner = ui.new_child(crate::common::column_in(frame.inner));
        inner.spacing_mut().item_spacing = vec2(GAP, GAP);
        if let Some(banner) = self.banner.take() {
            banner_row(&mut inner, &theme, banner);
        }
        if let Some(attachments) = self.attachments.take() {
            let slot = egui::UiStackInfo::default().with_tag(crate::attachment::COMPOSER_FILES);
            // Tops aligned, as a flex row's items start: a centred row set its first line half
            // a row below the top (RC-MESSAGE-COMPOSER-1.5).
            let row = Layout::left_to_right(egui::Align::Min).with_main_wrap(true);
            inner.scope_builder(UiBuilder::new().ui_stack_info(slot), |ui| {
                ui.allocate_ui_with_layout(vec2(ui.available_width(), 0.0), row, |ui| {
                    ui.spacing_mut().item_spacing = vec2(GAP, GAP);
                    attachments(ui);
                });
            });
        }

        // The text box (RC-MESSAGE-COMPOSER-1.1, 4.2): pills laid out by `token_text`.
        let text_before = message.text.clone();
        let pills = pill_tokens(&message);
        let mut text = message.text.clone();
        // egui follows the caret as the text box takes typing, not where the composer puts it.
        let placed = egui::text_edit::TextEditState::load(ui.ctx(), ids.control)
            .and_then(|state| state.cursor.char_range());
        // A paste taller than the box has its room only in the pass after it.
        let grown = std::mem::take(&mut memory.grown);
        let reveals = grown || memory.selection.is_some() && placed != memory.selection;
        let input = self.text_box(
            &mut inner,
            &pass,
            (&pills, &text_before, reveals),
            &mut text,
        );
        crate::common::reveal_focus(&input);
        if text.lines().count() > text_before.lines().count() {
            memory.grown = true;
            ui.ctx().request_repaint();
        }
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
            &pass,
            (&mut memory, &mut message),
            &Completing {
                caret,
                active: text_focused && enabled,
                keys: keys.list,
                anchor: input.rect,
                openers: &openers,
            },
        );

        // The row of controls (RC-MESSAGE-COMPOSER-1.5, 6).
        let action = self.action_state(ui, &message, &pass);
        let links = if self.web_links {
            web_links::addresses(ui, ids.id, &message)
        } else {
            Vec::new()
        };
        let row = (frame.inner, links.as_slice());
        let events = self.controls_row(&mut inner, &pass, &mut memory, row, action);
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
        memory.root = Some(root);
        self.paint_frame(ui, &pass, (frame_slot, root), drop_target);

        let attach = control_insertions(ui, &pass, &mut message, &events, self.max_length);
        let sent = self.send(ui, &pass, &mut memory, &message, (keys.chord, events.send));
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
        memory::store(ui.ctx(), ids.memory, memory.clone());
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
            pasted_elsewhere,
            opened_link: events.opened_link,
            menu: events.menu,
            ran,
            changed,
            draft,
            compact: memory.compact,
            insertions,
            selection_changed,
        }
    }

    /// Takes the files handed in as a paste ([`paste_files`]) after those `pasted` this pass, with
    /// those of another conversation, and stands ready for the next ones
    /// (RC-MESSAGE-COMPOSER-3.13).
    fn take_file_pastes(
        &self,
        ui: &Ui,
        pass: &Pass,
        mut pasted: Vec<crate::ChatFile>,
    ) -> (Vec<crate::ChatFile>, Option<PastedElsewhere>) {
        let control = pass.ids.control;
        let shown = self.file_target.as_ref().or(self.persist_key.as_ref());
        let takes = self.accepts_files
            && pass.enabled
            && !pass.editing
            && !pass.submitting
            && ui.memory(|m| m.has_focus(control));
        let target = takes.then(|| (shown.cloned(), self.pastes_original_files));
        file_pastes::aim(ui.ctx(), control, target);
        let (here, elsewhere) = file_pastes::take(ui.ctx(), control, shown.map(String::as_str));
        pasted.extend(here);
        (pasted, elsewhere)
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
        if memory::load::<u64>(ui.ctx(), ids.refocus).is_some_and(|until| ids.pass <= until)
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
                // The pass compares with the draft as it is from here on, so the emptied one is kept now.
                if self.value.is_none() {
                    store_draft(ui, id, self.persist_key.as_deref(), draft);
                }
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
        memory: &mut Memory,
        message: &mut ComposerMessage,
        rules: &KeyRules,
    ) -> Keys {
        let control_id = rules.pass.ids.control;
        let mut keys = Keys::default();
        let mut taken = Vec::new();
        let mut choice_at = None;
        let shortcuts = &self.shortcuts;
        if memory.active.is_some() && !memory.composing {
            crate::completion::leave_back(ui, control_id);
        }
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
                    taken.push((pressed.0, pressed.1));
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
        let (host, linked, limit) = (&mut self.paste, self.web_links, self.max_length);
        let sees = host.is_some() || linked;
        let mut hook = |paste: &ComposerPaste, message: &ComposerMessage| {
            let answer = host.as_mut().map_or(PasteAnswer::Plain, |host| host(paste));
            if linked && answer == PasteAnswer::Plain {
                web_links::paste(paste, message, limit)
            } else {
                answer
            }
        };
        if sees
            && !rules.pass.editing
            && !rules.pass.submitting
            && paste_through(ui, control_id, message, &mut hook)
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
        pass: &Pass,
        memory: &mut Memory,
        message: &mut ComposerMessage,
    ) -> Vec<(u64, InsertOutcome)> {
        let ids = &pass.ids;
        let gate = InsertGate {
            enabled: pass.enabled,
            editing: pass.editing,
            submitting: pass.submitting,
        };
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
                // All of a request's pills, or none when they do not all fit.
                let mut draft = message.clone();
                let mut at = selected_bytes(ui, ids.control, &draft.text).end;
                for token in request.tokens {
                    match insert_pill(&mut draft, at, token, (true, self.max_length)) {
                        Some(after) => at = after,
                        None => return InsertOutcome::NoRoom,
                    }
                }
                *message = draft;
                set_caret(ui, ids.control, &message.text, at.min(message.text.len()));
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
        pass: &Pass,
        (pills, read, reveals): (&[Token], &str, bool),
        text: &mut String,
    ) -> Response {
        let (control_id, enabled) = (pass.ids.control, pass.enabled);
        let theme = Theme::of(inner);
        // `font: var(--ref-font-size)/1.4`: a message is typed in the size it is read in.
        let font = theme.font(theme.tokens.font_size, Weight::Regular);
        let color = if enabled { theme.text() } else { theme.muted() };
        let look = TokenLook::new(&theme, &font, color);
        let look = &look;
        let placeholder = self.placeholder.clone().unwrap_or_default();
        let max_height = LINE * self.max_rows as f32 + INPUT_PAD.sum().y;
        let min_rows = self.min_rows;
        let max_length = self.max_length;
        // An edit of this frame leaves the text the pills were read from behind.
        crate::common::enabled_ui(inner, enabled, |ui| {
            egui::ScrollArea::vertical()
                .id_salt(control_id.with("scroll"))
                .auto_shrink([false, true])
                .max_height(max_height)
                .show(ui, |ui| {
                    let mut layouter = |ui: &Ui, buffer: &dyn egui::TextBuffer, wrap_width: f32| {
                        let measure = |font: &egui::FontId, c: char| {
                            ui.fonts_mut(|fonts| fonts.glyph_width(font, c))
                        };
                        let current = follow_tokens(pills, read, buffer.as_str());
                        let mut job = token_job(buffer.as_str(), &current, look, &measure);
                        job.wrap.max_width = wrap_width;
                        ui.fonts_mut(|fonts| fonts.layout_job(job))
                    };
                    let behind = ui.painter().add(Shape::Noop);
                    let hint = crate::common::placeholder(ui, &placeholder, &font, theme.muted());
                    let before = crate::common::typing::before_edit(ui, control_id, text);
                    let mut edit = TextEdit::multiline(text)
                        .id(control_id)
                        .interactive(ui.is_enabled())
                        .frame(egui::Frame::NONE.inner_margin(INPUT_PAD))
                        .font(font.clone())
                        .text_color(color)
                        .desired_rows(min_rows)
                        .desired_width(f32::INFINITY)
                        .hint_text(hint);
                    if !pills.is_empty() {
                        edit = edit.layouter(&mut layouter);
                    }
                    if let Some(limit) = max_length {
                        edit = edit.char_limit(limit);
                    }
                    let mut output = edit.show(ui);
                    before.settle(&mut output.response.response, text);
                    crate::common::keys::note_lines(&output.response.response);
                    if let Some(caret) = output.cursor_range.filter(|_| reveals) {
                        let caret = output.galley.pos_from_cursor(caret.primary);
                        let at = caret.translate(output.galley_pos.to_vec2());
                        ui.scroll_to_rect_animation(at, None, ScrollAnimation::none());
                    }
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
        pass: &Pass,
        (memory, message): (&mut Memory, &mut ComposerMessage),
        completing: &Completing<'_>,
    ) -> Option<String> {
        let ids = &pass.ids;
        crate::completion::hold_dismissal(
            &mut memory.dismissed,
            completing.keys.dismiss
                || crate::common::access::asked_open(ui.ctx(), ids.control) == Some(false),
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
            &label,
            !completing.openers.is_empty(),
            list_shown,
            active_row,
            pass.enabled,
        );
        if list_shown {
            crate::completion::hold_tab(ui, ids.control);
        } else {
            memory.active = None;
            if completing.keys.enter {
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
        } else if fits_pill(message, (at, caret), &token, self.max_length) {
            message.insert_token(at, caret, token)
        } else {
            // A pill cannot be cut: one that does not fit leaves the query as typed.
            caret
        };
        set_caret(ui, ids.control, &message.text, after);
        memory.active = None;
        memory.selection = None;
        ui.memory_mut(|m| m.request_focus(ids.control));
        ran
    }

    /// What an opener's list offers for `query`, and the kind of pill it makes. `None` keeps
    /// the list closed.
    fn answer(
        &mut self,
        opener: Opener,
        query: &str,
    ) -> (TokenKind, Option<Answer<ComposerSuggestion>>) {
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
                let answer = (!found.is_empty()).then_some(Answer::Ready(found));
                (kind, answer)
            }
            Opener::Host(index) => {
                let answer = self.triggers.get_mut(index).map(|trigger| {
                    match (trigger.completions)(query) {
                        TriggerAnswer::Loading => Answer::Loading,
                        TriggerAnswer::Ready(found) => Answer::Ready(found),
                        TriggerAnswer::Failed => Answer::Failed,
                    }
                });
                let answer = answer.filter(|answer| !answer.ends(query));
                (TokenKind::Trigger, answer)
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
        (opener, kind, answer): (Opener, TokenKind, Answer<ComposerSuggestion>),
        (at, caret): (usize, usize),
    ) -> Listed {
        let (found, message) = answer.rows();
        let list_label = match opener {
            Opener::Host(index) => self
                .triggers
                .get(index)
                .and_then(|trigger| trigger.label.as_deref()),
            Opener::BuiltIn(_) => None,
        }
        .unwrap_or(strings::SUGGESTIONS);
        let options: Vec<PickerOption> = found.iter().map(|s| suggestion_option(s, kind)).collect();
        let anchor = memory
            .root
            .filter(Rect::is_finite)
            .unwrap_or(completing.anchor);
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
                let token = MessageToken::from_trigger(
                    &trigger.id,
                    trigger.character,
                    &found.id,
                    &found.label,
                );
                if trigger.inserts_references {
                    // The same text, as a record reference (RC-MESSAGE-COMPOSER-4.14).
                    MessageToken {
                        kind: TokenKind::Reference,
                        label: token.text(),
                        bare: true,
                        ..token
                    }
                } else {
                    token
                }
            }),
            Opener::BuiltIn(kind) => Some(MessageToken::new(kind, &found.id, &found.label)),
        }
    }

    /// What the send button shows and whether it acts.
    fn action_state(&self, ui: &Ui, message: &ComposerMessage, pass: &Pass) -> ActionState {
        let &Pass {
            enabled,
            editing,
            submitting,
            ..
        } = pass;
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
            busy: pass.busy,
            chord: self
                .shortcuts
                .advertised(pass.replying, pass.touch)
                .map(|s| ui.ctx().format_shortcut(&s)),
        }
    }

    /// The row of controls (RC-MESSAGE-COMPOSER-1.5, 6): the host's start and end groups, the
    /// "+" menu and the send button, compact when they do not fit.
    fn controls_row(
        &mut self,
        inner: &mut Ui,
        pass: &Pass,
        memory: &mut Memory,
        (inner_rect, links): (Rect, &[String]),
        action: ActionState,
    ) -> ControlEvents {
        let theme = Theme::of(inner);
        let own_menu = !self.menu_sections.is_empty() && !memory.host_menu;
        // As tall as the action, the row's one medium button.
        let row_height = Size::Md.control_height(theme.tokens);
        let mut controls = ComposerControls {
            chat: self.chat,
            assistant: self.assistant,
            compact: memory.compact,
            enabled: pass.enabled,
            accepts_files: self.accepts_files,
            saved: 0.0,
            start_ends: f32::INFINITY,
            own_sections: &self.menu_sections,
            root: memory.root.unwrap_or(Rect::NOTHING),
            action,
            events: ControlEvents::default(),
            placed_send: false,
            placed_menu: false,
        };
        let (row, _) =
            inner.allocate_exact_size(vec2(inner_rect.width(), row_height), Sense::hover());
        // Ids of their own: what comes or goes above the composer, such as the bar of a voice
        // session, takes no focus from a control and closes no menu.
        let ids = pass.ids.control;
        controls.start_ends = row.right() - memory.end_width - GAP;
        let mut start_ui =
            inner.new_child(crate::common::row_in(row).scope_id(ids.with("start controls")));
        start_ui.spacing_mut().item_spacing = vec2(GAP, 0.0);
        if own_menu {
            controls.menu(&mut start_ui, &[]);
            controls.placed_menu = false;
        }
        if let Some(start) = self.start.as_mut() {
            start(&mut start_ui, &mut controls);
        }
        controls.draft_links(&mut start_ui, links);
        let start_width = start_ui.min_rect().width();
        let start_saved = controls.saved;
        controls.start_ends = f32::INFINITY;
        let end_left = (row.right() - memory.end_width).max(row.left());
        let end_row = Rect::from_min_max(egui::pos2(end_left, row.top()), row.max);
        let mut end_ui =
            inner.new_child(crate::common::row_in(end_row).scope_id(ids.with("end controls")));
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
            crate::common::lay_out_again(inner.ctx(), first, "a message composer's end controls");
        }
        memory.host_menu = controls.placed_menu;
        let shown = start_width + GAP + end_width;
        let end_saved = controls.saved - start_saved;
        // The composer's own menu goes once the host places one: the row is measured without it.
        let two_menus = own_menu && controls.placed_menu;
        if two_menus || memory.follow_row(shown, controls.saved, end_saved, row.width()) {
            crate::common::lay_out_again(inner.ctx(), true, "a message composer's row of controls");
        }
        controls.events
    }

    /// The frame: the field's, accented while editing, dashed while files hover. In a chat the
    /// composer is one rounded box (`border-radius: var(--ref-radius-xl)`). It keeps its border
    /// while its text box has focus: the caret shows where typing goes.
    fn paint_frame(
        &self,
        ui: &Ui,
        pass: &Pass,
        (slot, root): (egui::layers::ShapeIdx, Rect),
        drop_target: bool,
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
                status: ValidationStatus::Valid,
                disabled: !pass.enabled,
                ..FrameState::default()
            },
        );
        if drop_target {
            shapes.push(Shape::rect_filled(
                root.shrink(1.0),
                corner,
                theme.tint(theme.focus(), theme.tokens.tint_subtle),
            ));
            shapes.extend(dashed_rect(
                root.shrink(0.5),
                corner,
                Stroke::new(1.0, theme.focus()),
                4.0,
                3.0,
            ));
        } else if pass.editing {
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
        pass: &Pass,
        memory: &mut Memory,
        message: &ComposerMessage,
        (chord, pressed): (Option<Chord>, bool),
    ) -> Sends {
        let mut sends = Sends::default();
        let send = match chord {
            Some(Chord::Send) => true,
            Some(Chord::Queue) => self.allows_pending_submit,
            Some(Chord::SendNow) => !self.submit_now && self.allows_pending_submit,
            None => pressed,
        };
        let sendable =
            pass.enabled && !pass.submitting && (!message.is_blank() || self.allows_empty_submit);
        let awaiting = |sent| Awaiting {
            text: message.clone(),
            owner: self.persist_key.clone(),
            sent,
            since: pass.now,
        };
        // Typed web addresses go out as pills, as pasted ones do (RC-MESSAGE-COMPOSER-4.15).
        let outgoing = || {
            let message = message.clone();
            if self.web_links {
                message.with_web_links()
            } else {
                message
            }
        };
        if chord == Some(Chord::SendNow) && self.submit_now && sendable && !pass.editing {
            sends.submitted_now = Some(outgoing());
            memory.awaiting = Some(awaiting(Sent::Message));
        } else if send && sendable {
            if pass.editing {
                sends.saved = Some(outgoing());
                memory.awaiting = Some(awaiting(Sent::Edit));
            } else if !self.pending || self.allows_pending_submit {
                sends.submitted = Some(outgoing());
                memory.awaiting = Some(awaiting(Sent::Message));
                memory.recall = Recall::default();
            }
        }
        if pressed {
            ui.memory_mut(|m| m.request_focus(pass.ids.control));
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
        memory::store(ui.ctx(), self.refocus, self.pass + 2);
    }
}

/// What holds for the whole of a composer's pass, worked out before its steps.
#[derive(Clone, Copy)]
struct Pass {
    ids: Ids,
    enabled: bool,
    editing: bool,
    /// A sent message waits for the host's answer.
    submitting: bool,
    /// It has waited long enough to show (RC-MESSAGE-COMPOSER-3.9).
    busy: bool,
    /// A reply runs, and no edit.
    replying: bool,
    touch: bool,
    /// Pills are offered, and with them Markdown as typed.
    marks: bool,
    now: f64,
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
    pass: Pass,
    list_open: bool,
    arrows_free: bool,
}

impl KeyRules {
    /// Takes a pressed key into `keys`. Returns whether the composer took it.
    fn take(
        &self,
        shortcuts: &ComposerShortcuts,
        (key, modifiers, repeat): (Key, Modifiers, bool),
        keys: &mut Keys,
    ) -> bool {
        let bare = modifiers.is_none();
        let pass = &self.pass;
        // The open list's keys come first (RC-MESSAGE-COMPOSER-4.4).
        if self.list_open && keys.list.press(key, bare) {
            return true;
        }
        if let Some(hit) = shortcuts.chord(key, modifiers, pass.replying, pass.touch) {
            // A chord held down sends once: its repeats are taken and do nothing.
            if !repeat {
                let hit = if pass.editing { Chord::Send } else { hit };
                keys.chord.get_or_insert(hit);
            }
        } else if key == Key::Escape && pass.editing {
            keys.escape = true;
        } else if matches!(key, Key::ArrowUp | Key::ArrowDown) && bare && self.arrows_free {
            keys.arrow = Some(key == Key::ArrowUp);
        } else if pass.marks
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
}

/// What the completions of a pass go by.
struct Completing<'o> {
    caret: Option<usize>,
    /// The text box has focus in an enabled composer.
    active: bool,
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
        // The caret places the edit in a run of equal characters.
        let mut caret = edit_caret(ui.ctx(), control_id, text);
        if let Some(repaired) =
            repair_announced(ui.ctx(), text_before, text, &pills, (announcer, caret))
        {
            set_caret(ui, control_id, text, repaired);
            caret = Some(repaired);
        }
        if !message.tokens.is_empty() {
            let pilled = Arc::make_mut(&mut memory.pilled);
            if pilled.len() == PILLED {
                pilled.remove(0);
            }
            pilled.push(message.clone());
        }
        message.follow_edit(text, caret);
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
        .map(|range| byte_range(&message.text, &range))
        .filter(|range| memory.reported.as_ref() != Some(range));
    if let Some(range) = &selection_changed {
        memory.reported = Some(range.clone());
    }
    let caret = selection
        .filter(|range| range.primary.index == range.secondary.index)
        .map(|range| char_to_byte(&message.text, range.primary.index.0));
    (selection_changed, caret)
}

/// Insertions from the controls (RC-MESSAGE-COMPOSER-3.7, 5.3). Returns whether an action asked
/// for the host's file chooser.
fn control_insertions(
    ui: &Ui,
    pass: &Pass,
    message: &mut ComposerMessage,
    events: &ControlEvents,
    max_length: Option<usize>,
) -> bool {
    let ids = &pass.ids;
    if pass.enabled {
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
            let at = selected_bytes(ui, ids.control, &message.text).end;
            let rules = (pass.marks, max_length);
            if let Some(after) = insert_pill(message, at, token.clone(), rules) {
                set_caret(
                    ui,
                    ids.control,
                    &message.text,
                    after.min(message.text.len()),
                );
            }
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
        .fill(Theme::mix(
            theme.surface(),
            theme.accent(),
            tokens.tint_subtle,
        ))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            crate::common::line_row(ui, 0.0, |ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                ui.style_mut().override_font_id =
                    Some(theme.font(tokens.font_size_sm, Weight::Regular));
                ui.visuals_mut().override_text_color = Some(theme.muted());
                banner(ui);
            });
        });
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
    hook: &mut dyn FnMut(&ComposerPaste, &ComposerMessage) -> PasteAnswer,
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
        let Range {
            start: from,
            end: to,
        } = selected_bytes(ui, control_id, &message.text);
        let paste = ComposerPaste {
            text,
            range: from..to,
        };
        let answer = hook(&paste, message);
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

/// Inserts `insert` in place of the selection (at the end without one), as far as the length
/// limit allows in whole characters, and puts the caret after it; nothing changes when none fits.
fn insert_text(
    ui: &Ui,
    control_id: Id,
    message: &mut ComposerMessage,
    insert: &str,
    limit: Option<usize>,
) {
    let Range {
        start: from,
        end: to,
    } = selected_bytes(ui, control_id, &message.text);
    let count = message.text.chars().count();
    let selected = str_part(&message.text, from..to).chars().count();
    let room = limit.map_or(usize::MAX, |limit| limit.saturating_sub(count - selected));
    let fitting = crate::common::whole_prefix(insert, room);
    if fitting.is_empty() && !insert.is_empty() {
        return;
    }
    message.replace(from, to, fitting);
    set_caret(ui, control_id, &message.text, from + fitting.len());
}

/// Inserts a pill at byte `at` (the end of the selection, or the caret), a space before it after
/// a word, and gives the byte after it; in the plain composer (`rich` false), its text. Under
/// `limit` characters the plain composer's text is cut between letters, and a pill, which cannot
/// be cut, goes in only whole, with its spaces; nothing changes when nothing fits
/// (RC-MESSAGE-COMPOSER-1.1, 4.10, 5.3).
fn insert_pill(
    message: &mut ComposerMessage,
    mut at: usize,
    token: MessageToken,
    (rich, limit): (bool, Option<usize>),
) -> Option<usize> {
    let lead = if str_part(&message.text, ..at).ends_with(|c: char| !c.is_whitespace()) {
        " "
    } else {
        ""
    };
    let room = limit.map_or(usize::MAX, |limit| {
        limit.saturating_sub(message.text.chars().count())
    });
    if !rich {
        let text = format!("{lead}{} ", token.text());
        let fitting = crate::common::whole_prefix(&text, room);
        if fitting.is_empty() {
            return None;
        }
        message.replace(at, at, fitting);
        return Some(at + fitting.len());
    }
    let trailing = usize::from(!str_part(&message.text, at..).starts_with(' '));
    let needed = lead.len() + token.text().chars().count() + trailing;
    if needed > room {
        return None;
    }
    message.replace(at, at, lead);
    at += lead.len();
    Some(message.insert_token(at, at, token))
}

/// Whether the pill of `token` with the space after it fits under `limit` characters in place
/// of `from..to` of the message (RC-MESSAGE-COMPOSER-1.1).
fn fits_pill(
    message: &ComposerMessage,
    (from, to): (usize, usize),
    token: &MessageToken,
    limit: Option<usize>,
) -> bool {
    limit.is_none_or(|limit| {
        let kept = message.text.chars().count() - str_part(&message.text, from..to).chars().count();
        let trailing = usize::from(!str_part(&message.text, to..).starts_with(' '));
        kept + token.text().chars().count() + trailing <= limit
    })
}

/// Wraps the selection in `marker` (`**`, `_`), keeping it selected, or puts a pair around the
/// caret (RC-MESSAGE-COMPOSER-4.6).
fn wrap_selection(ui: &Ui, control_id: Id, message: &mut ComposerMessage, marker: &str) {
    let Range {
        start: from,
        end: to,
    } = selected_bytes(ui, control_id, &message.text);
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
    let own = id.with(("draft", key));
    let ctx = ui.ctx();
    let Some(key) = key else {
        return composer_drafts::load_draft(ctx, own, false);
    };
    let id = keyed_draft_id(key);
    composer_drafts::load_draft(ctx, id, true).or_else(|| {
        // Saved by an earlier version, under the composer's own id too.
        let draft: ComposerMessage = composer_drafts::load_draft(ctx, own, true)?;
        composer_drafts::store_draft::<ComposerMessage>(ctx, own, true, None);
        composer_drafts::store_draft(ctx, id, true, Some(draft.clone()));
        Some(draft)
    })
}

/// Stores the draft under `key`; an empty draft removes it.
fn store_draft(ui: &Ui, id: Id, key: Option<&str>, draft: &ComposerMessage) {
    let kept = (!draft.is_empty()).then(|| draft.clone());
    let id = key.map_or_else(|| id.with(("draft", key)), keyed_draft_id);
    composer_drafts::store_draft(ui.ctx(), id, key.is_some(), kept);
}

/// Where the draft the host keeps under `key` is saved: by the key alone, as the composer's own id
/// may hold something of the run, such as a session's number.
fn keyed_draft_id(key: &str) -> Id {
    Id::unique(("rusty-components/composer-draft", key))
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
                let file = ui.data(serde_json::to_string).expect("the saved memory");
                assert_eq!(file.contains("private words"), saved, "{key:?}");
            });
        }
    }
}
