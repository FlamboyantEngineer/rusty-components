//! View overlay: controls and notes that float over a view that is drawn on, such as a canvas, a 3D
//! view, a map or a picture, and keep clear of one another (`specs/VIEW-OVERLAY.md`).

use egui::{
    Align2, Area, Context, Frame, Id, InnerResponse, Margin, Rect, Response, Role, Ui, Vec2, vec2,
};
use rusty_theme::{Size, Theme};

use crate::common::{layer, raised_frame, rove, setters};

/// Between two overlays, and what makes one move clear of another.
const GAP: f32 = 6.0;
/// Between an overlay and the edge of the view, unless [`ViewOverlay::inset`] says otherwise.
const INSET: f32 = 10.0;
/// `.ui-floating-toolbar { padding: 2px 4px }`: an overlay is framed as that toolbar is.
const PADDING: Margin = Margin::symmetric(4, 2);
/// The width of the frame's line at both sides.
const LINES: f32 = 2.0;
/// The least width of an overlay in a view of any width.
const LEAST_WIDTH: f32 = 32.0;

/// What lies over a view in one layout pass.
#[derive(Clone, Default)]
struct Placed {
    pass: u64,
    rects: Vec<Rect>,
}

/// The overlays of one view: each floats at one of nine anchors, inside the view's rectangle, and
/// moves clear of those shown before it in the same pass (RC-VIEW-OVERLAY-1, RC-VIEW-OVERLAY-2).
///
/// ```
/// # egui::__run_test_ui(|ui| {
/// use egui::Align2;
/// use rusty_components::{Button, Glyph, ViewOverlay};
///
/// let map = ui.available_rect_before_wrap();
/// let over = ViewOverlay::new(ui, "map", map);
/// over.at(Align2::CENTER_BOTTOM, "zoom").label("Zoom").controls(ui, |ui| {
///     if ui.add(Button::tool(Glyph::Plus, "Zoom in")).clicked() { /* … */ }
/// });
/// over.at(Align2::RIGHT_BOTTOM, "scale").show(ui, |ui| ui.label("1 : 25 000"));
/// # });
/// ```
#[must_use = "place overlays with `.at(…)`"]
#[derive(Clone, Copy, Debug)]
pub struct ViewOverlay {
    id: Id,
    /// The view on the screen.
    rect: Rect,
    inset: f32,
}

impl ViewOverlay {
    /// The overlays over `rect`, the view drawn in `ui`. `id_salt` tells it from other views of the
    /// same `ui`; made again with the same salt in one pass, it still knows what was placed.
    pub fn new(ui: &Ui, id_salt: impl std::hash::Hash + std::fmt::Debug, rect: Rect) -> Self {
        let rect = if rect.is_finite() {
            rect
        } else {
            ui.clip_rect()
        };
        Self {
            id: ui.make_persistent_id(("rusty-view-overlay", id_salt)),
            rect: layer::on_screen(ui.ctx(), ui.layer_id(), rect),
            inset: INSET,
        }
    }

    /// The distance from the view's edges, 10 by default.
    pub fn inset(mut self, inset: f32) -> Self {
        if inset.is_finite() && inset >= 0.0 {
            self.inset = inset;
        }
        self
    }

    /// An overlay at `anchor`, a corner, a side or the center of the view. `id_salt` is unique
    /// among the view's overlays.
    pub fn at(
        &self,
        anchor: Align2,
        id_salt: impl std::hash::Hash + std::fmt::Debug,
    ) -> ViewOverlayItem {
        ViewOverlayItem {
            view: *self,
            anchor,
            id: self.id.with(id_salt),
            label: None,
            framed: true,
            padding: PADDING,
            max_width: f32::INFINITY,
        }
    }

    /// Keeps later overlays of this pass clear of `rect`, on the screen: something the view draws
    /// itself, such as a compass or an orientation cube (RC-VIEW-OVERLAY-2.3).
    pub fn reserve(&self, ui: &Ui, rect: Rect) {
        if rect.is_positive() && rect.is_finite() {
            self.placed(ui.ctx(), |rects| rects.push(rect));
        }
    }

