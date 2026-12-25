//! Scroll region: an area that scrolls on its own, with optional overlay scrollbars, an overview
//! of markers beside the vertical scrollbar, edge distances and fades, scrolling and hovering
//! states, edge events, sticking to the bottom and a scroll spy (RC-SCROLL-REGION-1 to
//! RC-SCROLL-REGION-4).

use std::collections::BTreeMap;

use egui::scroll_area::ScrollBarVisibility as EguiVisibility;
use egui::{
    Color32, Id, Key, Mesh, Pos2, Rect, Response, Role, Sense, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use rusty_theme::Theme;

use crate::common::keys::take_exact;
use crate::common::reveal::RevealingScroll as _;
use crate::common::{focus_visible, paint_focus_halo};
use crate::common::{memory, setters};

/// The axes a region scrolls on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ScrollAxis {
    /// Across.
    X,
    /// Down, the default.
    #[default]
    Y,
    /// Both ways.
    Both,
    /// Neither: the region clips.
    None,
}

impl ScrollAxis {
    fn enabled(self) -> [bool; 2] {
        match self {
            Self::X => [true, false],
            Self::Y => [false, true],
            Self::Both => [true, true],
            Self::None => [false, false],
        }
    }
}

/// Which scrollbars a region draws (RC-SCROLL-REGION-1.2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ScrollbarMode {
    /// egui's own scrollbars, styled by the theme.
    #[default]
    Native,
    /// Thin thumbs over the content that take no room (RC-SCROLL-REGION-2).
    Overlay,
}

/// When overlay scrollbars show (RC-SCROLL-REGION-2.8).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ScrollbarVisibility {
    /// While the axis overflows, the default.
    #[default]
    Auto,
    /// On every axis that scrolls, even when the content fits.
    Always,
    /// From a scroll until the hide delay passes without one.
    Scroll,
    /// While the pointer is over the region, and while scrolling.
    Hover,
}

/// A mark on the overview: content-relative `top` and `height`, a color and a priority (the
/// lowest wins a shared pixel) (RC-SCROLL-REGION-3.2).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OverviewMarker {
    /// Where the marked content starts, from the top of the content.
    pub top: f32,
    /// How tall the marked content is.
    pub height: f32,
    /// The mark's color.
    pub color: Color32,
    /// Which mark wins a shared pixel: the lowest.
    pub priority: i32,
}

impl OverviewMarker {
    /// A mark of `color` over `top..top + height` of the content, at priority 0.
    pub fn new(top: f32, height: f32, color: Color32) -> Self {
        Self {
            top,
            height,
            color,
            priority: 0,
        }
    }

    /// The mark's priority; the lowest wins a shared pixel.
    #[must_use]
    pub fn priority(mut self, priority: i32) -> Self {
        self.priority = priority;
        self
    }
}

/// How far the content reaches past each edge of the viewport, in whole pixels up to 64
/// (RC-SCROLL-REGION-4.1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EdgeDistances {
    /// Scrolled past the top.
    pub top: u8,
    /// Left below the bottom.
    pub bottom: u8,
    /// Scrolled past the start (left).
    pub start: u8,
    /// Left past the end (right).
    pub end: u8,
}

/// The cap on published edge distances.
pub const EDGE_DISTANCE_CAP: f32 = 64.0;

/// What [`ScrollRegion::show`] reports.
#[derive(Debug)]
pub struct ScrollRegionResponse<R> {
    /// What the content returned.
    pub inner: R,
    /// The visible area.
    pub viewport: Rect,
    /// The content's size.
    pub content_size: Vec2,
    /// How far the content is scrolled.
    pub offset: Vec2,
    /// Whether each axis (x, y) overflows.
    pub overflow: [bool; 2],
    /// How far the content reaches past each edge.
    pub edges: EdgeDistances,
    /// From a scroll until the hide delay passes without one (RC-SCROLL-REGION-4.2).
    pub scrolling: bool,
    /// While the pointer is over the region.
    pub hovering: bool,
    /// A scroll brought the viewport to the top from below it (RC-SCROLL-REGION-4.3).
    pub top_reached: bool,
    /// A scroll brought the viewport to the bottom from above it.
    pub bottom_reached: bool,
}

