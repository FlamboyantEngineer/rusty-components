//! Tokens in a plain text box: runs of the text (a mention's `@[Name](id)`) that the box draws as
//! a pill showing only part of the run, that the caret steps over whole and that one Backspace or
//! Delete removes whole, while the text keeps the raw token (after ui-components' rich composer
//! pills, `composer-pill.tsx`, RC-COMMENT-COMPOSER-2.2).
//!
//! The box lays the hidden parts of a token out in a tiny transparent face, so the text and its
//! characters stay one to one with what egui edits, and paints the pill behind the shown part.

use std::{borrow::Cow, ops::Range};

use egui::{
    Color32, CornerRadius, FontId, Galley, Pos2, Rect, Shape,
    epaint::text::CharIndex,
    pos2,
    text::{LayoutJob, TextFormat},
};

use crate::common::part::str_part;
use crate::common::text_edit::byte_to_char;
use crate::text_mask::MaskEdit;

// The composers' editing helpers.
#[cfg(feature = "conversation")]
use crate::common::text_edit::char_to_byte;
#[cfg(feature = "conversation")]
use egui::text::{CCursor, CCursorRange};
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
    /// The address of a picture the pill shows before its text, at the text's height (an
    /// image's thumbnail, RC-COMMENT-COMPOSER-3.4).
    pub picture: Option<String>,
}

impl Token {
    /// The token `shift` bytes on.
    fn moved(&self, shift: isize) -> Self {
        let shown = self.shown.iter();
        Self {
            range: shift_range(&self.range, shift),
            shown: shown.map(|run| shift_range(run, shift)).collect(),
            ..self.clone()
        }
    }

    /// Whether its ranges cut `text` at whole characters, in order.
    fn fits(&self, text: &str) -> bool {
        let mut at = self.range.start;
        text.get(self.range.clone()).is_some()
            && self.shown.iter().all(|run| {
                let ordered = at <= run.start && run.end <= self.range.end;
                at = run.end;
                ordered && text.get(run.clone()).is_some()
            })
    }
}

/// `range` moved `shift` bytes on.
pub(crate) fn shift_range(range: &Range<usize>, shift: isize) -> Range<usize> {
    range.start.saturating_add_signed(shift)..range.end.saturating_add_signed(shift)
}

/// The tokens of `old` where they stand in `new`, the text an edit made of it: those before the
/// edit stay, those after it move, and those it touched go. egui lays the text out again within
/// the frame of an edit, before the caller has read its tokens anew.
/// The caret is not known yet while egui lays the text out: in a run of equal characters the
/// edit is placed where it touches the fewest tokens, the run's last place first.
pub(crate) fn follow_tokens<'t>(tokens: &'t [Token], old: &str, new: &str) -> Cow<'t, [Token]> {
    if tokens.is_empty() || old == new {
        return Cow::Borrowed(tokens);
    }
    let touched = |edit: &MaskEdit<'_>| {
        let (from, to) = (edit.before.len(), edit.before.len() + edit.removed.len());
        let touches = |token: &&Token| token.range.end > from && token.range.start < to;
        let inside = |token: &&Token| token.range.start < from && from < token.range.end;
        tokens.iter().filter(|t| touches(t) || inside(t)).count()
    };
    let last = MaskEdit::between(old, new);
    let first = MaskEdit::around(old, new, Some(0));
    let edit = if touched(&first) < touched(&last) {
        first
    } else {
        last
    };
    let from = edit.before.len();
    let to = from + edit.removed.len();
    let shift = edit.inserted.len().cast_signed() - edit.removed.len().cast_signed();
    let kept = tokens.iter().filter_map(|token| {
        if token.range.end <= from {
            Some(token.clone())
        } else {
            (token.range.start >= to).then(|| token.moved(shift))
        }
    });
    Cow::Owned(kept.collect())
}

/// The face hidden characters are set in: too small to see or to take room.
const HIDDEN_SIZE: f32 = 0.01;

