//! The chat: a conversation's header, transcript, typing line, composer and disclaimer in one
//! widget over the host's messages (`Chat`, `specs/CHAT.md`).

mod header;
mod model;
mod row;

use std::collections::HashMap;

use egui::{Response, Sense, Ui, UiBuilder, vec2};
use rusty_theme::{Theme, Weight};

pub use header::ChatHeader;
pub use model::{ChatOutgoingMessage, ChatParticipant, ChatPreset, ParticipantKind, ThinkingUntil};
use model::{editable_text, has_written_text, read_message_text, to_excerpt};

use crate::{
    AppliedCode, ChatFeedback, ChatMessageData, ChatPartsExpansion, ChatQuestionAnswer, ChatQuote,
    ChatReactionChange, ChatRequestTarget, ChatSequenceItem, ChatStatus, ChatTextFormat,
    ChatTranscript, ChatTypingIndicator, ChatVariant, ChatWidth, ComposerControls,
    ComposerMenuEvent, ComposerMessage, ComposerSuggestion, Denial, GroupOptions, GroupableMessage,
    MessageComposer, ScrollMode, StatusLineIcon, Submission, TimePlacement, TranscriptEntry,
    TranscriptMessage, group_chat_messages, strings,
};

type Slot<'a> = Box<dyn FnOnce(&mut Ui) + 'a>;
type Controls<'a> = Box<dyn FnMut(&mut Ui, &mut ComposerControls<'_>) + 'a>;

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
    /// A question card the reader answered (`onAnswerQuestion`).
    pub answered: Option<(ChatRequestTarget, Vec<ChatQuestionAnswer>)>,
    /// A question card the reader dismissed (`onDismissQuestion`).
    pub dismissed_question: Option<ChatRequestTarget>,
    /// Code whose Apply was pressed (`onApplyCode`).
    pub applied_code: Option<AppliedCode>,
    /// A failed upload in a message whose Retry was pressed: message id, attachment id.
    pub retried_attachment: Option<(String, String)>,
    /// The attach button, or a menu item, asked for the host's file chooser (`onAttach`).
    pub attach: bool,
    /// A "+" menu item the reader chose.
    pub menu: Option<ComposerMenuEvent>,
    /// The transcript asks for older messages (`onLoadOlder`).
    pub load_older: bool,
    /// The newest message the reader has seen (`onRead`).
    pub read: Option<String>,
}

impl ChatResponse {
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
            answered: None,
            dismissed_question: None,
            applied_code: None,
            retried_attachment: None,
            attach: false,
            menu: None,
            load_older: false,
            read: None,
        }
    }
}

/// What a send waits for: the host's answer ends the reply or the edit once accepted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Awaiting {
    Send,
    Save,
}

/// What the chat keeps between frames, for one conversation.
#[derive(Clone, Debug, Default)]
struct State {
    conversation: u64,
    reply_to: Option<String>,
    editing: Option<String>,
    awaiting: Option<Awaiting>,
    expansions: HashMap<String, ChatPartsExpansion>,
    bottom_height: f32,
    /// How far last frame's column ran past its rect, taken off the transcript.
    excess: f32,
}