#[derive(Clone, Copy, Default)]
struct RegionState {
    offset: Option<Vec2>,
    last_scroll: f64,
    hover_left: f64,
    pending: Option<Vec2>,
    /// The offset a drag of a thumb began at.
    drag_from: f32,
    /// Whether the pointer was over the region last frame.
    hovered: bool,
    /// How far the content could scroll last frame.
    range: Vec2,
}

/// An area that scrolls on its own (RC-SCROLL-REGION-1).
#[must_use = "show it with `region.show(ui, |ui| …)`"]
pub struct ScrollRegion {
    id_salt: egui::IdSalt,
    axis: ScrollAxis,
    scrollbar: ScrollbarMode,
    visibility: ScrollbarVisibility,
    hide_delay: f32,
    stick_to_bottom: bool,
    edge_fades: bool,
    max_height: Option<f32>,
    max_width: Option<f32>,
    overview: BTreeMap<String, Vec<OverviewMarker>>,
    jump: Option<Vec2>,
}

fn state_id(ui: &Ui, salt: egui::IdSalt) -> Id {
    ui.make_persistent_id(salt).with("rusty-scroll-region")
}

impl ScrollRegion {
    /// A vertical region with native scrollbars; `id_salt` keeps its scroll position.
    pub fn new(id_salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        Self {
            id_salt: egui::IdSalt::new(id_salt),
            axis: ScrollAxis::Y,
            scrollbar: ScrollbarMode::Native,
            visibility: ScrollbarVisibility::Auto,
            hide_delay: 0.6,
            stick_to_bottom: false,
            edge_fades: false,
            max_height: None,
            max_width: None,
            overview: BTreeMap::new(),
            jump: None,
        }
    }

    setters! {
        /// The axes it scrolls on.
        axis(axis: ScrollAxis) = axis;
        /// Native or overlay scrollbars.
        scrollbar(mode: ScrollbarMode) = mode;
        /// When overlay scrollbars show.
        scrollbar_visibility(visibility: ScrollbarVisibility) => visibility = visibility;
    }

    /// How long scrolling lasts after the last scroll, in seconds; 0.6 by default.
    pub fn hide_delay(mut self, seconds: f32) -> Self {
        self.hide_delay = seconds.max(0.0);
        self
    }

    setters! {
        /// Starts at the bottom and stays there while the reader is there, as a log does
        /// (RC-SCROLL-REGION-4.4).
        stick_to_bottom(stick: bool) = stick;
        /// Fades the edges the content reaches past, up to 8 pixels deep (RC-SCROLL-REGION-4.6).
        edge_fades(fades: bool) = fades;
    }

    /// The tallest the viewport gets.
    pub fn max_height(mut self, height: f32) -> Self {
        self.max_height = crate::layout::bound(height);
        self
    }

    /// The widest the viewport gets.
    pub fn max_width(mut self, width: f32) -> Self {
        self.max_width = crate::layout::bound(width);
        self
    }

    /// Adds a named layer of overview markers (RC-SCROLL-REGION-3).
    pub fn overview_layer(
        mut self,
        name: impl Into<String>,
        markers: impl IntoIterator<Item = OverviewMarker>,
    ) -> Self {
        self.overview
            .entry(name.into())
            .or_default()
            .extend(markers);
        self
    }

    /// Scrolls to `offset` this frame, as following a link or restoring a position does.
    pub fn scroll_to(mut self, offset: Vec2) -> Self {
        self.jump = Some(offset).filter(|offset| !offset.any_nan());
        self
    }

