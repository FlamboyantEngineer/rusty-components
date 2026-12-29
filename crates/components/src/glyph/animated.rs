//! The animated glyphs of ui-components' tool calls (`tool-call-animated-*.tsx`, UIC-CHAT-39.10):
//! an open book turning its pages, a document that breaks up and assembles, a terminal printing, a magnifier reading, a globe
//! turning with links leaping off it and a wrench at work (RC-GLYPH-3). ui-components moves them
//! with SVG animation elements; here each frame is computed from the same key times, values and
//! splines, and its masks and clips are cut from the strokes.

use std::sync::LazyLock;

use egui::{Color32, Painter, Pos2, Rect, Ui, Vec2, pos2, vec2};

use super::Glyph;
use super::draw::{self, ViewBox};
use super::path;

/// The glyphs' stroke width on the view box.
const STROKE: f32 = 1.5;
/// An ease in and out, the spline of a move that starts and ends at rest.
const EASE: [f32; 4] = [0.45, 0.0, 0.55, 1.0];
/// A constant pace, the spline of a hold.
const HOLD: [f32; 4] = [0.0, 0.0, 1.0, 1.0];

/// A glyph that moves while a tool call runs (RC-GLYPH-3.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AnimatedGlyph {
    /// The open book (`book-open`): a page lifted on the left lands, three pages turn from right
    /// to left and a new page rises back to the lifted pose.
    Book,
    /// The document (`file-text`) breaks up into pixels, then assembles from the top down.
    FileText,
    /// The terminal (`terminal`) blinks, prints three chunks of text in three fast bursts and its
    /// prompt comes back.
    Terminal,
    /// The magnifier (`search`) shrinks toward lines of text and reads them sharp in its lens.
    Search,
    /// The globe (`globe`) turns while links leap off its face and land on it again.
    Globe,
    /// The wrench (`wrench`) shrinks, swings twice about its jaw and grows back.
    Wrench,
}

impl AnimatedGlyph {
    /// Every animated glyph.
    pub const ALL: [Self; 6] = [
        Self::Book,
        Self::FileText,
        Self::Terminal,
        Self::Search,
        Self::Globe,
        Self::Wrench,
    ];

    /// The provider name of the drawn glyph it stands for.
    pub fn name(self) -> &'static str {
        match self {
            Self::Book => "book-open",
            Self::FileText => "file-document",
            Self::Terminal => "terminal",
            Self::Search => "search",
            Self::Globe => "globe",
            Self::Wrench => "wrench",
        }
    }

    /// The still glyph it stands for: what a host's replacement or reduced motion shows.
    pub fn still(self) -> Glyph {
        match self {
            Self::Book => Glyph::BookOpen,
            Self::FileText => Glyph::DocumentText,
            Self::Terminal => Glyph::CommandLine,
            Self::Search => Glyph::MagnifyingGlass,
            Self::Globe => Glyph::GlobeAlt,
            Self::Wrench => Glyph::Wrench,
        }
    }

    /// The length of one loop, in seconds.
    pub fn period(self) -> f32 {
        match self {
            Self::Book => BOOK_LOOP,
            Self::FileText => 2.6,
            Self::Terminal => 1.725,
            Self::Search => 3.0,
            Self::Globe => 2.7,
            Self::Wrench => 2.4,
        }
    }

    /// Paints the frame `seconds` into the loop (RC-GLYPH-3.2).
    pub fn paint_at(self, painter: &Painter, rect: Rect, color: Color32, seconds: f32) {
        let view = ViewBox::new(rect);
        let t = seconds.rem_euclid(self.period());
        match self {
            Self::Book => book(painter, view, color, t),
            Self::FileText => file_text(painter, view, color, t),
            Self::Terminal => terminal(painter, view, color, t),
            Self::Search => search(painter, view, color, t),
            Self::Globe => globe(painter, view, color, t),
            Self::Wrench => wrench(painter, view, color, t),
        }
    }

    /// Paints the glyph's still form, the first frame of its animation (RC-GLYPH-3.5): what a
    /// call that succeeded and a group of steps that ended show for their kind.
    pub fn paint_still(self, painter: &Painter, rect: Rect, color: Color32) {
        self.paint_at(painter, rect, color, 0.0);
    }

    /// Paints the glyph at the current time and asks for the next frame; under reduced motion
    /// (egui's `animation_time` is zero) it rests on its first frame and asks for none
    /// (RC-GLYPH-3.3). Out of view it paints nothing and asks for none (RC-MOTION-1.2).
    pub fn paint(self, ui: &Ui, rect: Rect, color: Color32) {
        if !ui.is_rect_visible(rect) {
            return;
        }
        if is_reduced_motion(ui) {
            self.paint_still(ui.painter(), rect, color);
            return;
        }
        let time = ui.input(|input| input.time);
        // The loop's phase, kept in f64 until it is small.
        let seconds = time.rem_euclid(f64::from(self.period())) as f32;
        self.paint_at(ui.painter(), rect, color, seconds);
        ui.ctx().request_repaint();
    }
}