/// `.ui-message-composer__pill { padding: 0 4px }`.
const PILL_PAD: f32 = 4.0;

/// The gap between a pill's picture and its text.
const PICTURE_GAP: f32 = 4.0;

/// The side of the square a pill's picture fits in, for text of `size`.
fn picture_side(size: f32) -> f32 {
    (size * 1.15).round()
}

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
        if token.range.start < at || !token.fits(text) {
            continue;
        }
        job.append(str_part(text, at..token.range.start), 0.0, plain.clone());
        let mut inner = token.range.start;
        for (index, run) in token.shown.iter().enumerate() {
            let before = str_part(text, inner..run.start);
            if index == 0 {
                let lead = token
                    .picture
                    .as_ref()
                    .map_or(0.0, |_| picture_side(look.font.size) + PICTURE_GAP);
                pad_run(&mut job, before, look, measure, &hidden, lead);
            } else {
                job.append(before, 0.0, hidden.clone());
            }
            job.append(str_part(text, run.clone()), 0.0, shown.clone());
            inner = run.end;
        }
        if token.shown.is_empty() {
            // A pill with nothing to show: its picture alone.
            let lead = token
                .picture
                .as_ref()
                .map_or(0.0, |_| picture_side(look.font.size));
            let last = str_part(text, ..token.range.end).chars().next_back();
            let end = token.range.end - last.map_or(0, char::len_utf8);
            pad_run(
                &mut job,
                str_part(text, inner..end),
                look,
                measure,
                &hidden,
                lead,
            );
            inner = end;
        }
        let rest = str_part(text, inner..token.range.end);
        // The last character pads the pill's end; the rest before it is hidden.
        if let Some((last, c)) = rest.char_indices().last() {
            job.append(str_part(rest, ..last), 0.0, hidden.clone());
            let (mut pad, short) = spacer(look, measure, c, PILL_PAD);
            pad.extra_letter_spacing = short;
            job.append(str_part(rest, last..), 0.0, pad);
        }
        at = token.range.end;
    }
    job.append(str_part(text, at..), 0.0, plain);
    job
}

/// A token's hidden start: its first character pads the pill's start, the rest is hidden.
fn pad_run(
    job: &mut LayoutJob,
    run: &str,
    look: &TokenLook,
    measure: &dyn Fn(&FontId, char) -> f32,
    hidden: &TextFormat,
    lead: f32,
) {
    let mut chars = run.char_indices();
    let Some((_, first)) = chars.next() else {
        return;
    };
    let (pad, short) = spacer(look, measure, first, PILL_PAD);
    let at = first.len_utf8();
    job.append(str_part(run, ..at), 0.0, pad);
    let Some((_, second)) = chars.next() else {
        return;
    };
    // The first character is the start padding. What it lacks and a picture's room ride on the
    // second, beside a picture in the box's face so the row keeps its height: egui adds a
    // section's letter spacing before each of its characters, so the room lands between the two,
    // inside the pill.
    let split = at + second.len_utf8();
    let face = if lead > 0.0 {
        &look.font
    } else {
        &hidden.font_id
    };
    let mut format = TextFormat::simple(face.clone(), Color32::TRANSPARENT);
    format.extra_letter_spacing = (lead + short - measure(face, second)).max(0.0);
    job.append(str_part(run, at..split), 0.0, format);
    job.append(str_part(run, split..), 0.0, hidden.clone());
}

