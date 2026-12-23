//! `ChatMessage`: one message of a conversation, with its author, time, content, markers,
//! delivery, error, quote, actions, reactions and readers (RC-CHAT-TRANSCRIPT-2).

use std::borrow::Cow;

use egui::{
    Align, Frame, Id, Layout, Margin, Rect, Response, Role, Sense, Stroke, Ui, UiBuilder, pos2,
    vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::{
    Avatar, Bubble, BubbleVariant, Button, Glyph, MessageAlign, PresenceStatus, RelativeTime,
    Variant,
    common::{
        galley,
        memory::{keep_drawn, recall_drawn},
    },
    relative_time::{RelativeDescription, describe_relative_time},
    strings,
};

use super::{TranscriptRow, parts::ChatQuote};

/// Who a message is from, relative to the reader (`origin`, `data-origin`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ChatOrigin {
    /// Sent by the reader, on the end side.
    Sent,
    /// From someone else, on the start side. The default.
    #[default]
    Received,
    /// A system notice, centred and muted.
    System,
}

/// Whether a message is complete (`status`, `data-status`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ChatStatus {
    /// Complete. The default.
    #[default]
    Complete,
    /// Still streaming in: busy.
    Streaming,
    /// Failed: the bubble is outlined in the danger color.
    Error,
    /// Stopped by the reader: keeps its partial content and says "Stopped".
    Cancelled,
}

/// Where a message the reader sent has got to (`delivery`, `data-delivery`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChatDelivery {
    /// On its way: a clock.
    Sending,
    /// Sent: a check.
    Sent,
    /// Delivered: a check in a circle.
    Delivered,
    /// Read: an eye.
    Read,
    /// Not sent: an error glyph in the danger color.
    Failed,
}

impl ChatDelivery {
    /// The provider's `chatDelivery` words.
    pub fn label(self) -> &'static str {
        match self {
            Self::Sending => "Sending",
            Self::Sent => "Sent",
            Self::Delivered => "Delivered",
            Self::Read => "Read",
            Self::Failed => "Not sent",
        }
    }

    fn glyph(self) -> Glyph {
        match self {
            Self::Sending => Glyph::Clock,
            Self::Sent => Glyph::Check,
            Self::Delivered => Glyph::CheckCircle,
            Self::Read => Glyph::Eye,
            Self::Failed => Glyph::ExclamationCircle,
        }
    }
}

/// How a sending message shows it is on its way (`deliveryPresentation`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DeliveryPresentation {
    /// The Sending glyph and words. The default.
    #[default]
    Label,
    /// The content dimmed; the words only in the message's name.
    Fade,
}

/// A message's place in a run of messages by one author (`groupPosition`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum GroupPosition {
    /// Alone. The default.
    #[default]
    Single,
    /// The first of a run: avatar and name.
    First,
    /// Inside a run: no avatar or name, the time beside it on hover and focus.
    Middle,
    /// The last of a run, as `Middle`.
    Last,
}

impl GroupPosition {
    fn continues(self) -> bool {
        matches!(self, Self::Middle | Self::Last)
    }
}

/// How a message's content is drawn (`variant`, `data-variant`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ChatVariant {
    /// On a bubble. The default.
    #[default]
    Bubble,
    /// As text on the page; a received one fills the width.
    Plain,
}

/// How wide a message may grow (`width`, `data-width`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChatWidth {
    /// Up to 85 % of the transcript, keeping a margin away from the author.
    Inset,
    /// The whole width.
    Full,
}

/// Where a message shows its time (`timePlacement`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TimePlacement {
    /// In the header, after the name. The default.
    #[default]
    Header,
    /// In the footer, shown while the message is hovered or holds focus.
    Footer,
    /// In a tooltip over the message.
    Tooltip,
    /// Nowhere (still in the message's name).
    None,
}

/// A message's author: a name, the avatar's initials and color key, and a presence.
#[must_use]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatAuthor {
    /// The display name; "Unnamed" when blank.
    pub name: String,
    /// The avatar's initials, from the name by default.
    pub initials: Option<String>,
    /// The key the avatar's color is picked by, the name by default.
    pub color_key: Option<String>,
    /// A presence shown on the avatar, and named with it.
    pub status: Option<PresenceStatus>,
}

impl ChatAuthor {
    /// An author named `name`.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }

    /// The avatar's initials.
    pub fn initials(mut self, initials: impl Into<String>) -> Self {
        self.initials = Some(initials.into());
        self
    }

    /// The key the avatar's color is picked by.
    pub fn color_key(mut self, key: impl Into<String>) -> Self {
        self.color_key = Some(key.into());
        self
    }

    /// A presence on the avatar (RC-CHAT-TRANSCRIPT-2.5).
    pub fn status(mut self, status: PresenceStatus) -> Self {
        self.status = Some(status);
        self
    }

    /// The name shown: the name, or "Unnamed" when blank.
    pub fn display_name(&self) -> &str {
        if self.name.trim().is_empty() {
            strings::UNNAMED
        } else {
            &self.name
        }
    }

    fn avatar(&self) -> Avatar {
        let mut avatar = Avatar::new(self.display_name()).size(Size::Sm);
        if let Some(initials) = &self.initials {
            avatar = avatar.initials(initials.clone());
        }
        if let Some(key) = &self.color_key {
            avatar = avatar.color_key(key.clone());
        }
        match self.status {
            Some(status) => avatar.status(status),
            None => avatar.decorative(true),
        }
    }
}

