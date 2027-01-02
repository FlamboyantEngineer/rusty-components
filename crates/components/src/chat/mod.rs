//! The chat: a conversation's header, transcript, typing line, composer and disclaimer in one
//! widget over the host's messages (`Chat`, `specs/CHAT.md`).

mod header;
mod hint;
mod history;
mod model;
mod queue;
mod row;
mod search;
mod voice;

use std::collections::HashMap;
use std::hash::{Hash as _, Hasher as _};
use std::sync::Arc;

use egui::{Response, Sense, Ui, vec2};
use rusty_theme::{Theme, Weight};

pub use header::ChatHeader;
use hint::Placeholder;
pub use hint::{ChatComposerHint, ChatHintAction};
pub use model::{
    ChatOutgoingMessage, ChatParticipant, ChatPreset, ChatProgressAction, ChatQueueOperation,
    ChatQueuedMessage, ParticipantKind, ThinkingUntil, chat_prompts,
};
use model::{complete_files, editable_text, has_written_text, message_excerpt, read_message_text};
pub(crate) use model::{read_prompt, to_uploaded};

use crate::common::access::accesskit_node;
use crate::common::memory;
use crate::composer_drafts::{load_draft, store_draft};
use crate::{
    AppliedCode, AttachmentData, AttachmentList, ChatApprovalLevel, ChatApprovalPicker,
    ChatFeedback, ChatMessageData, ChatPartsExpansion, ChatQuestionAnswer, ChatQuote,
    ChatReactionChange, ChatRequestTarget, ChatSequenceItem, ChatStatus, ChatTextFormat,
    ChatTranscript, ChatTypingIndicator, ChatVariant, ChatWidth, ComposerAction, ComposerControls,
    ComposerMenuEvent, ComposerMenuItem, ComposerMenuSection, ComposerMessage, ComposerShortcuts,
    ComposerSuggestion, Denial, GroupOptions, GroupableMessage, MessageComposer, MessageToken,
    ScrollMode, StatusLineIcon, Submission, TimePlacement, TokenKind, TranscriptEntry,
    TranscriptMessage, common::setters, group_chat_messages, strings,
};

/// The id of the steering option in the composer's menu.
const STEER_OPTION: &str = "chat-steer-while-pending";
/// The id of the send-with-a-modifier option in the composer's menu.
const MODIFIER_OPTION: &str = "chat-send-with-modifier";
/// The "+" menu's item that shows the session's details (RC-CHAT-4.17).
const SESSION_INFO_ITEM: &str = "chat-session-info";

type Slot<'a> = Box<dyn FnOnce(&mut Ui) + 'a>;
type Controls<'a> = Box<dyn FnMut(&mut Ui, &mut ComposerControls<'_>) + 'a>;
type RetryCheck<'a> = Box<dyn Fn(&ChatMessageData) -> bool + 'a>;

/// What a chat reported this frame. The host owns the conversation: it applies what the reader
/// did and answers sends with [`Chat::submission`].
#[derive(Debug)]
pub struct ChatResponse {
    /// The whole chat.
    pub response: Response,
    /// A message to send (`onSend`), quoting the message replied to.
    pub sent: Option<ChatOutgoingMessage>,
    /// A message to send at once, ahead of the host's queue (`onSendNow`).
    pub sent_now: Option<ChatOutgoingMessage>,
    /// An edited message to save, by message id (`onEdit`).
    pub edited: Option<(String, ChatOutgoingMessage)>,
    /// Stop was pressed while a reply ran (`onStop`).
    pub stopped: bool,
    /// Retry was pressed on a failed message, by id (`onRetry`).
    pub retried: Option<String>,
    /// A message's text was copied, by id (`onCopy`).
    pub copied: Option<String>,
    /// A rating, with its reasons and comment, by message id (`onFeedback`).
    pub feedback: Option<(String, ChatFeedback)>,
    /// The reader reacted, or took a reaction back, by message id (`onReact`): apply it with
    /// [`crate::set_message_reaction`].
    pub reacted: Option<(String, ChatReactionChange)>,
    /// The reader confirmed deleting a message, by id (`onDelete`).
    pub deleted: Option<String>,
    /// A tool call the reader approved (`onApprove`).
    pub approved: Option<ChatRequestTarget>,
    /// A tool call the reader denied, with their reason (`onDeny`).
    pub denied: Option<(ChatRequestTarget, Denial)>,
    /// A tool call whose tool the reader always allows (`onAlwaysAllow`).
    pub always_allowed: Option<ChatRequestTarget>,
    /// The approval level the reader chose in the composer, by id (RC-CHAT-4.15).
    pub approval_level_changed: Option<String>,
    /// A question card the reader answered (`onAnswerQuestion`).
    pub answered: Option<(ChatRequestTarget, Vec<ChatQuestionAnswer>)>,
    /// A question card the reader dismissed (`onDismissQuestion`).
    pub dismissed_question: Option<ChatRequestTarget>,
    /// Code whose Apply was pressed (`onApplyCode`).
    pub applied_code: Option<AppliedCode>,
    /// The address of a link in a message the reader followed this frame, for the host to follow one of its
    /// own, such as `#record`: outside a web page a relative address is only reported.
    pub clicked_link: Option<String>,
    /// The attach button, or a menu item, asked for the host's file chooser (`onAttach`).
    pub attach: bool,
    /// Files dropped on the composer (`onAttach`).
    pub dropped: Vec<egui::DroppedFileHandle>,
    /// Files pasted into the draft, including bitmaps with [`egui::ColorImage`] data.
    pub pasted_files: Vec<crate::ChatFile>,
    /// Files pasted while another conversation was shown, which belong to its draft
    /// ([`Chat::pastes_original_files`], RC-CHAT-4.16).
    pub pasted_elsewhere: Option<crate::PastedElsewhere>,
    /// A composer file whose remove button was pressed, by id (`onRemoveAttachment`,
    /// RC-CHAT-4.8).
    pub attachment_removed: Option<String>,
    /// A failed composer file whose Retry was pressed, by id (`onRetryAttachment`).
    pub attachment_retried: Option<String>,
    /// What the reader asked for in a voice control ([`Chat::voice`]).
    pub voice: Option<crate::ChatVoiceRequest>,
    /// The queued message the reader began editing, or `None` when the edit ended
    /// (`onQueuedEditChange`): a host holds that message back meanwhile, from the queue and
    /// from Steer (RC-CHAT-4.5). An edit that another conversation ended is reported in that
    /// conversation's first frame.
    pub queued_edit_changed: Option<Option<String>>,
    /// A "+" menu item the reader chose.
    pub menu: Option<ComposerMenuEvent>,
    /// The transcript asks for older messages (`onLoadOlder`).
    pub load_older: bool,
    /// The newest message the reader has seen (`onRead`).
    pub read: Option<String>,
    /// With [`Chat::seen`], the position once the reader saw more this frame: the newest message
    /// in view with everything it holds now (`onSeenChange`, RC-CHAT-46.3).
    pub seen: Option<crate::ChatSeen>,
    /// Steer was pressed on a queued message, by id (`onSteer`).
    pub steered: Option<String>,
    /// The queue the reader proposes, and what they did to it (`onQueueChange`).
    pub queue_change: Option<(Vec<ChatQueuedMessage>, ChatQueueOperation)>,
    /// The reader turned steering during a reply on or off (`onSteersWhilePendingChange`).
    pub steers_while_pending_changed: Option<bool>,
    /// The reader turned sending with a modifier on or off (`onSendsWithModifierChange`).
    pub sends_with_modifier_changed: Option<bool>,
    /// The header's AI settings button was pressed (`onOpenSettings`, RC-CHAT-5.4).
    pub settings_opened: bool,
    /// The header's history button was pressed (`onOpenHistory`, RC-CHAT-5.4).
    pub history_opened: bool,
    /// Conversation id chosen in the header's [history menu](Chat::history_menu).
    pub history_selected: Option<String>,
    /// The header's New chat button was pressed (`onNewChat`, RC-CHAT-5.4).
    pub new_chat: bool,
    /// A host command that runs ([`ComposerSuggestion::runs`]) was picked, from the `/` list or
    /// the "+" menu, by id (`onRun`).
    pub command_ran: Option<String>,
    /// What became of each [`ComposerInsertion`](crate::ComposerInsertion) taken this frame, by
    /// request id, in order (RC-CHAT-4.9).
    pub insertions: Vec<(u64, crate::InsertOutcome)>,
    /// The conversation's draft, when it loaded and after each edit, as when a pill is added or
    /// removed (`onDraftChange`, RC-CHAT-4.11).
    pub draft_changed: Option<crate::ComposerMessage>,
    /// The composer's selection, or its caret as an empty range, in bytes of the shown text, when
    /// it moved (`onComposerSelectionChange`, RC-CHAT-4.11).
    pub composer_selection: Option<std::ops::Range<usize>>,
}

/// The built-in command's name, typed after `/`, and its id (RC-CHAT-5.4).
const SETTINGS_COMMAND: &str = "settings";
const SETTINGS_COMMAND_ID: &str = "chat-settings";

impl ChatResponse {
    /// A running command was picked: the built-in `/settings` opens the AI settings as the
    /// header's button does; a host's is reported.
    fn run_command(&mut self, id: String) {
        if id == SETTINGS_COMMAND_ID {
            self.settings_opened = true;
        } else {
            self.command_ran = Some(id);
        }
    }

    fn new(response: Response) -> Self {
        Self {
            response,
            sent: None,
            sent_now: None,
            edited: None,
            stopped: false,
            retried: None,
            copied: None,
            feedback: None,
            reacted: None,
            deleted: None,
            approved: None,
            denied: None,
            always_allowed: None,
            approval_level_changed: None,
            answered: None,
            dismissed_question: None,
            applied_code: None,
            clicked_link: None,
            attach: false,
            dropped: Vec::new(),
            pasted_files: Vec::new(),
            pasted_elsewhere: None,
            attachment_removed: None,
            attachment_retried: None,
            voice: None,
            queued_edit_changed: None,
            menu: None,
            load_older: false,
            read: None,
            seen: None,
            steered: None,
            queue_change: None,
            steers_while_pending_changed: None,
            sends_with_modifier_changed: None,
            settings_opened: false,
            command_ran: None,
            insertions: Vec::new(),
            draft_changed: None,
            composer_selection: None,
            history_opened: false,
            history_selected: None,
            new_chat: false,
        }
    }
}

/// The approval picker of a chat's composer: the host's levels, the one in force, what the choice
/// is called and whether the reader can change it (RC-CHAT-4.15).
#[derive(Clone, Copy, Debug)]
pub struct ChatApproval<'a> {
    levels: &'a [ChatApprovalLevel],
    level: Option<&'a str>,
    label: Option<&'a str>,
    enabled: bool,
}

impl<'a> ChatApproval<'a> {
    /// The choice among `levels`, with `level` in force.
    #[must_use]
    pub fn new(levels: &'a [ChatApprovalLevel], level: Option<&'a str>) -> Self {
        Self {
            levels,
            level,
            label: None,
            enabled: true,
        }
    }

    setters! {
        /// What the choice is called, in place of "Approval".
        #[must_use]
        label(label: &'a str) = Some(label);
        /// Whether the reader can change it.
        #[must_use]
        enabled(enabled: bool) = enabled;
    }

    fn picker(&self) -> ChatApprovalPicker<'a> {
        let picker = ChatApprovalPicker::new("chat", self.levels, self.level).enabled(self.enabled);
        match self.label {
            Some(label) => picker.label(label),
            None => picker,
        }
    }
}

/// A closure answering the composer's pastes.
type ComposerPasteHook<'a> = Box<dyn FnMut(&crate::ComposerPaste) -> crate::PasteAnswer + 'a>;

/// How long the message a quote jumped to stays marked (RC-CHAT-2.7).
const JUMP_MARK: f64 = 2.0;

/// What a send waits for: the host's answer ends the reply or the edit once accepted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sent {
    Send,
    Save,
}