/// A transparent character `c` sized so its advance is `advance`, a pill's padding, but no larger
/// than the text, whose row it would make taller, and the width it then lacks.
fn spacer(
    look: &TokenLook,
    measure: &dyn Fn(&FontId, char) -> f32,
    c: char,
    advance: f32,
) -> (TextFormat, f32) {
    let width = measure(&look.font, c).max(0.1);
    let size = (look.font.size * advance / width).clamp(HIDDEN_SIZE, look.font.size);
    let short = (advance - width * size / look.font.size).max(0.0);
    let face = FontId::new(size, look.font.family.clone());
    (TextFormat::simple(face, Color32::TRANSPARENT), short)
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
        if !token.fits(text) {
            continue;
        }
        let first = byte_to_char(text, token.range.start);
        let last = byte_to_char(text, token.range.end);
        for rect in text_rects(galley, &(first..last)) {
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

/// The rectangles a range of characters covers in a galley, one per row it takes width on.
pub(crate) fn text_rects(galley: &Galley, chars: &Range<usize>) -> Vec<Rect> {
    let mut rects = row_rects(galley, chars);
    rects.retain(|rect| rect.width() >= 0.5);
    rects
}

/// The rectangles a range of characters covers in a galley, one per row it has a character on.
/// Reading the rows rather than cursor positions keeps a range that wraps whole to the next row
/// off the end of the row before (a cursor at a wrap belongs to the earlier row).
pub(crate) fn row_rects(galley: &Galley, chars: &Range<usize>) -> Vec<Rect> {
    let mut rects = Vec::new();
    let mut row_start = 0;
    for row in &galley.rows {
        let from = chars.start.max(row_start);
        let to = (chars.end).min(row_start + row.char_count_excluding_newline().0);
        if from < to {
            let left = row.pos.x + row.x_offset(CharIndex(from - row_start));
            let right = row.pos.x + row.x_offset(CharIndex(to - row_start));
            rects.push(Rect::from_min_max(
                pos2(left, row.min_y()),
                pos2(right, row.max_y()),
            ));
        }
        row_start += row.char_count_including_newline().0;
        if row_start >= chars.end {
            break;
        }
    }
    rects
}

/// Where the pictures of a galley's pills go, with their addresses: a square at the text's
/// height after each such pill's start padding.
pub(crate) fn picture_rects<'t>(
    galley: &Galley,
    origin: Pos2,
    text: &str,
    tokens: &'t [Token],
    look: &TokenLook,
) -> Vec<(Rect, &'t str)> {
    let side = picture_side(look.font.size);
    let mut out = Vec::new();
    for token in tokens {
        let Some(picture) = token.picture.as_deref() else {
            continue;
        };
        if !token.fits(text) {
            continue;
        }
        let first = byte_to_char(text, token.range.start);
        if let Some(rect) = text_rects(galley, &(first..first + 2)).first() {
            let min = egui::pos2(rect.left() + PILL_PAD, rect.center().y - side / 2.0);
            out.push((
                Rect::from_min_size(min, egui::vec2(side, side)).translate(origin.to_vec2()),
                picture,
            ));
        }
    }
    out
}

/// Paints a pill's picture fitted into `rect`, at the pill's radius.
pub(crate) fn paint_picture(ui: &egui::Ui, rect: Rect, uri: &str, look: &TokenLook) {
    let poll = egui::Image::new(uri.to_owned()).load_for_size(ui.ctx(), rect.size());
    if let Ok(egui::load::TexturePoll::Ready { texture }) = poll {
        paint_contained(ui, rect, texture, look.corner);
    }
}

/// Paints `texture` whole in the middle of `rect`, as large as fits (`object-fit: contain`).
pub(crate) fn paint_contained(
    ui: &egui::Ui,
    rect: Rect,
    texture: egui::load::SizedTexture,
    corner: CornerRadius,
) {
    let natural = texture.size;
    let scale = (rect.width() / natural.x.max(1.0)).min(rect.height() / natural.y.max(1.0));
    egui::Image::from_texture(texture)
        .corner_radius(corner)
        .paint_at(ui, Rect::from_center_size(rect.center(), natural * scale));
}

/// The name of a raw token (`[A\]b]`) from byte `from` to its unquoted `]`: its runs without the
/// quoting backslashes, and where it ends.
#[cfg(feature = "conversation")]
pub(crate) fn unquoted_runs(raw: &str, from: usize) -> (Vec<Range<usize>>, usize) {
    let bytes = raw.as_bytes();
    let mut runs = Vec::new();
    let (mut start, mut at) = (from, from);
    while let Some(&byte) = bytes.get(at)
        && byte != b']'
    {
        if byte == b'\\' {
            runs.push(start..at);
            start = at + 1;
            at += 1;
        }
        at += 1;
    }
    runs.push(start..at);
    runs.retain(|run| !run.is_empty());
    (runs, at)
}

#[cfg(feature = "conversation")]
/// An edit that cut into a token, made whole: a deletion that took part of a token takes all of
/// it. The edit is placed by `caret`, the byte offset in `new` of the collapsed caret the text
/// box left after it, so deleting a character just before a token that starts with the same one
/// keeps the token. The repaired text, the caret's byte offset after it and the labels of the
/// tokens removed.
pub(crate) fn repair_edit(
    (old, new): (&str, &str),
    tokens: &[Token],
    caret: Option<usize>,
) -> Option<(String, usize, Vec<String>)> {
    let edit = MaskEdit::around(old, new, caret);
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
    text.push_str(str_part(old, ..start));
    text.push_str(edit.inserted);
    text.push_str(str_part(old, end..));
    Some((text, start + edit.inserted.len(), removed))
}

#[cfg(feature = "conversation")]
/// Repairs an edit of `text` from `old` that cut into a token, which then goes whole, and
/// announces each token removed: gives where the caret goes when it did.
pub(crate) fn repair_announced(
    ctx: &egui::Context,
    old: &str,
    text: &mut String,
    tokens: &[Token],
    (announcer, caret): (crate::Announcer, Option<usize>),
) -> Option<usize> {
    let (repaired, caret, removed) = repair_edit((old, text), tokens, caret)?;
    *text = repaired;
    for label in removed {
        announcer.announce(
            ctx,
            crate::strings::removed_from_message(&label),
            crate::Politeness::Polite,
        );
    }
    Some(caret)
}

#[cfg(feature = "conversation")]
/// The byte offset in `text` of the collapsed caret of the text edit `id`, none for a selection.
pub(crate) fn edit_caret(ctx: &egui::Context, id: egui::Id, text: &str) -> Option<usize> {
    let range = egui::text_edit::TextEditState::load(ctx, id)?
        .cursor
        .char_range()?;
    (range.primary.index == range.secondary.index)
        .then(|| char_to_byte(text, range.primary.index.0))
}

#[cfg(feature = "conversation")]
/// Steps the caret and selection of the text edit `id` over `text`'s tokens whole, from where
/// they were last pass (`previous`): gives the selection.
pub(crate) fn snap_caret(
    ctx: &egui::Context,
    id: egui::Id,
    text: &str,
    tokens: &[Token],
    previous: Option<CCursorRange>,
) -> Option<CCursorRange> {
    let mut state = egui::text_edit::TextEditState::load(ctx, id).unwrap_or_default();
    if let Some(range) = state.cursor.char_range() {
        let snapped = snap_range(text, tokens, range, previous);
        if snapped != range {
            state.cursor.set_char_range(Some(snapped));
            state.clone().store(ctx, id);
        }
    }
    state.cursor.char_range()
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
        let at = char_to_byte(text, cursor.index.0);
        let Some(token) = tokens
            .iter()
            .find(|token| token.range.start < at && at < token.range.end)
        else {
            return cursor;
        };
        let forward = match before.map(|b| char_to_byte(text, b.index.0)) {
            Some(was) if was < at => true,
            Some(was) if was > at => false,
            _ => at - token.range.start > token.range.end - at,
        };
        let edge = if forward {
            token.range.end
        } else {
            token.range.start
        };
        CCursor::new(byte_to_char(text, edge))
    };
    let mut snapped = range;
    snapped.primary = snap(range.primary, previous.map(|p| p.primary));
    snapped.secondary = snap(range.secondary, previous.map(|p| p.secondary));
    snapped
}

