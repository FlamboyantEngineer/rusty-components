//! Tokens in a plain text box: runs of the text (a mention's `@[Name](id)`) that the box draws as
//! a pill showing only part of the run, that the caret steps over whole and that one Backspace or
//! Delete removes whole, while the text keeps the raw token (after ui-components' rich composer
//! pills, `composer-pill.tsx`, RC-COMMENT-COMPOSER-2.2).
//!
//! The box lays the hidden parts of a token out in a tiny transparent face, so the text and its
//! characters stay one to one with what egui edits, and paints the pill behind the shown part.

use std::ops::Range;

use egui::{
    Color32, CornerRadius, FontId, Galley, Pos2, Rect, Shape,
    text::{CCursor, LayoutJob, TextFormat},
};

// The composers' editing helpers.
#[cfg(feature = "conversation")]
use crate::text_mask::MaskEdit;
#[cfg(feature = "conversation")]
use egui::text::CCursorRange;
#[cfg(feature = "conversation")]
use rusty_theme::{Theme, Weight};

/// A token of a text box's text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Token {
    /// The raw token, in bytes.
    pub range: Range<usize>,
    /// The byte ranges inside it that the pill shows, in order.
    pub shown: Vec<Range<usize>>,
    /// What the pill says, read aloud when the token is removed.
    pub label: String,
}

/// The face hidden characters are set in: too small to see or to take room.
const HIDDEN_SIZE: f32 = 0.01;

/// `.ui-message-composer__pill { padding: 0 4px }`.
const PILL_PAD: f32 = 4.0;

/// How a text box draws its tokens.
pub(crate) struct TokenLook {
    pub font: FontId,
    pub color: Color32,
    pub pill_text: Color32,
    pub pill_fill: Color32,
    pub pill_font: FontId,
    pub corner: CornerRadius,
}

impl TokenLook {
    #[cfg(feature = "conversation")]
    /// `.ui-message-composer__pill`: the accent tinted subtly over the surface, the text in
    /// medium weight and the small radius.
    pub(crate) fn new(theme: &Theme, font: &FontId, color: Color32) -> Self {
        let tokens = theme.tokens;
        Self {
            font: font.clone(),
            color,
            pill_text: theme.text(),
            pill_fill: Theme::mix(theme.surface(), theme.accent(), tokens.tint_subtle),
            pill_font: theme.font(font.size, Weight::Medium),
            corner: rusty_theme::radius(tokens.radius_sm),
        }
    }
}

/// The layout of `text` with its tokens: plain text in the box's face, the shown part of each
/// token in the pill's, the rest of the token hidden, with its first and last characters sized
/// to the pill's padding.
pub(crate) fn token_job(
    text: &str,
    tokens: &[Token],
    look: &TokenLook,
    measure: &dyn Fn(&FontId, char) -> f32,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    let plain = TextFormat::simple(look.font.clone(), look.color);
    let shown = TextFormat::simple(look.pill_font.clone(), look.pill_text);
    let hidden = TextFormat::simple(
        FontId::new(HIDDEN_SIZE, look.font.family.clone()),
        Color32::TRANSPARENT,
    );
    let mut at = 0;
    for token in tokens {
        if token.range.start < at || token.range.end > text.len() {
            continue;
        }
        job.append(&text[at..token.range.start], 0.0, plain.clone());
        let mut inner = token.range.start;
        for (index, run) in token.shown.iter().enumerate() {
            let before = &text[inner..run.start];
            if index == 0 {
                pad_run(&mut job, before, look, measure, &hidden);
            } else {
                job.append(before, 0.0, hidden.clone());
            }
            job.append(&text[run.clone()], 0.0, shown.clone());
            inner = run.end;
        }
        let rest = &text[inner..token.range.end];
        // The last character pads the pill's end; the rest before it is hidden.
        if let Some((last, c)) = rest.char_indices().last() {
            job.append(&rest[..last], 0.0, hidden.clone());
            job.append(&rest[last..], 0.0, spacer(look, measure, c));
        }
        at = token.range.end;
    }
    job.append(&text[at..], 0.0, plain);
    job
}

/// A token's hidden start: its first character pads the pill's start, the rest is hidden.
fn pad_run(
    job: &mut LayoutJob,
    run: &str,
    look: &TokenLook,
    measure: &dyn Fn(&FontId, char) -> f32,
    hidden: &TextFormat,
) {
    let Some(first) = run.chars().next() else {
        return;
    };
    let split = first.len_utf8();
    job.append(&run[..split], 0.0, spacer(look, measure, first));
    job.append(&run[split..], 0.0, hidden.clone());
}

/// A transparent character sized so its advance is the pill's padding.
fn spacer(look: &TokenLook, measure: &dyn Fn(&FontId, char) -> f32, c: char) -> TextFormat {
    let width = measure(&look.font, c).max(0.1);
    let size = (look.font.size * PILL_PAD / width).max(HIDDEN_SIZE);
    TextFormat::simple(
        FontId::new(size, look.font.family.clone()),
        Color32::TRANSPARENT,
    )
}

