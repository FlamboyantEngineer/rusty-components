//! A chat transcript: a feed of messages that follows the latest, anchors the reader's message,
//! loads older history in place, jumps to the latest, the unread and a highlighted message,
//! moves by keyboard, announces arrivals and reports what the reader read
//! (`specs/CHAT-TRANSCRIPT.md`, after ui-components' `ChatTranscript`).

mod glide;
mod grouping;
mod message;
mod parts;
pub(crate) use parts::pulse_dots;
mod state;

use std::borrow::Cow;
use std::collections::HashSet;
use std::hash::Hash;

use egui::{
    Align, Frame, Id, Key, Layout, Margin, Modifiers, Rect, Response, Role, Stroke, Ui, UiBuilder,
    pos2, vec2,
};
use rusty_theme::{Size, Theme};

use crate::common::flag;
use crate::{Announcer, Button, Glyph, Politeness, Spinner, Variant, motion, strings};

pub(crate) use grouping::chat_timestamp;
pub use grouping::{ChatSequenceItem, GroupOptions, GroupableMessage, group_chat_messages};
pub use message::{
    ChatAuthor, ChatDelivery, ChatMessage, ChatMessageResponse, ChatOrigin, ChatQuoteData,
    ChatStatus, ChatVariant, ChatWidth, DeliveryPresentation, GroupPosition, TimePlacement,
};
pub use parts::{
    ChatDateSeparator, ChatQuote, ChatReadReceipts, ChatTypingIndicator, ChatUnreadDivider,
    chat_day_label,
};

use glide::Glide;
use state::{
    LostFocus, Memory, Notice, Paging, Seen, classify, group_notices, neighbour, renamed, window,
};

/// What the transcript knows of a message: who sent it and what to announce
/// (RC-CHAT-TRANSCRIPT-3.7). Its text borrows the host's where it can.
#[must_use]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TranscriptMessage<'a> {
    /// The author's display name; none for a system notice.
    pub author: Option<Cow<'a, str>>,
    /// Who it is from: the reader's own messages are not announced.
    pub origin: ChatOrigin,
    /// Whether it is complete: a streaming message is announced once it completes.
    pub status: ChatStatus,
    /// The text announced for it (its `summary`, else its content).
    pub text: Cow<'a, str>,
    /// An error, announced in place of the message.
    pub error: Option<Cow<'a, str>>,
}

impl<'a> TranscriptMessage<'a> {
    /// A complete message from `origin` announced as `text`.
    pub fn new(origin: ChatOrigin, text: impl Into<Cow<'a, str>>) -> Self {
        Self {
            author: None,
            origin,
            status: ChatStatus::Complete,
            text: text.into(),
            error: None,
        }
    }

    /// Its author's display name.
    pub fn author(mut self, author: impl Into<Cow<'a, str>>) -> Self {
        self.author = Some(author.into());
        self
    }

    /// Its status.
    pub fn status(mut self, status: ChatStatus) -> Self {
        self.status = status;
        self
    }

    /// Its error.
    pub fn error(mut self, error: Option<impl Into<Cow<'a, str>>>) -> Self {
        self.error = error.map(Into::into);
        self
    }
}

/// What a row of the transcript is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EntryKind<'a> {
    /// A message: an article in the feed's keyboard model.
    Message(TranscriptMessage<'a>),
    /// A part between messages: a separator, a divider, a typing indicator.
    Part,
}

/// One row of the transcript, by a key stable across frames.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TranscriptEntry<'a> {
    /// The row's key; a message's key is its id.
    pub key: Cow<'a, str>,
    /// A message or a part.
    pub kind: EntryKind<'a>,
}

impl<'a> TranscriptEntry<'a> {
    /// A message row.
    pub fn message(key: impl Into<Cow<'a, str>>, message: TranscriptMessage<'a>) -> Self {
        Self {
            key: key.into(),
            kind: EntryKind::Message(message),
        }
    }

    /// A part row.
    pub fn part(key: impl Into<Cow<'a, str>>) -> Self {
        Self {
            key: key.into(),
            kind: EntryKind::Part,
        }
    }

    fn message_ref(&self) -> Option<&TranscriptMessage<'a>> {
        match &self.kind {
            EntryKind::Message(message) => Some(message),
            EntryKind::Part => None,
        }
    }
}

/// The row the transcript asks the caller to draw; pass it to [`ChatMessage::row`].
#[derive(Clone, Debug)]
pub struct TranscriptRow {
    /// The row's index in the entries.
    pub index: usize,
    /// The row's key.
    pub key: String,
    pub(crate) id: Id,
    pub(crate) tab_stop: bool,
    pub(crate) position: (usize, Option<usize>),
    pub(crate) highlighted: bool,
    pub(crate) embedded: bool,
}

/// How the transcript moves as messages arrive (`scrollMode`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ScrollMode {
    /// Keeps the latest message in view while the reader is at the bottom. The default.
    #[default]
    Follow,
    /// Holds the reader's sent message at the top while the reply fills in below.
    Anchor,
}

/// The transcript's frame (`presentation`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TranscriptPresentation {
    /// No frame: the messages draw directly on the surrounding surface. The default.
    #[default]
    Embedded,
    /// Its own canvas in a rounded border.
    Framed,
}

/// What [`ChatTranscript::show`] reports.
#[derive(Debug)]
pub struct TranscriptResponse {
    /// The transcript.
    pub response: Response,
    /// The reader came near the top while older messages remain (`onLoadOlder`).
    pub load_older: bool,
    /// The newest message the reader has seen, once settled (`onRead`).
    pub read: Option<String>,
    /// Escape on a focused message (`onEscape`), as for moving to a composer.
    pub escaped: bool,
}

type Slot<'a> = Box<dyn FnOnce(&mut Ui) + 'a>;

/// A conversation: messages oldest first in a feed that is one tab stop, following the latest,
/// as ui-components' `ChatTranscript` (RC-CHAT-TRANSCRIPT-1). The host passes the rows'
/// keys and what it knows of each message, and draws each row in [`Self::show`]'s closure,
/// usually as a [`ChatMessage`] with [`ChatMessage::row`].
#[must_use = "show it with `.show(ui, ..)`"]
pub struct ChatTranscript<'a> {
    id_salt: egui::IdSalt,
    id: Id,
    entries: &'a [TranscriptEntry<'a>],
    label: Option<String>,
    scroll_mode: ScrollMode,
    replying: bool,
    has_older: bool,
    loading_older: bool,
    loading_initial: bool,
    highlighted: Option<&'a str>,
    first_unread: Option<&'a str>,
    virtualized: bool,
    kept: Option<&'a str>,
    texts: Option<&'a dyn Fn(usize) -> String>,
    presentation: TranscriptPresentation,
    conversation: Option<u64>,
    height: Option<f32>,
    inert: bool,
    empty: Option<Slot<'a>>,
    overlay: Option<Slot<'a>>,
}

/// The log's padding (`.ui-chat-transcript__log > viewport { padding: 12px }`).
const PADDING: f32 = 12.0;
/// The feed's row gap (`gap: 12px`).
const GAP: f32 = 12.0;
/// The history row's height and its padding below (`min-height: 24px; padding-block-end: 12px`).
const HISTORY: f32 = 24.0 + 12.0;