/// Whether the reader asked for reduced motion (`motion::reduced`, RC-MOTION-1.3).
pub(crate) fn is_reduced_motion(ui: &Ui) -> bool {
    crate::motion::reduced(ui.ctx())
}

/// A SMIL value track: `values` at `times` (seconds), eased between by `splines` (one per
/// interval) or linearly when `splines` is empty.
fn track(t: f32, times: &[f32], values: &[f32], splines: &[[f32; 4]]) -> f32 {
    let (Some(&last_time), Some(&last_value)) = (times.last(), values.last()) else {
        return 0.0;
    };
    if t >= last_time {
        return last_value;
    }
    let index = times
        .array_windows()
        .position(|&[_, next]| t < next)
        .unwrap_or(0);
    let (Some(&[start, end]), Some(&[from, to])) = (
        times.array_windows().nth(index),
        values.array_windows().nth(index),
    ) else {
        return last_value;
    };
    let span = end - start;
    let mut progress = if span > 0.0 {
        ((t - start) / span).clamp(0.0, 1.0)
    } else {
        1.0
    };
    if let Some([x1, y1, x2, y2]) = splines.get(index) {
        progress = crate::motion::cubic_bezier(*x1, *y1, *x2, *y2, progress);
    }
    from + (to - from) * progress
}

/// A SMIL discrete track: each value holds from its time to the next.
fn discrete(t: f32, times: &[f32], values: &[f32]) -> f32 {
    let index = times.iter().rposition(|time| t >= *time).unwrap_or(0);
    values.get(index).copied().unwrap_or_default()
}

/// Strokes the flattened path `d`, each point moved by `map`, `width` wide on the view box.
fn stroke(
    painter: &Painter,
    view: ViewBox,
    d: &'static str,
    map: impl Fn(Pos2) -> Pos2,
    width: f32,
    color: Color32,
) {
    for subpath in path::flattened(d).iter() {
        let points: Vec<Pos2> = subpath.points.iter().map(|p| view.point(map(*p))).collect();
        draw::polyline(
            painter,
            &points,
            subpath.closed,
            view.width(width),
            color,
            true,
        );
    }
}

// The open book (`tool-call-animated-book.tsx`): the book-open glyph with one page lifted on the
// left. A page turned by an angle about the spine keeps its outline, moved across by the angle's
// cosine and raised by its sine; the book's lines behind it are cut away.

/// How wide a page is, from the spine to its outer edge.
const PAGE_WIDTH: f32 = 9.0;
/// How far a standing page rises above the open pages at its outer edge.
const PAGE_RISE: f32 = 3.0;
/// The lifted page's angle at rest (127°), from lying open on the right (0) to the left (π).
const REST_ANGLE: f32 = 127.0 * std::f32::consts::PI / 180.0;
/// The book's 3.54 s loop.
const BOOK_LOOP: f32 = 3.54;
/// The turns of a loop: when each starts and ends, in seconds, and its angles. The lifted page
/// lands, three pages turn a moment apart, then a new page rises to the rest pose.
const PAGE_TURNS: [(f32, f32, f32, f32); 5] = [
    (0.6, 0.9, REST_ANGLE, std::f32::consts::PI),
    (1.1, 1.58, 0.0, std::f32::consts::PI),
    (1.78, 2.26, 0.0, std::f32::consts::PI),
    (2.46, 2.94, 0.0, std::f32::consts::PI),
    (BOOK_LOOP - 0.4, BOOK_LOOP, 0.0, REST_ANGLE),
];
/// The right page's bottom edge from the spine out, then its top edge from the outer edge back,
/// each two cubic curves `(u, y)`, `u` across from the spine.
const PAGE_BOTTOM: [(f32, f32); 7] = [
    (0.0, 20.292),
    (1.592, 18.867),
    (3.695, 18.0),
    (6.0, 18.0),
    (7.052, 18.0),
    (8.062, 18.18),
    (9.0, 18.512),
];
const PAGE_TOP: [(f32, f32); 7] = [
    (9.0, 4.262),
    (8.062, 3.93),
    (7.052, 3.75),
    (6.0, 3.75),
    (3.695, 3.75),
    (1.592, 4.617),
    (0.0, 6.042),
];
/// How wide the cut around the lifted page is, as ui-components' mask stroke.
const PAGE_CUT: f32 = 2.5;

