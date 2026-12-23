//! Places on the screen and places in a layer. egui gives the pointer's place on the screen; a
//! widget's rectangles are in its layer, which a zoomed canvas (`egui::Scene`) scales and moves.
//! Compare the two only through here (RC-LAYOUT-5.1). In a layer without a transform, every
//! ordinary window, both are the same.

use egui::{Context, LayerId, Pos2, Rect, Ui};

/// The place `at` on the screen as `layer` counts it.
pub(crate) fn in_layer(ctx: &Context, layer: LayerId, at: Pos2) -> Pos2 {
    ctx.layer_transform_from_global(layer)
        .map_or(at, |transform| transform * at)
}

/// The rectangle `rect` of `layer` on the screen, for what is painted above every layer.
pub(crate) fn on_screen(ctx: &Context, layer: LayerId, rect: Rect) -> Rect {
    ctx.layer_transform_to_global(layer)
        .map_or(rect, |transform| transform * rect)
}

/// Where the pointer last interacted, in the layer of `ui`: also where a finger lifted, in the
/// frame that ends the pointer.
pub(crate) fn interact_pos(ui: &Ui) -> Option<Pos2> {
    let at = ui.input(|input| input.pointer.interact_pos())?;
    Some(in_layer(ui.ctx(), ui.layer_id(), at))
}

/// Where the pointer is, in the layer of `ui`; `None` once it left the window or the finger lifted.
pub(crate) fn latest_pos(ui: &Ui) -> Option<Pos2> {
    let at = ui.ctx().pointer_latest_pos()?;
    Some(in_layer(ui.ctx(), ui.layer_id(), at))
}
