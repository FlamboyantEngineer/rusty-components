//! One message of the chat: its view, parts, actions, reactions, readers and thinking line
//! (RC-CHAT-1.2 to 1.5, RC-CHAT-2, RC-CHAT-3).

use std::borrow::Cow;

use egui::Ui;

use super::model::{
    awaits_reader, has_written_text, message_excerpt, read_message_text, shown_parts,
};
use super::{Chat, ChatResponse, State, ThinkingUntil};
use crate::{
    Avatar, ChatAuthor, ChatDelivery, ChatMessage, ChatMessageActions, ChatMessageData, ChatOrigin,
    ChatPart, ChatParts, ChatQuoteData, ChatReactionChange, ChatReadReceipts, ChatStatus,
    ChatStatusLine, ChatVariant, ChatWidth, CompactionStatus, GroupPosition, ReactionBar,
    StatusLineActivity, TimePlacement, TranscriptRow, chat_reaction_entries,
};

/// Draws the message `index` of the chat in its transcript row.
#[expect(
    clippy::too_many_arguments,
    reason = "a drawing step of one pass, split out for length: its arguments are that pass's state, not an API"
)]
pub(super) fn draw(
    chat: &Chat<'_>,
    ui: &mut Ui,
    row: &TranscriptRow,
    index: usize,
    position: GroupPosition,
    assistant: bool,
    state: &mut State,
    out: &mut ChatResponse,
) {
    let Some(message) = chat.messages.get(index) else {
        return;
    };
    let origin = chat.origin_of(message);
    let sent = origin == ChatOrigin::Sent;
    let system = origin == ChatOrigin::System;
    let display = &chat.display;
    let streaming = message.status == ChatStatus::Streaming;
    let waiting = streaming && awaits_reader(message);
    let written = has_written_text(message, chat.updates);
    let show_avatars = display.show_avatars.unwrap_or(!assistant_preset(chat));
    let show_names = display.show_author_names.unwrap_or(!assistant_preset(chat));
    // A time shows only on the last message of a group, unless every time shows (RC-CHAT-1.4).
    let last_of_group = matches!(position, GroupPosition::Single | GroupPosition::Last);
    let placement = time_placement(display, written || message.deleted, last_of_group);
    let (variant, width) = message_look(chat, origin);
    let line = thinking(chat, message);
    let caret = display.streaming_caret
        && chat.preset != super::ChatPreset::Standard
        && !sent
        && streaming
        && message.status_text.is_none()
        && matches!(shown_parts(message, chat.updates).next_back(), Some(ChatPart::Text(text)) if !text.text.trim().is_empty())
        && line.is_none();

    // The commands (RC-CHAT-2.1).
    let text = read_message_text(message, chat.updates);
    let salt = egui::Id::unique((row.id, state.conversation));
    let actions = actions_of(chat, message, salt, &text, assistant, sent, system);
    let mut bar = None;
    // The reactions, whoever reacted (RC-CHAT-2.2).
    let entries = chat_reaction_entries(
        &message.reactions,
        |id| chat.participant(id).map(|p| p.name.clone()),
        chat.current_user,
    );
    let chips_toggle = chat.commands.react && !assistant;
    let mut toggled = None;
    // Who read up to here (RC-CHAT-3.3).
    let readers: Vec<Avatar> = chat
        .read_positions
        .iter()
        .filter(|(who, at)| at == &message.id && who != chat.current_user)
        .map(|(who, _)| {
            let avatar = chat.participant(who).map(super::ChatParticipant::avatar);
            avatar.unwrap_or_else(|| Avatar::new(chat.name_of(who)))
        })
        .collect();
    let mut view = ChatMessage::new(message.id.as_str())
        .row(row)
        .origin(origin)
        .group_position(position)
        .time(message.created_at.as_str())
        .delivery_presentation(chat.display.delivery)
        .now(chat.now.unwrap_or_default())
        // Its own instant's offset: daylight saving may differ between then and now.
        .utc_offset_minutes(
            crate::chat_transcript::chat_timestamp(&message.created_at, &chat.time_zone)
                .map_or(0, |at| chat.offset_at(at)),
        )
        .status(message.status)
        .awaiting_response(waiting)
        .edited(message.edited)
        .spoken(message.spoken)
        .deleted(message.deleted)
        .error(message.error.as_deref())
        .variant(variant)
        .show_avatar(show_avatars)
        .show_author_name(show_names)
        .time_placement(placement)
        .collapse_footer_time(display.collapse_footer_time)
        .streaming_caret(caret);
    view = framed(view, chat, message, (system, width));
    let failed =
        message.status == ChatStatus::Error || message.delivery == Some(ChatDelivery::Failed);
    let retries = chat.can_retry.as_ref().is_none_or(|check| check(message));
    view = view.retry(chat.commands.retry && failed && retries);
    if let Some(quote) = quote_of(ui.ctx(), chat, message) {
        view = view.quote(quote);
    }

    let held = actions.has_commands() && actions.is_open(ui.ctx());
    state.hold_actions(&message.id, held);
    if actions.has_commands() {
        view = view
            .actions_held(held)
            .actions(|ui| bar = Some(actions.bar(ui)));
    }

    if !entries.is_empty() {
        let list = &entries;
        view = view.reactions(|ui| {
            toggled = ReactionBar::new(list)
                .toggles(chips_toggle)
                .show(ui)
                .toggled;
        });
    }

    if !readers.is_empty() {
        view = view.readers(|ui| {
            ui.add(ChatReadReceipts::new(readers));
        });
    }

    let expansion = state.expansions.entry(message.id.clone()).or_default();
    let shown = view.show(ui, |ui| {
        let parts = drawn_parts(chat, message);
        let mut part_view = ChatParts::new(&message.id, &parts)
            .streaming(streaming)
            .updates(chat.updates)
            .text_format(chat.text_format)
            .line_breaks(chat.written_line_breaks && (sent || !assistant))
            .italic(message.spoken && !message.deleted)
            .math(chat.math)
            .link_schemes(chat.link_schemes)
            .web_links(chat.web_links)
            .images(chat.images)
            .approvable(chat.commands.approve && chat.drives_assistant())
            .deniable(chat.commands.deny && chat.drives_assistant())
            .always_allowable(chat.commands.always && chat.drives_assistant())
            .answers_questions(chat.commands.answer && chat.drives_assistant())
            .dismisses_questions(chat.commands.dismiss && chat.drives_assistant())
            .animated_tool_glyphs(chat.animated_tool_glyphs)
            .question_answered_mark(chat.question_mark)
            .question_drafts(chat.conversation)
            .expansion(expansion);
        if let Some(labels) = chat.tool_group_labels {
            part_view = part_view.tool_group_labels(labels);
        }
        if let Some(resolve) = chat.references {
            part_view = part_view.references(resolve);
        }
        #[cfg(feature = "math")]
        if let Some(renderer) = chat.math_renderer {
            part_view = part_view.math_renderer(renderer);
        }
        if let Some(expands) = chat
            .expands_activity
            .or_else(|| assistant_preset(chat).then_some(false))
        {
            part_view = part_view.expands_activity(expands);
        }
        // Apply shows only when the host takes code (`onApplyCode`).
        if chat.drives_assistant()
            && let Some(label) = chat.apply_code.as_deref()
        {
            part_view = part_view.apply_code(Some(label));
        }
        let draws = parts.iter().any(|part| chat.updates || !part.is_update());
        let parts_out = draws.then(|| part_view.show(ui));
        if let Some((text, activity)) = line {
            ChatStatusLine::new(("chat-thinking", &message.id))
                .text(text.as_deref().or(chat.thinking_text.as_deref()))
                .activity(activity)
                .icon(chat.thinking_icon)
                .show(ui);
        }
        parts_out
    });

    // Reports what the reader did.
    let mut acted = actions.menu(&shown.response);
    if let Some(bar) = bar {
        acted.merge(bar);
    }
    let id = message.id.clone();
    if acted.copied {
        out.copied = Some(id.clone());
    }
    if let Some(feedback) = acted.feedback {
        out.feedback = Some((id.clone(), feedback));
    }
    if acted.replied {
        state.start_reply(id.clone(), ui.ctx());
    }
    if acted.edited {
        state.start_edit(id.clone(), ui.ctx());
    }
    if let Some(quoted) = shown.quote_pressed {
        state.jump = Some((quoted, ui.input(|i| i.time)));
        ui.ctx().request_repaint();
    }
    if acted.deleted {
        out.deleted = Some(id.clone());
    }
    let reacted = toggled.or_else(|| acted.reacted.map(|emoji| (emoji, true)));
    if let Some((emoji, reacted)) = reacted {
        out.reacted = Some((
            id.clone(),
            ChatReactionChange {
                emoji,
                participant_id: chat.current_user.to_owned(),
                reacted,
            },
        ));
    }
    if shown.retry {
        out.retried = Some(id);
    }
    if let Some(Some(parts)) = shown.inner {
        out.approved = parts.approved.or(out.approved.take());
        out.denied = parts.denied.or(out.denied.take());
        out.always_allowed = parts.always_allowed.or(out.always_allowed.take());
        out.answered = parts.answered.or(out.answered.take());
        out.dismissed_question = parts.dismissed_question.or(out.dismissed_question.take());
        out.applied_code = parts.applied_code.or(out.applied_code.take());
        out.clicked_link = parts.clicked_link.or(out.clicked_link.take());
    }
}