/// The lifted page's angle at `t`: a smooth start and stop through each turn, resting between.
fn page_angle(t: f32) -> f32 {
    let mut angle = REST_ANGLE;
    for (start, end, from, to) in PAGE_TURNS {
        if t < start {
            break;
        }
        let progress = ((t - start) / (end - start)).clamp(0.0, 1.0);
        angle = from + (to - from) * progress * progress * (3.0 - 2.0 * progress);
    }
    angle
}

/// The outline of the page turned `angle` about the spine.
fn page_outline(angle: f32) -> Vec<Pos2> {
    let (lift, across) = angle.sin_cos();
    let point = |(u, y): (f32, f32)| pos2(12.0 + u * across, y - PAGE_RISE * u / PAGE_WIDTH * lift);
    let mut outline = path::Builder::new(0.1);
    for (edge, [start, a, b, c, d, e, end]) in [PAGE_BOTTOM, PAGE_TOP].into_iter().enumerate() {
        if edge == 0 {
            outline.move_to(point(start));
        } else {
            outline.line_to(point(start));
        }
        outline.cubic(point(a), point(b), point(c));
        outline.cubic(point(d), point(e), point(end));
    }
    outline.into_points()
}

/// Whether `point` lies inside the closed polygon `outline` (even-odd).
fn is_inside(point: Pos2, outline: &[Pos2]) -> bool {
    let mut inside = false;
    let Some(&last) = outline.last() else {
        return false;
    };
    let mut previous = last;
    for &current in outline {
        if (current.y > point.y) != (previous.y > point.y)
            && point.x
                < (previous.x - current.x) * (point.y - current.y) / (previous.y - current.y)
                    + current.x
        {
            inside = !inside;
        }
        previous = current;
    }
    inside
}

/// Splits a polyline into finely spaced runs that keep out of `page` and its cut.
fn behind_page(points: &[Pos2], page: &[Pos2]) -> Vec<Vec<Pos2>> {
    // The outline closed back to its start, the spine, for the distance to its edges.
    let edges: Vec<Pos2> = page.iter().chain(page.first()).copied().collect();
    // A point outside these bounds is neither inside the page nor in its cut.
    let near = Rect::from_points(page).expand(PAGE_CUT);
    visible_runs(points, &|point| {
        near.contains(point)
            && (is_inside(point, page) || distance_to(point, &edges) < PAGE_CUT / 2.0)
    })
}

/// Splits a polyline into finely spaced runs of the points that are not `hidden`.
#[expect(
    clippy::expect_used,
    reason = "runs starts with one run and never loses it"
)]
fn visible_runs(points: &[Pos2], hidden: &dyn Fn(Pos2) -> bool) -> Vec<Vec<Pos2>> {
    let mut runs = vec![Vec::new()];
    let mut keep = |point: Pos2| {
        let run = runs.last_mut().expect("runs starts with one run");
        if !hidden(point) {
            run.push(point);
        } else if !run.is_empty() {
            runs.push(Vec::new());
        }
    };
    for &[first, second] in points.array_windows() {
        let steps = (first.distance(second) / 0.2).ceil().max(1.0);
        for step in 0..steps as usize {
            keep(first.lerp(second, step as f32 / steps));
        }
    }
    if let Some(last) = points.last() {
        keep(*last);
    }
    runs.into_iter().filter(|run| run.len() > 1).collect()
}

/// The book with its page turned by an angle, on the view box: its lines where the page leaves
/// them in view, and the page's outline closed back to the spine.
struct BookPose {
    lines: Vec<Vec<Pos2>>,
    page: Vec<Pos2>,
}

fn book_pose(angle: f32) -> BookPose {
    let mut page = page_outline(angle);
    let mut lines = Vec::new();
    for part in Glyph::BookOpen.strokes() {
        for subpath in path::flattened(part.d).iter() {
            let mut points = subpath.points.clone();
            if subpath.closed
                && let Some(first) = points.first().copied()
            {
                points.push(first);
            }
            lines.extend(behind_page(&points, &page));
        }
    }
    // At the midpoint of a turn the edges nearly double back on themselves. egui limits
    // sharp joins on open strokes only, so close the page explicitly at the spine.
    if let Some(&first) = page.first() {
        page.push(first);
    }
    BookPose { lines, page }
}

fn book(painter: &Painter, view: ViewBox, color: Color32, t: f32) {
    // Every read that ended rests in this pose, in every frame.
    static REST: LazyLock<BookPose> = LazyLock::new(|| book_pose(REST_ANGLE));
    let angle = page_angle(t);
    let turned;
    let pose = if angle.to_bits() == REST_ANGLE.to_bits() {
        &*REST
    } else {
        turned = book_pose(angle);
        &turned
    };
    let width = view.width(STROKE);
    for line in pose.lines.iter().chain([&pose.page]) {
        draw::polyline(painter, &view.points(line), false, width, color, true);
    }
}

