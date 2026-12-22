//! A zoomable viewport around a canvas, shared by the zoomable images (image hotspots, the media
//! viewer): ui-components' `layoutMedia` fit and `useZoomViewport`. At 100% the canvas fits the
//! viewport and is never larger than its natural size; the zoom scales that fit. A new zoom keeps
//! the point at the viewport's centre in place, and a zoom the wheel asked for keeps the point under
//! the pointer instead. The reader pans by dragging, the wheel and the arrow keys.

use egui::{
    CornerRadius, Id, Key, Modifiers, Pos2, Rect, Role, Sense, Stroke, StrokeKind, Ui, UiBuilder,
    Vec2, WidgetInfo, pos2, vec2,
};
use rusty_theme::Theme;

use crate::common::{focus_visible, paint_focus_halo};
use crate::theme::radius;
use crate::zoom_control::{find_next_zoom_level, wheel_step};

/// The scale of the fit at 100%: the natural size fitted inside `stage`, never enlarged.
pub(crate) fn fit_scale(natural: Vec2, stage: Vec2) -> f32 {
    let mut scale = 1.0_f32;
    if natural.x > 0.0 && stage.x > 0.0 {
        scale = scale.min(stage.x / natural.x);
    }
    if natural.y > 0.0 && stage.y > 0.0 {
        scale = scale.min(stage.y / natural.y);
    }
    scale
}

/// Where the reader asked a zoom to keep a point: in the viewport and across the canvas.
#[derive(Clone, Copy, Debug)]
struct Anchor {
    zoom: f64,
    point: Pos2,
    /// The point's place across the canvas, from 0 at its start to 1 at its end.
    across: Vec2,
}

#[derive(Clone, Copy, Debug, Default)]
struct ViewState {
    offset: Vec2,
    zoom: f64,
    canvas: Vec2,
    stage: Vec2,
    anchor: Option<Anchor>,
}

/// The viewport's id, for focus checks before it is drawn.
pub(crate) fn viewport_id(id: Id) -> Id {
    id.with("viewport")
}

/// Forgets the view `id`, so it shows afresh next time.
pub(crate) fn forget(ctx: &egui::Context, id: Id) {
    ctx.data_mut(|d| d.remove::<ViewState>(id.with("zoom-view")));
}

/// A zoomable viewport: a focusable group of a fixed height over the available width.
pub(crate) struct ZoomView<'a> {
    pub id: Id,
    /// The content's natural size, already turned when it is shown on its side.
    pub natural: Vec2,
    /// In percent of the fitted size.
    pub zoom: f64,
    pub levels: &'a [f64],
    /// The wheel and a pinch step the zoom instead of scrolling.
    pub steps_on_wheel: bool,
    pub height: f32,
    pub label: &'a str,
    /// A 1 px border around the viewport (image hotspots); the media viewer has none.
    pub border: bool,
    /// `+`, `=` and `-` step the zoom while the viewport has focus.
    pub zoom_keys: bool,
}

/// What [`ZoomView::show`] reports.
pub(crate) struct ZoomViewOutput {
    /// The viewport.
    #[cfg(feature = "canvas")]
    pub response: egui::Response,
    /// A zoom the reader asked for from the keys or the wheel.
    pub requested: Option<f64>,
}