    /// Draws the region around `content`.
    ///
    /// # Panics
    ///
    /// Never: the region calls `content` exactly once.
    #[expect(
        clippy::expect_used,
        reason = "show_dyn calls the content closure exactly once"
    )]
    pub fn show<R>(
        self,
        ui: &mut Ui,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> ScrollRegionResponse<R> {
        let (mut content, mut inner) = (Some(content), None);
        let shown = self.show_dyn(ui, &mut |ui| inner = content.take().map(|draw| draw(ui)));
        ScrollRegionResponse {
            inner: inner.expect("a scroll region draws its content once"),
            viewport: shown.viewport,
            content_size: shown.content_size,
            offset: shown.offset,
            overflow: shown.overflow,
            edges: shown.edges,
            scrolling: shown.scrolling,
            hovering: shown.hovering,
            top_reached: shown.top_reached,
            bottom_reached: shown.bottom_reached,
        }
    }

    /// The area held to the region's greatest height and width.
    fn bounded(&self, mut area: egui::ScrollArea) -> egui::ScrollArea {
        if let Some(height) = self.max_height {
            area = area.max_height(height);
        }
        if let Some(width) = self.max_width {
            area = area.max_width(width);
        }
        area
    }

    /// [`ScrollRegion::show`]'s body, compiled once for every caller's `content`.
    #[expect(
        clippy::too_many_lines,
        reason = "one pass scrolls, measures and draws the bars"
    )]
    fn show_dyn(self, ui: &mut Ui, content: &mut dyn FnMut(&mut Ui)) -> ScrollRegionResponse<()> {
        let theme = Theme::of(ui);
        let id = state_id(ui, self.id_salt);
        let mut state: RegionState = memory::load(ui.ctx(), id).unwrap_or_default();
        let now = ui.input(|input| input.time);
        let enabled = self.axis.enabled();
        let native = self.scrollbar == ScrollbarMode::Native;
        let mut area = egui::ScrollArea::new(enabled)
            .id_salt(self.id_salt)
            .auto_shrink([false, true])
            .stick_to_bottom(self.stick_to_bottom)
            .scroll_bar_visibility(if native {
                EguiVisibility::VisibleWhenNeeded
            } else {
                EguiVisibility::AlwaysHidden
            });
        area = self.bounded(area);
        let kinetic = ui.spacing().scroll.kinetic;
        if let Some(asked) = self.jump.or(state.pending.take()) {
            let offset = jump_offset(asked, state.offset.unwrap_or_default());
            land_jump(ui);
            area = area.scroll_offset(offset);
            // egui keeps a region that sticks at its end until its own bar, the wheel or a finger
            // moves it, so a jump to a place lets go, wherever last frame's end was; the region
            // sticks again once it rests at the end. A jump to infinity goes back to the end.
            if asked.y.is_finite() {
                area = area.stick_to_bottom(false);
            }
        }
        let output = area.show_revealing(ui, |ui| content(ui));
        ui.spacing_mut().scroll.kinetic = kinetic;
        let viewport = output.inner_rect;
        let content_size = output.content_size;
        let offset = output.state.clamped_offset();
        let range = (content_size - viewport.size()).max(Vec2::ZERO);
        let overflow = [enabled[0] && range.x > 0.5, enabled[1] && range.y > 0.5];
        let edges = EdgeDistances::of(enabled, offset, range);
        let moved = state
            .offset
            .is_some_and(|last| (last - offset).length() > 0.1);
        if moved {
            state.last_scroll = now;
        }
        let top_reached = moved
            && state.offset.is_some_and(|last| last.y > 0.5)
            && offset.y <= 0.5
            && overflow[1];
        // Away from the end as it was: content added to a region that rests at its end moves the
        // end, not the reader.
        let bottom_reached = moved
            && state
                .offset
                .is_some_and(|last| last.y < state.range.y - 0.5)
            && offset.y >= range.y - 0.5
            && overflow[1];
        state.offset = Some(offset);
        state.range = range;
        let delay = f64::from(self.hide_delay);
        let scrolling = now - state.last_scroll < delay && state.last_scroll > 0.0;
        let hovering = crate::common::layer::pointer_over(ui, viewport);
        if hovering || state.hovered {
            state.hover_left = now;
        }
        state.hovered = hovering;
        // One frame when the bars are due to hide; a resting pointer asks for none.
        let hides_in = state.hides_in(now, delay, scrolling, hovering);
        crate::common::repaint_after_seconds(ui.ctx(), hides_in);

        // RC-SCROLL-REGION-4.6: fades over the edges the content reaches past.
        if self.edge_fades && self.axis != ScrollAxis::None {
            let shade = Theme::mix(Color32::TRANSPARENT, theme.text(), theme.tokens.tint);
            let painter = ui.painter().with_clip_rect(viewport);
            let depth = |distance: u8| f32::from(distance).min(8.0);
            fade(&painter, viewport, Side::Top, depth(edges.top), shade);
            fade(&painter, viewport, Side::Bottom, depth(edges.bottom), shade);
            fade(&painter, viewport, Side::Left, depth(edges.start), shade);
            fade(&painter, viewport, Side::Right, depth(edges.end), shade);
        }

        // RC-SCROLL-REGION-3: the overview of markers beside the vertical scrollbar.
        if overflow[1] && !self.overview.is_empty() {
            let width = if native { 6.0 } else { 8.0 };
            let inset = if native { 0.0 } else { 2.0 };
            let rect = Rect::from_min_max(
                pos2(viewport.right() - inset - width, viewport.top()),
                pos2(viewport.right() - inset, viewport.bottom()),
            );
            for (span, color) in overview_segments(&self.overview, content_size.y, rect.height()) {
                ui.painter().rect_filled(
                    Rect::from_min_max(
                        pos2(rect.left(), rect.top() + span.0),
                        pos2(rect.right(), rect.top() + span.1),
                    ),
                    0.0,
                    color.gamma_multiply(0.5),
                );
            }
        }

        // RC-SCROLL-REGION-2: overlay tracks and thumbs.
        if !native {
            let shown = |axis: usize, thumb_focused: bool| {
                let scrolls = crate::common::flag(&enabled, axis);
                let overflows = crate::common::flag(&overflow, axis);
                match self.visibility {
                    _ if thumb_focused => scrolls,
                    ScrollbarVisibility::Auto => overflows,
                    ScrollbarVisibility::Always => scrolls,
                    ScrollbarVisibility::Scroll => overflows && scrolling,
                    ScrollbarVisibility::Hover => {
                        overflows && (scrolling || now - state.hover_left < delay)
                    }
                }
            };
            for axis in [1_usize, 0] {
                let thumb_id = id.with(("thumb", axis));
                let focused = ui.memory(|memory| memory.has_focus(thumb_id));
                if !shown(axis, focused) {
                    continue;
                }
                let Bar {
                    track,
                    thumb,
                    visible,
                    range: scroll_range,
                    free,
                } = Bar::of(axis, viewport, (content_size, range, offset), overflow);
                let mut target = None;
                // RC-SCROLL-REGION-2.9: a press beside the thumb pages toward the pointer.
                let track_response = ui.interact(track, id.with(("track", axis)), Sense::CLICK);
                if track_response.clicked()
                    && let Some(pointer) = track_response.interact_pointer_pos()
                {
                    let before = if axis == 1 {
                        pointer.y < thumb.top()
                    } else {
                        pointer.x < thumb.left()
                    };
                    let step = if before { -visible } else { visible };
                    target = Some(offset[axis] + step);
                }
                let sense = if scroll_range > 0.0 {
                    Sense::click_and_drag()
                } else {
                    Sense::hover()
                };
                let response = crate::common::drag::primary(ui.interact(thumb, thumb_id, sense));
                scrollbar_info(&response, axis, offset[axis], scroll_range);
                // From where the drag began, so past an end and back the thumb meets the pointer
                // again (`active.value + delta / travel * max`).
                if response.drag_started() {
                    state.drag_from = offset[axis];
                }
                if response.dragged()
                    && free > 0.0
                    && let Some(travel) = crate::common::drag::travel(&response)
                {
                    target = Some(state.drag_from + travel[axis] * scroll_range / free);
                }
                if response.has_focus() {
                    target = target
                        .or_else(|| thumb_keys(ui, axis, offset[axis], visible, scroll_range));
                }
                if let Some(value) = target {
                    let mut next = offset;
                    next[axis] = value.clamp(0.0, scroll_range);
                    state.pending = Some(next);
                    state.last_scroll = now;
                    // A thumb held still moves nothing: the page rests.
                    if (next[axis] - offset[axis]).abs() > f32::EPSILON {
                        ui.ctx().request_repaint();
                    }
                }
                let opacity =
                    if response.hovered() || response.dragged() || focus_visible(&response) {
                        1.0
                    } else {
                        0.6
                    };
                let corner = rusty_theme::radius(theme.tokens.radius_sm);
                ui.painter().rect_filled(
                    thumb,
                    corner,
                    theme.border_strong().gamma_multiply(opacity),
                );
                if focus_visible(&response) {
                    paint_focus_halo(ui.painter(), thumb, corner, &theme);
                }
            }
        }
        memory::store(ui.ctx(), id, state);
        ScrollRegionResponse {
            inner: output.inner,
            viewport,
            content_size,
            offset,
            overflow,
            edges,
            scrolling,
            hovering,
            top_reached,
            bottom_reached,
        }
    }
}