// The document: a page with lines of text, masked by a grid of 6 by 7 pixels of 3 units. Each
// pixel goes out early in the loop, scattered, and comes back row by row from the top.

const DOCUMENT: &str =
    "M5.25 2.25h9l4.5 4.5v15H5.25ZM14.25 2.25v4.5h4.5M8.25 11.25h7.5M8.25 14.25h7.5M8.25 17.25h4.5";
const PIXEL: f32 = 3.0;
const PIXEL_COLUMNS: usize = 6;
const PIXEL_ROWS: usize = 7;

/// A repeatable scatter in [0, 1) for the pixel at `index`, different for each `salt`.
fn scatter(index: usize, salt: usize) -> f32 {
    ((index * 7919 + salt * 104_729) % 97) as f32 / 97.0
}

/// Whether the document's pixel `index` shows at `t`.
fn pixel_shows(index: usize, t: f32) -> bool {
    let row = index / PIXEL_COLUMNS;
    let out = 0.45 + scatter(index, 1) * 0.3;
    let back = 0.95 + (row as f32 / PIXEL_ROWS as f32) * 0.9 + scatter(index, 2) * 0.25;
    discrete(t, &[0.0, out, back], &[1.0, 0.0, 1.0]) > 0.5
}

fn file_text(painter: &Painter, view: ViewBox, color: Color32, t: f32) {
    for row in 0..PIXEL_ROWS {
        // Neighbouring pixels that show draw through one clip, which leaves no seam between them.
        let mut column = 0;
        while column < PIXEL_COLUMNS {
            if !pixel_shows(row * PIXEL_COLUMNS + column, t) {
                column += 1;
                continue;
            }
            let start = column;
            while column < PIXEL_COLUMNS && pixel_shows(row * PIXEL_COLUMNS + column, t) {
                column += 1;
            }
            let min = pos2(3.0 + start as f32 * PIXEL, 1.5 + row as f32 * PIXEL);
            let max = pos2(3.0 + column as f32 * PIXEL + 0.1, min.y + PIXEL + 0.1);
            let clipped = painter.with_clip_rect(view.rect(Rect::from_min_max(min, max)));
            stroke(&clipped, view, DOCUMENT, |p| p, STROKE, color);
        }
    }
}

// The terminal: a frame whose inside scrolls a prompt, three chunks of text and a copy of the
// prompt `SCROLL` units below, so the loop starts over where it ends. Its 1.725 s loop: the
// underscore blinks twice, the text scrolls a third of the way in each of three fast bursts, then
// the prompt holds still for 0.75 s.

const TERMINAL_FRAME: &str = "M4 21.75h16a2.5 2.5 0 0 0 2.5-2.5V4.75A2.5 2.5 0 0 0 20 2.25H4a2.5 2.5 0 0 0-2.5 2.5v14.5a2.5 2.5 0 0 0 2.5 2.5Z";
const SCROLL: f32 = 58.5;
/// A fast start that slows into place, the spline of a burst of scrolling.
const BURST: [f32; 4] = [0.4, 0.0, 0.2, 1.0];
/// The printed lines: where each starts down the scroll and how long it is.
const PRINTED: [(f32, f32); 10] = [
    (22.25, 9.0),
    (25.75, 13.0),
    (29.25, 7.5),
    (36.25, 11.5),
    (39.75, 6.0),
    (43.25, 13.0),
    (46.75, 8.5),
    (53.75, 10.0),
    (57.25, 12.5),
    (60.75, 6.5),
];

/// How far the terminal's inside has scrolled at `t`: a third of `SCROLL` in each burst.
fn terminal_scroll(t: f32) -> f32 {
    let third = SCROLL / 3.0;
    track(
        t,
        &[0.0, 0.4, 0.525, 0.625, 0.75, 0.85, 0.975, 1.725],
        &[
            0.0,
            0.0,
            -third,
            -third,
            -2.0 * third,
            -2.0 * third,
            -SCROLL,
            -SCROLL,
        ],
        &[HOLD, BURST, HOLD, BURST, HOLD, BURST, HOLD],
    )
}