/// A quoted message (`ChatQuoteData`).
#[must_use]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatQuoteData {
    /// Who wrote the quoted message.
    pub author_name: String,
    /// A line of it.
    pub excerpt: String,
    /// The quoted message, which a press jumps to.
    pub message_id: Option<String>,
}

impl ChatQuoteData {
    /// A quote of `excerpt` by `author_name`.
    pub fn new(author_name: impl Into<String>, excerpt: impl Into<String>) -> Self {
        Self {
            author_name: author_name.into(),
            excerpt: excerpt.into(),
            message_id: None,
        }
    }

    /// The quoted message, which makes the quote a button.
    pub fn message_id(mut self, id: impl Into<String>) -> Self {
        self.message_id = Some(id.into());
        self
    }
}

/// What [`ChatMessage::show`] reports.
#[derive(Debug)]
pub struct ChatMessageResponse<R> {
    /// The article.
    pub response: Response,
    /// What the content closure returned; none for a deleted message.
    pub inner: Option<R>,
    /// Retry was pressed (`onRetry`).
    pub retry: bool,
    /// The quote was pressed, with the quoted message's id (`onQuotePress`).
    pub quote_pressed: Option<String>,
}

type Slot<'a> = Box<dyn FnOnce(&mut Ui) + 'a>;
/// A part of the header, drawn in reading order.
type HeaderPart<'a> = Box<dyn FnOnce(&mut Ui) + 'a>;
/// A part of the footer; true when it was a pressed Retry.
type FooterPart<'a> = Box<dyn FnOnce(&mut Ui) -> bool + 'a>;

/// One message of a conversation: the author's avatar and name, a relative time, the content on
/// a bubble, its actions, footer markers, delivery, error, reactions and readers, as
/// ui-components' `ChatMessage` (RC-CHAT-TRANSCRIPT-2). Inside a [`ChatTranscript`], pass the
/// row it draws with [`ChatMessage::row`].
///
/// [`ChatTranscript`]: crate::ChatTranscript
#[must_use = "show it with `.show(ui, ..)`"]
pub struct ChatMessage<'a> {
    id: Cow<'a, str>,
    origin: ChatOrigin,
    status: ChatStatus,
    awaiting_response: bool,
    author: Option<ChatAuthor>,
    time: Option<Cow<'a, str>>,
    now: f64,
    utc_offset_minutes: i32,
    group: GroupPosition,
    delivery: Option<ChatDelivery>,
    delivery_presentation: DeliveryPresentation,
    error: Option<Cow<'a, str>>,
    retry: bool,
    edited: bool,
    deleted: bool,
    quote: Option<ChatQuoteData>,
    variant: ChatVariant,
    width: Option<ChatWidth>,
    show_avatar: bool,
    show_author_name: bool,
    time_placement: TimePlacement,
    collapse_footer_time: bool,
    streaming_caret: bool,
    caret_in_text: bool,
    embedded: bool,
    row: Option<&'a TranscriptRow>,
    actions: Option<Slot<'a>>,
    actions_held: bool,
    reactions: Option<Slot<'a>>,
    readers: Option<Slot<'a>>,
}

/// What the message remembers between frames.
#[derive(Clone, Copy, Debug, Default)]
struct Memory {
    rect: Option<Rect>,
    bubble: Option<Rect>,
    /// The actions bar as drawn last frame: it floats outside the message's rect, so the pointer
    /// or focus on it still counts as on the message (RC-CHAT-TRANSCRIPT-2.7).
    actions: Option<Rect>,
    actions_width: f32,
    readers_width: f32,
    reactions_width: f32,
    /// The reader clicked it: it takes focus.
    takes_focus: bool,
}

impl<'a> ChatMessage<'a> {
    /// A message whose logical id is `id`.
    pub fn new(id: impl Into<Cow<'a, str>>) -> Self {
        Self {
            id: id.into(),
            origin: ChatOrigin::Received,
            status: ChatStatus::Complete,
            awaiting_response: false,
            author: None,
            time: None,
            now: 0.0,
            utc_offset_minutes: 0,
            group: GroupPosition::Single,
            delivery: None,
            delivery_presentation: DeliveryPresentation::Label,
            error: None,
            retry: false,
            edited: false,
            deleted: false,
            quote: None,
            variant: ChatVariant::Bubble,
            width: None,
            show_avatar: true,
            show_author_name: true,
            time_placement: TimePlacement::Header,
            collapse_footer_time: false,
            streaming_caret: false,
            caret_in_text: false,
            embedded: false,
            row: None,
            actions: None,
            actions_held: false,
            reactions: None,
            readers: None,
        }
    }

    /// Who it is from (RC-CHAT-TRANSCRIPT-2.2).
    pub fn origin(mut self, origin: ChatOrigin) -> Self {
        self.origin = origin;
        self
    }

    /// Whether it is complete (RC-CHAT-TRANSCRIPT-2.2).
    pub fn status(mut self, status: ChatStatus) -> Self {
        self.status = status;
        self
    }

    /// A streaming message waiting for the reader: not busy, so its controls stay available.
    pub fn awaiting_response(mut self, awaiting: bool) -> Self {
        self.awaiting_response = awaiting;
        self
    }

    /// Its author: avatar and name.
    pub fn author(mut self, author: ChatAuthor) -> Self {
        self.author = Some(author);
        self
    }