impl ZoomView<'_> {
    /// Draws the viewport and calls `add` with a child clipped to it and the canvas rectangle.
    pub(crate) fn show(self, ui: &mut Ui, add: impl FnOnce(&mut Ui, Rect)) -> ZoomViewOutput {
        let theme = Theme::of(ui);
        let width = ui.available_width();
        let (_, rect) = ui.allocate_space(vec2(width, self.height));
        let response = ui.interact(rect, viewport_id(self.id), Sense::click_and_drag());
        // A press focuses the viewport, as a focusable element in a page.
        if response.clicked() || response.drag_started() {
            response.request_focus();
        }
        let label = self.label.to_owned();
        crate::common::access::widget_info(&response, &|| {
            WidgetInfo::labeled(Role::Group, true, &label)
        });
        // `.ui-image-hotspots__viewport { border: 1px }`.
        let stage = if self.border { rect.shrink(1.0) } else { rect };
        let scale = fit_scale(self.natural, stage.size()) * (self.zoom / 100.0) as f32;
        let size = self.natural * scale;
        let state_id = self.id.with("zoom-view");
        let mut view: ViewState = ui.data(|d| d.get_temp(state_id)).unwrap_or_default();
        let fresh = view.canvas == Vec2::ZERO;
        // A new zoom, turn, image size or viewport size keeps the centre (or the wheel's point).
        let resized = (view.canvas - size).length() > 0.5;
        if !fresh && ((view.zoom - self.zoom).abs() > f64::EPSILON || resized) {
            let anchor = match view.anchor {
                Some(anchor) if (anchor.zoom - self.zoom).abs() <= f64::EPSILON => anchor,
                _ => {
                    let before = place(
                        Rect::from_min_size(stage.min, view.stage),
                        view.canvas,
                        view.offset,
                    );
                    let point = stage.center();
                    Anchor {
                        zoom: self.zoom,
                        point,
                        across: across(before, point),
                    }
                }
            };
            for axis in 0..2 {
                if size[axis] > stage.size()[axis] {
                    view.offset[axis] =
                        anchor.across[axis] * size[axis] - (anchor.point[axis] - stage.min[axis]);
                }
            }
            view.anchor = None;
        }
        let mut requested = None;
        // Panning: drag, the wheel (unless it zooms) and the arrow keys.
        // A finger along an axis the canvas fits scrolls the page.
        let larger = [size.x > stage.width() + 0.5, size.y > stage.height() + 0.5];
        if let Some(drag) = crate::finger::drag(ui, &response, larger) {
            view.offset -= drag;
        }
        if self.steps_on_wheel {
            if let Some(level) = wheel_step(ui, self.id, &response, self.levels, self.zoom, true) {
                if let Some(pointer) = response.hover_pos() {
                    let canvas = place(stage, size, clamp(view.offset, size, stage.size()));
                    view.anchor = Some(Anchor {
                        zoom: level,
                        point: pointer,
                        across: across(canvas, pointer),
                    });
                }
                requested = Some(level);
            }
        } else if response.contains_pointer() {
            let room = (size - stage.size()).max(Vec2::ZERO);
            let delta = ui.input(|i| i.smooth_scroll_delta);
            let mut used = Vec2::ZERO;
            for axis in 0..2 {
                if room[axis] > 0.0 {
                    used[axis] = delta[axis];
                }
            }
            if used != Vec2::ZERO {
                view.offset -= used;
                ui.ctx().input_mut(|i| i.smooth_scroll_delta -= used);
            }
        }
        if response.has_focus() {
            let room = (size - stage.size()).max(Vec2::ZERO);
            let zoom_keys = self.zoom_keys;
            let (pan, step) = ui.input_mut(|input| {
                let mut pan = Vec2::ZERO;
                // Only an axis that scrolls takes its arrows; the others stay with the page.
                for (key, by) in [
                    (Key::ArrowLeft, vec2(-40.0, 0.0)),
                    (Key::ArrowRight, vec2(40.0, 0.0)),
                    (Key::ArrowUp, vec2(0.0, -40.0)),
                    (Key::ArrowDown, vec2(0.0, 40.0)),
                ] {
                    let axis = usize::from(by.x == 0.0);
                    if room[axis] > 0.0 && input.consume_key(Modifiers::NONE, key) {
                        pan += by;
                    }
                }
                if !zoom_keys {
                    return (pan, None);
                }
                let up = input.consume_key(Modifiers::NONE, Key::Plus)
                    || input.consume_key(Modifiers::SHIFT, Key::Plus)
                    || input.consume_key(Modifiers::NONE, Key::Equals);
                let down = input.consume_key(Modifiers::NONE, Key::Minus);
                (
                    pan,
                    if up {
                        Some(true)
                    } else if down {
                        Some(false)
                    } else {
                        None
                    },
                )
            });
            view.offset += pan;
            if let Some(up) = step
                && let Some(level) = find_next_zoom_level(self.levels, self.zoom, up)
            {
                requested = Some(level);
            }
        }
        view.offset = clamp(view.offset, size, stage.size());
        let canvas = place(stage, size, view.offset);
        view.zoom = self.zoom;
        view.canvas = size;
        view.stage = stage.size();
        ui.data_mut(|d| d.insert_temp(state_id, view));

        let corner = radius(theme.tokens.radius);
        let painter = ui.painter();
        painter.rect_filled(rect, corner, theme.canvas());
        let clip = stage.intersect(ui.clip_rect());
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(canvas)
                .id_salt(self.id.with("canvas")),
        );
        child.set_clip_rect(clip);
        add(&mut child, canvas);
        paint_bars(ui, stage, canvas, &theme);
        let painter = ui.painter();
        painter.rect_stroke(
            rect,
            corner,
            Stroke::new(1.0, theme.border()),
            StrokeKind::Inside,
        );
        if focus_visible(&response) {
            paint_focus_halo(painter, rect, corner, &theme);
        }
        ZoomViewOutput {
            #[cfg(feature = "canvas")]
            response,
            requested,
        }
    }
}