fn terminal(painter: &Painter, view: ViewBox, color: Color32, t: f32) {
    stroke(painter, view, TERMINAL_FRAME, |p| p, STROKE, color);
    let scroll = terminal_scroll(t);
    let flicker = discrete(t, &[0.0, 0.1, 0.2, 0.3, 0.4], &[1.0, 0.0, 1.0, 0.0, 1.0]);
    let clipped =
        painter.with_clip_rect(view.rect(Rect::from_min_size(pos2(2.25, 3.75), vec2(19.5, 17.25))));
    let width = view.width(STROKE);
    let line = |from: Pos2, to: Pos2, width: f32, color: Color32| {
        draw::polyline(
            &clipped,
            &[view.point(from), view.point(to)],
            false,
            width,
            color,
            true,
        );
    };
    for below in [0.0, SCROLL] {
        let y = scroll + below;
        let caret = [
            pos2(5.25, 12.75 + y),
            pos2(9.0, 15.75 + y),
            pos2(5.25, 18.75 + y),
        ];
        draw::polyline(&clipped, &view.points(&caret), false, width, color, true);
        if flicker > 0.5 {
            line(pos2(11.25, 18.75 + y), pos2(16.5, 18.75 + y), width, color);
        }
    }
    let faint = color.gamma_multiply(0.7);
    for (at, length) in PRINTED {
        let y = at + scroll;
        line(
            pos2(5.25, y),
            pos2(5.25 + length, y),
            view.width(1.25),
            faint,
        );
    }
}

// The magnifier: its lens moves about lines of text, which show blurred outside the lens and
// sharp inside it.

const LENS: &str = "m21 21-5.197-5.197m0 0A7.5 7.5 0 1 0 5.196 5.196a7.5 7.5 0 0 0 10.607 10.607Z";
/// The lines of text the magnifier reads: their height, start and end.
const READ_LINES: [(f32, f32, f32); 3] = [(8.0, 5.0, 18.0), (12.0, 5.0, 20.0), (16.0, 5.0, 14.0)];

fn search(painter: &Painter, view: ViewBox, color: Color32, t: f32) {
    let moves = [EASE, EASE, EASE, EASE, EASE];
    let splines = [HOLD, moves[0], moves[1], moves[2], moves[3], moves[4], HOLD];
    let times = [0.0, 0.4, 0.9, 1.3, 1.6, 1.9, 2.6, 3.0];
    let offset = vec2(
        track(
            t,
            &times,
            &[0.0, 0.0, -3.0, 4.0, 3.0, -2.5, 0.0, 0.0],
            &splines,
        ),
        track(
            t,
            &times,
            &[0.0, 0.0, -2.5, -2.5, 1.5, 5.0, 0.0, 0.0],
            &splines,
        ),
    );
    let scale = track(
        t,
        &[0.0, 0.4, 0.9, 2.1, 2.6, 3.0],
        &[1.0, 1.0, 0.55, 0.55, 1.0, 1.0],
        &[HOLD, EASE, HOLD, EASE, HOLD],
    );
    let center = pos2(10.5, 10.5) + offset;
    let radius = 6.75 * scale;
    let blurred = track(
        t,
        &[0.0, 0.4, 0.9, 2.2, 2.7, 3.0],
        &[0.0, 0.0, 0.5, 0.5, 0.0, 0.0],
        &[],
    );
    let sharp = track(
        t,
        &[0.0, 0.7, 0.9, 2.1, 2.3, 3.0],
        &[0.0, 0.0, 1.0, 1.0, 0.0, 0.0],
        &[],
    );
    for (y, from, to) in READ_LINES {
        // The part of the line inside the lens.
        let reach = (radius * radius - (y - center.y).powi(2)).max(0.0).sqrt();
        let (inside_from, inside_to) = ((center.x - reach).max(from), (center.x + reach).min(to));
        let has_inside = reach > 0.0 && inside_from < inside_to;
        let outside = if has_inside {
            vec![(from, inside_from), (inside_to, to)]
        } else {
            vec![(from, to)]
        };
        for (start, end) in outside {
            if end - start > 0.01 && blurred > 0.0 {
                // A blur as two soft strokes: a wide faint one under a thin one.
                let ends = [view.point(pos2(start, y)), view.point(pos2(end, y))];
                let soft = color.gamma_multiply(blurred * 0.45);
                draw::polyline(painter, &ends, false, view.width(STROKE + 0.9), soft, false);
                draw::polyline(painter, &ends, false, view.width(STROKE), soft, false);
            }
        }
        if has_inside && sharp > 0.0 {
            let ends = [
                view.point(pos2(inside_from, y)),
                view.point(pos2(inside_to, y)),
            ];
            draw::polyline(
                painter,
                &ends,
                false,
                view.width(STROKE),
                color.gamma_multiply(sharp),
                false,
            );
        }
    }
    let anchor = pos2(10.5, 10.5);
    let lens = |p: Pos2| center + (p - anchor) * scale;
    stroke(painter, view, LENS, lens, STROKE * scale, color);
}