/// A send the host has yet to answer (RC-CHAT-4.4).
#[derive(Clone, Debug)]
struct Awaiting {
    sent: Sent,
    /// The reply or the edit it was sent from ([`State::turn`]).
    turn: u64,
    /// What was sent: words the reader adds meanwhile keep the reply or the edit.
    message: ComposerMessage,
}

/// The files of the composer: the drafts added since a queued message's edit started, that
/// message's own files kept, and the files shown.
struct ComposerFiles {
    new_drafts: Vec<AttachmentData>,
    kept: Vec<AttachmentData>,
    files: Vec<AttachmentData>,
}

/// The message a saved draft replies to, kept beside the draft (RC-CHAT-2.3). The host may list the
/// message under another id in a later run, so what its quote says is kept too.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
struct SavedReply {
    message: String,
    author: Option<String>,
    excerpt: String,
}

/// The key of the composer's draft in `conversation`.
fn draft_key(conversation: &str) -> String {
    format!("chat-draft:{conversation}")
}

/// Where the reply of the draft in `conversation` is saved.
fn reply_id(conversation: &str) -> egui::Id {
    egui::Id::unique(("rusty-components/chat-reply", draft_key(conversation)))
}

/// What the chat keeps between frames, for one conversation.
#[derive(Clone, Debug, Default)]
struct State {
    conversation: u64,
    reply_to: Option<String>,
    /// The reply as it is saved, and the one of an earlier run whose message is not listed yet.
    saved_reply: Option<SavedReply>,
    returning_reply: Option<SavedReply>,
    editing: Option<String>,
    awaiting: Option<Awaiting>,
    expansions: HashMap<String, ChatPartsExpansion>,
    bottom_height: f32,
    /// How far last frame's column ran past its rect, taken off the transcript.
    excess: f32,
    search: search::Search,
    history_menu: history::Menu,
    editing_queued: Option<String>,
    /// What the chat waits for the host to do, since when.
    progress: Option<(ChatProgressAction, f64)>,
    /// Whether the host reported that progress pending yet.
    progress_seen: bool,
    /// The reader's sending options while the host holds none.
    steers: bool,
    with_modifier: bool,
    /// When the reader chose Session info in the "+" menu, while its details are open.
    session_info_at: Option<i64>,
    /// The queued message whose files the edit shows, its files the reader removed (kept until
    /// Save), and the composer's files when that edit began.
    files_for: Option<String>,
    queued_removed: Vec<String>,
    edit_drafts: Option<Vec<String>>,
    /// The composer's text box, where focus goes once its last file is removed.
    text_id: Option<egui::Id>,
    /// The message whose action menu or dialog is open: drawn while virtualized.
    actions_open: Option<String>,
    /// Counts the replies and edits begun and left, to tell a sent one from a later one.
    turn: u64,
    /// The composer's message last frame.
    shown: ComposerMessage,
    /// The frame a reply or an edit began in: the composer takes focus from the next one, so
    /// that the click or key that began it does not reach the text.
    focus_from: Option<u64>,
    /// The message a pressed quote jumped to, and when.
    jump: Option<(String, f64)>,
    /// The grouped messages, kept while their grouping inputs stay the same.
    grouped: Option<Grouped>,
    /// The voice control that held focus last frame.
    voice_focused: Option<egui::Id>,
    /// The conversation whose draft was last reported.
    draft_reported: Option<u64>,
}

impl State {
    /// Keeps which message's actions are held open: `id`'s while `held`.
    fn hold_actions(&mut self, id: &str, held: bool) {
        let open = self.actions_open.as_deref() == Some(id);
        if held && !open {
            self.actions_open = Some(id.to_owned());
        } else if !held && open {
            self.actions_open = None;
        }
    }

    /// Begins a reply to `id`, in place of any edit (RC-CHAT-2.3).
    fn start_reply(&mut self, id: String, ctx: &egui::Context) {
        self.leave();
        self.reply_to = Some(id);
        self.focus_from = Some(ctx.cumulative_frame_nr());
        ctx.request_repaint();
    }

    /// Begins the edit of the message `id`, in place of any reply or other edit (RC-CHAT-2.4).
    fn start_edit(&mut self, id: String, ctx: &egui::Context) {
        self.leave();
        self.editing = Some(id);
        self.focus_from = Some(ctx.cumulative_frame_nr());
        ctx.request_repaint();
    }

    /// Begins the edit of the queued message `id`, in place of any reply or other edit
    /// (RC-CHAT-4.5).
    fn start_queued_edit(&mut self, id: String, ctx: &egui::Context) {
        self.leave();
        self.editing_queued = Some(id);
        self.focus_from = Some(ctx.cumulative_frame_nr());
        ctx.request_repaint();
    }

    /// Ends the reply or the edit.
    fn leave(&mut self) {
        self.turn += 1;
        self.reply_to = None;
        self.returning_reply = None;
        self.editing = None;
        self.editing_queued = None;
    }

    /// A new state with the reply that was saved for `conversation`.
    fn with_saved_reply(ctx: &egui::Context, conversation: Option<&str>) -> Self {
        let saved: Option<SavedReply> =
            conversation.and_then(|key| load_draft(ctx, reply_id(key), true));
        Self {
            saved_reply: saved.clone(),
            returning_reply: saved,
            ..Self::default()
        }
    }

    /// The draft to hand the host: when the conversation loads and after each edit, but not an
    /// edit session's text (RC-CHAT-4.11).
    fn draft_to_report(
        &mut self,
        shown: &crate::MessageComposerResponse,
    ) -> Option<ComposerMessage> {
        let edits = self.editing.is_some() || self.editing_queued.is_some();
        let due = shown.changed || self.draft_reported != Some(self.conversation);
        if edits || !due {
            return None;
        }
        self.draft_reported = Some(self.conversation);
        Some(shown.draft.clone())
    }

    /// Leaves the reply when its banner's cancel was pressed, or the composer was `escaped`
    /// outside an edit.
    fn leave_reply(&mut self, cancelled: bool, escaped: bool) {
        let editing = self.editing.is_some() || self.editing_queued.is_some();
        if cancelled || (escaped && !editing) {
            self.leave();
        }
    }

    /// Whether the composer takes the focus asked for: the frame after it was asked for, so the
    /// press that asked does not take it back.
    fn focus_due(&mut self, ctx: &egui::Context) -> bool {
        let Some(since) = self.focus_from else {
            return false;
        };
        if ctx.cumulative_frame_nr() > since {
            self.focus_from = None;
            true
        } else {
            ctx.request_repaint();
            false
        }
    }

    /// The files the composer shows (RC-CHAT-4.8): none while editing a sent message; the
    /// queued message's own, less those removed, and the files added since, while editing a
    /// queued one; else the host's.
    fn composer_files(
        &self,
        attachments: &[AttachmentData],
        queued: Option<&ChatQueuedMessage>,
        editing: bool,
    ) -> ComposerFiles {
        let new_drafts: Vec<AttachmentData> = attachments
            .iter()
            .filter(|a| {
                self.edit_drafts
                    .as_ref()
                    .is_none_or(|ids| !ids.contains(&a.id))
            })
            .cloned()
            .collect();
        let kept: Vec<AttachmentData> = queued
            .map(|m| {
                m.attachments
                    .iter()
                    .filter(|a| !self.queued_removed.contains(&a.id))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        let files = if editing {
            Vec::new()
        } else {
            kept.iter().chain(&new_drafts).cloned().collect()
        };
        ComposerFiles {
            new_drafts,
            kept,
            files,
        }
    }

    /// Starts the composer's files over when another queued message's edit starts or ends: the
    /// host's files then are the drafts that message's own files do not include.
    fn follow_queued_files(&mut self, attachments: &[AttachmentData]) {
        if self.files_for != self.editing_queued {
            self.files_for.clone_from(&self.editing_queued);
            self.queued_removed.clear();
            self.edit_drafts = self
                .editing_queued
                .as_ref()
                .map(|_| attachments.iter().map(|a| a.id.clone()).collect());
        }
    }

    /// Follows the composer's file list: a queued message's own file goes on Save, the host
    /// removes a draft's; a retry goes to the host.
    fn follow_files(
        &mut self,
        out: &mut ChatResponse,
        list: crate::AttachmentListResponse,
        kept: &[AttachmentData],
    ) {
        if let Some(id) = list.removed {
            if kept.iter().any(|a| a.id == id) {
                self.queued_removed.push(id);
            } else {
                out.attachment_removed = Some(id);
            }
        }
        out.attachment_retried = list.retried;
    }

    /// Waits for the host's answer to `message`.
    fn await_answer(&mut self, sent: Sent, message: &ComposerMessage) {
        self.awaiting = Some(Awaiting {
            sent,
            turn: self.turn,
            message: message.clone(),
        });
    }
}

/// The chat's grouped messages and what they were grouped from.
#[derive(Clone, Debug)]
struct Grouped {
    key: u64,
    time_zone: jiff::tz::TimeZone,
    items: Arc<Vec<ChatSequenceItem>>,
}

/// Which message commands the chat offers (RC-CHAT-2.1).
#[derive(Clone, Copy, Debug, Default)]
struct Commands {
    copy: bool,
    ratings: bool,
    reply: bool,
    react: bool,
    edit: bool,
    delete: bool,
    retry: bool,
    approve: bool,
    deny: bool,
    always: bool,
    answer: bool,
    dismiss: bool,
}

/// How messages show (RC-CHAT-1.4).
#[derive(Clone, Copy, Debug)]
struct Display {
    show_avatars: Option<bool>,
    show_author_names: Option<bool>,
    time_placement: TimePlacement,
    activity_time_placement: Option<TimePlacement>,
    shows_every_time: bool,
    collapse_footer_time: bool,
    streaming_caret: bool,
    sent_variant: Option<ChatVariant>,
    received_variant: Option<ChatVariant>,
    sent_width: Option<ChatWidth>,
    received_width: Option<ChatWidth>,
    presentation: crate::TranscriptPresentation,
    delivery: crate::DeliveryPresentation,
}

/// A conversation in one widget, as ui-components' `Chat` (RC-CHAT): a header with the title,
/// the participants and who is typing; the transcript of the host's [`ChatMessageData`],
/// grouped by day and author, each message drawn with its parts, actions, reactions and read
/// receipts; a thinking line on a streaming reply; the typing line; a composer that replies to
/// and edits messages; and a disclaimer. The host owns the messages and applies what
/// [`ChatResponse`] reports.
#[must_use = "show it with `.show(ui)`"]
pub struct Chat<'a> {
    id_salt: egui::IdSalt,
    messages: &'a [ChatMessageData],
    participants: &'a [ChatParticipant],
    current_user: &'a str,
    conversation: Option<&'a str>,
    session: Option<&'a str>,
    can_retry: Option<RetryCheck<'a>>,
    preset: ChatPreset,
    assistant: Option<bool>,
    title: Option<String>,
    header_actions: Option<Slot<'a>>,
    show_header_identity: Option<bool>,
    label: Option<String>,
    typing: &'a [String],
    read_positions: &'a [(String, String)],
    first_unread: Option<&'a str>,
    tracks_seen: bool,
    seen: Option<&'a crate::ChatSeen>,
    now: Option<f64>,
    time_zone: jiff::tz::TimeZone,
    height: Option<f32>,
    scroll_mode: Option<ScrollMode>,
    has_older: bool,
    virtualized: bool,
    loading_older: bool,
    loading_initial: bool,
    empty_state: Option<Slot<'a>>,
    display: Display,
    commands: Commands,
    feedback_reasons: Vec<String>,
    apply_code: Option<String>,
    updates: bool,
    text_format: ChatTextFormat,
    written_line_breaks: bool,
    math: bool,
    link_schemes: &'a [&'a str],
    web_links: bool,
    images: crate::MarkupImagePolicy,
    #[cfg(feature = "math")]
    math_renderer: Option<crate::MathRenderer<'a>>,
    expands_activity: Option<bool>,
    animated_tool_glyphs: bool,
    tool_group_labels: Option<crate::ToolGroupLabelsFn<'a>>,
    references: Option<crate::MessageReferenceResolver<'a>>,
    thinking_text: Option<String>,
    thinking_until: Option<ThinkingUntil>,
    thinking_icon: StatusLineIcon,
    composer: bool,
    placeholder: Option<Placeholder<'a>>,
    shortcuts: Option<ComposerShortcuts>,
    group_gap: Option<f64>,
    menu_icons: &'a [(crate::ChatMessageMenuAction, Option<crate::Glyph>)],
    question_mark: crate::AnsweredMark,
    allows_empty_submit: bool,
    progress_spinner: bool,
    enabled: bool,
    pending: bool,
    submission: Submission,
    history: &'a [ComposerMessage],
    history_given: bool,
    slash_commands: &'a [ComposerSuggestion],
    accepts_files: bool,
    clipboard_files: Option<crate::message_composer::ClipboardFiles<'a>>,
    pastes_original_files: bool,
    attachments: &'a [AttachmentData],
    min_rows: Option<usize>,
    max_rows: Option<usize>,
    start_controls: Option<Controls<'a>>,
    end_controls: Option<Controls<'a>>,
    approval: Option<ChatApproval<'a>>,
    session_info: Option<&'a crate::ChatSessionInfo>,
    voice: Option<crate::ChatVoiceView<'a>>,
    disclaimer: Option<String>,
    searchable: bool,
    header_buttons: header::HeaderButtons<'a>,
    recent_chats: Option<history::Rows<'a>>,
    queue: &'a [ChatQueuedMessage],
    queue_changes: bool,
    queue_steers: bool,
    steers_while_pending: Option<bool>,
    sends_with_modifier: Option<bool>,
    show_send_options: Option<bool>,
    show_command_menu: Option<bool>,
    sends_now: bool,
    insertions: Option<&'a mut crate::ComposerInsertions>,
    composer_input_id: Option<egui::Id>,
    composer_paste: Option<ComposerPasteHook<'a>>,
    triggers: Vec<crate::ComposerTrigger<'a>>,
}

