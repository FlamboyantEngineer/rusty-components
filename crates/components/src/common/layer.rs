//! Places on the screen and places in a layer. egui gives the pointer's place on the screen; a
//! widget's rectangles are in its layer, which a zoomed canvas (`egui::Scene`) scales and moves.
//! Compare the two only through here. In a layer without a transform, every
//! ordinary window, both are the same.

use egui::{Context, LayerId, Pos2, Rect, Ui};

/// The place `at` on the screen as `layer` counts it.
pub(crate) fn in_layer(ctx: &Context, layer: LayerId, at: Pos2) -> Pos2 {
    ctx.layer_transform_from_global(layer)
        .map_or(at, |transform| transform * at)
}

/// Whether nothing lies over `layer` at the place `at` on the screen. A canvas that zooms draws on
/// a layer of its own over a window, and egui names only the window.
pub(crate) fn on_top(ctx: &Context, layer: LayerId, at: Pos2) -> bool {
    ctx.layer_id_at(at)
        .is_some_and(|top| top == layer || parent(ctx, layer) == Some(top))
}

/// The layer `layer` is drawn within, for a zoomed canvas.
pub(crate) fn parent(ctx: &Context, layer: LayerId) -> Option<LayerId> {
    ctx.memory(|memory| memory.areas().parent_layer(layer))
}

/// Whether the pointer is over the part of `rect`, in the layer of `ui`, in sight, also when a
/// widget inside it takes the pointer.
pub(crate) fn pointer_over(ui: &Ui, rect: Rect) -> bool {
    ui.input(|input| input.pointer.interact_pos())
        .is_some_and(|at| {
            let shown = ui.clip_rect().intersect(rect);
            shown.is_positive()
                && shown.contains(in_layer(ui.ctx(), ui.layer_id(), at))
                && on_top(ui.ctx(), ui.layer_id(), at)
        })
}