    /// When it was written (an ISO 8601 date and time), read against [`Self::now`].
    pub fn time(mut self, time: impl Into<Cow<'a, str>>) -> Self {
        self.time = Some(time.into());
        self
    }

    /// Now, in seconds since 1970 (UTC), for the relative time.
    pub fn now(mut self, now: f64) -> Self {
        self.now = now;
        self
    }

    /// The reader's clock offset east of UTC when it was written, in minutes, for its absolute
    /// time; UTC by default (RC-CHAT-TRANSCRIPT-2.15).
    pub fn utc_offset_minutes(mut self, minutes: i32) -> Self {
        self.utc_offset_minutes = minutes;
        self
    }

    /// Its place in a run by one author (RC-CHAT-TRANSCRIPT-2.6).
    pub fn group_position(mut self, position: GroupPosition) -> Self {
        self.group = position;
        self
    }

    /// Where a message the reader sent has got to (RC-CHAT-TRANSCRIPT-2.8).
    pub fn delivery(mut self, delivery: ChatDelivery) -> Self {
        self.delivery = Some(delivery);
        self
    }

    /// How a sending message shows it (RC-CHAT-TRANSCRIPT-2.8).
    pub fn delivery_presentation(mut self, presentation: DeliveryPresentation) -> Self {
        self.delivery_presentation = presentation;
        self
    }