/// Whether the assistant preset sets this chat's defaults.
fn assistant_preset(chat: &Chat<'_>) -> bool {
    chat.preset == super::ChatPreset::Assistant
}

/// The variant and width of a message from `origin`: the host's, else the preset's, else a
/// bubble at the message's own width; an assistant's replies are plain under its preset and the
/// reader's stay in bubbles (RC-CHAT-1.6). A notice keeps the defaults.
pub(super) fn message_look(
    chat: &Chat<'_>,
    origin: ChatOrigin,
) -> (ChatVariant, Option<ChatWidth>) {
    let display = &chat.display;
    match origin {
        ChatOrigin::System => (ChatVariant::Bubble, None),
        ChatOrigin::Sent => (
            display.sent_variant.unwrap_or(ChatVariant::Bubble),
            display.sent_width.or(preset_width(chat, true)),
        ),
        ChatOrigin::Received => {
            let preset = if assistant_preset(chat) {
                ChatVariant::Plain
            } else {
                ChatVariant::Bubble
            };
            (
                display.received_variant.unwrap_or(preset),
                display.received_width.or(preset_width(chat, false)),
            )
        }
    }
}

/// The preset's width for the reader's messages or everyone else's.
fn preset_width(chat: &Chat<'_>, sent: bool) -> Option<ChatWidth> {
    match chat.preset {
        super::ChatPreset::None => None,
        super::ChatPreset::Standard => Some(ChatWidth::Inset),
        super::ChatPreset::Assistant => Some(if sent {
            ChatWidth::Inset
        } else {
            ChatWidth::Full
        }),
    }
}

