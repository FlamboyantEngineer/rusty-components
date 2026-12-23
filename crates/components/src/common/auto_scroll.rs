//! Scrolling while a drag is held at the edge of what scrolls (RC-DRAG-HANDLE-1.5).

#[cfg(feature = "data-views")]
use egui::{Rangef, UiKind};
use egui::{Rect, Ui, Vec2, Vec2b, style::ScrollAnimation, vec2};

/// How near an edge the pointer scrolls, in points.
const EDGE: f32 = 24.0;
/// How fast it scrolls at the edge and past it, in points a second.
const SPEED: f32 = 900.0;

/// While something drags inside the scroll area `ui` draws the content of: scrolls towards the
/// edge of `view` the pointer is near or past, along the enabled axes, faster the nearer it is,
/// until the end of `content`. Call it once a pass, inside the area.
pub(crate) fn auto_scroll(ui: &Ui, view: Rect, content: Rect, axes: Vec2b) {
    let Some(pointer) = ui.ctx().pointer_latest_pos() else {
        return;
    };
    if !ui.input(|input| input.pointer.primary_down()) {
        return;
    }
    let near = view.expand(EDGE);
    let mut speed = Vec2::ZERO;
    if axes.y && near.x_range().contains(pointer.x) {
        speed.y = axis_speed(
            pointer.y,
            [view.top(), view.bottom()],
            [content.top(), content.bottom()],
        );
    }
    if axes.x && near.y_range().contains(pointer.y) {
        speed.x = axis_speed(
            pointer.x,
            [view.left(), view.right()],
            [content.left(), content.right()],
        );
    }
    if speed == Vec2::ZERO {
        return;
    }
    let seconds = ui.input(|input| input.stable_dt).min(0.1);
    // A scroll delta moves the content, so scrolling on is negative.
    let delta = vec2(-speed.x, -speed.y) * seconds;
    ui.scroll_with_delta_animation(delta, ScrollAnimation::none());
    ui.ctx().request_repaint();
}

/// Scrolls the host's scroll area around `ui` up or down the same way, until the end of `content`,
/// what `ui` drew. `owed` carries the points still to scroll from pass to pass. Call it once a
/// pass, outside every scroll area of the widget's own.
///
/// It asks for a place to come into view, which only an area around `ui` answers: a scroll delta
/// no area around it takes would move the next one drawn.
#[cfg(feature = "data-views")]
pub(crate) fn auto_scroll_around(ui: &Ui, content: Rect, owed: &mut f32) {
    let hosted = ui
        .stack()
        .iter()
        .take_while(|stack| !stack.is_area_ui())
        .any(|stack| stack.kind() == Some(UiKind::ScrollArea));
    let pointer = ui.input(|input| {
        let pointer = input.pointer.latest_pos();
        pointer.filter(|_| input.pointer.primary_down())
    });
    let view = ui.clip_rect();
    let speed = pointer
        .filter(|pointer| hosted && view.expand(EDGE).x_range().contains(pointer.x))
        .map_or(0.0, |pointer| {
            axis_speed(
                pointer.y,
                [view.top(), view.bottom()],
                [content.top(), content.bottom()],
            )
        });
    if speed == 0.0 {
        *owed = 0.0;
        return;
    }
    *owed += speed * ui.input(|input| input.stable_dt).min(0.1);
    ui.ctx().request_repaint();
    // egui brings a place into view with the item spacing beyond it, so that is the least step.
    let spacing = ui.spacing().item_spacing.y;
    let beyond = owed.abs() - spacing;
    if beyond <= 0.0 {
        return;
    }
    let y = if *owed > 0.0 {
        view.bottom() + beyond
    } else {
        view.top() - beyond
    };
    *owed = 0.0;
    let place = Rect::from_x_y_ranges(view.x_range(), Rangef::point(y));
    ui.scroll_to_rect_animation(place, None, ScrollAnimation::none());
}

/// The speed along one axis: negative towards its start, 0 away from the edges or at the end of
/// the content.
fn axis_speed(pointer: f32, view: [f32; 2], content: [f32; 2]) -> f32 {
    let [start, end] = view;
    // A short view keeps a middle that does not scroll.
    let edge = EDGE.min((end - start) / 4.0);
    if edge <= 0.0 {
        return 0.0;
    }
    let depth = |distance: f32| ((edge - distance) / edge).clamp(0.0, 1.0);
    let (back, on) = (depth(pointer - start), depth(end - pointer));
    if back > 0.0 && content[0] < start - 0.5 {
        -SPEED * back
    } else if on > 0.0 && content[1] > end + 0.5 {
        SPEED * on
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speed_grows_towards_an_edge_and_stops_at_the_end() {
        // RC-DRAG-HANDLE-1.5
        let speed = |pointer| axis_speed(pointer, [100.0, 300.0], [0.0, 1000.0]);
        assert_eq!(speed(200.0).to_bits(), 0.0_f32.to_bits(), "the middle");
        assert!(speed(280.0) > 0.0 && speed(280.0) < speed(295.0));
        assert!((speed(400.0) - SPEED).abs() < 0.1, "past the end");
        assert!(speed(110.0) < 0.0, "back at the start");
        let done = axis_speed(299.0, [100.0, 300.0], [0.0, 300.0]);
        assert_eq!(done.to_bits(), 0.0_f32.to_bits(), "nothing left");
    }
}