// The globe: its outline and latitude lines, three meridians sweeping across its face, and three
// links that leap off its face toward the viewer, breaking the globe's lines where they pass.

const GLOBE: &str = "M12 21a9.004 9.004 0 0 0 8.716-6.747M12 21a9.004 9.004 0 0 1-8.716-6.747M12 3a8.997 8.997 0 0 1 7.843 4.582M12 3a8.997 8.997 0 0 0-7.843 4.582m15.686 0A11.953 11.953 0 0 1 12 10.5c-2.998 0-5.74-1.1-7.843-2.918m15.686 0A8.959 8.959 0 0 1 21 12c0 .778-.099 1.533-.284 2.253m0 0A17.919 17.919 0 0 1 12 16.5c-3.162 0-6.133-.815-8.716-2.247m0 0A9.015 9.015 0 0 1 3 12c0-1.605.42-3.113 1.157-4.418";
const LINKS: [[Pos2; 4]; 3] = [
    [
        pos2(8.5, 12.5),
        pos2(5.0, -1.0),
        pos2(19.0, -1.0),
        pos2(15.5, 12.5),
    ],
    [
        pos2(15.5, 12.5),
        pos2(24.0, 13.0),
        pos2(20.5, 24.0),
        pos2(12.0, 19.0),
    ],
    [
        pos2(12.0, 19.0),
        pos2(3.5, 24.0),
        pos2(0.0, 13.0),
        pos2(8.5, 12.5),
    ],
];

/// The points of the cubic curve from the first of `at` to the last.
fn curve([from, a, b, to]: &[Pos2; 4], tolerance: f32) -> Vec<Pos2> {
    let mut points = path::Builder::new(tolerance);
    points.move_to(*from);
    points.cubic(*a, *b, *to);
    points.into_points()
}

/// A link in transit: its visible stretch of arc and its width, on the view box.
struct Leap {
    points: Vec<Pos2>,
    width: f32,
    knockout: f32,
}

/// Link `index` at `t`, while it is in transit.
fn leap(index: usize, t: f32) -> Option<Leap> {
    let start = index as f32 * 0.9;
    let times = [0.0, start, start + 0.7, 2.7];
    if discrete(t, &times, &[0.0, 1.0, 0.0, 0.0]) < 0.5 {
        return None;
    }
    // A dash 0.35 of the arc long, run from before its start to past its end.
    let offset = track(
        t,
        &times,
        &[0.35, 0.35, -1.0, -1.0],
        &[HOLD, [0.35, 0.0, 0.65, 1.0], HOLD],
    );
    let swell = [0.0, start, start + 0.35, start + 0.7, 2.7];
    let width = track(t, &swell, &[1.0, 1.0, 2.25, 1.0, 1.0], &[]);
    let knockout = track(t, &swell, &[3.5, 3.5, 4.75, 3.5, 3.5], &[]);
    let arc = curve(LINKS.get(index)?, 0.1);
    let length = draw::polyline_length(&arc);
    let (from, to) = ((-offset).max(0.0), (-offset + 0.35).min(1.0));
    (from < to).then(|| Leap {
        points: draw::sub_polyline(&arc, from * length, to * length),
        width,
        knockout,
    })
}

/// The distance from `point` to the polyline `line`.
fn distance_to(point: Pos2, line: &[Pos2]) -> f32 {
    line.array_windows()
        .map(|&[first, second]| {
            let along = second - first;
            let size = along.length_sq();
            let at = if size > 0.0 {
                ((point - first).dot(along) / size).clamp(0.0, 1.0)
            } else {
                0.0
            };
            point.distance(first + along * at)
        })
        .fold(f32::INFINITY, f32::min)
}

/// Splits a polyline into finely spaced runs that keep out of every leap's knockout stroke.
fn knock_out(points: &[Pos2], leaps: &[Leap]) -> Vec<Vec<Pos2>> {
    visible_runs(points, &|point| {
        leaps
            .iter()
            .any(|leap| distance_to(point, &leap.points) < leap.knockout / 2.0)
    })
}