impl<'a> ChatTranscript<'a> {
    /// A transcript of `entries`, oldest first.
    pub fn new(id_salt: impl Hash + std::fmt::Debug, entries: &'a [TranscriptEntry<'a>]) -> Self {
        Self {
            id_salt: egui::IdSalt::new(id_salt),
            id: Id::NULL,
            entries,
            label: None,
            scroll_mode: ScrollMode::Follow,
            replying: false,
            has_older: false,
            loading_older: false,
            loading_initial: false,
            highlighted: None,
            first_unread: None,
            virtualized: false,
            kept: None,
            texts: None,
            presentation: TranscriptPresentation::Embedded,
            conversation: None,
            height: None,
            inert: false,
            empty: None,
            overlay: None,
        }
    }

    /// Reads the text announced for the message at an entry's index, in place of its
    /// [`TranscriptMessage::text`]: a text that takes joining is built for arrivals only.
    pub(crate) fn texts(mut self, texts: &'a dyn Fn(usize) -> String) -> Self {
        self.texts = Some(texts);
        self
    }

    /// Names the feed ("Conversation" by default).
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Follows the latest message or anchors the reader's (RC-CHAT-TRANSCRIPT-1.2, 1.5).
    pub fn scroll_mode(mut self, mode: ScrollMode) -> Self {
        self.scroll_mode = mode;
        self
    }

    /// A reply is running (`isReplying`): a message sent now that stops it is a steer, which
    /// keeps the view where it is rather than gliding (RC-CHAT-TRANSCRIPT-1.5).
    pub fn replying(mut self, replying: bool) -> Self {
        self.replying = replying;
        self
    }

    /// Older messages remain to load (RC-CHAT-TRANSCRIPT-4.1).
    pub fn has_older(mut self, has_older: bool) -> Self {
        self.has_older = has_older;
        self
    }

    /// Older messages are loading: a spinner above the feed (RC-CHAT-TRANSCRIPT-4.1).
    pub fn loading_older(mut self, loading: bool) -> Self {
        self.loading_older = loading;
        self
    }

    /// The opening history is loading: arrivals are not announced until it settles
    /// (RC-CHAT-TRANSCRIPT-1.6).
    pub fn loading_initial(mut self, loading: bool) -> Self {
        self.loading_initial = loading;
        self
    }

    /// Scrolls to, focuses and marks this message (RC-CHAT-TRANSCRIPT-4.3).
    pub fn highlighted(mut self, key: Option<&'a str>) -> Self {
        self.highlighted = key;
        self
    }

    /// The first unread message, for the unread bar (RC-CHAT-TRANSCRIPT-4.5).
    pub fn first_unread(mut self, key: Option<&'a str>) -> Self {
        self.first_unread = key;
        self
    }

    /// Draws only the rows near the view (RC-CHAT-TRANSCRIPT-1.6).
    pub fn virtualized(mut self, virtualized: bool) -> Self {
        self.virtualized = virtualized;
        self
    }

    /// Keeps this row drawn while virtualized, such as a message whose menu is open
    /// (RC-CHAT-TRANSCRIPT-1.6).
    pub fn keep(mut self, key: Option<&'a str>) -> Self {
        self.kept = key;
        self
    }

    /// Its frame (RC-CHAT-TRANSCRIPT-1.7).
    pub fn presentation(mut self, presentation: TranscriptPresentation) -> Self {
        self.presentation = presentation;
        self
    }

    /// Names the conversation: a new one starts the transcript over (RC-CHAT-TRANSCRIPT-3.7).
    pub fn conversation(mut self, id: impl Hash) -> Self {
        use std::hash::Hasher as _;
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        id.hash(&mut hasher);
        self.conversation = Some(hasher.finish());
        self
    }

    /// Its height; the space left by default.
    pub fn height(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }

    /// Makes the log unavailable while an overlay works (RC-CHAT-TRANSCRIPT-1.8).
    pub fn inert(mut self, inert: bool) -> Self {
        self.inert = inert;
        self
    }

    /// Drawn in the log while there are no rows, such as suggested first questions.
    pub fn empty_state(mut self, empty: impl FnOnce(&mut Ui) + 'a) -> Self {
        self.empty = Some(Box::new(empty));
        self
    }

    /// Drawn over the log (RC-CHAT-TRANSCRIPT-1.8).
    pub fn overlay(mut self, overlay: impl FnOnce(&mut Ui) + 'a) -> Self {
        self.overlay = Some(Box::new(overlay));
        self
    }

    /// The key of the entry at `index`.
    fn key_at(&self, index: usize) -> Option<&str> {
        self.entries.get(index).map(|entry| entry.key.as_ref())
    }

    /// The key of the entry at `index`, to keep.
    fn key_owned(&self, index: usize) -> Option<String> {
        self.key_at(index).map(str::to_owned)
    }

    /// Whether the entry at `index` is a part between messages, such as a date.
    fn is_part(&self, index: usize) -> bool {
        self.entries
            .get(index)
            .is_some_and(|entry| entry.message_ref().is_none())
    }

    /// Whether a row has this key.
    fn holds(&self, key: &str) -> bool {
        self.entries.iter().any(|entry| entry.key == key)
    }

    fn row_id(&self, key: &str) -> Id {
        self.id.with(("row", key))
    }

    /// Shows the transcript, drawing each row with `row`.
    pub fn show(
        self,
        ui: &mut Ui,
        mut row: impl FnMut(&mut Ui, &TranscriptRow),
    ) -> TranscriptResponse {
        self.show_rows(ui, &mut row)
    }

    // One copy of the body for every caller's closure (generic shell).
    fn show_rows(
        mut self,
        ui: &mut Ui,
        row: &mut dyn FnMut(&mut Ui, &TranscriptRow),
    ) -> TranscriptResponse {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let ctx = ui.ctx().clone();
        let now = ui.input(|i| i.time);
        self.id = ui.make_persistent_id(self.id_salt);
        let memory_id = self.id.with("memory");
        let mut memory: Memory = ctx
            .data_mut(|d| d.remove_temp(memory_id))
            .unwrap_or_else(|| Memory::fresh(self.conversation));
        let mut out = TranscriptResponse {
            response: ui.response(),
            load_older: false,
            read: None,
            escaped: false,
        };
        let announcer = Announcer::new(self.id.with("announcer"));

        self.begin(&mut memory, &ctx, now);

        self.follow_loading(&mut memory);

        // The highlighted message (RC-CHAT-TRANSCRIPT-4.3).
        let highlighted = self.follow_highlight(&mut memory, &ctx);

        // Which message has focus, and the keyboard model (RC-CHAT-TRANSCRIPT-3).
        let focused = ctx.memory(egui::Memory::focused);
        let message_keys: Vec<usize> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| e.message_ref().is_some())
            .map(|(i, _)| i)
            .collect();
        let focused_row = focused.and_then(|f| {
            message_keys
                .iter()
                .copied()
                .find(|&i| self.key_at(i).is_some_and(|key| self.row_id(key) == f))
        });
        if !self.inert {
            self.keyboard(ui, &mut memory, &message_keys, focused_row, &mut out);
        }
        self.follow_focus_key(&mut memory, ui, (focused, focused_row));
        self.restore_lost_focus(&mut memory, ui, focused);

        // The tab stop: the focused message while focus is in the feed, else the newest.
        let newest = message_keys.last().and_then(|&i| self.key_owned(i));
        let entry_key = memory
            .focus_key
            .clone()
            .filter(|k| self.entries.iter().any(|e| &e.key == k))
            .or(newest);

        // Layout estimates.
        let Estimates {
            heights,
            tops,
            feed_bottom,
            history,
        } = self.estimates(&memory);

        let height = self
            .height
            .unwrap_or_else(|| ui.available_height())
            .max(80.0);
        let width = ui.available_width();
        let viewport = height - 2.0;
        let index_of = |key: &str| self.entries.iter().position(|e| e.key == key);

        // The anchor's spacer keeps the scroll range (RC-CHAT-TRANSCRIPT-1.5).
        let anchor_index = memory.anchor.as_deref().and_then(index_of);
        if memory.anchor.is_some() && anchor_index.is_none() {
            memory.anchor = None;
        }
        let kept_space = memory.kept_space;
        let spacer = |feed_bottom: f32, anchor_top: Option<f32>| {
            anchor_top.map_or(kept_space, |top| {
                (viewport - PADDING - (feed_bottom - (top - PADDING))).max(0.0)
            })
        };
        let top_at = |index: usize| tops.get(index).copied().unwrap_or(feed_bottom);
        let height_at = |index: usize| heights.get(index).copied().unwrap_or_default();
        let content_estimate =
            feed_bottom + spacer(feed_bottom, anchor_index.map(top_at)) + PADDING;

        // Where the view starts this frame.
        let max_offset = |content: f32| (content - viewport).max(0.0);
        let pending_index = memory.pending_focus.as_deref().and_then(index_of);
        let offset = self.start_offset(
            &mut memory,
            (pending_index, anchor_index),
            (&top_at, &height_at),
            (viewport, max_offset(content_estimate)),
            now,
        );
        let offset_used = offset.clamp(0.0, max_offset(content_estimate));

        // Which rows to draw (RC-CHAT-TRANSCRIPT-1.6).
        let forced = self.forced_rows(&memory, highlighted);
        let shown = if self.virtualized {
            window(
                &tops,
                &heights,
                offset_used..offset_used + viewport,
                &forced,
            )
        } else {
            vec![true; self.entries.len()]
        };

        // The frame.
        let framed = self.presentation == TranscriptPresentation::Framed;
        let frame = if framed {
            Frame::new()
                .fill(theme.canvas())
                .stroke(Stroke::new(1.0, theme.border()))
                .corner_radius(rusty_theme::radius(tokens.radius))
                .inner_margin(Margin::same(1))
        } else {
            Frame::new().inner_margin(Margin::same(1))
        };
        // Each row's place among the messages, from 1; 0 for a part.
        let mut positions = vec![0; self.entries.len()];
        for (position, &index) in message_keys.iter().enumerate() {
            if let Some(slot) = positions.get_mut(index) {
                *slot = position + 1;
            }
        }
        let set_size = if self.has_older {
            None
        } else {
            Some(message_keys.len())
        };
        let mut measured: Vec<Option<(f32, f32)>> = vec![None; self.entries.len()];
        let mut anchor_top = None;
        let mut feed_end = PADDING + history;
        let label = self
            .label
            .clone()
            .unwrap_or_else(|| strings::CONVERSATION.to_owned());
        let embedded = !framed;
        let scroll_id = self.id.with("log");
        let mut empty = self.empty.take();
        let shown_frame = frame.show(ui, |ui| {
            ui.set_width((width - 2.0).max(0.0));
            ui.set_height(viewport);
            // The transcript places itself: no spring back from an offset past last frame's end.
            ui.spacing_mut().scroll.kinetic.rubber_band = false;
            let mut scroll = egui::ScrollArea::vertical()
                .id_salt(scroll_id)
                .auto_shrink([false, false])
                .max_height(viewport)
                .vertical_scroll_offset(offset_used);
            if self.inert {
                scroll = scroll.scroll_source(egui::scroll_area::ScrollSource::NONE);
            }
            scroll.show_viewport(ui, |ui, _view| {
                let origin = ui.max_rect().min.y;
                let mut builder = UiBuilder::new()
                    .max_rect(
                        ui.max_rect()
                            .shrink2(vec2(PADDING.min(ui.max_rect().width() / 2.0), 0.0)),
                    )
                    .layout(Layout::top_down(Align::Min))
                    .accessibility_role(Role::Feed)
                    .accessibility_label(label.clone());
                if self.inert {
                    builder = builder.disabled();
                }
                ui.scope_builder(builder, |ui| {
                    if self.loading_older {
                        ui.ctx().accesskit_node_builder(
                            ui.unique_id(),
                            egui::accesskit::Node::set_busy,
                        );
                    }
                    ui.spacing_mut().item_spacing.y = GAP;
                    ui.add_space(PADDING);
                    if history > 0.0 {
                        let (rect, _) = ui.allocate_exact_size(
                            vec2(ui.available_width(), 24.0),
                            egui::Sense::hover(),
                        );
                        if self.loading_older {
                            let spot = Rect::from_center_size(rect.center(), vec2(16.0, 16.0));
                            let spinner = ui.interact(
                                spot,
                                ui.unique_id().with("history"),
                                egui::Sense::hover(),
                            );
                            crate::common::access::widget_info(&spinner, &|| {
                                egui::WidgetInfo::labeled(
                                    Role::ProgressIndicator,
                                    true,
                                    strings::LOADING_OLDER_MESSAGES,
                                )
                            });
                            Spinner::new().size(16.0).paint(ui, spot);
                            if ui.is_rect_visible(spot) {
                                ui.ctx().request_repaint();
                            }
                        }
                    }
                    if self.entries.is_empty() {
                        if let Some(empty) = empty.take() {
                            empty(ui);
                        }
                        return;
                    }
                    let mut index = 0;
                    while let Some(entry) = self.entries.get(index) {
                        if !flag(&shown, index) {
                            let mut skip = 0.0;
                            while index < self.entries.len() && !flag(&shown, index) {
                                skip += height_at(index) + GAP;
                                index += 1;
                            }
                            // A run of undrawn rows keeps its whole room: the cursor stands
                            // past the gap before it, and `add_space` adds none of its own.
                            ui.add_space(skip);
                            continue;
                        }
                        let top = ui.cursor().min.y;
                        let context = TranscriptRow {
                            index,
                            key: entry.key.to_string(),
                            id: self.row_id(&entry.key),
                            tab_stop: entry_key.as_deref() == Some(entry.key.as_ref())
                                || memory.pending_focus.as_deref() == Some(entry.key.as_ref()),
                            position: (positions.get(index).copied().unwrap_or(0), set_size),
                            highlighted: highlighted == Some(entry.key.as_ref()),
                            embedded,
                        };
                        ui.push_id(("transcript-row", &entry.key), |ui| row(ui, &context));
                        let bottom = ui.min_rect().max.y.max(top);
                        let content_top = top - origin;
                        if let Some(slot) = measured.get_mut(index) {
                            *slot = Some((content_top, bottom - top));
                        }
                        if memory.anchor.as_deref() == Some(entry.key.as_ref()) {
                            anchor_top = Some(content_top);
                        }
                        index += 1;
                    }
                    feed_end = ui.min_rect().max.y - origin;
                    let space = spacer(feed_end, anchor_top);
                    if space > 0.0 {
                        ui.add_space(space);
                    }
                    ui.add_space(PADDING - GAP);
                });
            })
        });
        let scroll = shown_frame.inner;
        let log_rect = scroll.inner_rect;
        let content = scroll.content_size.y;
        let scrolled_to = scroll.state.clamped_offset().y;
        out.response = shown_frame.response;

        // Measurements.
        self.remember_heights(&mut memory, &measured);
        let previous_limit = (memory.content - memory.viewport).max(0.0);
        memory.viewport = viewport;
        memory.content = content;
        let limit = max_offset(content);

        // The reader's own scrolling (RC-CHAT-TRANSCRIPT-1.2).
        let moved = (scrolled_to - offset_used).abs();
        // An offset past last frame's end is clamped to it before the content grows.
        let clamped = offset_used > scrolled_to && scrolled_to >= previous_limit.min(limit) - 0.5;
        let at_bottom = scrolled_to >= limit - 2.0;
        if moved >= 1.0 && !clamped {
            follow_reader(&mut memory, at_bottom);
        }
        stop_at_press(ui, &mut memory, log_rect, at_bottom);
        if at_bottom {
            memory.unseen.clear();
        }
        let mut next = scrolled_to;
        // Settle this frame's position against what the rows measured.
        let measured_at = |index: usize| measured.get(index).copied().flatten();
        let actual_top = |key: &str| index_of(key).and_then(measured_at).map(|(t, _)| t);
        // A reply that fills the anchor's reserve is followed from then on.
        if let Some(top) = memory.anchor.as_deref().and_then(actual_top) {
            memory.kept_space = spacer(feed_end, Some(top));
            if memory.kept_space <= 0.0 && memory.following {
                memory.anchor = None;
            }
        }
        let gliding = memory.glide.is_some();
        let rows = Measured {
            index_of: &index_of,
            span_at: &measured_at,
            actual_top: &actual_top,
        };
        let target = self.settle_target(
            &mut memory,
            &rows,
            (scrolled_to, moved < 1.0),
            (viewport, limit),
            now,
        );
        if let Some(target) = target {
            let target = target.clamp(0.0, limit);
            if (target - scrolled_to).abs() > 0.5 {
                next = target;
                // A glide to the end moves on over the next frames; one that brings a message to the
                // top keeps it where it is while rows appear above it.
                if !gliding || memory.anchor.is_some() {
                    ctx.request_discard("chat transcript settles its scroll position");
                }
                ctx.request_repaint();
            }
        }
        memory.offset = next;
        // Once the anchor lets go, the space below shrinks to what the view still shows, so
        // scrolling back down stops at the conversation's end.
        if memory.anchor.is_none() {
            memory.kept_space = glide::trim(memory.kept_space, next + viewport, feed_end, PADDING);
        }
        // The first message in view, to keep the reader's place (RC-CHAT-TRANSCRIPT-4.2).
        memory.place = measured
            .iter()
            .enumerate()
            .find(|(_, m)| m.is_some_and(|(t, h)| t + h > next + PADDING))
            .and_then(|(i, m)| Some((self.key_owned(i)?, (*m)?.0 - next)));

        // Focus a row asked for.
        self.focus_pending(&mut memory, &ctx, &rows, (next, scrolled_to, limit));

        // Older history near the top (RC-CHAT-TRANSCRIPT-4.1).
        if self.has_older && !self.loading_older && !self.inert {
            out.load_older |= request_older(&mut memory, next < viewport);
        }

        // The overlays over the log: the unread bar, the jump button, the host's overlay.
        if !self.inert {
            self.unread_bar(ui, &mut memory, log_rect, &measured, next, &message_keys);
            let at_bottom = next >= limit - 2.0;
            if !at_bottom && memory.glide.is_none() && !self.entries.is_empty() {
                let unseen = memory.unseen.len();
                let label = if unseen > 0 {
                    strings::new_message_count(unseen)
                } else {
                    strings::JUMP_TO_LATEST.to_owned()
                };
                let button = if unseen > 0 {
                    Button::new(label).start_glyph(Glyph::ArrowDown)
                } else {
                    Button::icon(Glyph::ArrowDown, label)
                }
                .variant(Variant::Outline)
                .size(Size::Sm);
                let size = vec2(log_rect.width(), tokens.control_height_sm);
                let rect =
                    Rect::from_min_size(pos2(log_rect.min.x, log_rect.max.y - 12.0 - size.y), size);
                let mut child = ui.new_child(
                    UiBuilder::new()
                        .max_rect(rect)
                        .layout(Layout::top_down(Align::Center)),
                );
                if child
                    .push_id(self.id.with("jump"), |ui| ui.add(button))
                    .inner
                    .clicked()
                {
                    memory.following = true;
                    memory.anchor = None;
                    memory.unseen.clear();
                    memory.pending_focus = message_keys.last().and_then(|&i| self.key_owned(i));
                    ctx.request_repaint();
                }
            }
        }
        if let Some(overlay) = self.overlay.take() {
            show_overlay(ui, log_rect, overlay, self.inert);
        }

        // What the reader read (RC-CHAT-TRANSCRIPT-4.6).
        if self.inert {
            memory.candidate = None;
        } else {
            out.read = self.read_position(&ctx, &mut memory, &measured, next, viewport, now);
        }

        // Announcements, at most one a second (RC-CHAT-TRANSCRIPT-3.6).
        if !self.inert {
            announce(&ctx, &mut memory, announcer, now);
        }
        announcer.show(ui);

        ctx.data_mut(|d| d.insert_temp(memory_id, memory));
        out
    }

    /// Starts a frame: a new conversation starts everything over (RC-CHAT-TRANSCRIPT-3.7), and
    /// the entries' changes since last frame are recorded.
    fn begin(&self, memory: &mut Memory, ctx: &egui::Context, now: f64) {
        if self.conversation.is_some() && self.conversation != memory.conversation {
            *memory = Memory::fresh(self.conversation);
        }
        // The message that held focus left (RC-CHAT-TRANSCRIPT-3.1).
        if let Some(holder) = memory.holder.take_if(|key| !self.holds(key))
            && let Some(to) = neighbour(&memory.known, self.entries, &holder)
        {
            memory.lost_focus = Some(LostFocus {
                from: memory.last_focused,
                to,
                since: now,
            });
        }
        // The reader's message under the server's id is the message there was.
        if let Some(sent) = memory.sent.take_if(|key| !self.holds(key))
            && let Some(key) = renamed(
                &memory.known,
                self.entries,
                &sent,
                self.conversation.is_some(),
            )
        {
            memory.rename(&sent, key);
            memory.sent = Some(key.to_owned());
        }
        let mut changes = classify(&memory.known, self.entries);
        if changes.fresh && memory.started && !memory.known.is_empty() {
            *memory = Memory::fresh(self.conversation);
            changes = classify(&memory.known, self.entries);
        }
        let quiet = !memory.started || self.loading_initial || memory.known.is_empty();
        if memory.started && memory.known.is_empty() {
            // The first message of an empty conversation is no arrival, but may be renamed too.
            memory.sent = self
                .entries
                .iter()
                .rev()
                .find_map(|entry| Some((entry, entry.message_ref()?)))
                .filter(|(_, message)| message.origin == ChatOrigin::Sent)
                .map(|(entry, _)| entry.key.to_string());
        }
        let glides = !motion::reduced(ctx);
        self.track_changes(memory, &changes, quiet, glides.then_some(now));
        memory.was_replying = self.replying;
        if !self.loading_initial {
            memory.started = true;
        }
    }

    /// Announces history loading, and lets a new load be asked for once it ends
    /// (RC-CHAT-TRANSCRIPT-4.1).
    fn follow_loading(&self, memory: &mut Memory) {
        if self.loading_older && !memory.was_loading {
            memory
                .notices
                .push(Notice::Status(strings::LOADING_OLDER_MESSAGES.to_owned()));
        }
        if !self.loading_older && memory.was_loading {
            memory.load_requested = false;
        }
        memory.was_loading = self.loading_older;
    }

    /// The highlighted message, while the entries hold it: a new one stops following and takes
    /// the focus, in the middle of the view, or quietly while a search box steps through
    /// matches and keeps the focus.
    fn follow_highlight(&self, memory: &mut Memory, ctx: &egui::Context) -> Option<&'a str> {
        let highlighted = self
            .highlighted
            .filter(|key| self.entries.iter().any(|e| e.key == *key));
        if highlighted.map(str::to_owned) == memory.highlighted {
            return highlighted;
        }
        memory.highlighted = highlighted.map(str::to_owned);
        if let Some(key) = highlighted {
            memory.following = false;
            memory.anchor = None;
            memory.focus_center = true;
            memory.pending_focus = Some(key.to_owned());
            memory.quiet_focus = ctx.text_edit_focused().then(|| key.to_owned());
        }
        highlighted
    }

    /// Remembers the focused message, and forgets it once focus leaves the transcript; and the
    /// message focus goes from when it leaves, which keeps it while an overlay it opened has
    /// focus.
    fn follow_focus_key(
        &self,
        memory: &mut Memory,
        ui: &Ui,
        (focused, focused_row): (Option<Id>, Option<usize>),
    ) {
        let ctx = ui.ctx();
        let holding =
            focused_row.or_else(|| focused.and_then(|focused| self.row_holding(ctx, focused)));
        if let Some(index) = focused_row {
            memory.focus_key = self.key_owned(index);
        } else if focused.is_some() && holding.is_none() {
            memory.focus_key = None;
        }
        memory.last_focused = focused;
        let kept = self.kept.filter(|kept| self.holds(kept)).map(str::to_owned);
        let held = memory.holder.take();
        memory.holder = if let Some(index) = holding {
            self.key_owned(index)
        } else if let Some(focused) = focused {
            ctx.read_response(focused)
                .filter(|response| response.layer_id != ui.layer_id())
                .and_then(|_| kept.or(held))
        } else {
            kept
        };
    }

    /// Moves focus on once it is lost with the message that held it (RC-CHAT-TRANSCRIPT-3.1).
    /// egui drops the focus of what is no longer drawn a frame later, and an overlay hands it
    /// back once it closed; focus that went to something else by then stays there.
    fn restore_lost_focus(&self, memory: &mut Memory, ui: &Ui, focused: Option<Id>) {
        /// How long, in seconds, a closing overlay may keep the focus.
        const CLOSING: f64 = 1.0;
        let Some(LostFocus { from, to, since }) = memory.lost_focus.clone() else {
            return;
        };
        let elsewhere = focused
            .filter(|focused| from != Some(*focused))
            .and_then(|focused| ui.ctx().read_response(focused))
            .is_some_and(|response| response.layer_id == ui.layer_id());
        if self.inert || elsewhere || ui.input(|i| i.time) - since > CLOSING || !self.holds(&to) {
            memory.lost_focus = None;
        } else if focused.is_none() {
            memory.lost_focus = None;
            memory.pending_focus = Some(to);
            memory.focus_top = false;
        } else {
            ui.ctx().request_repaint();
        }
    }

    /// The layout's estimates: each row's height as measured, else the average, and the tops
    /// they give below the history line.
    fn estimates(&self, memory: &Memory) -> Estimates {
        let average = memory.average_height();
        let heights: Vec<f32> = self
            .entries
            .iter()
            .map(|e| {
                memory
                    .heights
                    .get(e.key.as_ref())
                    .copied()
                    .unwrap_or(average)
            })
            .collect();
        let history = if self.has_older || self.loading_older {
            HISTORY
        } else {
            0.0
        };
        let mut tops = Vec::with_capacity(heights.len());
        let mut y = PADDING + history;
        for height in &heights {
            tops.push(y);
            y += height + GAP;
        }
        let feed_bottom = if heights.is_empty() { y } else { y - GAP };
        Estimates {
            heights,
            tops,
            feed_bottom,
            history,
        }
    }

    /// Where the view starts this frame: at a row to focus, at the anchor, gliding or following
    /// to the end, or at the reader's place, up to `max`.
    fn start_offset(
        &self,
        memory: &mut Memory,
        (pending, anchor): (Option<usize>, Option<usize>),
        (top_at, height_at): (&dyn Fn(usize) -> f32, &dyn Fn(usize) -> f32),
        (viewport, max): (f32, f32),
        now: f64,
    ) -> f32 {
        if pending.is_some() || !(anchor.is_some() || memory.following) {
            memory.glide = None;
        }
        if let Some(index) = pending {
            return self.focus_offset(
                memory,
                top_at(index),
                height_at(index),
                memory.offset,
                viewport,
            );
        }
        if let Some(index) = anchor {
            let offset = top_at(index) - PADDING;
            return memory.glide.as_mut().map_or(offset, |glide| {
                glide.follow(offset);
                glide.at(offset, now).0
            });
        }
        if let Some(glide) = memory.glide.as_mut() {
            return glide.at(max, now).0;
        }
        if memory.following {
            return max;
        }
        if let Some((key, delta)) = &memory.place
            && let Some(index) = self.entries.iter().position(|e| e.key == key.as_str())
        {
            return top_at(index) - delta;
        }
        memory.offset
    }

    /// The rows drawn whatever the view shows (RC-CHAT-TRANSCRIPT-1.6): the focused, anchored,
    /// asked-for, highlighted and kept messages with the part before each, the last two, and
    /// the messages streaming.
    fn forced_rows(&self, memory: &Memory, highlighted: Option<&str>) -> HashSet<usize> {
        let mut forced: HashSet<usize> = HashSet::new();
        for key in [
            memory.focus_key.as_deref(),
            memory.anchor.as_deref(),
            memory.pending_focus.as_deref(),
            highlighted,
            self.kept,
        ]
        .into_iter()
        .flatten()
        {
            if let Some(index) = self.entries.iter().position(|e| e.key == key) {
                forced.insert(index);
                if let Some(before) = index.checked_sub(1)
                    && self.is_part(before)
                {
                    forced.insert(before);
                }
            }
        }
        forced.extend(self.entries.len().saturating_sub(2)..self.entries.len());
        for (index, entry) in self.entries.iter().enumerate() {
            if entry
                .message_ref()
                .is_some_and(|m| m.status == ChatStatus::Streaming)
            {
                forced.insert(index);
            }
        }
        forced
    }

    /// Remembers the heights the drawn rows measured.
    fn remember_heights(&self, memory: &mut Memory, measured: &[Option<(f32, f32)>]) {
        for (entry, m) in self.entries.iter().zip(measured) {
            if let Some((_, h)) = m {
                memory.heights.insert(entry.key.to_string(), *h);
            }
        }
    }

    /// Where the view settles against what the rows measured: a row to focus, the anchor while
    /// followed or still, the end while following, or the reader's place while `still`.
    fn settle_target(
        &self,
        memory: &mut Memory,
        rows: &Measured<'_>,
        (scrolled_to, still): (f32, bool),
        (viewport, limit): (f32, f32),
        now: f64,
    ) -> Option<f32> {
        let gliding = memory.glide.is_some();
        if let Some(index) = memory.pending_focus.as_deref().and_then(rows.index_of)
            && let Some((top, h)) = (rows.span_at)(index)
        {
            return Some(self.focus_offset(memory, top, h, scrolled_to, viewport));
        }
        if let Some(top) = memory.anchor.as_deref().and_then(rows.actual_top) {
            return (memory.following || still).then(|| {
                let target = top - PADDING;
                if let Some(glide) = memory.glide.as_mut() {
                    glide.follow(target);
                }
                Self::glide_to(memory, target, now)
            });
        }
        if memory.following {
            return Some(if gliding {
                Self::glide_to(memory, limit, now)
            } else {
                limit
            });
        }
        if still
            && let Some((key, delta)) = &memory.place
            && let Some(top) = (rows.actual_top)(key)
        {
            return Some(top - delta);
        }
        None
    }

    /// Focuses the row asked for once it is measured, in place unless it is focused quietly;
    /// once the view settles there, the ask is done, and a message revealed at the bottom
    /// leaves the view following from there (RC-CHAT-TRANSCRIPT-1.2).
    fn focus_pending(
        &self,
        memory: &mut Memory,
        ctx: &egui::Context,
        rows: &Measured<'_>,
        (next, scrolled_to, limit): (f32, f32, f32),
    ) {
        let Some(key) = memory.pending_focus.clone() else {
            return;
        };
        if (rows.index_of)(&key).and_then(rows.span_at).is_none() {
            return;
        }
        if memory.quiet_focus.as_deref() != Some(key.as_str()) {
            crate::common::focus_in_place(ctx, self.row_id(&key));
        }
        if (next - scrolled_to).abs() <= 0.5 {
            memory.following |= next >= limit - 2.0;
            memory.pending_focus = None;
            memory.quiet_focus = None;
            memory.focus_top = false;
            memory.focus_center = false;
        }
    }

    /// Records arrivals, older history, completions and failures (RC-CHAT-TRANSCRIPT-3.6, 4.4).
    /// Where the glide is this frame towards `target`, ending it there once its time is up.
    fn glide_to(memory: &mut Memory, target: f32, now: f64) -> f32 {
        let Some(glide) = memory.glide.as_mut() else {
            return target;
        };
        let (at, done) = glide.at(target, now);
        if done {
            memory.glide = None;
        }
        at
    }

    /// Whether the reader's message at `index` stopped the reply that was running: a steer
    /// (`isAfterStoppedReply`).
    fn steers(&self, memory: &Memory, index: usize) -> bool {
        memory.was_replying
            && self
                .entries
                .get(..index)
                .unwrap_or_default()
                .iter()
                .rev()
                .filter_map(TranscriptEntry::message_ref)
                .find(|message| message.origin != ChatOrigin::Sent)
                .is_some_and(|message| message.status == ChatStatus::Cancelled)
    }

    /// `newMessageAnnouncement` for the message at `index`.
    fn announcement(&self, index: usize, message: &TranscriptMessage<'_>) -> String {
        let author = if message.origin == ChatOrigin::System {
            None
        } else {
            message.author.as_deref()
        };
        match self.texts {
            Some(texts) => strings::new_message_announcement(author, &texts(index)),
            None => strings::new_message_announcement(author, &message.text),
        }
    }

    /// Records arrivals, older history, completions and failures (RC-CHAT-TRANSCRIPT-3.6, 4.4);
    /// a sent message glides to the top from `glide_from`'s time, or jumps without one.
    fn track_changes(
        &self,
        memory: &mut Memory,
        changes: &state::Changes,
        quiet: bool,
        glide_from: Option<f64>,
    ) {
        if changes.older > 0 && !quiet {
            memory.load_requested = false;
            memory
                .notices
                .push(Notice::Status(strings::older_messages_loaded(
                    changes.older,
                )));
        }
        let at_bottom = memory.offset >= (memory.content - memory.viewport).max(0.0) - 2.0;
        for &index in &changes.arrivals {
            let Some(entry) = self.entries.get(index) else {
                continue;
            };
            let Some(message) = entry.message_ref() else {
                continue;
            };
            if message.origin == ChatOrigin::Sent {
                memory.sent = Some(entry.key.to_string());
                memory.following = true;
                memory.unseen.clear();
                // A steer keeps the view, and any anchor, where they are.
                if self.scroll_mode == ScrollMode::Anchor && !self.steers(memory, index) {
                    memory.anchor = Some(entry.key.to_string());
                    memory.glide = glide_from.map(|time| Glide::new(memory.offset, time));
                }
                continue;
            }
            if quiet {
                continue;
            }
            if !(at_bottom && memory.following) && memory.anchor.is_none() {
                memory.unseen.insert(entry.key.to_string());
            }
            if let Some(error) = message.error.as_deref().filter(|e| !e.is_empty()) {
                memory.notices.push(Notice::Status(error.to_owned()));
            } else if message.status != ChatStatus::Streaming {
                memory
                    .notices
                    .push(Notice::Message(self.announcement(index, message)));
            }
        }
        if self.scroll_mode == ScrollMode::Follow {
            memory.anchor = None;
            memory.glide = None;
        }
        // Completions and failures of messages already there.
        let arrived: HashSet<usize> = changes.arrivals.iter().copied().collect();
        let mut seen = std::collections::HashMap::new();
        for (index, entry) in self.entries.iter().enumerate() {
            let Some(message) = entry.message_ref() else {
                continue;
            };
            let now = Seen {
                status: message.status,
                error: message
                    .error
                    .as_deref()
                    .filter(|e| !e.is_empty())
                    .map(str::to_owned),
            };
            if let Some(before) = memory.seen.get(entry.key.as_ref())
                && !arrived.contains(&index)
                && !quiet
            {
                if now.error.is_some() && now.error != before.error {
                    memory
                        .notices
                        .push(Notice::Status(now.error.clone().unwrap_or_default()));
                } else if before.status == ChatStatus::Streaming
                    && now.status == ChatStatus::Complete
                    && message.origin != ChatOrigin::Sent
                {
                    memory
                        .notices
                        .push(Notice::Message(self.announcement(index, message)));
                }
            }
            seen.insert(entry.key.to_string(), now);
        }
        memory.seen = seen;
        memory.known = self
            .entries
            .iter()
            .filter(|e| e.message_ref().is_some())
            .enumerate()
            .map(|(place, e)| (e.key.to_string(), place))
            .collect();
        let Memory { unseen, known, .. } = memory;
        unseen.retain(|key| known.contains_key(key));
    }

    /// The row drawn last frame that holds the focused control, if any; not one an overlay over
    /// the row holds.
    fn row_holding(&self, ctx: &egui::Context, focused: Id) -> Option<usize> {
        let control = ctx.read_response(focused)?;
        self.entries.iter().position(|e| {
            e.message_ref().is_some()
                && self.row_id(&e.key) != focused
                && ctx.read_response(self.row_id(&e.key)).is_some_and(|row| {
                    row.layer_id == control.layer_id && row.rect.contains_rect(control.rect)
                })
        })
    }

    /// Up, Down, Home, End, Enter, Escape and the page keys on a focused message
    /// (RC-CHAT-TRANSCRIPT-3.2 to 3.5).
    fn keyboard(
        &self,
        ui: &Ui,
        memory: &mut Memory,
        messages: &[usize],
        focused_row: Option<usize>,
        out: &mut TranscriptResponse,
    ) {
        let ctx = ui.ctx();
        let now = ui.input(|i| i.time);
        // Escape: egui drops focus before the pass, so read it against last frame's focus.
        if ui.input(|i| i.key_pressed(Key::Escape))
            && let Some(last) = memory.last_focused
        {
            if messages
                .iter()
                .any(|&i| self.key_at(i).is_some_and(|key| self.row_id(key) == last))
            {
                out.escaped = true;
                ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
            } else if let Some(index) = self.row_holding(ctx, last) {
                memory.pending_focus = self.key_owned(index);
                memory.focus_top = false;
                ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
            }
        }
        // A paging request settles once scrolling paused (RC-CHAT-TRANSCRIPT-3.5).
        if let Some(paging) = memory.paging.clone() {
            let still = focused_row
                .and_then(|i| self.key_at(i))
                .is_some_and(|key| key == paging.from);
            if !still {
                memory.paging = None;
            } else if now - paging.at >= 0.15 {
                memory.paging = None;
                let view_top = memory.offset + PADDING;
                let mut target = None;
                for &index in messages {
                    let Some(key) = self.key_at(index) else {
                        continue;
                    };
                    let h = memory.heights.get(key).copied().unwrap_or(48.0);
                    let top = self.top_of(memory, index);
                    if top >= view_top - 0.5 || top + h > view_top {
                        target = Some(key.to_owned());
                        break;
                    }
                }
                if let Some(target) = target {
                    let id = self.row_id(&target);
                    memory.focus_key = Some(target);
                    // The rows stay where the key scrolled them.
                    crate::common::focus_in_place(ctx, id);
                }
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(150));
            }
        }
        let Some(current) = focused_row else {
            return;
        };
        let position = messages.iter().position(|&i| i == current).unwrap_or(0);
        let mut go = |target: Option<usize>, top: bool| {
            if let Some(&index) = target.and_then(|p| messages.get(p)) {
                memory.pending_focus = self.key_owned(index);
                memory.focus_top = top;
                memory.following = false;
                memory.anchor = None;
            }
        };
        let pressed = |key: Key| ui.input_mut(|i| i.consume_key(Modifiers::NONE, key));
        if pressed(Key::ArrowUp) {
            go(position.checked_sub(1), false);
            ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
        } else if pressed(Key::ArrowDown) {
            go(Some((position + 1).min(messages.len() - 1)), false);
            ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
        } else if pressed(Key::Home) {
            go(Some(0), true);
        } else if pressed(Key::End) {
            go(Some(messages.len() - 1), false);
        } else if pressed(Key::Enter) {
            // Into the message's controls: the next focusable widget is its first.
            ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::Next));
        } else if let Some(key) = [Key::PageDown, Key::PageUp]
            .into_iter()
            .find(|key| pressed(*key))
        {
            let down = key == Key::PageDown;
            let step = (memory.viewport - 40.0).max(40.0);
            let limit = (memory.content - memory.viewport).max(0.0);
            memory.offset = if down {
                (memory.offset + step).min(limit)
            } else {
                (memory.offset - step).max(0.0)
            };
            memory.following = memory.offset >= limit - 2.0;
            memory.anchor = None;
            memory.place = None;
            memory.paging = Some(Paging {
                from: self.key_owned(current).unwrap_or_default(),
                at: now,
            });
            ctx.request_repaint_after(std::time::Duration::from_millis(150));
        }
    }

    /// A row's top from last frame's measurements.
    fn top_of(&self, memory: &Memory, index: usize) -> f32 {
        let average = memory.average_height();
        let history = if self.has_older || self.loading_older {
            HISTORY
        } else {
            0.0
        };
        PADDING
            + history
            + self
                .entries
                .get(..index)
                .unwrap_or_default()
                .iter()
                .map(|e| {
                    memory
                        .heights
                        .get(e.key.as_ref())
                        .copied()
                        .unwrap_or(average)
                        + GAP
                })
                .sum::<f32>()
    }

    /// The offset that brings a row being focused into view: its top at the top for Home, a
    /// highlight or a row taller than the view, the middle for a highlight, else just enough.
    fn focus_offset(
        &self,
        memory: &Memory,
        top: f32,
        height: f32,
        offset: f32,
        viewport: f32,
    ) -> f32 {
        let room = viewport - 2.0 * PADDING;
        if memory.focus_center {
            if height > room {
                top - PADDING
            } else {
                top + height / 2.0 - viewport / 2.0
            }
        } else if memory.focus_top || height > room {
            // A separator right before it comes into view with it.
            let before = memory
                .pending_focus
                .as_deref()
                .and_then(|k| self.entries.iter().position(|e| e.key == k))
                .and_then(|i| i.checked_sub(1))
                .filter(|&before| self.is_part(before))
                .and_then(|before| self.key_at(before))
                .map_or(0.0, |key| {
                    memory.heights.get(key).copied().unwrap_or(0.0) + GAP
                });
            top - PADDING - before
        } else if top < offset + PADDING {
            top - PADDING
        } else if top + height > offset + viewport - PADDING {
            top + height - viewport + PADDING
        } else {
            offset
        }
    }

    /// The unread bar while the first unread message is wholly above the view
    /// (RC-CHAT-TRANSCRIPT-4.5).
    fn unread_bar(
        &self,
        ui: &mut Ui,
        memory: &mut Memory,
        log: Rect,
        measured: &[Option<(f32, f32)>],
        offset: f32,
        messages: &[usize],
    ) {
        let Some(first) = self
            .first_unread
            .and_then(|key| self.entries.iter().position(|e| e.key == key))
        else {
            return;
        };
        let bottom = measured.get(first).copied().flatten().map_or_else(
            || self.top_of(memory, first) + 48.0,
            |(top, height)| top + height,
        );
        if bottom > offset {
            return;
        }
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let count = messages.iter().filter(|&&i| i >= first).count();
        let words = strings::unread_message_count(count);
        // `top: 8px; padding: 4px 4px 4px 12px; gap: 8px`, centred.
        let text = crate::common::galley(
            ui,
            words.as_str(),
            theme.font(tokens.font_size_sm, rusty_theme::Weight::Regular),
        );
        let last: f32 = ui
            .data(|d| d.get_temp(self.id.with("unread-width")))
            .unwrap_or(text.size().x + 100.0);
        let height = tokens.control_height_xs + 8.0;
        let rect = Rect::from_center_size(
            pos2(log.center().x, log.min.y + 8.0 + height / 2.0),
            vec2(last, height),
        );
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(Rect::from_min_size(rect.min, vec2(log.width(), height)))
                .layout(Layout::left_to_right(Align::Center)),
        );
        let background = child.painter().add(egui::Shape::Noop);
        child.spacing_mut().item_spacing.x = 8.0;
        child.add_space(12.0);
        child.label(
            egui::RichText::new(&words)
                .font(theme.font(tokens.font_size_sm, rusty_theme::Weight::Regular))
                .color(theme.text()),
        );
        let jump = child
            .push_id(self.id.with("unread-jump"), |ui| {
                ui.add(
                    Button::new(strings::JUMP_TO_UNREAD)
                        .start_glyph(Glyph::ArrowUp)
                        .variant(Variant::Ghost)
                        .size(Size::Xs),
                )
            })
            .inner;
        let used = child.min_rect().width() + 4.0;
        let bar = Rect::from_min_size(rect.min, vec2(used, height));
        let shadow = crate::common::overlay_frame(&theme).shadow;
        child.painter().set(
            background,
            egui::Shape::Vec(vec![
                shadow
                    .as_shape(bar, rusty_theme::radius(tokens.radius_full.min(127.0)))
                    .into(),
                egui::epaint::RectShape::new(
                    bar,
                    rusty_theme::radius(tokens.radius_full.min(127.0)),
                    theme.raised(),
                    Stroke::new(1.0, theme.border()),
                    egui::StrokeKind::Inside,
                )
                .into(),
            ]),
        );
        if (used - last).abs() > 0.5 {
            ui.data_mut(|d| d.insert_temp(self.id.with("unread-width"), used));
            ui.ctx().request_repaint();
        }
        if jump.clicked() {
            memory.pending_focus = self.key_owned(first);
            memory.focus_top = true;
            memory.following = false;
            memory.anchor = None;
        }
    }

    /// The newest message at least half in view (or half the view for a taller one) or focused,
    /// once it stayed the newest seen for half a second (RC-CHAT-TRANSCRIPT-4.6).
    fn read_position(
        &self,
        ctx: &egui::Context,
        memory: &mut Memory,
        measured: &[Option<(f32, f32)>],
        offset: f32,
        viewport: f32,
        now: f64,
    ) -> Option<String> {
        let view = offset..offset + viewport;
        let reported = memory
            .reported
            .as_deref()
            .and_then(|k| self.entries.iter().position(|e| e.key == k));
        let focused = memory
            .focus_key
            .as_deref()
            .and_then(|k| self.entries.iter().position(|e| e.key == k));
        let newest = measured
            .iter()
            .enumerate()
            .filter(|(i, _)| {
                self.entries
                    .get(*i)
                    .is_some_and(|e| e.message_ref().is_some())
            })
            .filter_map(|(i, m)| {
                let (top, height) = (*m)?;
                let visible = (top + height).min(view.end) - top.max(view.start);
                let needed = (height / 2.0).min(viewport / 2.0);
                (visible >= needed || focused == Some(i)).then_some(i)
            })
            .max()?;
        if reported.is_some_and(|r| r >= newest) {
            memory.candidate = None;
            return None;
        }
        let key = self.key_owned(newest)?;
        match &memory.candidate {
            Some((candidate, since)) if *candidate == key => {
                if now - since >= 0.5 {
                    memory.candidate = None;
                    memory.reported = Some(key.clone());
                    return Some(key);
                }
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(0.5 - (now - since)));
            }
            _ => {
                memory.candidate = Some((key, now));
                ctx.request_repaint_after(std::time::Duration::from_millis(500));
            }
        }
        None
    }
}

