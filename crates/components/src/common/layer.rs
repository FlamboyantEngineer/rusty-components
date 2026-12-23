//! Places in a layer and on the screen: the same in an ordinary window, apart in a layer with a
//! transform, such as a zoomed `egui::Scene`.

use egui::{Context, LayerId, Rect};

/// Where `rect`, in the coordinates of `layer`, shows on the screen: for what opens on a layer of
/// its own against it.
pub(crate) fn on_screen(ctx: &Context, layer: LayerId, rect: Rect) -> Rect {
    ctx.layer_transform_to_global(layer)
        .map_or(rect, |to_global| to_global * rect)
}