fn globe(painter: &Painter, view: ViewBox, color: Color32, t: f32) {
    let leaps: Vec<Leap> = (0..LINKS.len())
        .filter_map(|index| leap(index, t))
        .collect();
    let mut lines: Vec<(Vec<Pos2>, bool)> = path::flattened(GLOBE)
        .iter()
        .map(|subpath| (subpath.points.clone(), subpath.closed))
        .collect();
    for index in 0..3 {
        // Each meridian sweeps from the left edge to the right, a third of a turn apart.
        let phase = (t + index as f32 * 0.9).rem_euclid(2.7) / 2.7;
        let x = 24.0 * crate::motion::cubic_bezier(EASE[0], EASE[1], EASE[2], EASE[3], phase);
        let meridian = [
            pos2(12.0, 3.0),
            pos2(x, 3.0),
            pos2(x, 21.0),
            pos2(12.0, 21.0),
        ];
        lines.push((curve(&meridian, 0.25), false));
    }
    let width = view.width(STROKE);
    for (mut points, closed) in lines {
        if closed && let Some(first) = points.first().copied() {
            points.push(first);
        }
        if leaps.is_empty() {
            draw::polyline(painter, &view.points(&points), false, width, color, true);
            continue;
        }
        for run in knock_out(&points, &leaps) {
            draw::polyline(painter, &view.points(&run), false, width, color, true);
        }
    }
    for leap in &leaps {
        let points = view.points(&leap.points);
        draw::polyline(painter, &points, false, view.width(leap.width), color, true);
    }
}

// The wrench: it shrinks about the view box's center, swings twice about its jaw and grows back.

/// The center of the wrench's jaw, the point it swings about.
const JAW: Pos2 = pos2(17.25, 6.75);