    /// The room left at `anchor` for an overlay `width` wide, between what was placed above and
    /// below it (RC-VIEW-OVERLAY-3.1).
    pub fn free_rect(&self, ui: &Ui, anchor: Align2, width: f32) -> Rect {
        let room = self.room();
        let width = if width.is_finite() {
            width.clamp(0.0, room.width())
        } else {
            room.width()
        };
        let rects = self.placed(ui.ctx(), |rects| rects.clone());
        let line = line_at(&rects, room, anchor, width);
        let (mut top, mut bottom) = (room.top(), room.bottom());
        let column = line.x_range().expand(GAP);
        for other in rects.iter().filter(|r| r.x_range().intersects(column)) {
            if other.center().y < line.center().y {
                top = top.max(other.bottom() + GAP);
            } else {
                bottom = bottom.min(other.top() - GAP);
            }
        }
        Rect::from_x_y_ranges(line.x_range(), top..=bottom.max(top))
    }

    /// The width left for the content of a framed overlay on the first line at `anchor`, beside
    /// what was placed there: 0 when nothing fits (RC-VIEW-OVERLAY-3.2).
    pub fn free_width(&self, ui: &Ui, anchor: Align2) -> f32 {
        let room = self.room();
        let height = Size::Sm.control_height(Theme::of(ui).tokens) + PADDING.sum().y;
        let line = anchor.align_size_within_rect(vec2(room.width(), height), room);
        let (mut left, mut right) = (line.left(), line.right());
        let rects = self.placed(ui.ctx(), |rects| rects.clone());
        for other in rects.iter().filter(|other| other.intersects(line)) {
            let before = match anchor.x() {
                egui::Align::Min => false,
                egui::Align::Max => true,
                egui::Align::Center => other.center().x < line.center().x,
            };
            if before {
                left = left.max(other.right() + GAP);
            } else {
                right = right.min(other.left() - GAP);
            }
        }
        let width = if anchor.x() == egui::Align::Center {
            let middle = line.center().x;
            2.0 * (middle - left).min(right - middle)
        } else {
            right - left
        };
        (width - PADDING.sum().x - LINES).max(0.0)
    }

    /// Where overlays stand: the view without its inset, or its middle where it is too small.
    fn room(&self) -> Rect {
        let inset = vec2(
            self.inset.min(self.rect.width().max(0.0) / 2.0),
            self.inset.min(self.rect.height().max(0.0) / 2.0),
        );
        self.rect.shrink2(inset)
    }

    /// What was placed in this pass. egui may lay a frame out twice: an overlay does not make room
    /// for its own rectangle of the pass before.
    fn placed<R>(&self, ctx: &Context, change: impl FnOnce(&mut Vec<Rect>) -> R) -> R {
        let pass = ctx.cumulative_pass_nr();
        ctx.data_mut(|data| {
            let placed: &mut Placed = data.get_temp_mut_or_default(self.id.with("placed"));
            if placed.pass != pass {
                placed.pass = pass;
                placed.rects.clear();
            }
            change(&mut placed.rects)
        })
    }
}

/// `size` at `anchor` of `room`, moved away from the edge it stands at until it is clear of
/// `rects`; `None` when that leaves the room.
fn clear_place(rects: &[Rect], room: Rect, anchor: Align2, size: Vec2) -> Option<Rect> {
    let mut place = anchor.align_size_within_rect(size, room);
    // Each move passes one of them for good.
    for _ in 0..=rects.len() {
        let near = place.expand(GAP - 0.5);
        let Some(other) = rects.iter().find(|other| near.intersects(**other)) else {
            break;
        };
        let top = if anchor.y() == egui::Align::Max {
            other.top() - GAP - size.y
        } else {
            other.bottom() + GAP
        };
        place = Rect::from_min_size(egui::pos2(place.left(), top), size);
    }
    let inside = place.top() >= room.top() - 0.5 && place.bottom() <= room.bottom() + 0.5;
    inside.then_some(place)
}

/// The first line without height at `anchor` that is clear of `rects`.
fn line_at(rects: &[Rect], room: Rect, anchor: Align2, width: f32) -> Rect {
    let size = vec2(width, 0.0);
    clear_place(rects, room, anchor, size)
        .unwrap_or_else(|| anchor.align_size_within_rect(size, room))
}

/// One overlay of a [`ViewOverlay`], from [`ViewOverlay::at`].
#[must_use = "show it with `.show(ui, …)` or `.controls(ui, …)`"]
#[derive(Clone, Debug)]
pub struct ViewOverlayItem {
    view: ViewOverlay,
    anchor: Align2,
    id: Id,
    label: Option<String>,
    framed: bool,
    padding: Margin,
    max_width: f32,
}

impl ViewOverlayItem {
    setters! {
        /// Names it for assistive technology: a group, or the toolbar of [`Self::controls`]
        /// (RC-VIEW-OVERLAY-1.4).
        label(label: impl Into<String>) = Some(label.into());
        /// Draws the raised panel behind the content, on by default; off for content with a card of
        /// its own, such as a [`Banner`](crate::Banner).
        framed(framed: bool) = framed;
        /// The most width it takes; the view's width within its inset by default.
        max_width(width: f32) = if width.is_nan() { f32::INFINITY } else { width };
    }