/// Lets the rows of `area` take their full height, at most what shows at once, where `ui` stands in
/// a row that grows with its content: that row has the height of one control to give, which would
/// cut the rows to egui's least height.
pub(crate) fn grow_in_row(ui: &Ui, area: egui::ScrollArea) -> egui::ScrollArea {
    if ui.available_height() > ui.spacing().interact_size.y {
        return area;
    }
    let shows = ui.clip_rect().height();
    area.min_scrolled_height(if shows.is_finite() {
        shows
    } else {
        ui.ctx().content_rect().height()
    })
}

/// Makes a scroll area shown next in `ui` land where its explicit offset puts it: an offset past
/// the end stops at the end instead of springing back to it, and the speed left from a spring or
/// a flick ends there. egui keeps that speed across an explicit offset, so it would carry the
/// area away from this jump and from the next one.
pub(crate) fn land_jump(ui: &mut Ui) {
    let kinetic = &mut ui.spacing_mut().scroll.kinetic;
    kinetic.rubber_band = false;
    kinetic.decay_time = 0.0;
}

/// Where a jump to `asked` goes: never before the start, infinity to the end, and an axis that is
/// not a number stays at `current`.
fn jump_offset(asked: Vec2, current: Vec2) -> Vec2 {
    // Further than any content reaches, and still exact to a pixel.
    const FAR: f32 = 8_388_608.0;
    let axis = |asked: f32, current: f32| {
        if asked.is_nan() {
            current
        } else {
            asked.clamp(0.0, FAR)
        }
    };
    vec2(axis(asked.x, current.x), axis(asked.y, current.y))
}