    /// An error after the content (RC-CHAT-TRANSCRIPT-2.9).
    pub fn error(mut self, error: Option<impl Into<Cow<'a, str>>>) -> Self {
        self.error = error
            .map(Into::into)
            .filter(|e: &Cow<'a, str>| !e.is_empty());
        self
    }

    /// Offers Retry on a failed message or with an error (`onRetry`).
    pub fn retry(mut self, retry: bool) -> Self {
        self.retry = retry;
        self
    }

    /// Marks it edited (RC-CHAT-TRANSCRIPT-2.10).
    pub fn edited(mut self, edited: bool) -> Self {
        self.edited = edited;
        self
    }

    /// Replaces its content with "Message deleted" (RC-CHAT-TRANSCRIPT-2.10).
    pub fn deleted(mut self, deleted: bool) -> Self {
        self.deleted = deleted;
        self
    }

    /// A quoted message before the content (RC-CHAT-TRANSCRIPT-2.11).
    pub fn quote(mut self, quote: ChatQuoteData) -> Self {
        self.quote = Some(quote);
        self
    }

    /// On a bubble or as plain text (RC-CHAT-TRANSCRIPT-2.13).
    pub fn variant(mut self, variant: ChatVariant) -> Self {
        self.variant = variant;
        self
    }

    /// How wide it may grow; full for a plain received message, inset otherwise.
    pub fn width(mut self, width: ChatWidth) -> Self {
        self.width = Some(width);
        self
    }

    /// Shows the author's avatar (default true).
    pub fn show_avatar(mut self, show: bool) -> Self {
        self.show_avatar = show;
        self
    }

    /// Shows the author's name (default true).
    pub fn show_author_name(mut self, show: bool) -> Self {
        self.show_author_name = show;
        self
    }

    /// Where the time shows (RC-CHAT-TRANSCRIPT-2.13).
    pub fn time_placement(mut self, placement: TimePlacement) -> Self {
        self.time_placement = placement;
        self
    }

    /// A footer holding only the time takes no room until it shows.
    pub fn collapse_footer_time(mut self, collapse: bool) -> Self {
        self.collapse_footer_time = collapse;
        self
    }

    /// Draws `▍` after a received message's content while it streams.
    pub fn streaming_caret(mut self, caret: bool) -> Self {
        self.streaming_caret = caret;
        self
    }

    /// Draws a received bubble as a faint wash over the surface below, for an embedded transcript.
    pub fn embedded(mut self, embedded: bool) -> Self {
        self.embedded = embedded;
        self
    }

    /// The transcript row it draws, which gives it its tab stop, position and highlight
    /// (RC-CHAT-TRANSCRIPT-3.7).
    pub fn row(mut self, row: &'a TranscriptRow) -> Self {
        self.embedded |= row.embedded;
        self.row = Some(row);
        self
    }

    /// The actions bar, shown over the bubble's top corner on hover and focus
    /// (RC-CHAT-TRANSCRIPT-2.7): small icon buttons.
    pub fn actions(mut self, actions: impl FnOnce(&mut Ui) + 'a) -> Self {
        self.actions = Some(Box::new(actions));
        self
    }

    /// Keeps the actions bar shown while one of its overlays is open (`data-open`,
    /// RC-CHAT-TRANSCRIPT-2.7), as [`crate::ChatMessageActions::is_open`] reports.
    pub fn actions_held(mut self, held: bool) -> Self {
        self.actions_held = held;
        self
    }

    /// Reactions after the content, such as a [`crate::ReactionBar`] (RC-CHAT-TRANSCRIPT-2.12).
    pub fn reactions(mut self, reactions: impl FnOnce(&mut Ui) + 'a) -> Self {
        self.reactions = Some(Box::new(reactions));
        self
    }

    /// Who has read up to it, such as [`crate::ChatReadReceipts`] (RC-CHAT-TRANSCRIPT-2.12).
    pub fn readers(mut self, readers: impl FnOnce(&mut Ui) + 'a) -> Self {
        self.readers = Some(Box::new(readers));
        self
    }

    /// The article's name: the author and the absolute time (RC-CHAT-TRANSCRIPT-2.4).
    fn name(&self, absolute: Option<&str>) -> String {
        let author = self.author.as_ref().map(|a| match a.status {
            Some(status) => format!("{}, {}", a.display_name(), status.label()),
            None => a.display_name().to_owned(),
        });
        let mut name = strings::chat_message_label(author.as_deref(), absolute);
        if self.delivery == Some(ChatDelivery::Sending)
            && self.delivery_presentation == DeliveryPresentation::Fade
            && !self.deleted
        {
            if !name.is_empty() {
                name.push_str(", ");
            }
            name.push_str(ChatDelivery::Sending.label());
        }
        name
    }

    /// The id a transcript focuses it by.
    pub(crate) fn focus_id(row: Option<&TranscriptRow>, id: &str, ui: &Ui) -> Id {
        row.map_or_else(|| ui.make_persistent_id(("chat-message", id)), |row| row.id)
    }

    /// Shows the message with its text as the content.
    pub fn show_text(mut self, ui: &mut Ui, text: &str) -> ChatMessageResponse<()> {
        let caret = self.caret();
        self.caret_in_text = true;
        let theme = Theme::of(ui);
        self.show(ui, |ui| {
            let mut job = egui::text::LayoutJob::default();
            let font = theme.font(theme.tokens.font_size, Weight::Regular);
            let color = ui
                .visuals()
                .override_text_color
                .unwrap_or_else(|| theme.text());
            job.append(text, 0.0, egui::TextFormat::simple(font, color));
            let width = ui.available_width();
            let label = ui.add(egui::Label::new(job.clone()).wrap());
            if caret {
                // The label's own layout, for where its text ends.
                job.wrap.max_width = width;
                let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
                let end = galley.pos_from_cursor(galley.end());
                let at = label.rect.min + end.min.to_vec2();
                paint_caret(ui, &theme, at, end.height());
            }
        })
    }

    /// Whether the content ends with a streaming caret (RC-CHAT-TRANSCRIPT-2.13).
    fn caret(&self) -> bool {
        self.streaming_caret
            && self.origin == ChatOrigin::Received
            && self.status == ChatStatus::Streaming
            && !self.deleted
    }

    /// Shows the message with `content` in its bubble.
    pub fn show<R>(
        self,
        ui: &mut Ui,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> ChatMessageResponse<R> {
        let mut content = Some(content);
        let mut out = None;
        let shown = self.show_content(ui, &mut |ui| {
            if let Some(content) = content.take() {
                out = Some(content(ui));
            }
        });
        ChatMessageResponse {
            response: shown.response,
            inner: shown.inner.and(out),
            retry: shown.retry,
            quote_pressed: shown.quote_pressed,
        }
    }

    // One copy of the body for every caller's closure (generic shell).
    fn show_content(
        mut self,
        ui: &mut Ui,
        content: &mut dyn FnMut(&mut Ui),
    ) -> ChatMessageResponse<()> {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let id = Self::focus_id(self.row, &self.id, ui);
        let memory_id = id.with("memory");
        let mut memory: Memory = recall_drawn(ui.ctx(), memory_id).unwrap_or_default();
        if std::mem::take(&mut memory.takes_focus) {
            ui.memory_mut(|m| m.request_focus(id));
        }
        let focused = ui.ctx().memory(egui::Memory::focused);
        let hovered = [memory.rect, memory.actions]
            .into_iter()
            .flatten()
            .any(|rect| ui.rect_contains_pointer(rect));
        let focus_within = focused == Some(id)
            || crate::common::focus_within(ui.ctx(), memory.rect)
            || crate::common::focus_within(ui.ctx(), memory.actions);
        let open = hovered || focus_within;

        let sent = self.origin == ChatOrigin::Sent;
        let system = self.origin == ChatOrigin::System;
        let plain = self.variant == ChatVariant::Plain || system;
        let width = self.width.unwrap_or(
            if self.variant == ChatVariant::Plain && self.origin == ChatOrigin::Received {
                ChatWidth::Full
            } else {
                ChatWidth::Inset
            },
        );
        let continues = self.group.continues();
        let show_avatar = self.show_avatar && self.author.is_some() && !system;
        let avatar_room = if show_avatar || (continues && self.show_avatar && !system) {
            // The avatar slot (28px) and its gap (8px).
            36.0
        } else {
            0.0
        };
        let row_rect = ui.available_rect_before_wrap();
        let max_width = match width {
            ChatWidth::Inset => row_rect.width() * 0.85,
            ChatWidth::Full => row_rect.width(),
        };
        let (start, end) = if system {
            let w = max_width.min(row_rect.width());
            let left = row_rect.center().x - w / 2.0;
            (left, left + w)
        } else if sent {
            (row_rect.max.x - max_width, row_rect.max.x)
        } else {
            (row_rect.min.x, row_rect.min.x + max_width)
        };
        let align = if sent {
            MessageAlign::End
        } else {
            MessageAlign::Start
        };
        let cross = if system {
            Align::Center
        } else if sent {
            Align::Max
        } else {
            Align::Min
        };
        if continues {
            // A grouped message sits closer: `margin-block-start: -8px`.
            ui.add_space(-8.0);
        }
        let top = ui.cursor().min.y;
        let (body_left, body_right) = if sent {
            (start, end - avatar_room)
        } else {
            (start + avatar_room, end)
        };
        let row = self.row;
        let tab_stop = row.is_some_and(|row| row.tab_stop);
        let sense = if tab_stop || focused == Some(id) {
            Sense::FOCUSABLE
        } else {
            Sense::hover()
        };
        // The time is read once for the name, the tooltip and the side time.
        let described = self.time.as_deref().and_then(|time| {
            let offset = i64::from(self.utc_offset_minutes) * 60;
            describe_relative_time(time, self.now, offset, 7)
        });
        let name = self.name(described.as_ref().map(|d| d.absolute.as_str()));
        let mut builder = UiBuilder::new()
            .scope_id(id)
            .sense(sense)
            .max_rect(Rect::from_min_max(
                pos2(row_rect.min.x, top),
                pos2(row_rect.max.x, row_rect.max.y),
            ))
            .layout(Layout::top_down(Align::Min))
            .accessibility_role(Role::Article);
        if !name.is_empty() {
            builder = builder.accessibility_label(name);
        }
        let mut retry = false;
        let mut quote_pressed = None;
        let busy = self.status == ChatStatus::Streaming && !self.awaiting_response;
        let scope = ui.scope_builder(builder, |ui| {
            if busy {
                ui.ctx()
                    .accesskit_node_builder(ui.unique_id(), egui::accesskit::Node::set_busy);
            }
            if let Some(row) = row {
                let (position, size) = row.position;
                ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                    node.set_position_in_set(position);
                    if let Some(size) = size {
                        node.set_size_of_set(size);
                    }
                });
            }
            // The highlight tint, behind everything.
            let highlight = ui.painter().add(egui::Shape::Noop);
            let body_rect =
                Rect::from_min_max(pos2(body_left, top), pos2(body_right, row_rect.max.y));
            let mut body_ui = ui.new_child(
                UiBuilder::new()
                    .max_rect(body_rect)
                    .layout(Layout::top_down(cross)),
            );
            // `.ui-chat-message__body { gap: 2px }`.
            body_ui.spacing_mut().item_spacing = vec2(6.0, 2.0);
            if system {
                body_ui.visuals_mut().override_text_color = Some(theme.muted());
                body_ui.style_mut().override_font_id =
                    Some(theme.font(tokens.font_size_sm, Weight::Regular));
            }
            self.header(&mut body_ui, &theme, continues, sent);
            if !self.deleted
                && let Some(quote) = self.quote.clone()
            {
                let pressed = ChatQuote::new(&quote.author_name, &quote.excerpt)
                    .pressable(quote.message_id.is_some())
                    .show(&mut body_ui)
                    .clicked();
                if pressed {
                    quote_pressed.clone_from(&quote.message_id);
                }
            }
            let fade = sent
                && self.delivery == Some(ChatDelivery::Sending)
                && self.delivery_presentation == DeliveryPresentation::Fade;
            let caret = self.caret() && !self.caret_in_text;
            let (bubble_rect, inner) = body_ui
                .push_id("content", |ui| {
                    if fade {
                        ui.multiply_opacity(0.7);
                    }
                    let draw = |ui: &mut Ui| {
                        if self.deleted {
                            ui.label(
                                egui::RichText::new(strings::CHAT_MESSAGE_DELETED)
                                    .italics()
                                    .color(theme.muted()),
                            );
                            None
                        } else {
                            content(ui);
                            if caret {
                                let line = ui.text_style_height(&egui::TextStyle::Body);
                                let (rect, _) =
                                    ui.allocate_exact_size(vec2(line, line), Sense::hover());
                                paint_caret(ui, &theme, rect.min, line);
                            }
                            Some(())
                        }
                    };
                    if plain {
                        let r = ui.scope(draw);
                        (r.response.rect, r.inner)
                    } else {
                        let mut bubble = Bubble::new().align(align);
                        bubble = if sent {
                            bubble.variant(BubbleVariant::Secondary)
                        } else if self.embedded {
                            // A faint wash of the text color over whatever surface the
                            // transcript sits on, a page's canvas or a panel's surface.
                            let tokens = theme.tokens;
                            bubble.fill(Theme::mix(
                                egui::Color32::TRANSPARENT,
                                theme.text(),
                                tokens.tint_subtle / 2.0,
                            ))
                        } else {
                            bubble.variant(BubbleVariant::Muted)
                        };
                        let r = bubble.show(ui, draw);
                        (r.response.rect, r.inner)
                    }
                })
                .inner;
            if !self.deleted
                && (self.status == ChatStatus::Error || self.delivery == Some(ChatDelivery::Failed))
            {
                // `outline: 1px solid danger`.
                body_ui.painter().rect_stroke(
                    bubble_rect,
                    rusty_theme::radius(tokens.radius_xl),
                    Stroke::new(1.0, tokens.danger.color()),
                    egui::StrokeKind::Outside,
                );
            }
            memory.bubble = Some(bubble_rect);
            retry |= self.footer(&mut body_ui, &theme, open, sent);
            if !self.deleted
                && let Some(error) = self.error.clone()
            {
                retry |= self.error_row(&mut body_ui, &theme, &error, row.is_some());
            }
            if !self.deleted
                && let Some(reactions) = self.reactions.take()
            {
                // At the end (`justify-content: flex-end`), placed by last frame's width and
                // drawn left to right, so the chips and their focus keep their order.
                let full = body_ui.available_rect_before_wrap();
                // Measured at full width first; a pixel of slack keeps the chips on one line.
                let x = if memory.reactions_width > 0.0 {
                    (full.max.x - memory.reactions_width - 1.0).max(full.min.x)
                } else {
                    full.min.x
                };
                let drawn = body_ui
                    .scope_builder(
                        UiBuilder::new()
                            .max_rect(Rect::from_min_size(
                                pos2(x, full.min.y),
                                vec2(full.max.x - x, 20.0),
                            ))
                            .layout(Layout::left_to_right(Align::Center)),
                        reactions,
                    )
                    .response
                    .rect;
                if (drawn.width() - memory.reactions_width).abs() > 0.5 {
                    if memory.reactions_width <= 0.0 {
                        body_ui
                            .ctx()
                            .request_discard("new reactions take their place");
                    }
                    memory.reactions_width = drawn.width();
                    body_ui.ctx().request_repaint();
                }
            }
            if let Some(readers) = self.readers.take() {
                // The readers sit at the end of a sent message: placed by last frame's width,
                // drawn left to right.
                let full = body_ui.available_rect_before_wrap();
                let x = if sent {
                    full.max.x - memory.readers_width
                } else {
                    full.min.x
                };
                let rect = Rect::from_min_size(pos2(x, full.min.y), vec2(full.max.x - x, 20.0));
                let drawn = body_ui
                    .scope_builder(
                        UiBuilder::new()
                            .max_rect(rect)
                            .layout(Layout::left_to_right(Align::Center)),
                        readers,
                    )
                    .response
                    .rect;
                if (drawn.width() - memory.readers_width).abs() > 0.5 {
                    if sent && memory.readers_width <= 0.0 {
                        body_ui
                            .ctx()
                            .request_discard("new readers take their place");
                    }
                    memory.readers_width = drawn.width();
                    body_ui.ctx().request_repaint();
                }
            }
            let body = body_ui.min_rect();
            ui.advance_cursor_after_rect(Rect::from_min_max(
                pos2(row_rect.min.x, top),
                pos2(row_rect.max.x, body.max.y),
            ));
            // The avatar, at the top of the message's side.
            if show_avatar
                && !continues
                && let Some(author) = &self.author
            {
                let x = if sent { end - 28.0 } else { start };
                let slot = Rect::from_min_size(pos2(x, top), vec2(28.0, 28.0));
                let mut avatar_ui = ui.new_child(
                    UiBuilder::new()
                        .max_rect(slot)
                        .layout(Layout::centered_and_justified(egui::Direction::TopDown)),
                );
                avatar_ui.add(author.avatar());
            }
            // A grouped message's time beside the bubble, on hover and focus.
            if continues && open && self.time_placement == TimePlacement::Header {
                self.side_time(ui, &theme, bubble_rect, sent, described.as_ref());
            }
            // The actions over the bubble's top corner (RC-CHAT-TRANSCRIPT-2.7).
            memory.actions = None;
            if (open || self.actions_held)
                && !self.deleted
                && let Some(actions) = self.actions.take()
            {
                let bar = Self::actions_bar(
                    ui,
                    &theme,
                    bubble_rect,
                    sent,
                    plain,
                    memory.actions_width,
                    actions,
                );
                memory.actions_width = bar.width();
                memory.actions = Some(bar);
            }
            if row.is_some_and(|row| row.highlighted) {
                let rect = Rect::from_min_max(pos2(start, top), pos2(end, body.max.y)).expand(4.0);
                ui.painter().set(
                    highlight,
                    egui::Shape::rect_filled(
                        rect,
                        rusty_theme::radius(tokens.radius_lg),
                        Theme::mix(theme.canvas(), tokens.warning_fill.color(), tokens.tint),
                    ),
                );
            }
            (
                Rect::from_min_max(pos2(start, top), pos2(end, body.max.y)),
                inner,
            )
        });
        let (rect, inner) = scope.inner;
        let response = scope.response;
        crate::common::access::placed(&response);
        // A click or tap on it focuses it, as a control inside it would take focus itself: on a
        // touch screen its actions show so (RC-CHAT-TRANSCRIPT-3.8). From the next frame on, as
        // egui takes focus from what a click did not press while that click lasts.
        memory.takes_focus = pressed_beside_controls(ui, rect);
        if memory.takes_focus {
            ui.ctx().request_repaint();
        }
        if self.time_placement == TimePlacement::Tooltip
            && let Some(description) = &described
        {
            crate::tooltip(response.clone(), &description.text);
        }
        if crate::focus_visible(&response) {
            crate::common::paint_focus_halo(
                ui.painter(),
                rect.expand(2.0),
                rusty_theme::radius(tokens.radius_lg),
                &theme,
            );
        }
        memory.rect = Some(rect);
        keep_drawn(ui.ctx(), memory_id, memory);
        ChatMessageResponse {
            response,
            inner,
            retry,
            quote_pressed,
        }
    }

