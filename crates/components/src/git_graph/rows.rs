//! Drawing a row of the graph: its lanes and node, its text and its ref chips (RC-GIT-GRAPH-1.2).

use std::sync::Arc;

use egui::epaint::CubicBezierShape;
use egui::{Color32, CornerRadius, FontId, Galley, Painter, Pos2, Rect, Stroke, Ui, pos2, vec2};
use rusty_theme::{Theme, Weight};

use super::model::{GitCommit, GitGraphRow, GitLineKind, GitRef, GitRefKind};
use crate::Glyph;

/// A row's height (`.ui-git-graph__row > .ui-git-graph__commit { height: 1.375rem }`).
pub(crate) const ROW: f32 = 22.0;
/// ui-components draws the cell on a view box `16` wide per lane and `24` high, sized by the
/// row's height.
const VIEW_LANE: f32 = 16.0;
const VIEW_ROW: f32 = 24.0;
const SCALE: f32 = ROW / VIEW_ROW;
/// The row's padding (`padding-inline: 4px 8px`) and gap (`gap: 6px`).
pub(crate) const PAD_START: f32 = 4.0;
pub(crate) const PAD_END: f32 = 8.0;
pub(crate) const GAP: f32 = 6.0;
/// A ref chip's height (`height: 1rem`), padding (`padding-inline: 4px 6px`), gap (`gap: 3px`)
/// and glyph (12 px), and the gap between chips (`.ui-git-graph__refs { gap: 4px }`).
const CHIP: f32 = 16.0;
const CHIP_START: f32 = 4.0;
const CHIP_END: f32 = 6.0;
const CHIP_GAP: f32 = 3.0;
const CHIP_GLYPH: f32 = 12.0;
const CHIPS_GAP: f32 = 4.0;
/// The longest chip (`max-width: 160px`).
const CHIP_MAX: f32 = 160.0;

/// The color of lane slot `slot`: the category colors, as the reference sheet's
/// `--ref-git-graph-lane` picks them.
pub(crate) fn lane_color(theme: &Theme, slot: usize) -> Color32 {
    let tokens = &theme.tokens;
    match slot {
        0 => tokens.category_0.color(),
        1 => tokens.category_1.color(),
        2 => tokens.category_2.color(),
        3 => tokens.category_3.color(),
        4 => tokens.category_4.color(),
        5 => tokens.category_5.color(),
        6 => tokens.category_6.color(),
        7 => tokens.category_9_fill.color(),
        8 => tokens.category_8_fill.color(),
        _ => tokens.category_10_fill.color(),
    }
}

/// The cell's width for a row spanning `lanes` lanes.
pub(crate) fn cell_width(lanes: usize) -> f32 {
    lanes as f32 * VIEW_LANE * SCALE
}

fn center_of(origin: Pos2, lane: usize) -> f32 {
    origin.x + (lane as f32 * VIEW_LANE + VIEW_LANE / 2.0) * SCALE
}

/// Paints the row's lines, then its node: a dot, a ring for a merge, a thick ring for the
/// checked-out commit (`.ui-git-graph__line`, `.ui-git-graph__node`).
pub(crate) fn paint_cell(
    painter: &Painter,
    origin: Pos2,
    row: &GitGraphRow,
    (merge, head): (bool, bool),
    (theme, color_count): (&Theme, usize),
) {
    let slot = |color: usize| lane_color(theme, color % color_count.max(1));
    let middle = origin.y + ROW / 2.0;
    for line in &row.lines {
        let (x1, x2) = (center_of(origin, line.from), center_of(origin, line.to));
        let (top, bottom) = match line.kind {
            GitLineKind::Pass => (origin.y, origin.y + ROW),
            GitLineKind::In => (origin.y, middle),
            GitLineKind::Out => (middle, origin.y + ROW),
        };
        let stroke = Stroke::new(2.0 * SCALE, slot(line.color));
        if (x1 - x2).abs() < f32::EPSILON {
            painter.line_segment([pos2(x1, top), pos2(x1, bottom)], stroke);
        } else {
            let bend = f32::midpoint(top, bottom);
            let points = [
                pos2(x1, top),
                pos2(x1, bend),
                pos2(x2, bend),
                pos2(x2, bottom),
            ];
            painter.add(CubicBezierShape::from_points_stroke(
                points,
                false,
                Color32::TRANSPARENT,
                stroke,
            ));
        }
    }
    let center = pos2(center_of(origin, row.column), middle);
    let color = slot(row.color);
    let radius = if head || merge { 5.0 } else { 4.0 } * SCALE;
    let ground = theme.canvas();
    if head || merge {
        let width = if head { 3.0 } else { 2.0 } * SCALE;
        painter.circle(center, radius, ground, Stroke::new(width, color));
    } else {
        painter.circle(center, radius, color, Stroke::new(1.5 * SCALE, ground));
    }
}