/// The parts only an assistant's work produces.
fn assistant_work(part: &ChatPart) -> bool {
    matches!(
        part,
        ChatPart::Reasoning(_)
            | ChatPart::ToolCall(_)
            | ChatPart::Question(_)
            | ChatPart::Plan(_)
            | ChatPart::Compaction(_)
    )
}

/// Whether the chat shows the message: a standard chat leaves out one that holds nothing but an
/// assistant's work, and updates it leaves out (RC-CHAT-1.14), unless there is something else to
/// tell about it (RC-CHAT-1.6).
pub(super) fn is_shown(chat: &Chat<'_>, message: &ChatMessageData) -> bool {
    chat.drives_assistant()
        || message.parts.is_empty()
        || !shown_parts(message, chat.updates).all(assistant_work)
        || matches!(message.status, ChatStatus::Streaming | ChatStatus::Error)
        || message.error.is_some()
        || message.deleted
        || message.status_text.is_some()
        || !message.reactions.is_empty()
}

/// The parts a message shows: a standard chat draws no reasoning, tool calls, questions or
/// plans (RC-CHAT-1.6).
fn drawn_parts<'m>(chat: &Chat<'_>, message: &'m ChatMessageData) -> Cow<'m, [ChatPart]> {
    if chat.drives_assistant() || !message.parts.iter().any(assistant_work) {
        return Cow::Borrowed(&message.parts);
    }
    Cow::Owned(
        message
            .parts
            .iter()
            .filter(|part| !assistant_work(part))
            .cloned()
            .collect(),
    )
}

/// The commands a message offers (RC-CHAT-2.1).
fn actions_of<'m>(
    chat: &'m Chat<'_>,
    message: &'m ChatMessageData,
    salt: egui::Id,
    text: &'m str,
    assistant: bool,
    sent: bool,
    system: bool,
) -> ChatMessageActions<'m> {
    let commands = &chat.commands;
    let complete = message.status == ChatStatus::Complete;
    let offered = !message.deleted && !system;
    let has_text = !text.trim().is_empty();
    let author_is_assistant = message
        .author_id
        .as_deref()
        .and_then(|id| chat.participant(id))
        .is_some_and(|p| p.kind == super::ParticipantKind::Assistant);
    let composer = chat.composer;
    // Known by the chat, its conversation and the message: ids repeat between conversations.
    let mut actions = ChatMessageActions::new(("chat-message", salt))
        .size(rusty_theme::Size::Xs)
        .menu_icons(chat.menu_icons)
        .reply(offered && commands.reply && composer && (!assistant || (complete && has_text)));
    if offered && commands.copy && complete && has_text {
        actions = actions.copy_text(text);
    }
    if offered && commands.ratings && complete && author_is_assistant && chat.drives_assistant() {
        actions = actions
            .ratings(true)
            .feedback_reasons_of(&chat.feedback_reasons);
    }
    if !assistant && offered {
        actions = actions
            .react(commands.react)
            .edit(commands.edit && composer && sent && has_written_text(message, chat.updates))
            .delete(commands.delete && sent);
    }
    actions
}

