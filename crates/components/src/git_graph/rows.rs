//! Drawing a row of the graph: its lanes and node, its text and its ref badges
//! (RC-GIT-GRAPH-1.2).

use std::sync::Arc;

use egui::epaint::PathShape;
use egui::{Color32, CornerRadius, FontId, Galley, Painter, Pos2, Rect, Stroke, Ui, pos2, vec2};
use rusty_theme::{Theme, Weight};

use super::model::{GitCommit, GitGraphRow, GitLineKind, GitRef, GitRefKind};
use crate::Glyph;

/// A row's height (`.ui-git-graph__row > .ui-git-graph__commit { height: 1.375rem }`).
pub(crate) const ROW: f32 = 22.0;
/// ui-components draws the cell as VS Code's graph does, on a view box as tall as the row: lanes
/// 11 wide, a lane that shifts turning by corners of 5, a line into or out of the node by a
/// lane-wide quarter circle.
const LANE: f32 = 11.0;
const CORNER: f32 = 5.0;
const MIDDLE: f32 = ROW / 2.0;
/// The points of a quarter circle's polyline.
const ARC_STEPS: usize = 8;
/// The row's padding (`padding-inline: 4px 8px`) and gap (`gap: 6px`).
pub(crate) const PAD_START: f32 = 4.0;
pub(crate) const PAD_END: f32 = 8.0;
pub(crate) const GAP: f32 = 6.0;
/// A ref badge's height (`height: 1.125rem`), padding (`padding-inline: 5px 6px`), gap
/// (`gap: 3px`) and glyph (12 px), and the gap between badges (`.ui-git-graph__refs { gap: 4px }`).
const CHIP: f32 = 18.0;
const CHIP_START: f32 = 5.0;
const CHIP_END: f32 = 6.0;
const CHIP_GAP: f32 = 3.0;
const CHIP_GLYPH: f32 = 12.0;
const CHIPS_GAP: f32 = 4.0;
/// The longest badge (`max-width: 160px`).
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

/// The fill of lane slot `slot`'s badges, under `on_fill` text (`--ref-git-graph-fill`).
pub(crate) fn lane_fill(theme: &Theme, slot: usize) -> Color32 {
    let tokens = &theme.tokens;
    match slot {
        0 => tokens.category_0_fill.color(),
        1 => tokens.category_1_fill.color(),
        2 => tokens.category_2_fill.color(),
        3 => tokens.category_3_fill.color(),
        4 => tokens.category_4_fill.color(),
        5 => tokens.category_5_fill.color(),
        6 => tokens.category_6_fill.color(),
        7 => tokens.category_9_fill.color(),
        8 => tokens.category_8_fill.color(),
        _ => tokens.category_10_fill.color(),
    }
}

/// The cell's width for a row spanning `lanes` lanes.
pub(crate) fn cell_width(lanes: usize) -> f32 {
    lanes as f32 * LANE
}

fn center_of(origin: Pos2, lane: usize) -> f32 {
    origin.x + lane as f32 * LANE + LANE / 2.0
}

/// Appends a quarter circle about `center` from the last point to `to`.
fn arc_to(points: &mut Vec<Pos2>, center: Pos2, to: Pos2) {
    let Some(&from) = points.last() else {
        return;
    };
    let start = (from - center).angle();
    let mut turn = (to - center).angle() - start;
    if turn > std::f32::consts::PI {
        turn -= std::f32::consts::TAU;
    } else if turn < -std::f32::consts::PI {
        turn += std::f32::consts::TAU;
    }
    let radius = (to - center).length();
    for step in 1..=ARC_STEPS {
        let angle = start + turn * step as f32 / ARC_STEPS as f32;
        points.push(center + radius * egui::Vec2::angled(angle));
    }
}

/// A line's polyline: straight within a lane; between two it runs across the row's middle with
/// rounded corners (`drawLine` in ui-components' `git-graph-cell.tsx`).
fn line_points(origin: Pos2, kind: GitLineKind, from: usize, to: usize) -> Vec<Pos2> {
    let (x1, x2) = (center_of(origin, from), center_of(origin, to));
    let at = |x: f32, y: f32| pos2(x, origin.y + y);
    let step = match to.cmp(&from) {
        std::cmp::Ordering::Greater => 1.0,
        std::cmp::Ordering::Less => -1.0,
        std::cmp::Ordering::Equal => 0.0,
    };
    let mut points = Vec::new();
    match kind {
        GitLineKind::Pass if from == to => points.extend([at(x1, 0.0), at(x1, ROW)]),
        GitLineKind::Pass => {
            points.extend([at(x1, 0.0), at(x1, MIDDLE - CORNER)]);
            arc_to(
                &mut points,
                at(x1 + step * CORNER, MIDDLE - CORNER),
                at(x1 + step * CORNER, MIDDLE),
            );
            points.push(at(x2 - step * CORNER, MIDDLE));
            arc_to(
                &mut points,
                at(x2 - step * CORNER, MIDDLE + CORNER),
                at(x2, MIDDLE + CORNER),
            );
            points.push(at(x2, ROW));
        }
        GitLineKind::In if from == to => points.extend([at(x1, 0.0), at(x1, MIDDLE)]),
        GitLineKind::In => {
            points.push(at(x1, 0.0));
            arc_to(
                &mut points,
                at(x1 + step * LANE, 0.0),
                at(x1 + step * LANE, MIDDLE),
            );
            points.push(at(x2, MIDDLE));
        }
        GitLineKind::Out if from == to => points.extend([at(x1, MIDDLE), at(x1, ROW)]),
        GitLineKind::Out => {
            points.extend([at(x1, MIDDLE), at(x2 - step * LANE, MIDDLE)]);
            arc_to(&mut points, at(x2 - step * LANE, ROW), at(x2, ROW));
        }
    }
    points
}

