//! One conversation row: its start, title, marks, time, last message and unread count
//! (RC-CHAT-LIST-2, labs/reference/chat.css `.ui-chat-list__conversation`).

use std::sync::Arc;

use egui::text::{LayoutJob, TextWrapping};
use egui::{Color32, CornerRadius, FontId, Galley, Painter, Rect, Ui, UiBuilder, pos2, vec2};
use rusty_theme::{Size, Theme, Weight};

use super::model::ChatConversation;
use crate::people::avatar_side;
use crate::relative_time::{describe_relative_time, recase};
use crate::strings::{self, ConversationLabelParts};
use crate::text_match::{TextMatchQuery, match_job};
use crate::{AvatarGroup, Glyph};

/// `.ui-chat-list__conversation { min-height: 34px; padding: 2px 10px }`.
pub(super) const MIN_HEIGHT: f32 = 34.0;
pub(super) const PAD_X: f32 = 10.0;
const PAD_Y: f32 = 2.0;
/// `.ui-chat-list__avatar { margin-inline-end: 10px }`.
const START_GAP: f32 = 10.0;
/// `.ui-chat-list__muted, __status, __time, __unread { margin-inline-start: 8px }`.
const MARK_GAP: f32 = 8.0;
/// `.ui-chat-list__activity { margin-inline-start: 10px; gap: 3px }`, 4 px dots.
const ACTIVITY_GAP: f32 = 10.0;
const DOT: f32 = 4.0;
const DOT_GAP: f32 = 3.0;
/// The count badge: `min-width: 18px; padding: 0 4px`, a small badge's 18 px height.
const COUNT_SIDE: f32 = 18.0;
const COUNT_PAD: f32 = 4.0;

/// The time as the row shows it and reads it: relative words, capitalized, or the absolute text.
pub(super) fn time_text(
    conversation: &ChatConversation,
    now: f64,
    utc_offset_minutes: i32,
    fallback_after_days: u32,
) -> Option<String> {
    let time = conversation.time.as_deref()?;
    let description = describe_relative_time(
        time,
        now,
        i64::from(utc_offset_minutes) * 60,
        i64::from(fallback_after_days),
    )?;
    Some(if description.relative {
        recase(&description.text, true)
    } else {
        description.text
    })
}

/// The row's name: its title, presence, unread count, muted state, status, activity and time
/// (RC-CHAT-LIST-3.1).
pub(super) fn row_label(conversation: &ChatConversation, time: Option<&str>) -> String {
    let presence = conversation.only_participant().and_then(|only| {
        only.presence_label
            .as_deref()
            .or_else(|| only.presence.map(crate::PresenceStatus::label))
    });
    strings::conversation_label(&ConversationLabelParts {
        title: &conversation.title,
        presence,
        unread_count: conversation.unread_count,
        muted: conversation.muted,
        status: conversation
            .status
            .as_ref()
            .map(|status| status.label.as_str()),
        activity: conversation.activity.as_deref(),
        time,
    })
}

/// How the start of a row draws, if it has one.
enum Start {
    Avatar(f32),
    Group,
    Glyph,
}

fn start_of(conversation: &ChatConversation) -> Option<Start> {
    if conversation.avatar.is_some() {
        Some(Start::Avatar(avatar_side(Size::Md)))
    } else if conversation.participants.len() > 1 {
        Some(Start::Group)
    } else if conversation.participants.len() == 1 {
        Some(Start::Avatar(avatar_side(Size::Md)))
    } else {
        conversation.glyph.map(|_| Start::Glyph)
    }
}

fn title_font(theme: &Theme, unread: bool) -> FontId {
    let weight = if unread {
        Weight::Strong
    } else {
        Weight::Regular
    };
    theme.font(theme.tokens.font_size, weight)
}

fn small_font(theme: &Theme) -> FontId {
    theme.font(theme.tokens.font_size_sm, Weight::Regular)
}

/// `line-height: 1.4`.
fn line_height(font: &FontId) -> f32 {
    font.size * 1.4
}

/// The row's height: one or two lines, or the start's, whichever is taller.
pub(super) fn row_height(theme: &Theme, conversation: &ChatConversation) -> f32 {
    let mut lines = line_height(&title_font(theme, false));
    if conversation.last_message.is_some() {
        lines += line_height(&small_font(theme));
    }
    let start = match start_of(conversation) {
        Some(Start::Avatar(side)) => side,
        Some(Start::Group) => avatar_side(Size::Sm),
        Some(Start::Glyph) => theme.tokens.icon_size_md,
        None => 0.0,
    };
    (lines.max(start) + 2.0 * PAD_Y).max(MIN_HEIGHT)
}