    /// The space between the frame and the content.
    pub(crate) fn padding(mut self, padding: Margin) -> Self {
        self.padding = padding;
        self
    }

    /// The id its parts and what they keep go by.
    pub(crate) fn id(&self) -> Id {
        self.id
    }

    /// Draws `content` over the view, taking no room in `ui`. The pointer does not reach the view
    /// under it. The response has its rectangle on the screen.
    pub fn show<R>(self, ui: &Ui, content: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        crate::common::with_response(content, |content| self.show_dyn(ui, Role::Group, content))
    }

    /// Draws a row of controls, 2 points apart, that wraps where the view is narrow: a toolbar, one
    /// Tab stop whose arrows walk its controls (RC-VIEW-OVERLAY-1.4).
    pub fn controls<R>(self, ui: &Ui, content: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        let (id, under) = (self.id, ui.layer_id());
        crate::common::with_response(content, |content| {
            self.show_dyn(ui, Role::Toolbar, &mut |ui| {
                ui.horizontal_wrapped(|ui| {
                    // `.ui-floating-toolbar__row { gap: 2px }`.
                    ui.spacing_mut().item_spacing = Vec2::splat(2.0);
                    let roves = rove::begin(ui, id, rove::Rove::default()).leaving_to(under);
                    content(ui);
                    roves.end(ui);
                });
            })
        })
    }

    /// The body of both, compiled once.
    fn show_dyn(self, ui: &Ui, role: Role, content: &mut dyn FnMut(&mut Ui)) -> Response {
        let ctx = ui.ctx();
        let (view, anchor) = (self.view, self.anchor);
        let room = view.room();
        let before = ctx.memory(|memory| memory.area_rect(self.id));
        let size = before.map_or(Vec2::ZERO, |rect| rect.size());
        let rects = view.placed(ctx, |rects| rects.clone());
        let place = clear_place(&rects, room, anchor, size).unwrap_or_else(|| {
            // No room is left: over the others, from the first line that was free.
            let line = line_at(&rects, room, anchor, size.x);
            let place = anchor.anchor_size(anchor.pos_in_rect(&line), size);
            let up = (place.bottom() - room.bottom()).max(0.0);
            let down = (room.top() - (place.top() - up)).max(0.0);
            place.translate(vec2(0.0, down - up))
        });
        let under = ui.layer_id();
        let clip = layer::on_screen(ctx, under, ui.clip_rect());
        // A frame that egui lays out once more counts as shown: an invisible overlay is disabled,
        // which would take the focus from its controls.
        let shown = ui.is_visible() || ctx.will_discard();
        let area = Area::new(self.id)
            .order(under.order)
            .movable(false)
            .enabled(ui.is_enabled())
            // Scrolled out of sight with its view, it takes no press meant for what is there.
            .interactable(shown && before.is_none_or(|before| before.intersects(clip)))
            .constrain_to(view.rect)
            .pivot(anchor)
            .fixed_pos(anchor.pos_in_rect(&place));
        let own = area.layer();
        let response = area
            .show(ctx, |ui| {
                ui.shrink_clip_rect(clip);
                if !shown {
                    ui.set_invisible();
                }
                ui.set_max_width(self.max_width.min(room.width()).max(LEAST_WIDTH));
                if let Some(label) = &self.label {
                    crate::common::access::name_node(ctx, ui.unique_id(), role, label);
                } else if role == Role::Toolbar {
                    crate::common::access::accesskit_node(ctx, ui.unique_id(), &mut |node| {
                        node.set_role(role);
                    });
                }
                let frame = if self.framed {
                    let theme = Theme::of(ui);
                    let corner = rusty_theme::radius(theme.tokens.radius);
                    raised_frame(&theme, corner, self.padding)
                } else {
                    Frame::NONE
                };
                frame.show(ui, |ui| content(ui));
                crate::common::access::placed_at(ctx, ui.unique_id(), ui.min_rect());
            })
            .response;
        // Right above the view and what it draws, under any window over the view.
        let base = layer::parent(ctx, under).unwrap_or(under);
        ctx.set_sublayer(base, own);
        ctx.move_to_top(own);
        view.placed(ctx, |rects| rects.push(response.rect));
        if (response.rect.size() - size).abs().max_elem() > 0.5 {
            ctx.request_repaint();
        }
        response
    }
}