    /// The header: the author's name and the time; a grouped message shows neither here
    /// (RC-CHAT-TRANSCRIPT-2.1, 2.6, 2.13).
    fn header(&self, ui: &mut Ui, theme: &Theme, continues: bool, sent: bool) {
        let tokens = theme.tokens;
        let name = self
            .author
            .as_ref()
            .filter(|_| self.show_author_name && !continues)
            .map(ChatAuthor::display_name);
        let time = self
            .time
            .as_deref()
            .filter(|_| self.time_placement == TimePlacement::Header && !continues);
        if name.is_none() && time.is_none() {
            return;
        }
        let layout = if sent {
            Layout::right_to_left(Align::Center)
        } else if self.origin == ChatOrigin::System {
            Layout::top_down(Align::Center)
        } else {
            Layout::left_to_right(Align::Center)
        };
        ui.allocate_ui_with_layout(vec2(ui.available_width(), 18.0), layout, |ui| {
            // `.ui-chat-message__header { gap: 6px; padding-inline: 4px }`.
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.add_space(4.0);
            let mut parts: Vec<HeaderPart<'_>> = Vec::new();
            if let Some(name) = name {
                let name = name.to_owned();
                parts.push(Box::new(move |ui: &mut Ui| {
                    ui.label(
                        egui::RichText::new(name)
                            .font(theme.font(tokens.font_size_sm, Weight::Strong))
                            .color(theme.text()),
                    );
                }));
            }
            if let Some(time) = time {
                let time = time.to_owned();
                let (now, offset) = (self.now, self.utc_offset_minutes);
                parts.push(Box::new(move |ui: &mut Ui| {
                    ui.scope(|ui| {
                        ui.visuals_mut().override_text_color = Some(theme.muted());
                        ui.add(
                            RelativeTime::new(time, now)
                                .utc_offset_minutes(offset)
                                .font_size(tokens.font_size_sm),
                        );
                    });
                }));
            }
            if sent {
                parts.reverse();
            }
            for part in parts {
                part(ui);
            }
        });
    }