/// The pills behind the tokens of a galley laid out by [`token_job`] at `origin`.
pub(crate) fn pill_shapes(
    galley: &Galley,
    origin: Pos2,
    text: &str,
    tokens: &[Token],
    look: &TokenLook,
) -> Vec<Shape> {
    let row_height = galley
        .rows
        .first()
        .map_or(look.font.size, |row| row.height());
    let mut shapes = Vec::new();
    for token in tokens {
        if token.range.end > text.len() {
            continue;
        }
        let start = galley.pos_from_cursor(CCursor::new(char_index(text, token.range.start)));
        let end = galley.pos_from_cursor(CCursor::new(char_index(text, token.range.end)));
        // A token wrapped across rows draws one piece a row.
        let rows = if (start.top() - end.top()).abs() < 0.5 {
            vec![Rect::from_min_max(
                start.min,
                egui::pos2(end.min.x, start.max.y),
            )]
        } else {
            vec![
                Rect::from_min_max(start.min, egui::pos2(galley.rect.right(), start.max.y)),
                Rect::from_min_max(egui::pos2(galley.rect.left(), end.min.y), end.max),
            ]
        };
        for rect in rows {
            let rect = Rect::from_center_size(
                rect.center(),
                egui::vec2(rect.width(), rect.height().min(row_height)),
            );
            shapes.push(Shape::rect_filled(
                rect.translate(origin.to_vec2()),
                look.corner,
                look.pill_fill,
            ));
        }
    }
    shapes
}

/// The character index of byte `at`.
pub(crate) fn char_index(text: &str, at: usize) -> usize {
    text.get(..at)
        .map_or_else(|| text.chars().count(), |head| head.chars().count())
}

#[cfg(feature = "conversation")]
/// The byte offset of character `index`.
pub(crate) fn byte_index(text: &str, index: usize) -> usize {
    text.char_indices()
        .nth(index)
        .map_or(text.len(), |(at, _)| at)
}

#[cfg(feature = "conversation")]
/// An edit that cut into a token, made whole: a deletion that took part of a token takes all of
/// it. The repaired text, the caret's byte offset after it and the labels of the tokens removed.
pub(crate) fn repair_edit(
    old: &str,
    new: &str,
    tokens: &[Token],
) -> Option<(String, usize, Vec<String>)> {
    let edit = MaskEdit::between(old, new);
    if edit.removed.is_empty() {
        return None;
    }
    let mut start = edit.before.len();
    let mut end = start + edit.removed.len();
    let mut removed = Vec::new();
    let mut cut = false;
    for token in tokens {
        let overlaps = token.range.start < end && start < token.range.end;
        if !overlaps {
            continue;
        }
        let partly = token.range.start < start || end < token.range.end;
        cut |= partly;
        start = start.min(token.range.start);
        end = end.max(token.range.end);
        removed.push(token.label.clone());
    }
    if !cut {
        return None;
    }
    let mut text = String::with_capacity(old.len());
    text.push_str(&old[..start]);
    text.push_str(edit.inserted);
    text.push_str(&old[end..]);
    Some((text, start + edit.inserted.len(), removed))
}

#[cfg(feature = "conversation")]
/// Keeps both ends of a selection out of tokens: an end that moved forward into a token goes to
/// its end, one that moved back to its start, and one placed inside to the nearer edge.
pub(crate) fn snap_range(
    text: &str,
    tokens: &[Token],
    range: CCursorRange,
    previous: Option<CCursorRange>,
) -> CCursorRange {
    let snap = |cursor: CCursor, before: Option<CCursor>| -> CCursor {
        let at = byte_index(text, cursor.index.0);
        let Some(token) = tokens
            .iter()
            .find(|token| token.range.start < at && at < token.range.end)
        else {
            return cursor;
        };
        let forward = match before.map(|b| byte_index(text, b.index.0)) {
            Some(was) if was < at => true,
            Some(was) if was > at => false,
            _ => at - token.range.start > token.range.end - at,
        };
        let edge = if forward {
            token.range.end
        } else {
            token.range.start
        };
        CCursor::new(char_index(text, edge))
    };
    let mut snapped = range;
    snapped.primary = snap(range.primary, previous.map(|p| p.primary));
    snapped.secondary = snap(range.secondary, previous.map(|p| p.secondary));
    snapped
}

#[cfg(all(test, feature = "conversation"))]
mod tests {
    use super::*;

    fn token(text: &str, raw: &str) -> Token {
        let start = text.find(raw).unwrap();
        Token {
            range: start..start + raw.len(),
            shown: std::iter::once(start + 2..start + raw.find(']').unwrap()).collect(),
            label: raw[2..raw.find(']').unwrap()].to_owned(),
        }
    }

    #[test]
    fn a_cut_into_a_token_takes_it_whole() {
        let old = "Hi @[Ana](1) there";
        let tokens = vec![token(old, "@[Ana](1)")];
        // Backspace after the token removes its last character.
        let (text, caret, removed) = repair_edit(old, "Hi @[Ana](1 there", &tokens).unwrap();
        assert_eq!(text, "Hi  there");
        assert_eq!(caret, 3);
        assert_eq!(removed, vec!["Ana".to_owned()]);
        // Typing elsewhere is left alone.
        assert_eq!(repair_edit(old, "Hi @[Ana](1) there!", &tokens), None);
    }

    #[test]
    fn the_caret_steps_over_tokens() {
        let text = "Hi @[Ana](1) x";
        let tokens = vec![token(text, "@[Ana](1)")];
        let one = |at| CCursorRange::one(CCursor::new(at));
        // Moving right from the token's start lands at its end.
        let snapped = snap_range(text, &tokens, one(4), Some(one(3)));
        assert_eq!(snapped.primary.index.0, 12);
        let snapped = snap_range(text, &tokens, one(11), Some(one(12)));
        assert_eq!(snapped.primary.index.0, 3);
    }
}