/// The layout's estimates of the rows' heights and tops, where the feed ends and the history
/// line's height.
struct Estimates {
    heights: Vec<f32>,
    tops: Vec<f32>,
    feed_bottom: f32,
    history: f32,
}

/// What the rows measured this frame, by place and by key.
struct Measured<'m> {
    index_of: &'m dyn Fn(&str) -> Option<usize>,
    span_at: &'m dyn Fn(usize) -> Option<(f32, f32)>,
    actual_top: &'m dyn Fn(&str) -> Option<f32>,
}

/// A press on the log stops a glide too, which keeps what the reader presses under the pointer.
fn stop_at_press(ui: &Ui, memory: &mut Memory, log_rect: Rect, at_bottom: bool) {
    if memory.glide.is_some()
        && ui.input(|input| input.pointer.any_pressed())
        && ui.rect_contains_pointer(log_rect)
    {
        follow_reader(memory, at_bottom);
        memory.place = None;
    }
}

/// The reader's own scroll or press stops a glide (`readerInputs`): the view follows only from the
/// bottom, and lets go of the anchor and of a row to center elsewhere.
fn follow_reader(memory: &mut Memory, at_bottom: bool) {
    memory.glide = None;
    memory.following = at_bottom;
    if !at_bottom {
        memory.anchor = None;
    }
    memory.pending_focus.take_if(|_| memory.focus_center);
}