    /// The footer: a time placed there, the edited and stopped markers, the delivery and its
    /// Retry (RC-CHAT-TRANSCRIPT-2.8, 2.10, 2.13). True when Retry was pressed.
    fn footer(&self, ui: &mut Ui, theme: &Theme, open: bool, sent: bool) -> bool {
        let tokens = theme.tokens;
        let time = self
            .time
            .as_deref()
            .filter(|_| self.time_placement == TimePlacement::Footer);
        let edited = self.edited && !self.deleted;
        let stopped = self.status == ChatStatus::Cancelled && !self.deleted;
        let delivery = self.delivery.filter(|_| sent && !self.deleted).filter(|d| {
            !(*d == ChatDelivery::Sending
                && self.delivery_presentation == DeliveryPresentation::Fade)
        });
        let retry_here = self.retry
            && self.error.is_none()
            && self.delivery == Some(ChatDelivery::Failed)
            && !self.deleted;
        let time_only = time.is_some() && !edited && !stopped && delivery.is_none() && !retry_here;
        if time.is_none() && !edited && !stopped && delivery.is_none() && !retry_here {
            return false;
        }
        if time_only && self.collapse_footer_time && !open {
            return false;
        }
        let layout = if sent {
            Layout::right_to_left(Align::Center)
        } else {
            Layout::left_to_right(Align::Center)
        };
        let font = theme.font(tokens.font_size_xs, Weight::Regular);
        let mut pressed = false;
        ui.allocate_ui_with_layout(vec2(ui.available_width(), 18.0), layout, |ui| {
            // `.ui-chat-message__footer { gap: 6px; font-size: xs; color: muted }`.
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.visuals_mut().override_text_color = Some(theme.muted());
            let mut parts: Vec<FooterPart<'_>> = Vec::new();
            if let Some(time) = time {
                let (now, offset) = (self.now, self.utc_offset_minutes);
                parts.push(Box::new(move |ui: &mut Ui| {
                    // Shown while the message is hovered or holds focus; its line stays.
                    if open {
                        // `transition: opacity var(--ref-duration) ease-out`: the time fades in
                        // (RC-CHAT-TRANSCRIPT-2.14).
                        let shown = crate::motion::enter(
                            ui.ctx(),
                            ui.scope_id().with("footer-time"),
                            tokens.duration,
                            crate::motion::Ease::Out,
                        );
                        ui.scope(|ui| {
                            ui.multiply_opacity(shown);
                            ui.add(
                                RelativeTime::new(time, now)
                                    .utc_offset_minutes(offset)
                                    .font_size(tokens.font_size_xs),
                            );
                        });
                    } else {
                        let size =
                            galley(ui, "0", theme.font(tokens.font_size_xs, Weight::Regular))
                                .size();
                        ui.allocate_exact_size(vec2(1.0, size.y), Sense::hover());
                    }
                    false
                }));
            }
            for (on, words) in [(edited, strings::EDITED), (stopped, strings::CHAT_STOPPED)] {
                if on {
                    let font = font.clone();
                    parts.push(Box::new(move |ui: &mut Ui| {
                        ui.label(egui::RichText::new(words).font(font).italics());
                        false
                    }));
                }
            }
            if let Some(delivery) = delivery {
                parts.push(Box::new(move |ui: &mut Ui| {
                    let color = if delivery == ChatDelivery::Failed {
                        tokens.danger.color()
                    } else {
                        theme.muted()
                    };
                    let words = galley(ui, delivery.label(), font.clone());
                    // `.ui-chat-message__delivery { gap: 3px }`, a 14px glyph.
                    let size = vec2(14.0 + 3.0 + words.size().x, words.size().y.max(14.0));
                    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
                    crate::common::access::widget_info(&response, &|| {
                        egui::WidgetInfo::labeled(Role::Label, true, delivery.label())
                    });
                    let glyph = Rect::from_min_size(
                        pos2(rect.min.x, rect.center().y - 7.0),
                        vec2(14.0, 14.0),
                    );
                    delivery.glyph().paint(ui.painter(), glyph, color);
                    ui.painter().galley(
                        pos2(rect.min.x + 17.0, rect.center().y - words.size().y / 2.0),
                        words,
                        color,
                    );
                    false
                }));
            }
            if retry_here {
                parts.push(Box::new(|ui: &mut Ui| {
                    ui.add(
                        Button::new(strings::RETRY)
                            .variant(Variant::Ghost)
                            .size(Size::Xs),
                    )
                    .clicked()
                }));
            }
            if sent {
                parts.reverse();
            }
            for part in parts {
                pressed |= part(ui);
            }
        });
        pressed
    }