fn ref_glyph(kind: GitRefKind) -> Glyph {
    match kind {
        GitRefKind::Head | GitRefKind::Branch => Glyph::GitBranch,
        GitRefKind::Remote => Glyph::Cloud,
        GitRefKind::Tag => Glyph::Tag,
    }
}

/// A chip's name laid out, cut to the chip's longest width.
fn chip_galley(ui: &Ui, item: &GitRef, theme: &Theme) -> Arc<Galley> {
    let weight = if item.kind == GitRefKind::Head {
        Weight::Medium
    } else {
        Weight::Regular
    };
    let font = theme.font(theme.tokens.font_size_xs, weight);
    let room = CHIP_MAX - CHIP_START - CHIP_GLYPH - CHIP_GAP - CHIP_END;
    cut_galley(ui, &item.name, font, theme.text(), room)
}

/// One line of `text`, ending in an ellipsis where it is wider than `room`.
pub(crate) fn cut_galley(
    ui: &Ui,
    text: &str,
    font: FontId,
    color: Color32,
    room: f32,
) -> Arc<Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(room.max(0.0));
    ui.fonts_mut(|fonts| fonts.layout_job(job))
}

/// The width the chips of `refs` take, gaps included.
pub(crate) fn chips_width(ui: &Ui, refs: &[&GitRef], theme: &Theme) -> f32 {
    let widths = refs.iter().map(|item| {
        CHIP_START + CHIP_GLYPH + CHIP_GAP + chip_galley(ui, item, theme).size().x + CHIP_END
    });
    let total: f32 = widths.sum();
    total + CHIPS_GAP * refs.len().saturating_sub(1) as f32
}

/// Paints the chips of `refs` from `start`, centered on `middle`, bordered in the lane's color;
/// the checked-out branch's chip tinted with it (`.ui-git-graph__ref`).
pub(crate) fn paint_chips(
    ui: &Ui,
    painter: &Painter,
    (start, middle): (f32, f32),
    refs: &[&GitRef],
    lane: Color32,
) {
    let theme = Theme::of(ui);
    let mut x = start;
    for item in refs {
        let name = chip_galley(ui, item, &theme);
        let width = CHIP_START + CHIP_GLYPH + CHIP_GAP + name.size().x + CHIP_END;
        let rect = Rect::from_min_size(pos2(x, middle - CHIP / 2.0), vec2(width, CHIP));
        let corner = CornerRadius::same(u8::MAX);
        if item.kind == GitRefKind::Head {
            painter.rect_filled(rect, corner, Theme::mix(theme.canvas(), lane, 0.22));
        }
        painter.rect_stroke(
            rect,
            corner,
            Stroke::new(1.0, lane),
            egui::StrokeKind::Inside,
        );
        let glyph = Rect::from_min_size(
            pos2(rect.min.x + CHIP_START, middle - CHIP_GLYPH / 2.0),
            vec2(CHIP_GLYPH, CHIP_GLYPH),
        );
        ref_glyph(item.kind).paint(painter, glyph, theme.text());
        let text = pos2(glyph.max.x + CHIP_GAP, middle - name.size().y / 2.0);
        painter.galley(text, name, theme.text());
        x = rect.max.x + CHIPS_GAP;
    }
}

/// What a row's button reads: the subject, the author, "Merge" for a merge and each ref
/// (RC-GIT-GRAPH-1.2).
pub(crate) fn row_name(commit: &GitCommit) -> String {
    let mut parts = vec![commit.subject.clone(), commit.author.name.clone()];
    if commit.is_merge() {
        parts.push(crate::strings::GIT_GRAPH_MERGE.to_owned());
    }
    parts.extend(
        commit
            .ordered_refs()
            .iter()
            .map(|item| crate::strings::git_graph_ref(item.kind.words(), &item.name)),
    );
    parts.join(", ")
}

/// The widths the subject and author get in `room`: the author shrinks first, then the subject.
pub(crate) fn share_text(room: f32, subject: f32, author: f32) -> (f32, f32) {
    let subject_room = subject.min(room.max(0.0));
    let author_room = (room - subject_room - GAP).clamp(0.0, author);
    (subject_room, author_room)
}