/// Where the canvas sits: centred on an axis where it fits, else scrolled by `offset`.
fn place(stage: Rect, size: Vec2, offset: Vec2) -> Rect {
    let mut min = Pos2::ZERO;
    for axis in 0..2 {
        min[axis] = if size[axis] <= stage.size()[axis] {
            stage.min[axis] + (stage.size()[axis] - size[axis]) / 2.0
        } else {
            stage.min[axis] - offset[axis]
        };
    }
    Rect::from_min_size(min, size)
}

fn clamp(offset: Vec2, size: Vec2, stage: Vec2) -> Vec2 {
    let room = (size - stage).max(Vec2::ZERO);
    vec2(offset.x.clamp(0.0, room.x), offset.y.clamp(0.0, room.y))
}

fn across(canvas: Rect, point: Pos2) -> Vec2 {
    let part = |offset: f32, size: f32| if size > 0.0 { offset / size } else { 0.5 };
    vec2(
        part(point.x - canvas.min.x, canvas.width()),
        part(point.y - canvas.min.y, canvas.height()),
    )
}

/// Thin overlay bars showing where a canvas larger than the viewport is scrolled.
fn paint_bars(ui: &Ui, stage: Rect, canvas: Rect, theme: &Theme) {
    let painter = ui.painter();
    let color = theme.muted().gamma_multiply(0.5);
    // The overlay scroll bars of ScrollRegion: 6 px thick, 2 px from the edge.
    let thickness = 6.0;
    let inset = 2.0;
    if canvas.width() > stage.width() + 0.5 {
        let length = stage.width() * stage.width() / canvas.width();
        let start = (stage.min.x - canvas.min.x) / (canvas.width() - stage.width())
            * (stage.width() - length);
        let top = stage.max.y - inset - thickness;
        let bar = Rect::from_min_size(pos2(stage.min.x + start, top), vec2(length, thickness));
        painter.rect_filled(bar, CornerRadius::same(3), color);
    }
    if canvas.height() > stage.height() + 0.5 {
        let length = stage.height() * stage.height() / canvas.height();
        let start = (stage.min.y - canvas.min.y) / (canvas.height() - stage.height())
            * (stage.height() - length);
        let left = stage.max.x - inset - thickness;
        let bar = Rect::from_min_size(pos2(left, stage.min.y + start), vec2(thickness, length));
        painter.rect_filled(bar, CornerRadius::same(3), color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-IMAGE-HOTSPOTS-1.2: the fit never enlarges and fits the smaller ratio.
    #[test]
    fn fits_without_enlarging() {
        assert!((fit_scale(vec2(200.0, 100.0), vec2(400.0, 400.0)) - 1.0).abs() < f32::EPSILON);
        assert!((fit_scale(vec2(800.0, 400.0), vec2(400.0, 400.0)) - 0.5).abs() < f32::EPSILON);
        assert!((fit_scale(vec2(400.0, 800.0), vec2(400.0, 200.0)) - 0.25).abs() < f32::EPSILON);
    }

    #[test]
    fn centres_what_fits_and_scrolls_the_rest() {
        let stage = Rect::from_min_size(Pos2::ZERO, vec2(100.0, 100.0));
        let canvas = place(stage, vec2(50.0, 200.0), vec2(30.0, 40.0));
        assert_eq!(canvas.min, pos2(25.0, -40.0));
        assert_eq!(
            clamp(vec2(-5.0, 500.0), vec2(50.0, 200.0), stage.size()),
            vec2(0.0, 100.0)
        );
    }
}