    /// The error and its Retry (RC-CHAT-TRANSCRIPT-2.9). True when Retry was pressed.
    fn error_row(&self, ui: &mut Ui, theme: &Theme, error: &str, in_transcript: bool) -> bool {
        let tokens = theme.tokens;
        let width = ui.available_width();
        let height = theme.tokens.control_height_xs;
        ui.allocate_ui_with_layout(
            vec2(width, height),
            Layout::left_to_right(Align::Min).with_main_wrap(true),
            |ui| {
                if !in_transcript {
                    let id = ui.unique_id();
                    ui.ctx().accesskit_node_builder(id, |node| {
                        node.set_role(Role::Alert);
                        node.set_label(error.to_owned());
                    });
                }
                // `.ui-chat-message__error { gap: 8px; color: danger; font-size: sm }`.
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(error)
                            .font(theme.font(tokens.font_size_sm, Weight::Regular))
                            .color(tokens.danger.color()),
                    )
                    .wrap(),
                );
                self.retry
                    && ui
                        .add(
                            Button::new(strings::RETRY)
                                .variant(Variant::Ghost)
                                .size(Size::Xs),
                        )
                        .clicked()
            },
        )
        .inner
    }

    /// A grouped message's time beside its bubble.
    fn side_time(
        &self,
        ui: &Ui,
        theme: &Theme,
        bubble: Rect,
        sent: bool,
        described: Option<&RelativeDescription>,
    ) {
        if self.time.is_none() {
            return;
        }
        let tokens = theme.tokens;
        let text = described.map_or("", |d| d.text.as_str());
        let words = galley(ui, text, theme.font(tokens.font_size_sm, Weight::Regular));
        // `inset-block-end: 6px; padding-inline: 6px`, beside the bubble.
        let plain = self.variant == ChatVariant::Plain && !sent;
        let pos = if plain {
            pos2(bubble.max.x - words.size().x - 6.0, bubble.min.y)
        } else if sent {
            pos2(
                bubble.min.x - 6.0 - words.size().x,
                bubble.max.y - 6.0 - words.size().y,
            )
        } else {
            pos2(bubble.max.x + 6.0, bubble.max.y - 6.0 - words.size().y)
        };
        ui.painter().galley(pos, words, theme.muted());
    }

    /// The floating actions bar; returns its rect, whose width lays it out next frame.
    fn actions_bar(
        ui: &mut Ui,
        theme: &Theme,
        bubble: Rect,
        sent: bool,
        plain: bool,
        last_width: f32,
        actions: Slot<'_>,
    ) -> Rect {
        let tokens = theme.tokens;
        // `inset-block-end: calc(100% - 4px)` (100% for a plain message), `inset-inline: 4px`,
        // `padding: 2px; gap: 2px`.
        let height = tokens.control_height_xs + 4.0;
        let bottom = if plain {
            bubble.min.y
        } else {
            bubble.min.y + 4.0
        };
        let left = if sent {
            bubble.min.x + 4.0
        } else {
            bubble.max.x - 4.0 - last_width
        };
        let rect = Rect::from_min_size(pos2(left, bottom - height), vec2(400.0, height));
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(rect)
                .layout(Layout::left_to_right(Align::Center)),
        );
        // `.ui-chat-message-actions { transition: opacity var(--ref-duration-fast) ease-out }`:
        // the bar fades in as it shows (RC-CHAT-TRANSCRIPT-2.14).
        child.multiply_opacity(crate::motion::enter(
            ui.ctx(),
            ui.scope_id().with("actions-bar"),
            tokens.duration_fast,
            crate::motion::Ease::Out,
        ));
        // The bar draws no box of its own, only its buttons (RC-CHAT-TRANSCRIPT-2.7).
        let shown = Frame::new()
            .inner_margin(Margin::same(2))
            .show(&mut child, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    actions(ui);
                });
            });
        let bar = shown.response.rect;
        if (bar.width() - last_width).abs() > 0.5 {
            ui.ctx().request_repaint();
        }
        bar
    }
}

/// The caret after a streaming message's text (`content: '▍'`, muted): the block's left three
/// eighths, painted, since a font may lack the character.
fn paint_caret(ui: &Ui, theme: &Theme, at: egui::Pos2, line: f32) {
    let size = theme.tokens.font_size;
    let rect = egui::Rect::from_min_size(
        egui::pos2(at.x, at.y + (line - size) / 2.0),
        vec2(size * 3.0 / 8.0, size),
    );
    ui.painter().rect_filled(rect, 0.0, theme.muted());
}

/// Whether the reader clicked or tapped inside `rect` without dragging, and no control there
/// took the click: selectable text takes a pointer, not focus.
fn pressed_beside_controls(ui: &Ui, rect: Rect) -> bool {
    if !ui.input(|input| input.pointer.primary_clicked()) || !ui.rect_contains_pointer(rect) {
        return false;
    }
    let ctx = ui.ctx();
    ctx.interaction_snapshot(|snapshot| snapshot.clicked)
        .and_then(|clicked| ctx.read_response(clicked))
        .is_none_or(|clicked| !clicked.sense.is_focusable())
}