/// The thinking line of a streaming reply, with its text (the reply's status text) and activity
/// (RC-CHAT-3.2); none for a reply that waits for the reader.
fn thinking(
    chat: &Chat<'_>,
    message: &ChatMessageData,
) -> Option<(Option<String>, StatusLineActivity)> {
    let streaming = message.status == ChatStatus::Streaming;
    let sent = message.author_id.as_deref() == Some(chat.current_user);
    if !streaming || sent || awaits_reader(message) || !chat.drives_assistant() {
        return None;
    }
    let until = chat.thinking_until.unwrap_or(if assistant_preset(chat) {
        ThinkingUntil::Content
    } else {
        ThinkingUntil::Text
    });
    let Some(latest) = shown_parts(message, chat.updates).next_back() else {
        return Some((None, StatusLineActivity::Thinking));
    };
    if let ChatPart::Compaction(part) = latest {
        // It says itself that it runs; once it ended, the assistant thinks on (RC-CHAT-3.2).
        return (part.status != CompactionStatus::Running)
            .then(|| (message.status_text.clone(), StatusLineActivity::Thinking));
    }
    // Until content, a running group at the reply's end says what it does itself (RC-CHAT-3.2).
    if until == ThinkingUntil::Content
        && matches!(
            crate::chat_parts::group_chat_parts(&message.parts, chat.updates).last(),
            Some(crate::chat_parts::PartsItem::Steps { .. })
        )
    {
        return None;
    }
    if message.status_text.is_some() {
        return Some((message.status_text.clone(), StatusLineActivity::Thinking));
    }
    let latest_text = matches!(latest, ChatPart::Text(_));
    match until {
        ThinkingUntil::Content => None,
        ThinkingUntil::Text => (!latest_text).then_some((None, StatusLineActivity::Thinking)),
        ThinkingUntil::End => Some((
            None,
            if latest_text {
                StatusLineActivity::Writing
            } else {
                StatusLineActivity::Thinking
            },
        )),
    }
}

/// Where a message's time shows: an activity line may place it apart from written messages, and
/// only the last message of a group shows it, unless every time shows (RC-CHAT-1.4).
fn time_placement(display: &super::Display, written: bool, last_of_group: bool) -> TimePlacement {
    if !last_of_group && !display.shows_every_time {
        TimePlacement::None
    } else if written {
        display.time_placement
    } else {
        display
            .activity_time_placement
            .unwrap_or(display.time_placement)
    }
}

/// A message's width, its author, unless the system wrote it, and its delivery.
fn framed<'m>(
    mut view: ChatMessage<'m>,
    chat: &Chat<'_>,
    message: &ChatMessageData,
    (system, width): (bool, Option<ChatWidth>),
) -> ChatMessage<'m> {
    if let Some(width) = width {
        view = view.width(width);
    }
    if let Some(author) = message.author_id.as_deref()
        && !system
    {
        view = view.author(
            chat.participant(author)
                .map_or_else(|| ChatAuthor::new(author), super::ChatParticipant::author),
        );
    }
    if let Some(delivery) = message.delivery {
        view = view.delivery(delivery);
    }
    view
}

/// The message a message replies to, quoted.
fn quote_of(
    ctx: &egui::Context,
    chat: &Chat<'_>,
    message: &ChatMessageData,
) -> Option<ChatQuoteData> {
    let id = message.reply_to.as_deref()?;
    let quoted = chat.messages.iter().find(|m| m.id == id)?;
    let author = quoted
        .author_id
        .as_deref()
        .map(|id| chat.name_of(id))
        .unwrap_or_default();
    Some(
        ChatQuoteData::new(
            author,
            message_excerpt(ctx, quoted, chat.text_format, chat.updates),
        )
        .message_id(quoted.id.clone()),
    )
}