/// `text` on one line at most `width` wide, ending in an ellipsis when cut.
fn one_line(painter: &Painter, mut job: LayoutJob, width: f32) -> Arc<Galley> {
    job.wrap = TextWrapping {
        max_width: width.max(0.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('\u{2026}'),
    };
    painter.layout_job(job)
}

/// What a row paints, beyond its background.
pub(super) struct RowPaint<'a> {
    pub conversation: &'a ChatConversation,
    pub query: Option<&'a TextMatchQuery>,
    pub time: Option<&'a str>,
}

/// Paints the row's content in `rect`, the avatars in children of `ui`.
pub(super) fn paint_row(ui: &mut Ui, rect: Rect, row: &RowPaint<'_>) {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let conversation = row.conversation;
    let unread = conversation.unread_count > 0;
    let painter = ui.painter_at(rect);
    let inner = rect.shrink2(vec2(PAD_X, PAD_Y));
    let mut left = inner.min.x;

    // The start, hidden from assistive technology.
    match start_of(conversation) {
        Some(Start::Avatar(side)) => {
            let at =
                Rect::from_min_size(pos2(left, inner.center().y - side / 2.0), vec2(side, side));
            let avatar = match (&conversation.avatar, conversation.only_participant()) {
                (Some(avatar), _) => avatar.clone(),
                (None, Some(only)) => {
                    let avatar = only.avatar.clone();
                    match only.presence {
                        Some(presence) => avatar.status(presence),
                        None => avatar,
                    }
                }
                (None, None) => unreachable!("an avatar start has an avatar or one participant"),
            };
            let mut child = ui.new_child(UiBuilder::new().max_rect(at));
            child.add(avatar.size(Size::Md).decorative(true));
            left += side + START_GAP;
        }
        Some(Start::Group) => {
            let side = avatar_side(Size::Sm);
            let at = Rect::from_min_size(
                pos2(left, inner.center().y - side / 2.0),
                vec2(inner.width() / 2.0, side),
            );
            let mut group = AvatarGroup::new(
                conversation
                    .participants
                    .iter()
                    .map(|person| person.avatar.clone()),
            )
            .size(Size::Sm)
            .max_visible(2);
            group.decorative = true;
            let mut child = ui.new_child(
                UiBuilder::new()
                    .max_rect(at)
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            let drawn = child.add(group);
            left += drawn.rect.width() + START_GAP;
        }
        Some(Start::Glyph) => {
            let side = tokens.icon_size_md;
            if let Some(glyph) = conversation.glyph {
                let at = Rect::from_min_size(
                    pos2(left, inner.center().y - side / 2.0),
                    vec2(side, side),
                );
                glyph.paint(&painter, at, theme.muted());
            }
            left += side + START_GAP;
        }
        None => {}
    }

    let title_font = title_font(&theme, unread);
    let small = small_font(&theme);
    let two_lines = conversation.last_message.is_some();
    let title_height = line_height(&title_font);
    let lines_height = title_height + if two_lines { line_height(&small) } else { 0.0 };
    let top = inner.center().y - lines_height / 2.0;
    let title_mid = top + title_height / 2.0;
    let preview_mid = top + title_height + line_height(&small) / 2.0;
    let muted_text = theme.muted();

    // The end of the first line, laid out from the right: time, activity, status, muted, and
    // the unread count on a row without a last message.
    let mut right = inner.max.x;
    let count = unread.then(|| count_galley(&painter, &theme, conversation.unread_count));
    if let (Some(count), false) = (&count, two_lines) {
        right = paint_count(
            &painter,
            &theme,
            count,
            right,
            title_mid,
            conversation.muted,
        ) - MARK_GAP;
    }
    if let Some(time) = row.time {
        let galley = painter.layout_no_wrap(time.to_owned(), small.clone(), muted_text);
        let at = pos2(right - galley.size().x, title_mid - galley.size().y / 2.0);
        right = at.x - MARK_GAP;
        painter.galley(at, galley, muted_text);
    }
    let icon = tokens.icon_size_md;
    if conversation.activity.is_some() {
        let width = 3.0 * DOT + 2.0 * DOT_GAP;
        let start = right - width;
        let time = ui.input(|input| input.time);
        // `ref-chat-list-activity`: each dot rests at 35% and peaks at 30% of the loop, a sixth
        // of the loop after the one before.
        let duration = f64::from(tokens.duration_loop.max(0.001));
        // Reduced motion rests every dot at 35% (RC-MOTION-1.3).
        let still = crate::motion::reduced(ui.ctx());
        for dot in 0..3u8 {
            let phase = ((time / duration) - f64::from(dot) / 6.0).rem_euclid(1.0);
            let peak = if still {
                0.0
            } else if phase < 0.3 {
                phase / 0.3
            } else if phase < 0.6 {
                (0.6 - phase) / 0.3
            } else {
                0.0
            };
            let opacity = 0.35 + 0.65 * peak as f32;
            let center = pos2(
                start + f32::from(dot) * (DOT + DOT_GAP) + DOT / 2.0,
                title_mid,
            );
            painter.circle_filled(center, DOT / 2.0, muted_text.gamma_multiply(opacity));
        }
        if !still {
            ui.ctx().request_repaint();
        }
        right = start - ACTIVITY_GAP;
    }
    if let Some(status) = &conversation.status {
        let at = Rect::from_min_size(pos2(right - icon, title_mid - icon / 2.0), vec2(icon, icon));
        // `.ui-chat-list__status { opacity: 0.8 }`.
        status
            .glyph
            .paint(&painter, at, muted_text.gamma_multiply(0.8));
        right = at.min.x - MARK_GAP;
    }
    if conversation.muted {
        let at = Rect::from_min_size(pos2(right - icon, title_mid - icon / 2.0), vec2(icon, icon));
        Glyph::BellSlash.paint(&painter, at, muted_text);
        right = at.min.x - MARK_GAP;
    }
    let title = one_line(
        &painter,
        match_job(
            &theme,
            &conversation.title,
            row.query,
            title_font,
            theme.text(),
        ),
        right + MARK_GAP - left,
    );
    painter.galley(
        pos2(left, title_mid - title.size().y / 2.0),
        title,
        theme.text(),
    );

    // The second line: the last message, then the unread count.
    if let Some(message) = &conversation.last_message {
        let mut end = inner.max.x;
        if let Some(count) = &count {
            end = paint_count(
                &painter,
                &theme,
                count,
                end,
                preview_mid,
                conversation.muted,
            ) - MARK_GAP;
        }
        // `[data-unread]:not([data-muted]) .ui-chat-list__preview { color: var(--ref-text) }`.
        let color = if unread && !conversation.muted {
            theme.text()
        } else {
            muted_text
        };
        // A last message reads on one line, its line breaks as spaces.
        let flat = message.split_whitespace().collect::<Vec<_>>().join(" ");
        let preview = one_line(
            &painter,
            match_job(&theme, &flat, row.query, small, color),
            end - left,
        );
        painter.galley(
            pos2(left, preview_mid - preview.size().y / 2.0),
            preview,
            color,
        );
    }
}

/// The unread count, capped at 99.
fn count_galley(painter: &Painter, theme: &Theme, count: u32) -> Arc<Galley> {
    let text = if count > 99 {
        "99+".to_owned()
    } else {
        count.to_string()
    };
    painter.layout_no_wrap(
        text,
        theme.font(theme.tokens.font_size_2xs, Weight::Medium),
        theme.muted(),
    )
}

/// Paints the count badge ending at `right`, centred on `mid`; returns its left edge.
fn paint_count(
    painter: &Painter,
    theme: &Theme,
    galley: &Arc<Galley>,
    right: f32,
    mid: f32,
    muted: bool,
) -> f32 {
    let width = (galley.size().x + 2.0 * COUNT_PAD).max(COUNT_SIDE);
    let rect = Rect::from_min_max(
        pos2(right - width, mid - COUNT_SIDE / 2.0),
        pos2(right, mid + COUNT_SIDE / 2.0),
    );
    // `.ui-badge[data-count][data-variant='subtle']`: the muted color at 12% on the canvas;
    // a muted conversation's count takes the surface.
    let fill = if muted {
        theme.surface()
    } else {
        Theme::mix(theme.canvas(), theme.muted(), 0.12)
    };
    painter.rect_filled(rect, CornerRadius::from(COUNT_SIDE / 2.0), fill);
    painter.galley(
        rect.center() - galley.size() / 2.0,
        galley.clone(),
        theme.muted(),
    );
    rect.min.x
}

/// The text color a row's veil leaves: the canvas at `amount` over the row (edge fades).
pub(super) fn veil(theme: &Theme, amount: f32) -> Color32 {
    theme.canvas().gamma_multiply(amount)
}