/// Which message commands the chat offers (RC-CHAT-2.1).
#[derive(Clone, Copy, Debug, Default)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent switches, as the props are"
)]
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
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent switches, as the props are"
)]
struct Display {
    show_avatars: Option<bool>,
    show_author_names: Option<bool>,
    time_placement: TimePlacement,
    activity_time_placement: Option<TimePlacement>,
    shows_every_time: bool,
    collapse_footer_time: bool,
    streaming_caret: bool,
    sent_variant: ChatVariant,
    received_variant: ChatVariant,
    sent_width: Option<ChatWidth>,
    received_width: Option<ChatWidth>,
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
    preset: ChatPreset,
    assistant: Option<bool>,
    title: Option<String>,
    header_actions: Option<Slot<'a>>,
    show_header_identity: bool,
    label: Option<String>,
    typing: &'a [String],
    read_positions: &'a [(String, String)],
    first_unread: Option<&'a str>,
    now: f64,
    time_zone: jiff::tz::TimeZone,
    height: Option<f32>,
    scroll_mode: Option<ScrollMode>,
    has_older: bool,
    loading_older: bool,
    loading_initial: bool,
    empty_state: Option<Slot<'a>>,
    display: Display,
    commands: Commands,
    feedback_reasons: Vec<String>,
    apply_code: Option<String>,
    text_format: ChatTextFormat,
    expands_activity: Option<bool>,
    thinking_text: Option<String>,
    thinking_until: Option<ThinkingUntil>,
    thinking_icon: StatusLineIcon,
    composer: bool,
    placeholder: Option<String>,
    enabled: bool,
    pending: bool,
    submission: Submission,
    history: &'a [ComposerMessage],
    slash_commands: &'a [ComposerSuggestion],
    accepts_files: bool,
    min_rows: Option<usize>,
    max_rows: Option<usize>,
    start_controls: Option<Controls<'a>>,
    end_controls: Option<Controls<'a>>,
    disclaimer: Option<String>,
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
            preset: ChatPreset::None,
            assistant: None,
            title: None,
            header_actions: None,
            show_header_identity: true,
            label: None,
            typing: &[],
            read_positions: &[],
            first_unread: None,
            now: 0.0,
            time_zone: jiff::tz::TimeZone::UTC,
            height: None,
            scroll_mode: None,
            has_older: false,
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
                sent_variant: ChatVariant::Bubble,
                received_variant: ChatVariant::Bubble,
                sent_width: None,
                received_width: None,
            },
            commands: Commands {
                copy: true,
                ..Commands::default()
            },
            feedback_reasons: Vec::new(),
            apply_code: None,
            text_format: ChatTextFormat::default(),
            expands_activity: None,
            thinking_text: None,
            thinking_until: None,
            thinking_icon: StatusLineIcon::Auto,
            composer: false,
            placeholder: None,
            enabled: true,
            pending: false,
            submission: Submission::Idle,
            history: &[],
            slash_commands: &[],
            accepts_files: false,
            min_rows: None,
            max_rows: None,
            start_controls: None,
            end_controls: None,
            disclaimer: None,
        }
    }

    /// The conversation shown (`conversationId`): the reply, the edit, the composer's draft and
    /// the reader's open parts are its own (RC-CHAT-1.2).
    pub fn conversation(mut self, id: &'a str) -> Self {
        self.conversation = Some(id);
        self
    }

    /// A ready-made kind of chat (RC-CHAT-1.6).
    pub fn preset(mut self, preset: ChatPreset) -> Self {
        self.preset = preset;
        self
    }

    /// Whether this is an assistant chat; by default, one whose participants include an
    /// assistant (RC-CHAT-1.3).
    pub fn assistant(mut self, assistant: bool) -> Self {
        self.assistant = Some(assistant);
        self
    }

    /// The header's title (RC-CHAT-5.1).
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// The header's actions, after the title (RC-CHAT-5.1).
    pub fn header_actions(mut self, actions: impl FnOnce(&mut Ui) + 'a) -> Self {
        self.header_actions = Some(Box::new(actions));
        self
    }

    /// Whether the header shows the participants (`showHeaderIdentity`, true by default).
    pub fn show_header_identity(mut self, show: bool) -> Self {
        self.show_header_identity = show;
        self
    }

    /// The transcript's accessible name; else the title, else "Conversation".
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// The participants typing now (`typingIds`, RC-CHAT-3.1).
    pub fn typing(mut self, ids: &'a [String]) -> Self {
        self.typing = ids;
        self
    }

    /// The last message each participant read, as (participant, message) (`readPositions`,
    /// RC-CHAT-3.3).
    pub fn read_positions(mut self, positions: &'a [(String, String)]) -> Self {
        self.read_positions = positions;
        self
    }

    /// The first message the reader has not seen (`firstUnreadId`).
    pub fn first_unread(mut self, id: Option<&'a str>) -> Self {
        self.first_unread = id;
        self
    }

    /// Now, in seconds since 1970 (UTC), for the times and days (`getNow`).
    pub fn now(mut self, now: f64) -> Self {
        self.now = now;
        self
    }

    /// The reader's time zone, whose days the date separators follow; UTC by default.
    pub fn time_zone(mut self, zone: jiff::tz::TimeZone) -> Self {
        self.time_zone = zone;
        self
    }

    /// The chat's height; the space left by default.
    pub fn height(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }

    /// How the transcript scrolls: anchor in an assistant chat, follow otherwise.
    pub fn scroll_mode(mut self, mode: ScrollMode) -> Self {
        self.scroll_mode = Some(mode);
        self
    }

    /// Older messages can load (`hasOlder`), and are loading (`isLoadingOlder`).
    pub fn older(mut self, has_older: bool, loading: bool) -> Self {
        self.has_older = has_older;
        self.loading_older = loading;
        self
    }

    /// The first history is loading (`isLoadingInitial`).
    pub fn loading_initial(mut self, loading: bool) -> Self {
        self.loading_initial = loading;
        self
    }

    /// What shows while there are no messages, such as a welcome (`emptyState`).
    pub fn empty_state(mut self, empty: impl FnOnce(&mut Ui) + 'a) -> Self {
        self.empty_state = Some(Box::new(empty));
        self
    }

    /// Whether messages show their avatars (`showAvatars`).
    pub fn show_avatars(mut self, show: bool) -> Self {
        self.display.show_avatars = Some(show);
        self
    }

    /// Whether messages show their authors' names (`showAuthorNames`).
    pub fn show_author_names(mut self, show: bool) -> Self {
        self.display.show_author_names = Some(show);
        self
    }

    /// Where a message's time shows (`timePlacement`, footer by default).
    pub fn time_placement(mut self, placement: TimePlacement) -> Self {
        self.display.time_placement = placement;
        self
    }

    /// Where the time of a message without written text shows (`activityTimePlacement`).
    pub fn activity_time_placement(mut self, placement: TimePlacement) -> Self {
        self.display.activity_time_placement = Some(placement);
        self
    }

    /// Every message shows its time, not only the last of a group (`showsEveryTime`).
    pub fn shows_every_time(mut self, shows: bool) -> Self {
        self.display.shows_every_time = shows;
        self
    }

    /// A time alone in a footer takes no room until it shows (`collapseFooterTime`).
    pub fn collapse_footer_time(mut self, collapse: bool) -> Self {
        self.display.collapse_footer_time = collapse;
        self
    }

    /// A caret follows a reply's text while it streams in (`streamingCaret`).
    pub fn streaming_caret(mut self, caret: bool) -> Self {
        self.display.streaming_caret = caret;
        self
    }

    /// The variants of the reader's messages and everyone else's (`sentVariant`,
    /// `receivedVariant`).
    pub fn variants(mut self, sent: ChatVariant, received: ChatVariant) -> Self {
        self.display.sent_variant = sent;
        self.display.received_variant = received;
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

    /// Reply (`allowsReply`).
    pub fn replies(mut self, replies: bool) -> Self {
        self.commands.reply = replies;
        self
    }

    /// React and reaction chips that toggle, in a chat between people (`onReact`).
    pub fn reacts(mut self, reacts: bool) -> Self {
        self.commands.react = reacts;
        self
    }

    /// Edit on the reader's messages, in a chat between people (`onEdit`).
    pub fn edits(mut self, edits: bool) -> Self {
        self.commands.edit = edits;
        self
    }

    /// Delete on the reader's messages, in a chat between people (`onDelete`).
    pub fn deletes(mut self, deletes: bool) -> Self {
        self.commands.delete = deletes;
        self
    }

    /// Retry on failed messages (`onRetry`).
    pub fn retries(mut self, retries: bool) -> Self {
        self.commands.retry = retries;
        self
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

    /// Apply on code blocks, labelled `label` ("Apply" by default) (`onApplyCode`).
    pub fn apply_code(mut self, label: Option<&str>) -> Self {
        self.apply_code = Some(label.unwrap_or(strings::CODE_BLOCK_APPLY).to_owned());
        self
    }

    /// How text parts read (`textFormat`).
    pub fn text_format(mut self, format: ChatTextFormat) -> Self {
        self.text_format = format;
        self
    }

    /// Whether reasoning and running steps open on their own (`expandsActivity`).
    pub fn expands_activity(mut self, expands: bool) -> Self {
        self.expands_activity = Some(expands);
        self
    }

    /// What the thinking line reads without a reply's status text (`thinkingText`).
    pub fn thinking_text(mut self, text: impl Into<String>) -> Self {
        self.thinking_text = Some(text.into());
        self
    }

    /// How long a streaming reply shows its thinking line (`thinkingUntil`, RC-CHAT-3.2).
    pub fn thinking_until(mut self, until: ThinkingUntil) -> Self {
        self.thinking_until = Some(until);
        self
    }

    /// The thinking line's indicator (`thinkingIcon`).
    pub fn thinking_icon(mut self, icon: StatusLineIcon) -> Self {
        self.thinking_icon = icon;
        self
    }

    /// Ends the chat with a composer (`composer`, RC-CHAT-4.1).
    pub fn composer(mut self, shown: bool) -> Self {
        self.composer = shown;
        self
    }

    /// The composer's placeholder.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// Whether the chat can be used (`isDisabled`).
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// A reply runs: the composer offers Stop (`isPending`, `onStop`).
    pub fn pending(mut self, pending: bool) -> Self {
        self.pending = pending;
        self
    }

    /// Where the last send or save stands, as the host reports it (RC-CHAT-4.4): a send that
    /// is accepted ends the reply or the edit; a failed one keeps them.
    pub fn submission(mut self, submission: Submission) -> Self {
        self.submission = submission;
        self
    }

    /// The reader's earlier messages, oldest first, which Up recalls in an assistant chat
    /// (`history`).
    pub fn history(mut self, history: &'a [ComposerMessage]) -> Self {
        self.history = history;
        self
    }

    /// The commands `/` completes (`commands`).
    pub fn commands(mut self, commands: &'a [ComposerSuggestion]) -> Self {
        self.slash_commands = commands;
        self
    }

    /// The host takes files: the attach button shows (`onAttach`).
    pub fn accepts_files(mut self, accepts: bool) -> Self {
        self.accepts_files = accepts;
        self
    }

    /// The composer's rows (`minRows`, `maxRows`).
    pub fn rows(mut self, min: usize, max: usize) -> Self {
        self.min_rows = Some(min);
        self.max_rows = Some(max);
        self
    }

    /// The controls at the start of the composer's row (`composerStartControls`).
    pub fn composer_start_controls(
        mut self,
        controls: impl FnMut(&mut Ui, &mut ComposerControls<'_>) + 'a,
    ) -> Self {
        self.start_controls = Some(Box::new(controls));
        self
    }

    /// The controls at the end of the composer's row, such as a model picker
    /// (`composerEndControls`).
    pub fn composer_end_controls(
        mut self,
        controls: impl FnMut(&mut Ui, &mut ComposerControls<'_>) + 'a,
    ) -> Self {
        self.end_controls = Some(Box::new(controls));
        self
    }

    /// A quiet line under the composer, such as "AI can make mistakes." (`disclaimer`).
    pub fn disclaimer(mut self, disclaimer: impl Into<String>) -> Self {
        self.disclaimer = Some(disclaimer.into()).filter(|text| !text.trim().is_empty());
        self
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

    /// The header's line: who is typing, else the status text of the reply that streams.
    fn header_status(&self) -> Option<String> {
        let names: Vec<String> = self
            .typing
            .iter()
            .filter(|id| id.as_str() != self.current_user)
            .map(|id| self.name_of(id))
            .collect();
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

    /// Shows the chat.
    #[allow(clippy::too_many_lines)]
    pub fn show(mut self, ui: &mut Ui) -> ChatResponse {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let id = ui.make_persistent_id(("chat", &self.id_salt));
        let conversation = hash_of(self.conversation.unwrap_or(""));
        let state_id = id.with("state");
        let mut state: State = ui.data(|d| d.get_temp(state_id)).unwrap_or_default();
        if state.conversation != conversation {
            state = State {
                conversation,
                bottom_height: state.bottom_height,
                excess: state.excess,
                ..State::default()
            };
        }
        self.settle(&mut state);
        let assistant = self.is_assistant();
        let total = self.height.unwrap_or_else(|| ui.available_height());
        let width = ui.available_width();
        let (rect, response) = ui.allocate_exact_size(vec2(width, total), Sense::hover());
        let mut out = ChatResponse::new(response);
        let mut column = ui.new_child(
            UiBuilder::new()
                .id_salt("chat-column")
                .max_rect(rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        // .ui-chat { gap: 8px }
        let gap = 8.0;
        column.spacing_mut().item_spacing.y = gap;
        if self.title.is_some() || self.header_actions.is_some() {
            let mut header = ChatHeader::new(id.with("header"))
                .status(self.header_status())
                .show_identity(self.show_header_identity)
                .people(
                    self.participants
                        .iter()
                        .filter(|p| p.id != self.current_user)
                        .map(|p| {
                            let avatar = crate::Avatar::new(p.name.clone()).color_key(p.id.clone());
                            match p.status {
                                Some(status) => avatar.status(status),
                                None => avatar,
                            }
                        }),
                );
            if let Some(title) = &self.title {
                header = header.title(title.clone());
            }
            if let Some(actions) = self.header_actions.take() {
                header = header.actions(actions);
            }
            header.show(&mut column);
        }
        let used = column.min_rect().height();
        let transcript_height = (total - used - state.bottom_height - gap - state.excess).max(80.0);
        self.transcript(
            &mut column,
            &mut state,
            &mut out,
            transcript_height,
            assistant,
            conversation,
        );
        // The bottom block, measured for the next frame's transcript height.
        let top = column.cursor().min.y;
        let names: Vec<String> = self
            .typing
            .iter()
            .filter(|id| id.as_str() != self.current_user)
            .map(|id| self.name_of(id))
            .collect();
        // While nobody types the line takes no room (`.ui-chat__typing[data-empty]`).
        if !names.is_empty() {
            column.add(ChatTypingIndicator::new(names));
        }
        if self.composer {
            self.composer_view(&mut column, &mut state, &mut out, assistant);
        }
        if let Some(disclaimer) = &self.disclaimer {
            let font = theme.font(tokens.font_size_xs, Weight::Regular);
            column.vertical_centered(|ui| {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(disclaimer)
                            .font(font)
                            .color(theme.muted()),
                    )
                    .wrap(),
                );
            });
        }
        let bottom = column.min_rect().max.y - top;
        let excess = (state.excess + column.min_rect().max.y - rect.max.y).max(0.0);
        if (excess - state.excess).abs() > 0.5 {
            state.excess = excess;
            ui.ctx().request_repaint();
        }
        if (bottom - state.bottom_height).abs() > 0.5 {
            state.bottom_height = bottom;
            ui.ctx().request_repaint();
        }
        ui.data_mut(|d| d.insert_temp(state_id, state));
        out
    }

    /// Ends the reply or the edit once the host accepts what was sent; keeps them when it fails.
    fn settle(&self, state: &mut State) {
        match (state.awaiting, &self.submission) {
            (Some(Awaiting::Send), Submission::Idle) => {
                state.reply_to = None;
                state.awaiting = None;
            }
            (Some(Awaiting::Save), Submission::Idle) => {
                state.editing = None;
                state.awaiting = None;
            }
            (Some(_), Submission::Failed) => state.awaiting = None,
            _ => {}
        }
        // A reply or an edit whose message left or was deleted ends at once (RC-CHAT-2.3).
        let present = |id: &String| self.messages.iter().any(|m| &m.id == id && !m.deleted);
        if state.reply_to.as_ref().is_some_and(|id| !present(id)) {
            state.reply_to = None;
        }
        if state.editing.as_ref().is_some_and(|id| !present(id)) {
            state.editing = None;
        }
        if !self.composer {
            state.reply_to = None;
            state.editing = None;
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
        let groupable: Vec<GroupableMessage> = self
            .messages
            .iter()
            .map(|m| {
                let mut g = GroupableMessage::new(&m.id, m.author_id.as_deref(), &m.created_at);
                g.system = m.author_id.is_none();
                g.delivery = m.delivery;
                g
            })
            .collect();
        let mut options = GroupOptions::new(self.time_zone.clone());
        options.first_unread_id = self.first_unread.map(str::to_owned);
        let items = group_chat_messages(&groupable, &options);
        let entries: Vec<TranscriptEntry> = items
            .iter()
            .map(|item| match item {
                ChatSequenceItem::Message { key, index, .. } => {
                    let m = &self.messages[*index];
                    let origin = self.origin_of(m);
                    let mut message = TranscriptMessage::new(origin, read_message_text(m))
                        .status(m.status)
                        .error(m.error.clone());
                    if let Some(author) = &m.author_id {
                        message = message.author(self.name_of(author));
                    }
                    TranscriptEntry::message(key.clone(), message)
                }
                other => TranscriptEntry::part(other.key()),
            })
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
        let mut transcript = ChatTranscript::new(self.id_salt_for("transcript"), &entries)
            .label(label)
            .scroll_mode(mode)
            .has_older(self.has_older)
            .loading_older(self.loading_older)
            .loading_initial(self.loading_initial)
            .first_unread(self.first_unread)
            .conversation(conversation)
            .height(height);
        if let Some(empty) = self.empty_state.take() {
            transcript = transcript.empty_state(empty);
        }
        let offset = self.utc_offset_minutes();
        let this = &*self;
        let shown = transcript.show(ui, |ui, transcript_row| {
            match &items[transcript_row.index] {
                ChatSequenceItem::Date { date, .. } => {
                    ui.add(
                        crate::ChatDateSeparator::new(date.clone(), this.now)
                            .utc_offset_minutes(offset),
                    );
                }
                ChatSequenceItem::Unread { .. } => {
                    ui.add(crate::ChatUnreadDivider);
                }
                ChatSequenceItem::Message {
                    index, position, ..
                } => {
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
    }

    fn id_salt_for(&self, part: &str) -> (egui::IdSalt, String) {
        (self.id_salt, part.to_owned())
    }

    fn utc_offset_minutes(&self) -> i32 {
        #[expect(clippy::cast_possible_truncation, reason = "whole seconds since 1970")]
        let seconds = self.now as i64;
        jiff::Timestamp::from_second(seconds)
            .map_or(0, |at| self.time_zone.to_offset(at).seconds() / 60)
    }

    fn origin_of(&self, message: &ChatMessageData) -> crate::ChatOrigin {
        match message.author_id.as_deref() {
            None => crate::ChatOrigin::System,
            Some(id) if id == self.current_user => crate::ChatOrigin::Sent,
            Some(_) => crate::ChatOrigin::Received,
        }
    }

    /// The composer, with the banner of the reply or the edit.
    fn composer_view(
        &mut self,
        ui: &mut Ui,
        state: &mut State,
        out: &mut ChatResponse,
        assistant: bool,
    ) {
        let editing = state
            .editing
            .as_ref()
            .and_then(|id| self.messages.iter().find(|m| &m.id == id));
        let replied = state
            .reply_to
            .as_ref()
            .and_then(|id| self.messages.iter().find(|m| &m.id == id));
        let mut cancel_reply = false;
        let draft_key = self
            .conversation
            .map(|conversation| format!("chat-draft:{conversation}"));
        // `@` mentions the participants other than the reader (RC-CHAT-4.1).
        let mentions: Vec<ComposerSuggestion> = self
            .participants
            .iter()
            .filter(|p| p.id != self.current_user)
            .map(|p| ComposerSuggestion::new(p.id.clone(), p.name.clone()))
            .collect();
        let mut composer = MessageComposer::new(self.id_salt_for("composer"))
            .enabled(self.enabled)
            .pending(self.pending)
            .stoppable(self.pending)
            .submission(self.submission)
            .mentions(&mentions)
            .commands(self.slash_commands)
            .accepts_files(self.accepts_files && editing.is_none());
        if let Some(key) = draft_key {
            composer = composer.persist_key(key);
        }
        if let Some(placeholder) = &self.placeholder {
            composer = composer.placeholder(placeholder.clone());
        }
        if let (Some(min), Some(max)) = (self.min_rows, self.max_rows) {
            composer = composer.min_rows(min).max_rows(max);
        }
        if assistant {
            composer = composer.history(self.history);
        } else {
            composer = composer.edit_last(self.commands.edit);
        }
        if let Some(message) = editing
            && let Some(text) = editable_text(message)
        {
            composer = composer.edit(("message", &message.id), text);
        }
        let banner = if editing.is_some() {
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
                    Some((author, to_excerpt(&read_message_text(message)))),
                )
            })
        };
        if let Some((label, quote)) = banner {
            let cancel = &mut cancel_reply;
            composer = composer.banner(move |ui| banner_view(ui, label, quote.as_ref(), cancel));
        }
        if let Some(start) = self.start_controls.as_mut() {
            composer = composer.start_controls(|ui, controls| start(ui, controls));
        }
        if let Some(end) = self.end_controls.as_mut() {
            composer = composer.end_controls(|ui, controls| end(ui, controls));
        }
        let shown = composer.show(ui);
        let escaped = shown.response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape));
        if cancel_reply || (escaped && state.editing.is_none()) {
            state.reply_to = None;
        }
        if cancel_reply {
            shown.response.request_focus();
        }
        if let Some(message) = shown.submitted {
            out.sent = Some(ChatOutgoingMessage::from_composer(
                message,
                state.reply_to.clone(),
            ));
            state.awaiting = Some(Awaiting::Send);
        }
        if let Some(message) = shown.submitted_now {
            out.sent_now = Some(ChatOutgoingMessage::from_composer(
                message,
                state.reply_to.clone(),
            ));
            state.awaiting = Some(Awaiting::Send);
        }
        if let Some(message) = shown.saved
            && let Some(id) = state.editing.clone()
        {
            out.edited = Some((id, ChatOutgoingMessage::from_composer(message, None)));
            state.awaiting = Some(Awaiting::Save);
        }
        if shown.cancelled {
            state.editing = None;
        }
        if shown.edit_last {
            state.editing = self
                .messages
                .iter()
                .rev()
                .find(|m| {
                    m.author_id.as_deref() == Some(self.current_user)
                        && !m.deleted
                        && has_written_text(m)
                })
                .map(|m| m.id.clone());
        }
        out.stopped |= shown.stopped;
        out.attach |= shown.attach;
        if shown.menu.is_some() {
            out.menu = shown.menu;
        }
    }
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
                    egui::RichText::new(label)
                        .font(theme.font(tokens.font_size_xs, Weight::Regular))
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

fn hash_of(value: &str) -> u64 {
    use std::hash::{Hash as _, Hasher as _};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}