/// Asks once for older history while the view is `near_top` (RC-CHAT-TRANSCRIPT-4.1), and again
/// after it left. Tells whether it asks now.
fn request_older(memory: &mut Memory, near_top: bool) -> bool {
    if !near_top {
        memory.load_requested = false;
        return false;
    }
    let asks = !memory.load_requested;
    memory.load_requested = true;
    asks
}

/// Announces the notices gathered, at most once a second (RC-CHAT-TRANSCRIPT-3.6).
fn announce(ctx: &egui::Context, memory: &mut Memory, announcer: Announcer, now: f64) {
    if memory.notices.is_empty() {
        return;
    }
    let wait = 1.0 - (now - memory.announced_at);
    if wait <= 0.0 {
        let text = group_notices(&memory.notices);
        memory.notices.clear();
        memory.announced_at = now;
        announcer.announce(ctx, text, Politeness::Polite);
    } else {
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
    }
}

/// Shows the host's overlay over the log, centred, over a near solid canvas while the
/// transcript is inert.
fn show_overlay(ui: &mut Ui, log_rect: Rect, overlay: Slot<'_>, inert: bool) {
    let theme = Theme::of(ui);
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(log_rect)
            .layout(Layout::centered_and_justified(egui::Direction::TopDown)),
    );
    if inert {
        child.painter().rect_filled(
            log_rect,
            0.0,
            Theme::mix(
                egui::Color32::TRANSPARENT,
                theme.canvas(),
                theme.tokens.tint_solid,
            ),
        );
    }
    child.with_layout(
        Layout::centered_and_justified(egui::Direction::TopDown),
        overlay,
    );
}
