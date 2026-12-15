//! Drawing the source: its tokens' colours, the rectangles of a range of it, and the gutter
//! (`labs/reference/code-editor.css`).

use std::ops::Range;

use egui::{
    Align2, Color32, FontId, Galley, Pos2, Rect, Stroke, Ui, pos2,
    text::{LayoutJob, TextFormat},
};
use rusty_theme::Theme;

use super::Metrics;
use crate::CodeToken;

/// The colours of the token types (`.ui-code-editor__token[data-token]`).
#[derive(Clone, Copy, Hash)]
pub(crate) struct TokenColors {
    text: Color32,
    keyword: Color32,
    string: Color32,
    number: Color32,
    muted: Color32,
    danger: Color32,
}

impl TokenColors {
    pub(crate) fn of(theme: &Theme, text: Color32) -> Self {
        let tokens = theme.tokens;
        Self {
            text,
            keyword: theme.accent_ink(),
            string: tokens.success.color(),
            number: tokens.warning.color(),
            muted: theme.muted(),
            danger: tokens.danger.color(),
        }
    }

    fn format(&self, kind: Option<&str>, font: &FontId, line: f32) -> TextFormat {
        let color = match kind {
            // Keywords, keys and links in the accent ink; strings green; numbers and literals in
            // the warning tone; comments and punctuation muted; invalid text red, underlined.
            Some("keyword" | "key" | "link") => self.keyword,
            Some("string") => self.string,
            Some("number" | "literal") => self.number,
            Some("comment" | "punctuation") => self.muted,
            Some("invalid") => self.danger,
            _ => self.text,
        };
        TextFormat {
            font_id: font.clone(),
            color,
            line_height: Some(line),
            italics: kind == Some("comment"),
            underline: if kind == Some("invalid") {
                Stroke::new(1.0, self.danger)
            } else {
                Stroke::NONE
            },
            ..TextFormat::default()
        }
    }
}

/// The layout of `source`: each token in `window` (all of them without one) in its type's colour,
/// the rest plain, wrapped at `wrap_width`.
pub(crate) fn job(
    source: &str,
    tokens: &[CodeToken],
    window: Option<Range<usize>>,
    font: &FontId,
    line: f32,
    colors: &TokenColors,
    wrap_width: f32,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap_width;
    let mut at = 0;
    let tokens = match window {
        Some(window) => {
            let first = tokens.partition_point(|token| token.range.end <= window.start);
            let last = tokens.partition_point(|token| token.range.start < window.end);
            &tokens[first..last.max(first)]
        }
        None => tokens,
    };
    for token in tokens {
        let start = token.range.start.max(at);
        let end = token.range.end.min(source.len());
        if start >= end || !source.is_char_boundary(start) || !source.is_char_boundary(end) {
            continue;
        }
        if start > at {
            job.append(&source[at..start], 0.0, colors.format(None, font, line));
        }
        job.append(
            &source[start..end],
            0.0,
            colors.format(token.kind.as_deref(), font, line),
        );
        at = end;
    }
    if at < source.len() || job.sections.is_empty() {
        // An empty source still has a section, for its row height.
        job.append(&source[at..], 0.0, colors.format(None, font, line));
    }
    job
}

/// The rectangles, in galley coordinates, that a range of chars covers: one per row it touches.
pub(crate) fn range_rects(galley: &Galley, chars: Range<usize>) -> Vec<Rect> {
    let mut rects = Vec::new();
    let mut row_start = 0;
    for placed in &galley.rows {
        let count = placed.row.char_count_excluding_newline().0;
        let row_end = row_start + count;
        let start = chars.start.max(row_start);
        let end = chars.end.min(row_end);
        if start < end {
            let rect = placed.rect();
            let left = placed.pos.x
                + placed
                    .row
                    .x_offset(egui::text::CharIndex(start - row_start));
            let right = placed.pos.x + placed.row.x_offset(egui::text::CharIndex(end - row_start));
            rects.push(Rect::from_x_y_ranges(left..=right, rect.y_range()));
        }
        row_start = row_end + usize::from(placed.ends_with_newline);
        if row_start >= chars.end {
            break;
        }
    }
    rects
}

/// The bytes of `source` within one viewport above and below the rows `clip` shows.
pub(crate) fn visible_window(
    galley: &Galley,
    galley_pos: Pos2,
    clip: Rect,
    source: &str,
) -> Option<Range<usize>> {
    let reach = clip.height();
    let top = clip.top() - reach - galley_pos.y;
    let bottom = clip.bottom() + reach - galley_pos.y;
    let mut chars = 0;
    let mut first = None;
    let mut last = 0;
    for placed in &galley.rows {
        let count =
            placed.row.char_count_excluding_newline().0 + usize::from(placed.ends_with_newline);
        if placed.pos.y + placed.rect().height() >= top && placed.pos.y <= bottom {
            first.get_or_insert(chars);
            last = chars + count;
        }
        chars += count;
        if placed.pos.y > bottom {
            break;
        }
    }
    let first = first?;
    let mut bytes = source
        .char_indices()
        .map(|(at, _)| at)
        .chain([source.len()]);
    let start = bytes.nth(first).unwrap_or(source.len());
    let end = match last.checked_sub(first + 1) {
        Some(step) => bytes.nth(step).unwrap_or(source.len()),
        None => start,
    };
    Some(start..end.max(start))
}

/// The gutter (RC-CODE-EDITOR-2): the surface fill, a rule at its end, and each line's number
/// level with its first row, a wrapped line keeping one number.
pub(crate) fn gutter(
    ui: &Ui,
    theme: &Theme,
    metrics: &Metrics,
    rect: Rect,
    galley: &Galley,
    galley_pos: Pos2,
    first_line_number: usize,
) {
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let corner = rusty_theme::radius(theme.tokens.radius);
    // `background: var(--ref-surface)`, clipped to the frame's rounded corners.
    painter.rect_filled(
        rect.shrink(1.0),
        egui::CornerRadius {
            nw: corner.nw.saturating_sub(1),
            sw: corner.sw.saturating_sub(1),
            ne: 0,
            se: 0,
        },
        theme.surface(),
    );
    painter.line_segment(
        [rect.right_top(), rect.right_bottom()],
        Stroke::new(1.0, theme.border()),
    );
    let font = theme.mono(metrics.font_size);
    let mut number = first_line_number;
    let mut starts_line = true;
    for placed in &galley.rows {
        let top = galley_pos.y + placed.pos.y;
        if starts_line && top + metrics.line >= rect.top() && top <= rect.bottom() {
            // `.ui-code-editor__line-number { padding-inline-end: pad; text-align: end }`.
            painter.text(
                pos2(rect.right() - metrics.pad, top + metrics.line / 2.0),
                Align2::RIGHT_CENTER,
                number.to_string(),
                font.clone(),
                theme.muted(),
            );
        }
        if placed.ends_with_newline {
            number += 1;
            starts_line = true;
        } else {
            starts_line = false;
        }
        if top > rect.bottom() {
            break;
        }
    }
}
