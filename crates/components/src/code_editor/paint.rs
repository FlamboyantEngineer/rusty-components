//! Drawing the source: its tokens' colours, the rectangles of a range of it, and the gutter
//! (`labs/reference/code-editor.css`).

use std::ops::Range;

use egui::{
    Align2, Color32, FontId, Galley, Pos2, Rect, Stroke, Ui, pos2,
    text::{LayoutJob, TextFormat},
    vec2,
};
use rusty_theme::Theme;

use super::{Metrics, diagnostics::Mark};
use crate::{CodeToken, Severity};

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
            tokens.get(first..last.max(first)).unwrap_or_default()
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
            job.append(
                source.get(at..start).unwrap_or_default(),
                0.0,
                colors.format(None, font, line),
            );
        }
        job.append(
            source.get(start..end).unwrap_or_default(),
            0.0,
            colors.format(token.kind.as_deref(), font, line),
        );
        at = end;
    }
    if at < source.len() || job.sections.is_empty() {
        // An empty source still has a section, for its row height.
        job.append(
            source.get(at..).unwrap_or_default(),
            0.0,
            colors.format(None, font, line),
        );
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
    (galley, galley_pos): (&Galley, Pos2),
    first_line_number: usize,
    severity: &dyn Fn(usize) -> Option<Color32>,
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
            // `.ui-code-editor__line-number { padding-inline-end: pad; text-align: end }`; a line
            // with a problem takes its severity's tone (the mono face has no strong weight).
            painter.text(
                pos2(rect.right() - metrics.pad, top + metrics.line / 2.0),
                Align2::RIGHT_CENTER,
                number.to_string(),
                font.clone(),
                severity(number - first_line_number).unwrap_or_else(|| theme.muted()),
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

/// The problems' places along the scroll track (`.ui-code-editor__scroll-marker`): `min-height:
/// 2px`, the danger tone for errors and the warning fill for warnings, at the right edge of `rect`.
pub(crate) fn scroll_marks(ui: &Ui, theme: &Theme, rect: Rect, galley: &Galley, marks: &[Mark]) {
    // Where each row starts, in characters: a galley finds a cursor by walking its rows.
    let mut chars = 0;
    let starts: Vec<usize> = (galley.rows.iter())
        .map(|placed| {
            let start = chars;
            chars +=
                placed.row.char_count_excluding_newline().0 + usize::from(placed.ends_with_newline);
            start
        })
        .collect();
    let row_of = |char: usize| {
        let after = starts.partition_point(|start| *start <= char);
        galley
            .rows
            .get(after.saturating_sub(1))
            .map_or(Rect::NOTHING, egui::epaint::text::PlacedRow::rect)
    };
    let total = galley.rect.height().max(1.0);
    let width = ui.spacing().scroll.bar_width.min(6.0);
    let track = Rect::from_min_max(
        pos2(rect.right() - width - 2.0, rect.top() + 2.0),
        rect.max - vec2(2.0, 2.0),
    );
    let painter = ui.painter().with_clip_rect(track);
    for mark in marks {
        let (start, end) = (row_of(mark.chars.start), row_of(mark.chars.end));
        let top = track.top() + track.height() * start.top() / total;
        let height = (track.height() * (end.bottom() - start.top()) / total).max(2.0);
        let color = match mark.severity {
            Severity::Error => theme.tokens.danger.color(),
            Severity::Warning => theme.tokens.warning_fill.color(),
        };
        painter.rect_filled(
            Rect::from_min_size(pos2(track.left(), top), vec2(track.width(), height)),
            0.0,
            color,
        );
    }
}