fn scrollbar_info(response: &Response, axis: usize, value: f32, range: f32) {
    let name = if axis == 1 {
        "Scroll vertically"
    } else {
        "Scroll horizontally"
    };
    crate::common::access::widget_info(response, &|| {
        let mut info = WidgetInfo::labeled(Role::ScrollBar, true, name);
        info.value = Some(f64::from(value.round()));
        info
    });
    let ctx = response.ctx.clone();
    crate::common::access::accesskit_node(&ctx, response.id, &mut |node| {
        node.set_orientation(if axis == 1 {
            egui::accesskit::Orientation::Vertical
        } else {
            egui::accesskit::Orientation::Horizontal
        });
        node.set_min_numeric_value(0.0);
        node.set_max_numeric_value(f64::from(range.round()));
    });
}

/// RC-SCROLL-REGION-2.3: arrows scroll 40 pixels along the thumb's axis, Page Up and Page Down a
/// visible length, Home and End to the ends.
fn thumb_keys(ui: &Ui, axis: usize, at: f32, visible: f32, range: f32) -> Option<f32> {
    let (back, forward) = if axis == 1 {
        (Key::ArrowUp, Key::ArrowDown)
    } else {
        (Key::ArrowLeft, Key::ArrowRight)
    };
    ui.input_mut(|input| {
        let mods = egui::Modifiers::NONE;
        if take_exact(input, mods, back) {
            Some(at - 40.0)
        } else if take_exact(input, mods, forward) {
            Some(at + 40.0)
        } else if take_exact(input, mods, Key::PageUp) {
            Some(at - visible)
        } else if take_exact(input, mods, Key::PageDown) {
            Some(at + visible)
        } else if take_exact(input, mods, Key::Home) {
            Some(0.0)
        } else if take_exact(input, mods, Key::End) {
            Some(range)
        } else {
            None
        }
    })
}

#[derive(Clone, Copy)]
enum Side {
    Top,
    Bottom,
    Left,
    Right,
}