impl<'a> Chat<'a> {
    /// A chat of `messages` among `participants`, read by `current_user` (`currentUserId`).
    pub fn new(
        id_salt: impl std::hash::Hash + std::fmt::Debug,
        messages: &'a [ChatMessageData],
        participants: &'a [ChatParticipant],
        current_user: &'a str,
    ) -> Self {
        Self {
            id_salt: egui::IdSalt::new(id_salt),
            messages,
            participants,
            current_user,
            conversation: None,
            session: None,
            can_retry: None,
            preset: ChatPreset::None,
            assistant: None,
            title: None,
            header_actions: None,
            show_header_identity: None,
            label: None,
            typing: &[],
            read_positions: &[],
            first_unread: None,
            tracks_seen: false,
            seen: None,
            now: None,
            time_zone: jiff::tz::TimeZone::UTC,
            height: None,
            scroll_mode: None,
            has_older: false,
            virtualized: true,
            loading_older: false,
            loading_initial: false,
            empty_state: None,
            display: Display {
                show_avatars: None,
                show_author_names: None,
                time_placement: TimePlacement::Footer,
                activity_time_placement: None,
                shows_every_time: false,
                collapse_footer_time: false,
                streaming_caret: false,
                sent_variant: None,
                received_variant: None,
                sent_width: None,
                received_width: None,
                presentation: crate::TranscriptPresentation::Embedded,
                delivery: crate::DeliveryPresentation::Label,
            },
            commands: Commands {
                copy: true,
                ..Commands::default()
            },
            feedback_reasons: Vec::new(),
            apply_code: None,
            updates: true,
            text_format: ChatTextFormat::default(),
            written_line_breaks: false,
            math: true,
            link_schemes: &[],
            web_links: false,
            images: crate::MarkupImagePolicy::Show,
            #[cfg(feature = "math")]
            math_renderer: None,
            expands_activity: None,
            animated_tool_glyphs: true,
            tool_group_labels: None,
            references: None,
            thinking_text: None,
            thinking_until: None,
            thinking_icon: StatusLineIcon::Auto,
            composer: false,
            placeholder: None,
            shortcuts: None,
            group_gap: None,
            menu_icons: &[],
            question_mark: crate::AnsweredMark::Icon,
            allows_empty_submit: false,
            progress_spinner: false,
            enabled: true,
            pending: false,
            submission: Submission::Idle,
            history: &[],
            history_given: false,
            slash_commands: &[],
            accepts_files: false,
            clipboard_files: None,
            pastes_original_files: false,
            attachments: &[],
            min_rows: None,
            max_rows: None,
            start_controls: None,
            end_controls: None,
            approval: None,
            session_info: None,
            voice: None,
            disclaimer: None,
            searchable: false,
            header_buttons: header::HeaderButtons::default(),
            recent_chats: None,
            queue: &[],
            queue_changes: false,
            queue_steers: false,
            steers_while_pending: None,
            sends_with_modifier: None,
            show_send_options: None,
            show_command_menu: None,
            sends_now: false,
            insertions: None,
            composer_input_id: None,
            composer_paste: None,
            triggers: Vec::new(),
        }
    }

