//! Sharing a finger's drag between a widget and the page it stands in.
//!
//! A widget that senses drags takes them from the scroll area around it, in every direction. In a
//! browser it takes only the ones it has a use for (`touch-action: pan-y`); [`drag`] does the same.

use egui::{Rect, Response, Ui, Vec2, style::ScrollAnimation};

use crate::common::layer::{in_layer, interact_pos};
use crate::common::memory;

/// The travel after which a drag has a direction, in points of the screen.
const DECIDES: f32 = 6.0;

/// The drag of `response` this pass, less what belongs to the page. `room` tells the axes, across
/// and down, the widget moves along. A finger whose drag goes mostly along another axis scrolls the
/// page and answers `None`; a mouse, which scrolls by its wheel, keeps every drag.
pub(crate) fn drag(ui: &Ui, response: &Response, room: [bool; 2]) -> Option<Vec2> {
    let finger = ui.input(egui::InputState::any_touches);
    if !finger || !response.dragged() {
        return Some(response.drag_delta());
    }
    let key = response.id.with("finger-axis");
    if response.drag_started() {
        ui.data_mut(|data| data.remove::<usize>(key));
    }
    let decided = memory::load::<usize>(ui.ctx(), key);
    let (delta, axis) = if let Some(axis) = decided {
        (response.drag_delta(), axis)
    } else {
        let travel = travel(ui);
        let scale = ui.ctx().layer_transform_to_global(ui.layer_id());
        let scale = scale.map_or(1.0, |transform| transform.scaling);
        if travel.length() * scale < DECIDES {
            return Some(Vec2::ZERO);
        }
        let axis = main_axis(travel);
        memory::store(ui.ctx(), key, axis);
        // What the finger went before it had a direction counts too.
        (travel, axis)
    };
    if room.get(axis).copied().unwrap_or(false) {
        return Some(delta);
    }
    let mut page = Vec2::ZERO;
    page[axis] = delta[axis];
    ui.scroll_with_delta_animation(page, ScrollAnimation::none());
    None
}

/// How far the pointer is from where its button went down, in the layer of `ui`.
fn travel(ui: &Ui) -> Vec2 {
    let origin = ui.input(|input| input.pointer.press_origin());
    let origin = origin.map(|at| in_layer(ui.ctx(), ui.layer_id(), at));
    origin
        .zip(interact_pos(ui))
        .map_or(Vec2::ZERO, |(origin, now)| now - origin)
}

/// The axis `travel` goes mostly along: 0 across, 1 down.
pub(crate) fn main_axis(travel: Vec2) -> usize {
    usize::from(travel.y.abs() >= travel.x.abs())
}

/// Whether the button went down on a control inside `area` that takes presses, `own` aside.
pub(crate) fn pressed_a_control(ui: &Ui, area: Rect, own: egui::Id) -> bool {
    let Some(origin) = ui.input(|input| input.pointer.press_origin()) else {
        return false;
    };
    let origin = in_layer(ui.ctx(), ui.layer_id(), origin);
    ui.ctx().viewport(|viewport| {
        let widgets = &viewport.prev_pass.widgets;
        widgets.get_layer(ui.layer_id()).any(|widget| {
            widget.id != own
                && widget.enabled
                && widget.sense.senses_click()
                && widget.interact_rect.contains(origin)
                && area.contains_rect(widget.interact_rect)
        })
    })
}