/// A shade at `side` of `rect` fading to nothing `depth` pixels in.
fn fade(painter: &egui::Painter, rect: Rect, side: Side, depth: f32, shade: Color32) {
    if depth <= 0.0 {
        return;
    }
    let (band, from_edge): (Rect, [Pos2; 2]) = match side {
        Side::Top => (
            Rect::from_min_size(rect.min, vec2(rect.width(), depth)),
            [rect.left_top(), rect.right_top()],
        ),
        Side::Bottom => (
            Rect::from_min_max(pos2(rect.left(), rect.bottom() - depth), rect.max),
            [rect.left_bottom(), rect.right_bottom()],
        ),
        Side::Left => (
            Rect::from_min_size(rect.min, vec2(depth, rect.height())),
            [rect.left_top(), rect.left_bottom()],
        ),
        Side::Right => (
            Rect::from_min_max(pos2(rect.right() - depth, rect.top()), rect.max),
            [rect.right_top(), rect.right_bottom()],
        ),
    };
    let inner: [Pos2; 2] = match side {
        Side::Top => [band.left_bottom(), band.right_bottom()],
        Side::Bottom => [band.left_top(), band.right_top()],
        Side::Left => [band.right_top(), band.right_bottom()],
        Side::Right => [band.left_top(), band.left_bottom()],
    };
    let mut mesh = Mesh::default();
    mesh.colored_vertex(from_edge[0], shade);
    mesh.colored_vertex(from_edge[1], shade);
    mesh.colored_vertex(inner[1], Color32::TRANSPARENT);
    mesh.colored_vertex(inner[0], Color32::TRANSPARENT);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(mesh);
}

/// The tallest overview drawn, in pixels, which the spans take memory for.
const MAX_OVERVIEW: f32 = 16_384.0;

/// The overview's painted spans over `height` pixels for content `content_height` tall: each
/// layer's lowest-priority marker per pixel, layers mixed equally in name order, adjacent pixels
/// of one color joined (RC-SCROLL-REGION-3.2, RC-SCROLL-REGION-3.3).
pub fn overview_segments(
    layers: &BTreeMap<String, Vec<OverviewMarker>>,
    content_height: f32,
    height: f32,
) -> Vec<((f32, f32), Color32)> {
    // A bar no screen shows, or of a height still unknown (infinite in a grid cell), has no marks.
    if !(height <= MAX_OVERVIEW && content_height.is_finite()) {
        return Vec::new();
    }
    let pixels = height.max(0.0).floor() as usize;
    if pixels == 0 || content_height <= 0.0 {
        return Vec::new();
    }
    let scale = height / content_height;
    let mut per_layer: Vec<Vec<Option<(i32, Color32)>>> = Vec::with_capacity(layers.len());
    for markers in layers.values() {
        let mut column: Vec<Option<(i32, Color32)>> = vec![None; pixels];
        for marker in markers {
            let start = (marker.top * scale).floor().max(0.0);
            // At least two pixels.
            let end = ((marker.top + marker.height) * scale)
                .ceil()
                .max(start + 2.0);
            let (start, end) = (start as usize, (end as usize).min(pixels));
            for slot in column.iter_mut().take(end).skip(start.min(pixels)) {
                if slot.is_none_or(|(priority, _)| marker.priority < priority) {
                    *slot = Some((marker.priority, marker.color));
                }
            }
        }
        per_layer.push(column);
    }
    let mut segments: Vec<((f32, f32), Color32)> = Vec::new();
    for pixel in 0..pixels {
        let colors: Vec<Color32> = per_layer
            .iter()
            .filter_map(|column| column.get(pixel).copied().flatten().map(|(_, color)| color))
            .collect();
        let Some(first) = colors.first().copied() else {
            continue;
        };
        // Equal weights: mixing the n-th color in at 1/n keeps every color at 1/n.
        let color = colors
            .iter()
            .enumerate()
            .skip(1)
            .fold(first, |mixed, (index, color)| {
                Theme::mix(mixed, *color, 1.0 / (index as f32 + 1.0))
            });
        match segments.last_mut() {
            Some(((_, end), last)) if *last == color && (*end - pixel as f32).abs() < 0.5 => {
                *end += 1.0;
            }
            _ => segments.push(((pixel as f32, pixel as f32 + 1.0), color)),
        }
    }
    segments
}