#[cfg(test)]
#[cfg(feature = "conversation")]
mod tests {
    use super::*;

    fn token(text: &str, raw: &str) -> Token {
        let start = text.find(raw).unwrap();
        Token {
            range: start..start + raw.len(),
            shown: std::iter::once(start + 2..start + raw.find(']').unwrap()).collect(),
            label: raw.get(2..raw.find(']').unwrap()).unwrap().to_owned(),
            picture: None,
        }
    }

    // RC-MESSAGE-COMPOSER-4.3: within the frame of an edit the pills are laid out where it left
    // them, and never across a character.
    #[test]
    fn tokens_follow_an_edit_before_they_are_read_anew() {
        let old = "@[José](1) and @[Ana](2)";
        let tokens = vec![token(old, "@[José](1)"), token(old, "@[Ana](2)")];
        let new = "é@[José](1) and @[Ana](2)";
        let moved = follow_tokens(&tokens, old, new);
        assert_eq!(*moved, [token(new, "@[José](1)"), token(new, "@[Ana](2)")]);
        let cut = "@[José](1) and @[An](2)";
        assert_eq!(*follow_tokens(&tokens, old, cut), tokens[..1]);
        assert!(follow_tokens(&tokens, old, "こんにちは").is_empty());
        assert!(!tokens[0].fits("こんにちは世界"));
    }

