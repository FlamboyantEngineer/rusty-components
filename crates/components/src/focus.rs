//! Keeping the keyboard's place when the control that holds it goes (RC-FOCUS-1.5).
//!
//! In a browser the next Tab goes on from where a removed element was; egui starts over at the top
//! of the window. A widget that takes away its own button, such as a restore button or a removed
//! row's, watches it with [`watch`] and hands its focus on with [`recover`].

use crate::common::memory;

use egui::{Id, Rect, Response, Ui};

/// The control that had focus when its group last drew.
#[derive(Clone, Copy, Debug)]
struct Held {
    id: Id,
    rect: Rect,
}

/// Notes under `key` that `control` holds the focus, if it does.
pub(crate) fn watch(control: &Response, key: Id) {
    if control.has_focus() {
        let held = Held {
            id: control.id,
            rect: control.rect,
        };
        memory::store(&control.ctx, key.with("held-focus"), held);
    }
}

/// As [`watch`], for whatever control inside `area` holds the focus. Call it after they drew.
pub(crate) fn watch_area(ui: &Ui, area: Rect, key: Id) {
    if let Some(held) = held_in(ui, area) {
        memory::store(ui.ctx(), key.with("held-focus"), held);
    }
}

/// The first control drawn inside `area` that takes focus.
pub(crate) fn first_in(ui: &Ui, area: Rect) -> Option<Id> {
    ui.ctx().viewport(|viewport| {
        let mut widgets = viewport.this_pass.widgets.get_layer(ui.layer_id());
        widgets
            .find(|widget| {
                let takes_focus = widget.enabled && widget.sense.is_focusable();
                takes_focus && area.contains(widget.rect.center())
            })
            .map(|widget| widget.id)
    })
}

/// The control inside `area` that holds the focus, for a widget that hands it on by its own rules.
/// Call it after they drew.
pub(crate) fn focused_in(ui: &Ui, area: Rect) -> Option<Id> {
    held_in(ui, area).map(|held| held.id)
}

/// Whether the focused control stands in `area`, a place of `ui`'s, by this pass or, where it has
/// not drawn yet, the last one. A dialog or menu that lies over the area is not in it, nor is what
/// stands beside the view that `area` runs on out of.
pub(crate) fn inside(ui: &Ui, area: Option<Rect>) -> bool {
    let Some(area) = area else {
        return false;
    };
    let focused = ui.memory(egui::Memory::focused);
    focused
        .and_then(|focused| ui.ctx().read_response(focused))
        .is_some_and(|control| {
            control.layer_id == ui.layer_id() && holds(area, ui.clip_rect(), &control)
        })
}

/// Whether `area`, of which `view` shows, holds `control`. One scrolled out of sight itself counts
/// by its place alone.
pub(crate) fn holds(area: Rect, view: Rect, control: &Response) -> bool {
    let seen = control.interact_rect;
    area.contains_rect(control.rect) && (!seen.is_positive() || view.intersects(seen))
}

fn held_in(ui: &Ui, area: Rect) -> Option<Held> {
    let id = ui.memory(egui::Memory::focused)?;
    ui.ctx().viewport(|viewport| {
        let widget = viewport.this_pass.widgets.get(id);
        widget
            .filter(|widget| {
                widget.layer_id == ui.layer_id() && area.contains(widget.rect.center())
            })
            .map(|widget| Held {
                id,
                rect: widget.rect,
            })
    })
}

/// Once the control watched under `key` is gone with its focus, gives the focus to `heir`, else to
/// the control nearest to where it was inside `area`. Call it after everything in `area` drew.
/// `false` says that neither is there, which leaves the focus nowhere.
pub(crate) fn recover(ui: &Ui, key: Id, area: Rect, heir: Option<Id>) -> bool {
    let key = key.with("held-focus");
    let Some(held) = memory::load::<Held>(ui.ctx(), key) else {
        return true;
    };
    let focused = ui.memory(egui::Memory::focused);
    let heir = (focused == Some(held.id))
        .then(|| {
            ui.ctx().viewport(|viewport| {
                let widgets = &viewport.this_pass.widgets;
                let takes_focus =
                    |widget: &egui::WidgetRect| widget.enabled && widget.sense.is_focusable();
                if widgets.get(held.id).is_some_and(takes_focus) {
                    return None;
                }
                let lost = held.rect.center();
                Some(
                    heir.filter(|id| widgets.get(*id).is_some_and(takes_focus))
                        .or_else(|| {
                            widgets
                                .get_layer(ui.layer_id())
                                .filter(|widget| {
                                    takes_focus(widget) && area.contains(widget.rect.center())
                                })
                                .min_by(|a, b| {
                                    let far = |rect: Rect| rect.distance_sq_to_pos(lost);
                                    far(a.rect).total_cmp(&far(b.rect))
                                })
                                .map(|widget| widget.id)
                        }),
                )
            })
        })
        .flatten();
    match heir {
        // It still holds the focus.
        None if focused == Some(held.id) => return true,
        Some(Some(heir)) => ui.memory_mut(|memory| memory.request_focus(heir)),
        _ => {}
    }
    ui.data_mut(|data| data.remove::<Held>(key));
    heir != Some(None)
}