fn wrench(painter: &Painter, view: ViewBox, color: Color32, t: f32) {
    let scale = track(
        t,
        &[0.0, 0.35, 1.85, 2.2, 2.4],
        &[1.0, 0.8, 0.8, 1.0, 1.0],
        &[EASE, HOLD, EASE, HOLD],
    );
    let angle = track(
        t,
        &[0.0, 0.35, 0.6, 0.9, 1.15, 1.45, 1.75, 2.4],
        &[0.0, 0.0, -20.0, 6.0, -20.0, 6.0, 0.0, 0.0],
        &[HOLD, EASE, EASE, EASE, EASE, EASE, HOLD],
    )
    .to_radians();
    let (sin, cos) = angle.sin_cos();
    let middle = pos2(12.0, 12.0);
    let place = |p: Pos2| {
        let from_jaw = p - JAW;
        let turned = JAW
            + Vec2::new(
                from_jaw.x * cos - from_jaw.y * sin,
                from_jaw.x * sin + from_jaw.y * cos,
            );
        middle + (turned - middle) * scale
    };
    // The wrench is one stroke: its path data, kept flattened.
    for part in Glyph::Wrench.strokes() {
        stroke(painter, view, part.d, place, STROKE * scale, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-GLYPH-3.2: the key frames follow ui-components' SMIL values.
    #[test]
    fn tracks_hold_ease_and_step_like_smil() {
        let times = [0.0, 1.0, 2.0];
        assert!(track(0.5, &times, &[0.0, 0.0, 10.0], &[HOLD, EASE]).abs() < 1e-6);
        assert!((track(1.5, &times, &[0.0, 0.0, 10.0], &[HOLD, EASE]) - 5.0).abs() < 0.01);
        assert!((track(3.0, &times, &[0.0, 0.0, 10.0], &[]) - 10.0).abs() < 1e-6);
        assert!(discrete(1.2, &times, &[1.0, 0.0, 1.0]) < 0.5);
        assert!(discrete(2.0, &times, &[1.0, 0.0, 1.0]) > 0.5);
    }

    // RC-GLYPH-3.2: the document starts whole, has holes early on and is whole at the loop's end.
    #[test]
    fn document_pixels_go_out_and_come_back() {
        let count = PIXEL_COLUMNS * PIXEL_ROWS;
        assert!((0..count).all(|index| pixel_shows(index, 0.0)));
        assert!((0..count).all(|index| !pixel_shows(index, 0.8)));
        assert!((0..count).all(|index| pixel_shows(index, 2.55)));
        // The top row is back before the bottom row.
        assert!(pixel_shows(0, 1.25) && !pixel_shows(count - 1, 1.25));
    }

    // RC-GLYPH-3.2: a link shows only in transit and breaks the globe's lines around it.
    #[test]
    fn links_show_in_transit_and_knock_out_the_globe() {
        assert!(leap(0, 0.35).is_some());
        assert!(leap(0, 1.0).is_none());
        assert!(leap(1, 0.5).is_none() && leap(1, 1.2).is_some());
        let crossing = [pos2(0.0, 12.0), pos2(24.0, 12.0)];
        let leaps = [Leap {
            points: vec![pos2(12.0, 6.0), pos2(12.0, 18.0)],
            width: 1.0,
            knockout: 4.0,
        }];
        let runs = knock_out(&crossing, &leaps);
        assert_eq!(runs.len(), 2);
        assert!(runs[0].last().unwrap().x <= 10.0 && runs[1][0].x >= 14.0);
    }

    // RC-GLYPH-3.1: the terminal blinks twice, scrolls in three bursts a moment apart and holds
    // its prompt still for the last 0.75 s of its 1.725 s loop.
    #[test]
    fn the_terminal_scrolls_in_three_bursts() {
        let scroll = terminal_scroll;
        assert!((AnimatedGlyph::Terminal.period() - 1.725).abs() < 1e-6);
        assert!(scroll(0.39).abs() < 1e-6);
        assert!((scroll(0.55) + SCROLL / 3.0).abs() < 1e-4);
        assert!((scroll(0.8) + 2.0 * SCROLL / 3.0).abs() < 1e-4);
        assert!((scroll(1.0) + SCROLL).abs() < 1e-4);
        assert!((scroll(1.7) + SCROLL).abs() < 1e-4);
    }

    // RC-GLYPH-3.1: the book rests with its page lifted on the left, lands it, turns three pages
    // from right to left a moment apart and raises a new page back to rest in its 3.54 s loop.
    #[test]
    fn the_book_turns_three_pages_and_comes_back_to_rest() {
        assert!((page_angle(0.0) - REST_ANGLE).abs() < 1e-6);
        assert!((page_angle(0.95) - std::f32::consts::PI).abs() < 1e-6);
        for (start, end, _, _) in &PAGE_TURNS[1..4] {
            assert!(page_angle(*start).abs() < 1e-6);
            let middle = page_angle((start + end) / 2.0);
            assert!((middle - std::f32::consts::FRAC_PI_2).abs() < 1e-3);
        }
        assert!((page_angle(BOOK_LOOP) - REST_ANGLE).abs() < 1e-6);
        assert!((AnimatedGlyph::Book.period() - BOOK_LOOP).abs() < 1e-6);
    }

    // RC-GLYPH-3.2: the stroke joins must stay inside the book's view box even edge-on.
    #[test]
    fn the_turning_page_stays_in_bounds() {
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(pos2(80.0, 80.0), Vec2::splat(48.0));
        let color = Color32::GREEN;
        for time in [0.0, 1.32, 1.339, 1.34, 1.341, 1.36, 1.58] {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                AnimatedGlyph::Book.paint_at(ui.painter(), rect, color, time);
            });
            output.textures_delta.clear();
            let mut painted = false;
            for primitive in ctx.tessellate(output.shapes, output.pixels_per_point) {
                if let egui::epaint::Primitive::Mesh(mesh) = primitive.primitive {
                    for vertex in mesh.vertices.iter().filter(|v| v.color == color) {
                        painted = true;
                        assert!(rect.contains(vertex.pos), "at {time}s: {:?}", vertex.pos);
                    }
                }
            }
            assert!(painted);
        }
    }

    // RC-GLYPH-3.2: the lifted page hides the book's lines behind it.
    #[test]
    fn the_lifted_page_cuts_the_book_lines_behind_it() {
        let page = page_outline(REST_ANGLE);
        assert!(is_inside(pos2(10.0, 12.0), &page));
        assert!(!is_inside(pos2(16.0, 12.0), &page));
        let across = [pos2(2.0, 12.0), pos2(22.0, 12.0)];
        let runs = behind_page(&across, &page);
        assert_eq!(runs.len(), 2);
        assert!(runs[0].last().unwrap().x < 6.0 && runs[1][0].x > 13.0);
    }

    // RC-GLYPH-3.2: only points near the page are tested against its edges, and none is missed.
    #[test]
    fn the_bounds_of_the_page_hide_no_more_and_no_less() {
        for time in [0.0, 0.3, 0.7, 1.34, 2.5, 3.5] {
            let page = page_outline(page_angle(time));
            let edges: Vec<Pos2> = page.iter().chain(page.first()).copied().collect();
            for y in 0..96 {
                let y = y as f32 / 4.0;
                let across = [pos2(0.0, y), pos2(24.0, y)];
                let tested = visible_runs(&across, &|point| {
                    is_inside(point, &page) || distance_to(point, &edges) < PAGE_CUT / 2.0
                });
                assert_eq!(behind_page(&across, &page), tested, "at {time}s, y {y}");
            }
        }
    }

    // A curve drawn anew in each frame is built from its points, as its path text would read.
    #[test]
    fn a_curve_flattens_as_its_path_data() {
        let read = path::flatten("M8.5 12.5C5 -1 19 -1 15.5 12.5", 0.1);
        assert_eq!(read.len(), 1);
        assert_eq!(curve(&LINKS[0], 0.1), read[0].points);
    }

    #[test]
    fn every_animated_glyph_stands_for_a_named_glyph() {
        for glyph in AnimatedGlyph::ALL {
            assert_eq!(Glyph::named(glyph.name()), Some(glyph.still()));
        }
    }
}