    #[test]
    fn a_cut_into_a_token_takes_it_whole() {
        let old = "Hi @[Ana](1) there";
        let tokens = vec![token(old, "@[Ana](1)")];
        // Backspace after the token removes its last character.
        let (text, caret, removed) =
            repair_edit((old, "Hi @[Ana](1 there"), &tokens, None).unwrap();
        assert_eq!(text, "Hi  there");
        assert_eq!(caret, 3);
        assert_eq!(removed, vec!["Ana".to_owned()]);
        // Typing elsewhere is left alone.
        assert_eq!(
            repair_edit((old, "Hi @[Ana](1) there!"), &tokens, None),
            None
        );
    }

    // RC-COMMENT-COMPOSER-2.2, RC-MESSAGE-COMPOSER-4.3: an edit just before a token that starts
    // with the character edited is placed by the caret, so the token stays; with the caret after
    // the token's first character it cuts the token, which goes whole.
    #[test]
    fn the_caret_places_an_edit_beside_a_token() {
        let old = "@@[Ana](1) x";
        let tokens = vec![token(old, "@[Ana](1)")];
        let new = "@[Ana](1) x";
        assert_eq!(repair_edit((old, new), &tokens, Some(0)), None);
        let (text, _, removed) = repair_edit((old, new), &tokens, Some(1)).unwrap();
        assert_eq!((text.as_str(), removed), ("@ x", vec!["Ana".to_owned()]));
        let typed = "@@@[Ana](1) x";
        let moved = follow_tokens(&tokens, old, typed);
        assert_eq!(*moved, [token(typed, "@[Ana](1)")]);
    }