/// The current section of a scrolling viewport: the last of `tops` (content-relative, in order)
/// that reached `spy_offset` below the viewport's top, the first before any has, and the last
/// once the viewport is scrolled to its end (RC-SCROLL-REGION-4.5).
pub fn scroll_spy(
    tops: &[f32],
    scroll_offset: f32,
    scroll_range: f32,
    spy_offset: f32,
) -> Option<usize> {
    if tops.is_empty() {
        return None;
    }
    if scroll_range > 0.0 && scroll_offset >= scroll_range - 1.0 {
        return Some(tops.len() - 1);
    }
    let line = scroll_offset + spy_offset;
    Some(tops.iter().rposition(|top| *top <= line + 0.5).unwrap_or(0))
}

impl EdgeDistances {
    /// How far the content reaches past each edge along the axes that scroll, capped.
    fn of(enabled: [bool; 2], offset: Vec2, range: Vec2) -> Self {
        let capped = |value: f32| value.clamp(0.0, EDGE_DISTANCE_CAP).round() as u8;
        let [across, down] = enabled;
        let along = |on: bool, value: f32| if on { capped(value) } else { 0 };
        Self {
            top: along(down, offset.y),
            bottom: along(down, range.y - offset.y),
            start: along(across, offset.x),
            end: along(across, range.x - offset.x),
        }
    }
}

impl RegionState {
    /// The seconds until the overlay bars are due to hide, once scrolling or the pointer left;
    /// a resting pointer asks for no frame.
    fn hides_in(&self, now: f64, delay: f64, scrolling: bool, hovering: bool) -> f64 {
        let after_scroll = if scrolling {
            self.last_scroll + delay - now
        } else {
            f64::INFINITY
        };
        if !hovering && now - self.hover_left < delay {
            after_scroll.min(self.hover_left + delay - now)
        } else {
            after_scroll
        }
    }
}

/// Where an overlay scrollbar's track and thumb stand on one axis.
struct Bar {
    track: Rect,
    thumb: Rect,
    /// The viewport's length along the axis.
    visible: f32,
    /// How far the content scrolls along the axis.
    range: f32,
    /// How far the thumb travels.
    free: f32,
}

impl Bar {
    /// The bar of `axis` (1 is vertical) over `viewport`, for content of `size` that scrolls
    /// `range` and stands at `offset`. `.ui-scroll-region__track`: 8px wide, 2px from the edges;
    /// 12px clear of the other track when both overflow.
    fn of(
        axis: usize,
        viewport: Rect,
        (size, range, offset): (Vec2, Vec2, Vec2),
        overflow: [bool; 2],
    ) -> Self {
        let vertical = axis == 1;
        let clear = |other: bool| if other { 12.0 } else { 2.0 };
        let [across, down] = overflow;
        let track = if vertical {
            Rect::from_min_max(
                pos2(viewport.right() - 10.0, viewport.top() + 2.0),
                pos2(viewport.right() - 2.0, viewport.bottom() - clear(across)),
            )
        } else {
            Rect::from_min_max(
                pos2(viewport.left() + 2.0, viewport.bottom() - 10.0),
                pos2(viewport.right() - clear(down), viewport.bottom() - 2.0),
            )
        };
        let pick = |v: Vec2| if vertical { v.y } else { v.x };
        let (length, visible, total) = (pick(track.size()), pick(viewport.size()), pick(size));
        let range = pick(range);
        let thumb_length = if range <= 0.0 || length <= 0.0 {
            length.max(0.0)
        } else {
            (length * visible / total.max(1.0)).clamp(24.0_f32.min(length), length)
        };
        let free = (length - thumb_length).max(0.0);
        let at = if range > 0.0 {
            free * pick(offset) / range
        } else {
            0.0
        };
        let thumb = if vertical {
            Rect::from_min_size(
                pos2(track.left(), track.top() + at),
                vec2(8.0, thumb_length),
            )
        } else {
            Rect::from_min_size(
                pos2(track.left() + at, track.top()),
                vec2(thumb_length, 8.0),
            )
        };
        Self {
            track,
            thumb,
            visible,
            range,
            free,
        }
    }
}