    setters! {
        /// Shows another view of the messages, keeping the rest of the setup from
        /// [`ChatController::chat`](crate::ChatController::chat). Keep the message ids so
        /// actions still address the same messages (RC-CHAT-CONTROLLER-3.4).
        messages(messages: &'a [ChatMessageData]) = messages;
        /// Starts the chat's view afresh whenever `key` changes, even when the conversation and its
        /// message ids stay the same (`sessionKey`, RC-CHAT-1.10): the reply, edit and expansion
        /// choices of the old one never carry over.
        session(key: &'a str) = Some(key);
        /// Which failed messages offer Retry, with [`Chat::retries`] (`canRetry`, RC-CHAT-2.1); by
        /// default every failed one.
        can_retry(check: impl Fn(&ChatMessageData) -> bool + 'a) = Some(Box::new(check));
        /// Ctrl+Enter sends at once while a reply runs, ahead of the queue (`onSendNow`).
        sends_now(sends_now: bool) = sends_now;
        /// A search button in the header opens a find bar over the conversation (`showSearch`,
        /// RC-CHAT-5.3).
        searchable(searchable: bool) = searchable;
        /// An AI settings button (the gear) in the header after the search; pressing it reports
        /// [`ChatResponse::settings_opened`] (`onOpenSettings`, RC-CHAT-5.4).
        settings_button(shown: bool) => header_buttons.settings = shown;
        /// A history button in the header after AI settings; pressing it reports
        /// [`ChatResponse::history_opened`] (`onOpenHistory`, RC-CHAT-5.4). Use
        /// [`Self::history_menu`] for the built-in dropdown.
        history_button(shown: bool) => header_buttons.history = shown;
    }

    /// Shows the history button with a searchable dropdown (RC-CHAT-5.5). Supply recent
    /// conversations in display order. Each row shows its title and optional time relative to
    /// [`Self::now`] or the system clock. [`Self::conversation`] marks the current chat. Switch conversations
    /// when [`ChatResponse::history_selected`] reports a choice.
    ///
    /// This is independent of the composer's [prompt history](Self::history).
    pub fn history_menu(mut self, conversations: &'a [crate::ChatConversation]) -> Self {
        self.recent_chats = Some(history::Rows::Ready(conversations));
        self.history_button(true)
    }

    /// Like [`Self::history_menu`], but asks for rows only when drawing the dropdown
    /// (RC-CHAT-5.5). Use this when preparing the list would cost work on every frame.
    pub fn history_menu_with(mut self, rows: &'a dyn Fn() -> Vec<crate::ChatConversation>) -> Self {
        self.recent_chats = Some(history::Rows::Build(rows));
        self.history_button(true)
    }

    setters! {
        /// A New chat button at the header's end; pressing it reports [`ChatResponse::new_chat`]
        /// (`onNewChat`, RC-CHAT-5.4).
        new_chat_button(shown: bool) => header_buttons.new_chat = shown;
        /// Keeps the reader in this conversation: with a reason, the history and New chat buttons
        /// are disabled and say it in their tooltips (RC-CHAT-5.6). `None`, the default, leaves
        /// them enabled.
        conversation_locked(reason: Option<&'a str>) => header_buttons.locked = reason;
        /// The messages waiting for the running reply to end (`queue`, RC-CHAT-4.5).
        queue(queue: &'a [ChatQueuedMessage]) = queue;
        /// The reader can edit, reorder and remove queued messages (`onQueueChange`).
        queue_changes(changes: bool) = changes;
        /// Steer on queued messages (`onSteer`).
        queue_steers(steers: bool) = steers;
        /// Steering during a reply, held by the host (`steersWhilePending`, RC-CHAT-4.7); the chat
        /// holds the reader's choice without it.
        steers_while_pending(steers: bool) = Some(steers);
        /// Sending with Ctrl+Enter only, held by the host (`sendsWithModifier`, RC-CHAT-4.7); the
        /// chat holds the reader's choice without it.
        sends_with_modifier(with_modifier: bool) = Some(with_modifier);
        /// The composer's "+" menu ends with the sending options (`showSendOptions`).
        show_send_options(show: bool) = Some(show);
        /// The composer's "+" menu lists the commands (`showCommandMenu`).
        show_command_menu(show: bool) = Some(show);
        /// The conversation shown (`conversationId`): the reply, the edit, the composer's draft and
        /// the reader's open parts are its own (RC-CHAT-1.2).
        conversation(id: &'a str) = Some(id);
        /// A ready-made kind of chat (RC-CHAT-1.6).
        preset(preset: ChatPreset) = preset;
        /// Whether this is an assistant chat; by default, one whose participants include an
        /// assistant (RC-CHAT-1.3).
        assistant(assistant: bool) = Some(assistant);
        /// The header's title (RC-CHAT-5.1).
        title(title: impl Into<String>) = Some(title.into());
        /// The header's actions, after the title (RC-CHAT-5.1).
        header_actions(actions: impl FnOnce(&mut Ui) + 'a) = Some(Box::new(actions));
        /// Whether the header shows the participants (`showHeaderIdentity`; true by default, false
        /// under [`ChatPreset::Assistant`]).
        show_header_identity(show: bool) = Some(show);
        /// The transcript's accessible name; else the title, else "Conversation".
        label(label: impl Into<String>) = Some(label.into());
        /// The participants typing now (`typingIds`, RC-CHAT-3.1).
        typing(ids: &'a [String]) = ids;
        /// The last message each participant read, as (participant, message) (`readPositions`,
        /// RC-CHAT-3.3).
        read_positions(positions: &'a [(String, String)]) = positions;
        /// The first message the reader has not seen (`firstUnreadId`).
        first_unread(id: Option<&'a str>) = id;
        /// Now, in seconds since 1970 (UTC), for the times and days (`getNow`). Give it on every
        /// frame: without it no time reads as relative and no day as Today or Yesterday, as the chat
        /// has no clock of its own. [`crate::ChatController::chat`] gives the controller's clock.
        now(now: f64) = Some(now);
        /// The reader's time zone, whose days the date separators follow; UTC by default.
        time_zone(zone: jiff::tz::TimeZone) = zone;
        /// The chat's height; the space left by default.
        height(height: f32) = crate::layout::bound(height);
        /// Draws only the messages near the view, as by default (`virtualized`, RC-CHAT-1.8); off,
        /// every message draws every frame, at a cost that grows with the conversation.
        virtualized(virtualized: bool) = virtualized;
        /// The transcript's frame (`presentation`, RC-CHAT-1.11): embedded by default, drawing no
        /// frame so the messages sit directly on the host's surface, or framed on its own canvas.
        presentation(presentation: crate::TranscriptPresentation)
            => display.presentation = presentation;
        /// How the reader's messages show their delivery (`deliveryPresentation`, RC-CHAT-1.11): a
        /// label by default, or faded while sending.
        delivery_presentation(presentation: crate::DeliveryPresentation)
            => display.delivery = presentation;
        /// How the transcript scrolls: anchor in an assistant chat, follow otherwise.
        scroll_mode(mode: ScrollMode) = Some(mode);
    }

    /// Older messages can load (`hasOlder`), and are loading (`isLoadingOlder`).
    pub fn older(mut self, has_older: bool, loading: bool) -> Self {
        self.has_older = has_older;
        self.loading_older = loading;
        self
    }

    setters! {
        /// The first history is loading (`isLoadingInitial`).
        loading_initial(loading: bool) = loading;
        /// What shows while there are no messages, such as a welcome (`emptyState`).
        empty_state(empty: impl FnOnce(&mut Ui) + 'a) = Some(Box::new(empty));
        /// Whether messages show their avatars (`showAvatars`).
        show_avatars(show: bool) => display.show_avatars = Some(show);
        /// Whether messages show their authors' names (`showAuthorNames`).
        show_author_names(show: bool) => display.show_author_names = Some(show);
        /// Where a message's time shows (`timePlacement`, footer by default).
        time_placement(placement: TimePlacement) => display.time_placement = placement;
        /// Where the time of a message without written text shows (`activityTimePlacement`).
        activity_time_placement(placement: TimePlacement)
            => display.activity_time_placement = Some(placement);
        /// Every message shows its time, not only the last of a group (`showsEveryTime`).
        shows_every_time(shows: bool) => display.shows_every_time = shows;
        /// A time alone in a footer takes no room until it shows (`collapseFooterTime`).
        collapse_footer_time(collapse: bool) => display.collapse_footer_time = collapse;
        /// A caret follows a reply's text while it streams in (`streamingCaret`).
        streaming_caret(caret: bool) => display.streaming_caret = caret;
    }

    /// The variants of the reader's messages and everyone else's (`sentVariant`,
    /// `receivedVariant`). Both default to bubbles, except replies under
    /// [`ChatPreset::Assistant`], which are plain.
    pub fn variants(mut self, sent: ChatVariant, received: ChatVariant) -> Self {
        self.display.sent_variant = Some(sent);
        self.display.received_variant = Some(received);
        self
    }

    /// How wide the reader's messages and everyone else's grow (`sentWidth`, `receivedWidth`).
    pub fn widths(mut self, sent: ChatWidth, received: ChatWidth) -> Self {
        self.display.sent_width = Some(sent);
        self.display.received_width = Some(received);
        self
    }

    /// Copy on messages with text (`allowsCopy`, on by default).
    pub fn copies(mut self, copies: bool) -> Self {
        self.commands.copy = copies;
        self
    }

    /// Ratings on an assistant's messages, offering `reasons` (`onFeedback`,
    /// `feedbackReasons`).
    pub fn feedback<S: Into<String>>(mut self, reasons: impl IntoIterator<Item = S>) -> Self {
        self.commands.ratings = true;
        self.feedback_reasons = reasons.into_iter().map(Into::into).collect();
        self
    }

    setters! {
        /// Reply (`allowsReply`).
        replies(replies: bool) => commands.reply = replies;
        /// React and reaction chips that toggle, in a chat between people (`onReact`).
        reacts(reacts: bool) => commands.react = reacts;
        /// Edit on the reader's messages, in a chat between people (`onEdit`).
        edits(edits: bool) => commands.edit = edits;
        /// Delete on the reader's messages, in a chat between people (`onDelete`).
        deletes(deletes: bool) => commands.delete = deletes;
        /// Retry on failed messages (`onRetry`).
        retries(retries: bool) => commands.retry = retries;
    }

    /// Approve, Deny and Always allow on tool calls waiting for approval (`onApprove`,
    /// `onDeny`, `onAlwaysAllow`).
    pub fn approvals(mut self, approve: bool, deny: bool, always: bool) -> Self {
        self.commands.approve = approve;
        self.commands.deny = deny;
        self.commands.always = always;
        self
    }

    /// Question cards take answers and dismissals (`onAnswerQuestion`, `onDismissQuestion`).
    pub fn questions(mut self, answer: bool, dismiss: bool) -> Self {
        self.commands.answer = answer;
        self.commands.dismiss = dismiss;
        self
    }

    setters! {
        /// Apply on code blocks, labelled `label` ("Apply" by default) (`onApplyCode`).
        apply_code(label: Option<&str>) =
            Some(label.unwrap_or(strings::CODE_BLOCK_APPLY).to_owned());
        /// Whether the assistant's updates between its steps show ([`ChatTextPart::update`],
        /// RC-CHAT-1.14), as they do by default; without them the chat neither draws, copies,
        /// quotes nor searches them.
        ///
        /// [`ChatTextPart::update`]: crate::ChatTextPart::update
        updates(shown: bool) = shown;
        /// How text parts read (`textFormat`).
        text_format(format: ChatTextFormat) = format;
        /// Draws every line break in the Markdown text of people's messages, sent and received,
        /// as they typed it; an assistant's stays Markdown, where a single one is a space
        /// (RC-CHAT-1.17). Off by default.
        written_line_breaks(line_breaks: bool) = line_breaks;
        /// What Markdown images in messages draw
        /// (RC-CHAT-PARTS-2.6): the picture, fetched from its address once it comes near the view (the
        /// default), or, for writers the reader does not trust, a link, which fetches nothing until
        /// the reader follows it ([`crate::MarkupImagePolicy::Link`]).
        message_images(images: crate::MarkupImagePolicy) => images = images;
        /// Whether Markdown messages typeset `$…$` and `$$…$$` as math (RC-CHAT-PARTS-2.5): on by
        /// default. The composer never reads math.
        math(math: bool) = math;
        /// Typesets message math with `renderer` instead of [`crate::render_latex_math`].
        #[cfg(feature = "math")]
        math_renderer(renderer: crate::MathRenderer<'a>) = Some(renderer);
        /// Links the host's own `schemes` too in messages, such as `["item"]` for
        /// `[Item 12](item:12)` (RC-CHAT-1.15): a followed one is only reported in
        /// [`ChatResponse::clicked_link`] and never opened. `javascript`, `vbscript`, `data` and
        /// `file` stay refused.
        link_schemes(schemes: &'a [&'a str]) = schemes;
        /// Makes web addresses written as plain text links (RC-CHAT-1.16): in the messages, and in
        /// the composer as [`MessageComposer::web_links`] does; off by default.
        web_links(web_links: bool) = web_links;
        /// Whether reasoning and running steps open on their own (`expandsActivity`).
        expands_activity(expands: bool) = Some(expands);
        /// Unless false (the default is true), running tool calls show their kind's animated glyph
        /// (`animatedToolGlyphs`, RC-GLYPH-3.4).
        animated_tool_glyphs(animates: bool) = animates;
        /// Labels each automatic group of tool calls from its kinds, statuses and progress
        /// (`toolGroupLabels`, RC-CHAT-PARTS-5.4); a standard chat draws no groups.
        tool_group_labels(labels: crate::ToolGroupLabelsFn<'a>) = Some(labels);
        /// Draws reference tokens in the transcript as record chips with what `resolve` returns for
        /// each record's id (`getReference`, RC-CHAT-1.10, RC-CHAT-PARTS-2.4): its name, icon, links
        /// and description, or a replaced label for a missing or restricted record. Without it a
        /// reference draws as a pill of its label.
        references(resolve: crate::MessageReferenceResolver<'a>) = Some(resolve);
        /// What the thinking line reads without a reply's status text (`thinkingText`).
        thinking_text(text: impl Into<String>) = Some(text.into());
        /// How long a streaming reply shows its thinking line (`thinkingUntil`, RC-CHAT-3.2).
        thinking_until(until: ThinkingUntil) = Some(until);
        /// The thinking line's indicator (`thinkingIcon`).
        thinking_icon(icon: StatusLineIcon) = icon;
        /// Ends the chat with a composer (`composer`, RC-CHAT-4.1).
        composer(shown: bool) = shown;
        /// Pills that controls outside the chat ask to insert into the composer's draft, such as
        /// mentions picked in a directory (RC-CHAT-4.9): each request goes in once, in order, at the
        /// caret, keeping the text, the other pills, the reply and the files, and only into the
        /// [`Chat::conversation`] it names. The outcomes are in [`ChatResponse::insertions`]; a chat
        /// without a composer refuses every request as
        /// [`InsertOutcome::Unavailable`](crate::InsertOutcome).
        insertions(insertions: &'a mut crate::ComposerInsertions) = Some(insertions);
        /// The composer's text box id, apart from the chat's own (`composerInputId`, RC-CHAT-4.11):
        /// a control outside the chat focuses it by this id.
        composer_input_id(id: egui::Id) = Some(id);
        /// Sees text pasted into the composer first (`onComposerPaste`, RC-CHAT-4.11,
        /// [`MessageComposer::on_paste`]).
        on_composer_paste(paste: impl FnMut(&crate::ComposerPaste) -> crate::PasteAnswer + 'a)
            => composer_paste = Some(Box::new(paste));
    }

    /// Adds one of the host's own vocabularies to the composer, opened by its character
    /// (`triggers`, RC-CHAT-4.11, [`MessageComposer::trigger`]).
    pub fn composer_trigger(mut self, trigger: crate::ComposerTrigger<'a>) -> Self {
        self.triggers.push(trigger);
        self
    }

    /// The composer's placeholder.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(Placeholder::Text(placeholder.into()));
        self
    }

    setters! {
        /// The composer's placeholder from what a send would do now and its keys (`placeholder` as
        /// a function of the [`ChatComposerHint`], RC-CHAT-4.10).
        placeholder_with(placeholder: impl Fn(&ChatComposerHint) -> String + 'a) => placeholder =
            Some(Placeholder::Hint(Box::new(placeholder)));
        /// The longest pause, in seconds, between two messages of one author's burst
        /// (`groupGap`, in milliseconds there): a longer one starts a new group with the author's name
        /// and avatar again, and the time shows on the last message of each burst. Five minutes by
        /// default (RC-CHAT-1.9).
        group_gap(seconds: f64) = Some(seconds);
        /// Icons for the message menu's commands (`messageMenuIcons`): a glyph replaces the
        /// command's own, `None` removes it (RC-CHAT-2.6).
        message_menu_icons(icons: &'a [(crate::ChatMessageMenuAction, Option<crate::Glyph>)])
            => menu_icons = icons;
        /// How a question card marks its answered tabs (`questionAnsweredMark`): a check
        /// (`Icon`, the default) or the style alone (RC-CHAT-3.4).
        question_answered_mark(mark: crate::AnsweredMark) => question_mark = mark;
        /// The composer's chords for sending, queuing and sending now (`shortcuts`, RC-CHAT-4.10).
        /// With sending with a modifier on, Ctrl+Enter sends and queues and `send_now` stays.
        shortcuts(shortcuts: ComposerShortcuts) = Some(shortcuts);
        /// A message without text or files can go, for a host that sends something else with it,
        /// such as a selection (`allowsEmptySubmit`, RC-CHAT-4.10).
        allows_empty_submit(allows: bool) = allows;
        /// The progress line shows the library's spinner in place of the clock (`progressIcon`,
        /// RC-CHAT-4.6).
        progress_spinner(spinner: bool) = spinner;
        /// Whether the chat can be used (`isDisabled`).
        enabled(enabled: bool) = enabled;
        /// A reply runs: the composer offers Stop (`isPending`, `onStop`).
        pending(pending: bool) = pending;
        /// Where the last send or save stands, as the host reports it (RC-CHAT-4.4): a send that
        /// is accepted ends the reply or the edit; a failed one keeps them.
        submission(submission: Submission) = submission;
    }

    /// The reader's earlier messages, oldest first, which Up recalls in an assistant chat
    /// (`history`). Without it, Up recalls the reader's messages in the chat, as
    /// [`chat_prompts`] lists them (RC-CHAT-4.2).
    pub fn history(mut self, history: &'a [ComposerMessage]) -> Self {
        self.history = history;
        self.history_given = true;
        self
    }

    /// The composer's banner: the edit under way, else the message the reply quotes, by its
    /// author and excerpt.
    fn banner(
        &self,
        ctx: &egui::Context,
        (editing_queued, editing): (bool, bool),
        replied: Option<&ChatMessageData>,
    ) -> Option<(&'static str, Option<(String, String)>)> {
        if editing_queued {
            Some((strings::CHAT_EDITING_QUEUED, None))
        } else if editing {
            Some((strings::CHAT_EDITING_MESSAGE, None))
        } else {
            replied.map(|message| {
                let author = message
                    .author_id
                    .as_deref()
                    .map(|id| self.name_of(id))
                    .unwrap_or_default();
                (
                    strings::CHAT_REPLYING_TO,
                    Some((
                        author,
                        message_excerpt(ctx, message, self.text_format, self.updates),
                    )),
                )
            })
        }
    }

    /// The composer's placeholder: the host's text, or its hint for what the composer offers.
    fn placeholder_text(
        &self,
        ctx: &egui::Context,
        shortcuts: &ComposerShortcuts,
        (saving, pending, steers): (bool, bool, bool),
    ) -> Option<String> {
        match self.placeholder.as_ref()? {
            Placeholder::Text(text) => Some(text.clone()),
            Placeholder::Hint(hint) => {
                let (action, blocked) = self.hint_action(saving, pending, steers);
                Some(hint(&ChatComposerHint::new(
                    ctx,
                    shortcuts,
                    action,
                    blocked,
                    self.sends_now && self.enabled,
                )))
            }
        }
    }

    /// What the composer's hint offers, and whether that is blocked: saving an edit, sending,
    /// steering the running reply or queueing behind it.
    fn hint_action(&self, saving: bool, pending: bool, steers: bool) -> (ChatHintAction, bool) {
        let action = if saving {
            ChatHintAction::Save
        } else if !pending {
            ChatHintAction::Send
        } else if steers && self.sends_now {
            ChatHintAction::Steer
        } else {
            ChatHintAction::Queue
        };
        let blocked = !self.enabled
            || (pending && !saving && !self.queue_changes && action != ChatHintAction::Steer);
        (action, blocked)
    }

    /// Up in an empty composer edits the newest queued message, `queued`, else the reader's
    /// last written message (RC-CHAT-4.2).
    fn edit_last(&self, state: &mut State, ctx: &egui::Context, queued: bool) {
        if queued {
            if let Some(last) = self.queue.last() {
                state.start_queued_edit(last.id.clone(), ctx);
            }
        } else if let Some(last) = self.messages.iter().rev().find(|m| {
            m.author_id.as_deref() == Some(self.current_user)
                && !m.deleted
                && has_written_text(m, self.updates)
        }) {
            state.start_edit(last.id.clone(), ctx);
        }
    }

    /// Follows a choice in the composer's menu: the sending options, a command that runs, else
    /// the host's event.
    fn follow_menu(
        state: &mut State,
        out: &mut ChatResponse,
        commands: &[ComposerSuggestion],
        event: ComposerMenuEvent,
        now_ms: i64,
    ) {
        match event {
            ComposerMenuEvent::Toggled(id, on) if id == STEER_OPTION => {
                state.steers = on;
                out.steers_while_pending_changed = Some(on);
            }
            ComposerMenuEvent::Toggled(id, on) if id == MODIFIER_OPTION => {
                state.with_modifier = on;
                out.sends_with_modifier_changed = Some(on);
            }
            ComposerMenuEvent::Chosen(id) if id == SESSION_INFO_ITEM => {
                state.session_info_at = Some(now_ms);
            }
            ComposerMenuEvent::Chosen(id)
                if commands
                    .iter()
                    .any(|command| command.runs && command.id == id) =>
            {
                out.run_command(id);
            }
            event @ (ComposerMenuEvent::Chosen(_) | ComposerMenuEvent::Toggled(..)) => {
                out.menu = Some(event);
            }
        }
    }

    /// Hands the host a message sent, queued behind a running reply when `pending`, or sent
    /// now to steer it, with the files uploaded.
    fn send(
        &self,
        state: &mut State,
        out: &mut ChatResponse,
        (sent, sent_now): (Option<ComposerMessage>, Option<ComposerMessage>),
        pending: bool,
        now: f64,
    ) {
        if let Some(message) = sent {
            let action = if pending {
                ChatProgressAction::Queue
            } else {
                ChatProgressAction::Send
            };
            out.sent = Some(self.hand_over(state, message, (action, now)));
        }
        if let Some(message) = sent_now {
            let steer = (ChatProgressAction::Steer, now);
            out.sent_now = Some(self.hand_over(state, message, steer));
        }
    }

    /// The outgoing message of what the composer sent, with the uploaded files; the chat waits
    /// for the host's answer and shows `progress` from its time on.
    fn hand_over(
        &self,
        state: &mut State,
        message: ComposerMessage,
        progress: (ChatProgressAction, f64),
    ) -> ChatOutgoingMessage {
        state.await_answer(Sent::Send, &message);
        state.progress = Some(progress);
        ChatOutgoingMessage {
            attachments: complete_files(self.attachments).collect(),
            ..ChatOutgoingMessage::from_composer(message, state.reply_to.clone())
        }
    }

    /// Saves an edit: a queued message's text and files (those `kept` and the drafts added) go
    /// to the queue, a sent message's text to the host.
    fn save_edit(
        &self,
        state: &mut State,
        out: &mut ChatResponse,
        message: ComposerMessage,
        (kept, new_drafts): (&[AttachmentData], &[AttachmentData]),
        now: f64,
    ) {
        state.await_answer(Sent::Save, &message);
        if let Some(id) = state.editing_queued.clone() {
            let attachments: Vec<AttachmentData> = kept
                .iter()
                .cloned()
                .chain(complete_files(new_drafts))
                .collect();
            let next = self
                .queue
                .iter()
                .map(|queued| {
                    if queued.id == id {
                        ChatQueuedMessage {
                            text: message.text.clone(),
                            tokens: message.tokens.clone(),
                            attachments: attachments.clone(),
                            id: queued.id.clone(),
                            reply_to: queued.reply_to.clone(),
                            steer: queued.steer,
                        }
                    } else {
                        queued.clone()
                    }
                })
                .collect();
            out.queue_change = Some((
                next,
                ChatQueueOperation::Edit {
                    id,
                    text: message.text,
                    tokens: message.tokens,
                    attachments,
                },
            ));
            state.progress = Some((ChatProgressAction::Save, now));
        } else if let Some(id) = state.editing.clone() {
            out.edited = Some((id, ChatOutgoingMessage::from_composer(message, None)));
            state.progress = Some((ChatProgressAction::Save, now));
        }
    }

    setters! {
        /// The commands `/` completes (`commands`).
        commands(commands: &'a [ComposerSuggestion]) => slash_commands = commands;
        /// The host takes files: the attach button shows (`onAttach`).
        accepts_files(accepts: bool) = accepts;
        /// Reads files pasted into the composer (RC-CHAT-4.12, [`MessageComposer::clipboard_files`]).
        /// Return an empty list for text. [`ChatResponse::pasted_files`] also includes image pastes
        /// without a reader. Both require [`Self::accepts_files`].
        clipboard_files(read: impl FnMut() -> Vec<crate::ChatFile> + 'a) = Some(Box::new(read));
        /// In a web page, reports pasted files as the browser gave them, in place of decoded
        /// pictures (RC-CHAT-4.16, [`MessageComposer::pastes_original_files`]).
        pastes_original_files(originals: bool) = originals;
        /// The files the host uploads for the next message, shown above the input with Remove and
        /// Retry; an uploaded one lets a message go without text (RC-CHAT-4.8).
        attachments(attachments: &'a [AttachmentData]) = attachments;
    }

    /// The composer's rows (`minRows`, `maxRows`).
    pub fn rows(mut self, min: usize, max: usize) -> Self {
        self.min_rows = Some(min);
        self.max_rows = Some(max);
        self
    }

    setters! {
        /// The controls at the start of the composer's row (`composerStartControls`).
        composer_start_controls(controls: impl FnMut(&mut Ui, &mut ComposerControls<'_>) + 'a)
            => start_controls = Some(Box::new(controls));
        /// The controls at the end of the composer's row, such as a model picker
        /// (`composerEndControls`).
        composer_end_controls(controls: impl FnMut(&mut Ui, &mut ComposerControls<'_>) + 'a)
            => end_controls = Some(Box::new(controls));
        /// The approval picker at the end of the composer's start controls, over the host's levels
        /// (RC-CHAT-4.15); none without levels.
        approval(approval: ChatApproval<'a>) = Some(approval);
        /// A Session info item in the composer's "+" menu, which shows what the session's replies
        /// used: the providers, models, work time and tokens (RC-CHAT-4.17).
        /// [`crate::ChatController::chat`] gives the controller's with
        /// [`crate::ChatController::show_session_info`].
        session_info(info: Option<&'a crate::ChatSessionInfo>) = info;
        /// Voice beside the text chat (RC-CHAT-VOICE-4): a start button among the composer's
        /// controls, the session's bar above the composer and the turns being spoken under the
        /// messages. [`crate::ChatController::chat`] gives the controller's; none shows nothing.
        voice(voice: Option<crate::ChatVoiceView<'a>>) = voice;
        /// A quiet line under the composer, such as "AI can make mistakes." (`disclaimer`).
        disclaimer(disclaimer: impl Into<String>) =
            Some(disclaimer.into()).filter(|text| !text.trim().is_empty());
    }

    /// Whether the chat drives an assistant: the preset's, else the host's, else whether an
    /// assistant takes part.
    fn is_assistant(&self) -> bool {
        match self.preset {
            ChatPreset::Standard => false,
            ChatPreset::Assistant => true,
            ChatPreset::None => self.assistant.unwrap_or_else(|| {
                self.participants
                    .iter()
                    .any(|p| p.kind == ParticipantKind::Assistant)
            }),
        }
    }

    fn participant(&self, id: &str) -> Option<&ChatParticipant> {
        self.participants.iter().find(|p| p.id == id)
    }

    fn name_of(&self, id: &str) -> String {
        self.participant(id)
            .map_or_else(|| id.to_owned(), |p| p.name.clone())
    }

    /// The names of the others who are typing.
    fn typing_names(&self) -> Vec<String> {
        self.typing
            .iter()
            .filter(|id| id.as_str() != self.current_user)
            .map(|id| self.name_of(id))
            .collect()
    }

    /// The header's line: who is typing, else the status text of the reply that streams.
    fn header_status(&self) -> Option<String> {
        let names = self.typing_names();
        if !names.is_empty() {
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            return Some(strings::chat_typing(&names));
        }
        self.messages
            .iter()
            .rev()
            .find(|m| m.status == ChatStatus::Streaming)
            .and_then(|m| m.status_text.clone())
    }

    /// How far the reader has seen the conversation, from a [`crate::ChatSeenTracker`] or the
    /// host's own store: the chat then reports in [`ChatResponse::seen`] the position it moves on
    /// to as messages and tool calls come into view while it is drawn (`seen`, RC-CHAT-46.3).
    pub fn seen(mut self, seen: Option<&'a crate::ChatSeen>) -> Self {
        self.tracks_seen = true;
        self.seen = seen;
        self
    }

    /// Shows the chat.
    pub fn show(self, ui: &mut Ui) -> ChatResponse {
        crate::common::upright(ui, |ui| self.show_upright(ui))
    }

    /// [`Self::show`] in a layout that runs down from the top left.
    fn show_upright(mut self, ui: &mut Ui) -> ChatResponse {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let id = ui.make_persistent_id(("chat", &self.id_salt));
        let conversation = egui::util::hash(self.conversation.unwrap_or(""))
            ^ self
                .session
                .map_or(0, |key| egui::util::hash(key).rotate_left(1));
        let state_id = id.with("state");
        // Taken out and put back at the end, so its maps are not cloned every frame.
        let mut state: State = ui.data_mut(|d| d.remove_temp(state_id)).unwrap_or_default();
        // Another conversation ends the edit too, so it is read before the state starts over.
        let queued_edit_before = state.editing_queued.clone();
        if state.conversation != conversation {
            state = State {
                conversation,
                bottom_height: state.bottom_height,
                excess: state.excess,
                ..State::with_saved_reply(ui.ctx(), self.conversation)
            };
        }
        if !self.searchable {
            state.search.reset();
        }
        if !self.drives_assistant() {
            // A chat between people has no queue or steering (RC-CHAT-1.6).
            self.queue = &[];
            self.queue_steers = false;
            self.sends_now = false;
        }
        let now = ui.input(|i| i.time);
        self.settle(ui.ctx(), &mut state, now);
        let assistant = self.is_assistant();
        let total = self.height.unwrap_or_else(|| ui.available_height());
        let width = ui.available_width();
        let (rect, response) = ui.allocate_exact_size(vec2(width, total), Sense::hover());
        let mut out = ChatResponse::new(response);
        if !self.composer
            && let Some(queue) = self.insertions.take()
        {
            // Without a composer every request is refused (RC-CHAT-4.9).
            out.insertions = queue
                .take()
                .into_iter()
                .map(|request| (request.id, crate::InsertOutcome::Unavailable))
                .collect();
        }
        let mut column = ui.new_child(crate::common::column_in(rect).id_salt("chat-column"));
        // .ui-chat { gap: 8px }
        let gap = 8.0;
        column.spacing_mut().item_spacing.y = gap;
        let buttons = self.header_buttons;
        if !buttons.history || buttons.locked.is_some() || self.recent_chats.is_none() {
            state.history_menu = history::Menu::default();
        }
        let history_open = state.history_menu.open;
        let mut presses = header::HeaderPresses::default();
        if self.title.is_some() || self.header_actions.is_some() || self.searchable || buttons.any()
        {
            let mut header = ChatHeader::new(id.with("header"))
                .status(self.header_status())
                .show_identity(
                    self.show_header_identity
                        .unwrap_or(self.preset != ChatPreset::Assistant),
                )
                .people(
                    self.participants
                        .iter()
                        .filter(|p| p.id != self.current_user)
                        .map(|p| match p.status {
                            Some(status) => p.avatar().status(status),
                            None => p.avatar(),
                        }),
                );
            if let Some(title) = &self.title {
                header = header.title(title.clone());
            }
            let host_actions = self.header_actions.take();
            let searchable = self.searchable;
            let search = &mut state.search;
            let search_id = id.with("search-toggle");
            let pressed_slot = &mut presses;
            if searchable || host_actions.is_some() || buttons.any() {
                // Right to left: New chat, history, AI settings, search, then the host's actions.
                header = header.actions(move |ui| {
                    if let Some(actions) = host_actions {
                        actions(ui);
                    }
                    if searchable {
                        search.button(ui, search_id);
                    }
                    *pressed_slot = buttons.show(ui, id.with("header-buttons"), history_open);
                });
            }
            header.show(&mut column);
        }
        out.settings_opened = presses.settings;
        if let Some(trigger) = presses.history {
            out.history_opened = trigger.clicked() && !history_open;
            if let Some(chats) = self.recent_chats.filter(|_| buttons.locked.is_none()) {
                out.history_selected = state.history_menu.show(&trigger, rect, chats, &self);
            }
        }
        out.new_chat = presses.new_chat;
        if self.searchable {
            state
                .search
                .bar(&mut column, id.with("search"), self.messages, self.updates);
        }
        let used = column.min_rect().height();
        let transcript_height = (total - used - state.bottom_height - gap - state.excess).max(80.0);
        // The open search's terms are marked wherever the messages show text (RC-CHAT-5.3).
        let query = state.search.open.then(|| {
            crate::TextMatchQuery::with_options(
                &state.search.query,
                crate::text_match::FILTER_MATCH,
            )
        });
        let mut transcript = |ui: &mut Ui| {
            self.transcript(
                ui,
                &mut state,
                &mut out,
                transcript_height,
                assistant,
                conversation,
            );
        };
        match &query {
            Some(query) => crate::with_text_match(&mut column, query, transcript),
            None => transcript(&mut column),
        }
        // The bottom block, measured for the next frame's transcript height.
        let top = column.cursor().min.y;
        let names = self.typing_names();
        // While nobody types the line takes no room (`.ui-chat__typing[data-empty]`).
        if !names.is_empty() {
            column.add(ChatTypingIndicator::new(names));
        }
        self.voice_bar(&mut column, &mut state, &mut out);
        if self.composer {
            let now = ui.input(|i| i.time);
            progress_line(&mut column, state.progress, now, self.progress_spinner);
            let edited = state.editing_queued.clone();
            let action = queue::show(
                &mut column,
                self.queue,
                edited.as_deref(),
                self.queue_steers,
                self.queue_changes,
                self.enabled && state.awaiting.is_none(),
            );
            if !self.queue.is_empty() {
                // The queue sits on the composer's top edge.
                column.add_space(-gap);
            }
            if let Some(id) = action.steer {
                state.progress = Some((ChatProgressAction::Steer, now));
                out.steered = Some(id);
            }
            if let Some(id) = action.edit {
                state.start_queued_edit(id, ui.ctx());
            }
            if let Some(change) = action.change {
                if matches!(change.1, ChatQueueOperation::Remove { .. }) {
                    state.progress = Some((ChatProgressAction::Remove, now));
                } else {
                    state.progress = Some((ChatProgressAction::Save, now));
                }
                out.queue_change = Some(change);
            }
            self.composer_view(&mut column, &mut state, &mut out, assistant, now);
        }
        if let Some(disclaimer) = &self.disclaimer {
            let font = theme.font(tokens.font_size_xs, Weight::Regular);
            column.vertical_centered(|ui| {
                crate::common::text(ui, disclaimer, font, theme.muted());
            });
        }
        let bottom = column.min_rect().max.y - top;
        let excess = (state.excess + column.min_rect().max.y - rect.max.y).max(0.0);
        // What stands over the edge while the log's room is not known says nothing yet.
        let first = state.bottom_height <= 0.0;
        if !first && (excess - state.excess).abs() > 0.5 {
            state.excess = excess;
            ui.ctx().request_repaint();
        }
        if (bottom - state.bottom_height).abs() > 0.5 {
            state.bottom_height = bottom;
            crate::common::lay_out_again(ui.ctx(), first, "a chat's composer");
        }
        if state.editing_queued != queued_edit_before {
            out.queued_edit_changed = Some(state.editing_queued.clone());
        }
        self.save_reply(ui.ctx(), &mut state);
        memory::store(ui.ctx(), state_id, state);
        out
    }

    /// The reply to `message` as it is saved.
    fn reply_as_saved(&self, ctx: &egui::Context, message: &ChatMessageData) -> SavedReply {
        SavedReply {
            message: message.id.clone(),
            author: message.author_id.clone(),
            excerpt: message_excerpt(ctx, message, self.text_format, self.updates),
        }
    }

    /// Saves the reply beside the draft when it is another one than the saved.
    fn save_reply(&self, ctx: &egui::Context, state: &mut State) {
        let Some(conversation) = self.conversation else {
            return;
        };
        let now = match &state.reply_to {
            Some(id) => (self.messages.iter())
                .find(|m| &m.id == id)
                .map(|m| self.reply_as_saved(ctx, m)),
            None => state.returning_reply.clone(),
        };
        if now != state.saved_reply {
            state.saved_reply.clone_from(&now);
            store_draft(ctx, reply_id(conversation), true, now);
        }
    }

    /// The listed message that a `saved` reply quotes: the one of its id, else the last one of its
    /// author whose quote says the same.
    fn find_replied(&self, ctx: &egui::Context, saved: &SavedReply) -> Option<String> {
        let mut listed = self.messages.iter().filter(|m| !m.deleted);
        let says_it = |m: &&ChatMessageData| {
            m.author_id == saved.author
                && message_excerpt(ctx, m, self.text_format, self.updates) == saved.excerpt
        };
        let found = listed
            .clone()
            .find(|m| m.id == saved.message)
            .or_else(|| listed.rfind(|m| !saved.excerpt.is_empty() && says_it(m)))?;
        Some(found.id.clone())
    }

    /// Ends the reply or the edit once the host accepts what was sent; keeps them when it fails.
    fn settle(&self, ctx: &egui::Context, state: &mut State, now: f64) {
        if self.submission != Submission::Pending
            && let Some(awaiting) = state.awaiting.take()
            && self.submission == Submission::Idle
            && awaiting.turn == state.turn
            && awaiting.message == state.shown
        {
            match awaiting.sent {
                Sent::Send => {
                    state.reply_to = None;
                    state.returning_reply = None;
                }
                Sent::Save => state.leave(),
            }
        }
        // A reply or an edit whose message left or was deleted ends at once (RC-CHAT-2.3).
        let present = |id: &String| self.messages.iter().any(|m| &m.id == id && !m.deleted);
        // One from an earlier run comes back once its message is listed.
        if self.composer
            && let Some(saved) = &state.returning_reply
            && let Some(id) = self.find_replied(ctx, saved)
        {
            state.reply_to = Some(id);
            state.returning_reply = None;
        }
        if state.reply_to.as_ref().is_some_and(|id| !present(id)) {
            state.reply_to = None;
        }
        let editable = |id: &String| {
            self.messages
                .iter()
                .any(|m| &m.id == id && !m.deleted && editable_text(m).is_some())
        };
        if state.editing.as_ref().is_some_and(|id| !editable(id)) {
            state.editing = None;
        }
        if !self.composer {
            state.reply_to = None;
            state.editing = None;
            state.editing_queued = None;
        }
        if state
            .editing_queued
            .as_ref()
            .is_some_and(|id| !self.queue.iter().any(|m| &m.id == id))
        {
            state.editing_queued = None;
        }
        // The host reports Pending a frame or so after the chat asks; until it does, or until
        // the line could show, the progress stands.
        if self.submission == Submission::Pending {
            // A wait the host began by itself leaves a later send's progress alone.
            state.progress_seen = state.progress.is_some();
        } else if state
            .progress
            .is_some_and(|(_, since)| state.progress_seen || now - since >= PROGRESS_DELAY)
        {
            state.progress = None;
            state.progress_seen = false;
        }
    }

    /// The transcript of the messages, grouped by day and author.
    fn transcript(
        &mut self,
        ui: &mut Ui,
        state: &mut State,
        out: &mut ChatResponse,
        height: f32,
        assistant: bool,
        conversation: u64,
    ) {
        let empty = self.empty_state.take();
        let items = self.grouped(state);
        let turns = self.voice.map_or(&[][..], |voice| voice.turns);
        let heard = (self.voice).is_some_and(|voice| voice::is_heard(voice.status));
        let entries: Vec<TranscriptEntry<'_>> = items
            .iter()
            .map(|item| match item {
                ChatSequenceItem::Message { key, index, .. } => {
                    let Some(m) = self.messages.get(*index) else {
                        return TranscriptEntry::part(key.as_str());
                    };
                    // Its text is read by `texts` below, only once it is announced.
                    let mut message = TranscriptMessage::new(self.origin_of(m), "")
                        .status(m.status)
                        .error(m.error.as_deref())
                        .steer(m.steer)
                        .spoken(m.spoken);
                    message.heard = m.spoken && heard;
                    if let Some(author) = m.author_id.as_deref() {
                        message = message.author(
                            self.participant(author)
                                .map_or(author, |participant| participant.name.as_str()),
                        );
                    }
                    TranscriptEntry::message(key.as_str(), message)
                }
                other @ (ChatSequenceItem::Date { .. } | ChatSequenceItem::Unread { .. }) => {
                    TranscriptEntry::part(other.key())
                }
            })
            .chain(turns.iter().map(|turn| voice::entry(turn)))
            .collect();
        let label = self
            .label
            .clone()
            .or_else(|| self.title.clone())
            .unwrap_or_else(|| strings::CONVERSATION.to_owned());
        let mode = self.scroll_mode.unwrap_or(if assistant {
            ScrollMode::Anchor
        } else {
            ScrollMode::Follow
        });
        // The search's match, else the message a quote jumped to for two seconds.
        let now = ui.input(|i| i.time);
        if let Some((_, since)) = &state.jump {
            let left = JUMP_MARK - (now - since);
            if left > 0.0 {
                ui.ctx().request_repaint_after_secs(left as f32);
            } else {
                state.jump = None;
            }
        }
        let jumped = state.jump.as_ref().map(|(id, _)| id.clone());
        let highlighted = state.search.current.clone().or(jumped);
        let kept = state.actions_open.clone();
        let texts = |index: usize| match items.get(index) {
            Some(ChatSequenceItem::Message { index, .. }) => self
                .messages
                .get(*index)
                .map(|message| read_message_text(message, self.updates).into_owned())
                .unwrap_or_default(),
            _ => String::new(),
        };
        let mut transcript = ChatTranscript::new(self.id_salt_for("transcript"), &entries)
            .texts(&texts)
            .virtualized(self.virtualized)
            .keep(kept.as_deref())
            .label(label)
            .scroll_mode(mode)
            .replying(self.pending)
            .has_older(self.has_older)
            .loading_older(self.loading_older)
            .loading_initial(self.loading_initial)
            .first_unread(self.first_unread)
            .conversation(conversation)
            .highlighted(highlighted.as_deref())
            .presentation(self.display.presentation)
            .height(height);
        if let Some(empty) = empty {
            transcript = transcript.empty_state(empty);
        }
        let offset = self.utc_offset_minutes();
        let this = &*self;
        let shown = transcript.show(ui, |ui, transcript_row| {
            match items.get(transcript_row.index) {
                None => {
                    // The turns being spoken follow the messages.
                    let turn = transcript_row.index.checked_sub(items.len());
                    if let Some(turn) = turn.and_then(|turn| turns.get(turn)) {
                        voice::turn(this, ui, turn);
                    }
                }
                Some(ChatSequenceItem::Date { date, .. }) => {
                    ui.add(
                        crate::ChatDateSeparator::new(date.clone(), this.now.unwrap_or_default())
                            .utc_offset_minutes(offset),
                    );
                }
                Some(ChatSequenceItem::Unread { .. }) => {
                    ui.add(crate::ChatUnreadDivider);
                }
                Some(ChatSequenceItem::Message {
                    index, position, ..
                }) => {
                    row::draw(
                        this,
                        ui,
                        transcript_row,
                        *index,
                        *position,
                        assistant,
                        state,
                        out,
                    );
                }
            }
        });
        out.load_older = shown.load_older;
        out.read = shown.read;
        if let (true, Some(id)) = (self.tracks_seen, shown.in_view.as_deref()) {
            out.seen = crate::mark_chat_seen(self.messages, id, self.seen)
                .filter(|next| Some(next) != self.seen);
        }
    }

    /// The messages grouped by day and author: last frame's while the ids, authors, times,
    /// deliveries, first unread message and time zone stay the same, as a streaming reply
    /// keeps them (RC-CHAT-1.7). Without the messages the chat leaves out (RC-CHAT-1.6).
    fn grouped(&self, state: &mut State) -> Arc<Vec<ChatSequenceItem>> {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.first_unread.hash(&mut hasher);
        self.group_gap.map(f64::to_bits).hash(&mut hasher);
        for m in self.messages {
            (&m.id, m.author_id.as_deref(), &m.created_at, m.delivery).hash(&mut hasher);
            row::is_shown(self, m).hash(&mut hasher);
        }
        let key = hasher.finish();
        if let Some(grouped) = &state.grouped
            && grouped.key == key
            && grouped.time_zone == self.time_zone
        {
            return Arc::clone(&grouped.items);
        }
        let shown: Vec<(usize, &ChatMessageData)> = self
            .messages
            .iter()
            .enumerate()
            .filter(|(_, message)| row::is_shown(self, message))
            .collect();
        let groupable: Vec<GroupableMessage> = shown
            .iter()
            .map(|(_, m)| {
                let mut g = GroupableMessage::new(&m.id, m.author_id.as_deref(), &m.created_at);
                g.system = m.author_id.is_none();
                g.delivery = m.delivery;
                g
            })
            .collect();
        let mut options = GroupOptions::new(self.time_zone.clone());
        options.first_unread_id = self.first_unread.map(str::to_owned);
        if let Some(gap) = self.group_gap {
            options.max_gap = gap;
        }
        let mut items = group_chat_messages(&groupable, &options);
        // The items count in the messages the host gave.
        for item in &mut items {
            if let ChatSequenceItem::Message { index, .. } = item
                && let Some(&(given, _)) = shown.get(*index)
            {
                *index = given;
            }
        }
        let items = Arc::new(items);
        state.grouped = Some(Grouped {
            key,
            time_zone: self.time_zone.clone(),
            items: Arc::clone(&items),
        });
        items
    }

    fn id_salt_for(&self, part: &str) -> (egui::IdSalt, String) {
        (self.id_salt, part.to_owned())
    }

    /// The time zone's offset now, for the days.
    fn utc_offset_minutes(&self) -> i32 {
        #[expect(clippy::cast_possible_truncation, reason = "whole seconds since 1970")]
        let seconds = self.now.unwrap_or_default() as i64;
        jiff::Timestamp::from_second(seconds).map_or(0, |at| self.offset_at(at))
    }

    /// The time zone's offset at `at`, in minutes east of UTC.
    fn offset_at(&self, at: jiff::Timestamp) -> i32 {
        self.time_zone.to_offset(at).seconds() / 60
    }

    fn origin_of(&self, message: &ChatMessageData) -> crate::ChatOrigin {
        match message.author_id.as_deref() {
            None => crate::ChatOrigin::System,
            Some(id) if id == self.current_user => crate::ChatOrigin::Sent,
            Some(_) => crate::ChatOrigin::Received,
        }
    }

    /// The composer, with the banner of the reply or the edit, the sending options and the
    /// commands in its "+" menu.
    fn composer_view(
        &mut self,
        ui: &mut Ui,
        state: &mut State,
        out: &mut ChatResponse,
        assistant: bool,
        now: f64,
    ) {
        let editing = state
            .editing
            .as_ref()
            .and_then(|id| self.messages.iter().find(|m| &m.id == id));
        let editing_queued = state
            .editing_queued
            .as_ref()
            .and_then(|id| self.queue.iter().find(|m| &m.id == id));
        let replied = state
            .reply_to
            .as_ref()
            .and_then(|id| self.messages.iter().find(|m| &m.id == id));
        let mut cancel_reply = false;
        state.follow_queued_files(self.attachments);
        let ComposerFiles {
            new_drafts,
            kept,
            files,
        } = state.composer_files(self.attachments, editing_queued, editing.is_some());
        let uploaded = files
            .iter()
            .any(|file| file.upload_status() == crate::AttachmentStatus::Complete);
        let deciding = state.awaiting.is_some() && self.submission == Submission::Pending;
        let file_actions = self.enabled && !deciding;
        let mut listed = None;
        let draft_key = self.conversation.map(draft_key);
        // `@` mentions the participants other than the reader (RC-CHAT-4.1).
        let mentions: Vec<ComposerSuggestion> = self
            .participants
            .iter()
            .filter(|p| p.id != self.current_user)
            .map(|p| ComposerSuggestion::new(p.id.clone(), p.name.clone()))
            .collect();
        let steers = self.steers_while_pending.unwrap_or(state.steers);
        let with_modifier = self.sends_with_modifier.unwrap_or(state.with_modifier);
        let pending = self.pending && self.drives_assistant();
        let commands = self.chat_commands();
        let prompts: Vec<ComposerMessage>;
        let mut composer = MessageComposer::new(self.id_salt_for("composer"))
            .chat_style()
            .session(state.conversation)
            .assistant_preset(self.preset == ChatPreset::Assistant)
            .enabled(self.enabled)
            .pending(pending)
            .stoppable(pending)
            .allows_pending_submit(self.queue_changes || (steers && self.sends_now))
            .submit_now(self.sends_now)
            .submission(self.submission)
            .mentions(&mentions)
            .commands(&commands)
            .accepts_files(self.accepts_files && editing.is_none())
            .pastes_original_files(self.pastes_original_files)
            .web_links(self.web_links)
            .file_target(self.conversation.map(str::to_owned))
            .allows_empty_submit(uploaded || self.allows_empty_submit);
        if !files.is_empty() {
            let files = &files;
            let listed = &mut listed;
            let final_focus = state.text_id;
            composer = composer.attachments(move |ui| {
                let mut list = AttachmentList::new(files)
                    .removes(file_actions)
                    .retries(file_actions)
                    .id_salt("chat-composer-files");
                if let Some(id) = final_focus {
                    list = list.final_focus(id);
                }
                *listed = Some(list.show(ui));
            });
        }
        let shortcuts = self.composer_shortcuts(with_modifier);
        composer = composer.shortcuts(shortcuts.clone());
        if let Some(key) = draft_key {
            composer = composer.persist_key(key);
        }
        if let Some(id) = self.composer_input_id {
            composer = composer.input_id(id);
        }
        if state.focus_due(ui.ctx()) {
            composer = composer.takes_focus(true);
        }
        for trigger in std::mem::take(&mut self.triggers) {
            composer = composer.trigger(trigger);
        }
        if let Some(insertions) = self.insertions.take() {
            composer = composer
                .insertions(insertions)
                .insert_target(self.conversation.map(str::to_owned));
        }
        let saving = editing.is_some() || editing_queued.is_some();
        if let Some(placeholder) =
            self.placeholder_text(ui.ctx(), &shortcuts, (saving, pending, steers))
        {
            composer = composer.placeholder(placeholder);
        }
        if let (Some(min), Some(max)) = (self.min_rows, self.max_rows) {
            composer = composer.min_rows(min).max_rows(max);
        }
        // Up edits the newest queued message first, else edits the reader's last message
        // between people or recalls the history in an assistant chat (RC-CHAT-4.2).
        let queued_edit = self.queue_changes && !self.queue.is_empty();
        if queued_edit || !assistant {
            composer = composer.edit_last(queued_edit || self.commands.edit);
        } else if self.history_given {
            composer = composer.history(self.history);
        } else {
            // Without the host's history, the reader's own messages are recalled, as the
            // controller's `composer.history` lists them (RC-CHAT-4.2).
            prompts = chat_prompts(self.messages, self.current_user);
            composer = composer.history(&prompts);
        }
        if let Some((key, text)) = edit_session(editing_queued, editing) {
            composer = composer.edit(key, text);
        }
        let banner = self.banner(
            ui.ctx(),
            (editing_queued.is_some(), editing.is_some()),
            replied,
        );
        if let Some((label, quote)) = banner {
            let cancel = &mut cancel_reply;
            composer = composer.banner(move |ui| banner_view(ui, label, quote.as_ref(), cancel));
        }
        let chord = ui.ctx().format_shortcut(&egui::KeyboardShortcut::new(
            egui::Modifiers::COMMAND,
            egui::Key::Enter,
        ));
        composer = composer.menu_sections(self.menu_sections(
            &commands,
            assistant,
            steers,
            with_modifier,
            &chord,
        ));
        // ui-components' own start controls (`renderStartControls`): the attach button, which shows
        // only with `accepts_files`, and between people the emoji button (RC-CHAT-4.3).
        let (mut start, approval) = (self.start_controls.as_mut(), self.approval);
        let approval_level = &mut out.approval_level_changed;
        composer = composer.start_controls(move |ui, controls| {
            if let Some(start) = start.as_mut() {
                start(ui, controls);
            } else {
                controls.attach(ui);
                if !assistant {
                    controls.emoji(ui);
                }
            }
            if let Some(approval) = &approval {
                let chosen = controls.approval_picker(ui, approval.picker()).changed;
                *approval_level = chosen.or(approval_level.take());
            }
        });
        let (mut end, voice) = (self.end_controls.as_mut(), self.voice);
        let asked = &mut out.voice;
        if end.is_some() || voice.is_some() {
            composer = composer.end_controls(move |ui, controls| {
                if let Some(end) = end.as_mut() {
                    end(ui, controls);
                }
                if let Some(voice) = voice {
                    *asked = controls.voice(ui, voice).or(asked.take());
                }
            });
        }
        let placed = ui.scope(|ui| {
            composer
                .paste_hooks(self.clipboard_files.take(), self.composer_paste.take())
                .show(ui)
        });
        let (shown, composer_rect) = (placed.inner, placed.response.rect);
        state.text_id = Some(shown.response.id);
        state.shown.clone_from(&shown.shown);
        if let Some(draft) = state.draft_to_report(&shown) {
            out.draft_changed = Some(draft);
        }
        out.composer_selection.clone_from(&shown.selection_changed);
        if let Some(id) = shown.ran.clone() {
            out.run_command(id);
        }
        if let Some(list) = listed {
            state.follow_files(out, list, &kept);
        }
        out.dropped = shown.dropped;
        out.pasted_files = shown.pasted_files;
        out.pasted_elsewhere = shown.pasted_elsewhere;
        if shown.opened_link.is_some() {
            out.clicked_link = shown.opened_link;
        }
        out.insertions = shown.insertions;
        let escaped = shown.response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape));
        state.leave_reply(cancel_reply, escaped);
        if cancel_reply {
            shown.response.request_focus();
        }
        // A message sent while a reply runs steers it with the option on, else is queued.
        let steering = pending && steers && self.sends_now;
        let (sent, sent_now) = if steering {
            (None, shown.submitted.or(shown.submitted_now))
        } else {
            (shown.submitted, shown.submitted_now)
        };
        self.send(state, out, (sent, sent_now), pending, now);
        if let Some(message) = shown.saved {
            self.save_edit(state, out, message, (&kept, &new_drafts), now);
        }
        if shown.cancelled {
            state.leave();
        }
        if shown.edit_last {
            self.edit_last(state, ui.ctx(), queued_edit);
        }
        out.stopped |= shown.stopped;
        out.attach |= shown.attach;
        if let Some(event) = shown.menu {
            // The chat's clock in milliseconds, which counts the work under way (RC-CHAT-4.17).
            #[expect(clippy::cast_possible_truncation, reason = "milliseconds of a clock")]
            let now_ms = (self.now.unwrap_or_default() * 1000.0) as i64;
            Self::follow_menu(state, out, &commands, event, now_ms);
        }
        self.session_info_panel(ui, state, composer_rect);
    }

    /// The session's details the reader chose in the "+" menu, above the composer, until closed
    /// (RC-CHAT-4.17).
    fn session_info_panel(&self, ui: &Ui, state: &mut State, composer: egui::Rect) {
        let (Some(info), Some(at)) = (self.session_info, state.session_info_at) else {
            state.session_info_at = None;
            return;
        };
        let anchor = crate::common::layer::on_screen(ui.ctx(), ui.layer_id(), composer);
        let id = ("chat-session-info", &self.id_salt);
        if !crate::chat_session_info::session_info_panel(ui.ctx(), id, (info, at), anchor) {
            state.session_info_at = None;
        }
    }

    /// The commands `/` completes: the host's, then `/settings` while the header offers AI
    /// settings, unless the host has a command of that name (RC-CHAT-5.4).
    fn chat_commands(&self) -> Vec<ComposerSuggestion> {
        let mut commands = self.slash_commands.to_vec();
        let taken = commands.iter().any(|c| c.label == SETTINGS_COMMAND);
        if self.header_buttons.settings && !taken {
            commands.push(
                ComposerSuggestion::new(SETTINGS_COMMAND_ID, SETTINGS_COMMAND)
                    .description(strings::CHAT_SETTINGS_COMMAND)
                    .runs(true),
            );
        }
        commands
    }

    /// Whether the chat may drive an assistant: a standard chat leaves out Stop, the queue,
    /// steering and the sending options (RC-CHAT-1.6).
    fn drives_assistant(&self) -> bool {
        self.preset != ChatPreset::Standard
    }

    /// The chat's own sections of the "+" menu: the commands, the sending options (RC-CHAT-4.7) and
    /// the session's details (RC-CHAT-4.17).
    fn menu_sections(
        &self,
        commands: &[ComposerSuggestion],
        assistant: bool,
        steers: bool,
        with_modifier: bool,
        chord: &str,
    ) -> Vec<ComposerMenuSection> {
        let preset_default = self.preset == ChatPreset::Assistant;
        let mut sections = Vec::new();
        if self.show_command_menu.unwrap_or(preset_default) && !commands.is_empty() {
            let items = commands
                .iter()
                .map(|command| {
                    let mut item =
                        ComposerMenuItem::new(command.id.clone(), format!("/{}", command.label));
                    // A command that runs is reported; the others insert their pill.
                    if !command.runs {
                        item = item.action(ComposerAction::InsertPill(MessageToken::new(
                            TokenKind::Command,
                            command.id.clone(),
                            command.label.clone(),
                        )));
                    }
                    if let Some(description) = &command.description {
                        item = item.description(description.clone());
                    }
                    item
                })
                .collect();
            sections.push(ComposerMenuSection::new(
                "chat-commands",
                strings::CHAT_COMMANDS,
                items,
            ));
        }
        if assistant && self.drives_assistant() && self.show_send_options.unwrap_or(preset_default)
        {
            sections.push(ComposerMenuSection::new(
                "chat-send-options",
                strings::CHAT_SEND_OPTIONS,
                vec![
                    ComposerMenuItem::new(STEER_OPTION, strings::CHAT_STEER_WHILE_PENDING)
                        .description(strings::CHAT_STEER_WHILE_PENDING_NOTE)
                        .selected(steers),
                    ComposerMenuItem::new(
                        MODIFIER_OPTION,
                        format!("{} {chord}", strings::CHAT_SEND_WITH),
                    )
                    .selected(with_modifier),
                ],
            ));
        }
        if self.session_info.is_some() {
            sections.push(ComposerMenuSection::new(
                "chat-session",
                strings::CHAT_SESSION_SECTION,
                vec![
                    ComposerMenuItem::new(SESSION_INFO_ITEM, strings::CHAT_SESSION_INFO)
                        .glyph(crate::Glyph::InformationCircle),
                ],
            ));
        }
        sections
    }
}

/// The edit the composer holds, by its session key: the queued message's, else the sent
/// message's text while it can be edited.
fn edit_session<'m>(
    queued: Option<&'m ChatQueuedMessage>,
    sent: Option<&'m ChatMessageData>,
) -> Option<((&'static str, &'m str), ComposerMessage)> {
    if let Some(message) = queued {
        let text = ComposerMessage {
            text: message.text.clone(),
            tokens: message.tokens.clone(),
        };
        return Some((("queued", message.id.as_str()), text));
    }
    let message = sent?;
    Some((("message", message.id.as_str()), editable_text(message)?))
}

/// The banner above the composer's input: what is replied to or edited, and Cancel reply.
fn banner_view(ui: &mut Ui, label: &str, quote: Option<&(String, String)>, cancel: &mut bool) {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let width = ui.available_width();
    let button = rusty_theme::Size::Sm.control_height(tokens);
    ui.horizontal_top(|ui| {
        let text_width = if quote.is_some() {
            (width - button - 8.0).max(0.0)
        } else {
            width
        };
        ui.allocate_ui_with_layout(
            vec2(text_width, 0.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                // .ui-chat__banner { gap: 2px }
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(
                    crate::common::rich(
                        &theme,
                        label,
                        theme.font(tokens.font_size_xs, Weight::Regular),
                    )
                    .color(theme.muted()),
                );
                if let Some((author, excerpt)) = quote {
                    ChatQuote::new(author.clone(), excerpt.clone()).show(ui);
                }
            },
        );
        if quote.is_some() {
            let pressed = ui
                .add(
                    crate::Button::icon(crate::Glyph::XMark, strings::CHAT_CANCEL_REPLY)
                        .variant(crate::Variant::Ghost)
                        .size(rusty_theme::Size::Sm),
                )
                .clicked();
            *cancel |= pressed;
        }
    });
}

/// The line saying what the chat waits for the host to do, once it has waited 400 ms
/// The 400 ms progress delay of ui-components' pending buttons.
const PROGRESS_DELAY: f64 = 0.4;

/// (`ui-chat__progress`, RC-CHAT-4.6).
fn progress_line(
    ui: &mut Ui,
    progress: Option<(ChatProgressAction, f64)>,
    now: f64,
    spinner: bool,
) {
    let Some((action, since)) = progress else {
        return;
    };
    let delay = PROGRESS_DELAY;
    if now - since < delay {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f64(delay - (now - since)));
        return;
    }
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let text = strings::chat_progress(action);
    // .ui-chat__progress { gap: 3px; padding-inline: 4px }, a 14 px icon.
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        ui.add_space(4.0);
        let (rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
        if spinner {
            crate::Spinner::new().color(theme.muted()).paint(ui, rect);
        } else {
            crate::Glyph::Clock.paint(ui.painter(), rect, theme.muted());
        }
        let label = ui.label(
            crate::common::rich(
                &theme,
                text,
                theme.font(tokens.font_size_xs, Weight::Regular),
            )
            .color(theme.muted()),
        );
        crate::common::live_region(
            ui,
            label.id,
            egui::accesskit::Role::Status,
            egui::accesskit::Live::Polite,
        );
        accesskit_node(ui.ctx(), label.id, &mut |node| node.set_label(text));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ChatPart, ChatTextPart};

    fn message(id: &str, at: &str, text: &str) -> ChatMessageData {
        let part = ChatPart::Text(ChatTextPart {
            text: text.to_owned(),
            ..ChatTextPart::default()
        });
        ChatMessageData::new(id, Some("ana"), at, vec![part])
    }

    // RC-CHAT-1.6: an assistant chat draws its replies plain and the reader's messages in
    // bubbles; a host's variants win, and other chats keep bubbles.
    #[test]
    fn assistant_preset_draws_plain_replies() {
        use crate::{ChatOrigin, ChatVariant, ChatWidth};
        let look = |chat: &Chat<'_>| {
            [ChatOrigin::Sent, ChatOrigin::Received].map(|origin| row::message_look(chat, origin))
        };
        let assistant = Chat::new("c", &[], &[], "me").preset(ChatPreset::Assistant);
        assert_eq!(
            look(&assistant),
            [
                (ChatVariant::Bubble, Some(ChatWidth::Inset)),
                (ChatVariant::Plain, Some(ChatWidth::Full)),
            ]
        );
        let chosen = Chat::new("c", &[], &[], "me")
            .preset(ChatPreset::Assistant)
            .variants(ChatVariant::Bubble, ChatVariant::Bubble);
        assert_eq!(look(&chosen)[1].0, ChatVariant::Bubble);
        for preset in [ChatPreset::None, ChatPreset::Standard] {
            let chat = Chat::new("c", &[], &[], "me").preset(preset);
            assert_eq!(
                look(&chat).map(|(variant, _)| variant),
                [ChatVariant::Bubble; 2]
            );
        }
    }

    // RC-CHAT-1.7: a streaming update keeps the grouped sequence; a new message regroups.
    #[test]
    fn keeps_the_grouping_while_its_inputs_stay() {
        let participants = [ChatParticipant::new("ana", "Ana")];
        let mut messages = vec![
            message("m1", "2026-03-02T09:40:00Z", "Hello"),
            message("m2", "2026-03-02T09:41:00Z", "Wor"),
        ];
        let mut state = State::default();
        let first = Chat::new("chat", &messages, &participants, "me").grouped(&mut state);
        messages[1] = message("m2", "2026-03-02T09:41:00Z", "World");
        let streamed = Chat::new("chat", &messages, &participants, "me").grouped(&mut state);
        assert!(Arc::ptr_eq(&first, &streamed));
        messages.push(message("m3", "2026-03-03T09:00:00Z", "Next day"));
        let grown = Chat::new("chat", &messages, &participants, "me").grouped(&mut state);
        assert!(!Arc::ptr_eq(&first, &grown));
        assert_eq!(grown.len(), 5);
    }
}