    /// Lays `text` out with its tokens at `width` and returns the galley and the pills.
    fn pills_at(text: &str, tokens: &[Token], width: f32) -> (std::sync::Arc<Galley>, Vec<Rect>) {
        let ctx = egui::Context::default();
        let mut out = None;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let look = TokenLook::new(&Theme::of(ui), &FontId::proportional(14.0), Color32::BLACK);
            let measure = |font: &FontId, c: char| ui.fonts_mut(|fonts| fonts.glyph_width(font, c));
            let mut job = token_job(text, tokens, &look, &measure);
            job.wrap.max_width = width;
            let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
            let rects = pill_shapes(&galley, Pos2::ZERO, text, tokens, &look)
                .into_iter()
                .map(|shape| shape.visual_bounding_rect())
                .collect();
            out = Some((galley, rects));
        });
        output.textures_delta.clear();
        out.unwrap()
    }

    // RC-COMMENT-COMPOSER-3.4: a picture pill starts where the text before it ends, with its
    // picture inside it.
    #[test]
    fn a_picture_pill_takes_no_room_before_it() {
        let text = "The badge ![Badge|small](badge:1) sits";
        let mut badge = token(text, "![Badge|small](badge:1)");
        badge.shown = std::iter::once(badge.range.start + 2..badge.range.start + 7).collect();
        badge.picture = Some("badge:1".to_owned());
        let (galley, pills) = pills_at(text, std::slice::from_ref(&badge), 2000.0);
        let space = &galley.rows[0].glyphs[9];
        let gap = pills[0].left() - (space.pos.x + space.advance_width);
        assert!(gap.abs() < 0.5, "gap before the pill: {gap}");
        let label = &galley.rows[0].glyphs[12];
        let room = label.pos.x - pills[0].left();
        let want = PILL_PAD + picture_side(14.0) + PICTURE_GAP;
        assert!((room - want).abs() < 0.5, "room before the label: {room}");
    }

    // RC-COMMENT-COMPOSER-3.4: the narrow marks that pad a picture's pill leave its row as high as
    // any other, so the pill, its picture and its label stand on one middle.
    #[test]
    fn a_picture_pill_leaves_its_row_as_high() {
        let text = "The badge ![Badge|small](badge:1) sits";
        let mut badge = token(text, "![Badge|small](badge:1)");
        badge.shown = std::iter::once(badge.range.start + 2..badge.range.start + 7).collect();
        badge.picture = Some("badge:1".to_owned());
        let (plain, _) = pills_at("The badge sits", &[], 2000.0);
        let (galley, pills) = pills_at(text, std::slice::from_ref(&badge), 2000.0);
        assert!((galley.rows[0].height() - plain.rows[0].height()).abs() < 0.01);
        let last = &galley.rows[0].glyphs[16];
        let end = pills[0].right() - (last.pos.x + last.advance_width);
        // egui sets each glyph on a whole pixel, the letter as well as the end's.
        assert!((end - PILL_PAD).abs() < 1.0, "end padding: {end}");
    }

    #[test]
    fn a_pill_wrapped_whole_to_the_next_row_draws_nothing_on_the_row_before() {
        // RC-MESSAGE-COMPOSER-4.3: the second mention starts the second row.
        let text = "Review @[first-board.layout](1) and @[second-board.layout](2) together";
        let tokens = vec![
            token(text, "@[first-board.layout](1)"),
            token(text, "@[second-board.layout](2)"),
        ];
        let (_, wide) = pills_at(text, &tokens, 2000.0);
        let one_row = wide[1].height();
        // Narrow enough that the second mention cannot follow "and" on the first row.
        let width = wide[1].left() + 4.0;
        let (galley, pills) = pills_at(text, &tokens, width);
        assert!(galley.rows.len() >= 2, "the text wraps");
        assert_eq!(pills.len(), 2, "one pill a mention: {pills:?}");
        let second_row = galley.rows[1].min_y();
        assert!(
            pills[0].bottom() <= second_row + 0.5,
            "first pill on row one"
        );
        assert!(
            pills[1].top() >= second_row - 0.5,
            "second pill only on row two"
        );
        assert!((pills[1].height() - one_row).abs() < 0.5);
    }

    #[test]
    fn a_pill_broken_across_rows_draws_one_piece_a_row() {
        // RC-MESSAGE-COMPOSER-4.3: a mention whose name has spaces may break inside it.
        let text = "@[alpha beta gamma delta epsilon zeta eta theta](1)";
        let tokens = vec![token(
            text,
            "@[alpha beta gamma delta epsilon zeta eta theta](1)",
        )];
        let (_, wide) = pills_at(text, &tokens, 2000.0);
        let (galley, pills) = pills_at(text, &tokens, wide[0].width() / 3.0);
        assert!(galley.rows.len() >= 3, "the mention spans three rows");
        assert_eq!(pills.len(), galley.rows.len(), "{pills:?}");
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