/// Paints the row's lines, then its node: a dot, a ring for a merge, a wider ring for the
/// checked-out commit (`.ui-git-graph__line`, `.ui-git-graph__node`).
pub(crate) fn paint_cell(
    painter: &Painter,
    origin: Pos2,
    row: &GitGraphRow,
    (merge, head): (bool, bool),
    (theme, color_count): (&Theme, usize),
) {
    let slot = |color: usize| lane_color(theme, color % color_count.max(1));
    for line in &row.lines {
        let points = line_points(origin, line.kind, line.from, line.to);
        painter.add(PathShape::line(points, Stroke::new(2.0, slot(line.color))));
    }
    let center = pos2(center_of(origin, row.column), origin.y + MIDDLE);
    let color = slot(row.color);
    if head || merge {
        let radius = if head { 6.5 } else { 5.0 };
        painter.circle(center, radius, theme.canvas(), Stroke::new(2.0, color));
    } else {
        painter.circle_filled(center, 4.0, color);
    }
}

fn ref_glyph(kind: GitRefKind) -> Glyph {
    match kind {
        GitRefKind::Head | GitRefKind::Branch => Glyph::GitBranch,
        GitRefKind::Remote => Glyph::Cloud,
        GitRefKind::Tag => Glyph::Tag,
    }
}

/// Whether a remote branch only repeats a local branch at the same commit, as `origin/main`
/// beside `main`: its badge then shows the remote's glyph alone.
pub(crate) fn is_repeated_remote(item: &GitRef, refs: &[&GitRef]) -> bool {
    if item.kind != GitRefKind::Remote {
        return false;
    }
    let local = item
        .name
        .split_once('/')
        .map_or(item.name.as_str(), |(_, name)| name);
    refs.iter().any(|other| {
        matches!(other.kind, GitRefKind::Head | GitRefKind::Branch) && other.name == local
    })
}

/// A badge's name laid out, cut to the badge's longest width.
fn chip_galley(ui: &Ui, item: &GitRef, theme: &Theme) -> Arc<Galley> {
    let font = theme.font(theme.tokens.font_size_xs, Weight::Medium);
    let room = CHIP_MAX - CHIP_START - CHIP_GLYPH - CHIP_GAP - CHIP_END;
    cut_galley(ui, &item.name, font, theme.on_fill(), room)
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

/// A badge's width: the glyph alone in a circle when compact, else the glyph and the name.
fn chip_width(ui: &Ui, item: &GitRef, refs: &[&GitRef], theme: &Theme) -> f32 {
    if is_repeated_remote(item, refs) {
        CHIP
    } else {
        CHIP_START + CHIP_GLYPH + CHIP_GAP + chip_galley(ui, item, theme).size().x + CHIP_END
    }
}

/// The width the badges of `refs` take, gaps included.
pub(crate) fn chips_width(ui: &Ui, refs: &[&GitRef], theme: &Theme) -> f32 {
    let total: f32 = refs
        .iter()
        .map(|item| chip_width(ui, item, refs, theme))
        .sum();
    total + CHIPS_GAP * refs.len().saturating_sub(1) as f32
}

/// Paints the badges of `refs` from `start`, centered on `middle`, filled with the lane's fill
/// (a remote branch's with the purple one) under `on_fill` text (`.ui-git-graph__ref`).
pub(crate) fn paint_chips(
    ui: &Ui,
    painter: &Painter,
    (start, middle): (f32, f32),
    refs: &[&GitRef],
    fill: Color32,
) {
    let theme = Theme::of(ui);
    let ink = theme.on_fill();
    let mut x = start;
    for item in refs {
        let width = chip_width(ui, item, refs, &theme);
        let rect = Rect::from_min_size(pos2(x, middle - CHIP / 2.0), vec2(width, CHIP));
        let background = if item.kind == GitRefKind::Remote {
            theme.tokens.category_2_fill.color()
        } else {
            fill
        };
        painter.rect_filled(rect, CornerRadius::same(u8::MAX), background);
        if is_repeated_remote(item, refs) {
            let glyph = Rect::from_center_size(rect.center(), vec2(CHIP_GLYPH, CHIP_GLYPH));
            ref_glyph(item.kind).paint(painter, glyph, ink);
        } else {
            let glyph = Rect::from_min_size(
                pos2(rect.min.x + CHIP_START, middle - CHIP_GLYPH / 2.0),
                vec2(CHIP_GLYPH, CHIP_GLYPH),
            );
            ref_glyph(item.kind).paint(painter, glyph, ink);
            let name = chip_galley(ui, item, &theme);
            let text = pos2(glyph.max.x + CHIP_GAP, middle - name.size().y / 2.0);
            painter.galley(text, name, ink);
        }
        x = rect.max.x + CHIPS_GAP;
    }
}

/// What a row's button reads: the subject, "Merge" for a merge and each ref (RC-GIT-GRAPH-1.2).
pub(crate) fn row_name(commit: &GitCommit) -> String {
    let mut parts = vec![commit.subject.clone()];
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
