//! Places on the screen and places in a layer. egui gives the pointer's place on the screen; a
//! widget's rectangles are in its layer, which a zoomed canvas (`egui::Scene`) scales and moves.
//! Compare the two only through here (RC-LAYOUT-5.1). In a layer without a transform, every
//! ordinary window, both are the same. And painting above everything else of a layer, in its own coordinates.

use egui::{Context, Id, LayerId, Order, Painter, Pos2, Rect, Ui};

/// Where `rect`, in the coordinates of `layer`, shows on the screen: for what opens on a layer of
/// its own against it.
pub(crate) fn on_screen(ctx: &Context, layer: LayerId, rect: Rect) -> Rect {
    ctx.layer_transform_to_global(layer)
        .map_or(rect, |to_global| to_global * rect)
}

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

/// A painter on a layer of `order` above the one `ui` draws on, with the same coordinates: where
/// `ui` stands in a zoomed scene, what it paints is placed and scaled as `ui` paints it.
pub(crate) fn painter_over(ui: &Ui, order: Order, id: Id) -> Painter {
    let ctx = ui.ctx();
    let layer = LayerId::new(order, id);
    // A layer's transform lasts one pass.
    if let Some(to_global) = ctx.layer_transform_to_global(ui.layer_id()) {
        ctx.set_transform_layer(layer, to_global);
        let whole = to_global.inverse() * ctx.content_rect();
        return ctx.layer_painter(layer).with_clip_rect(whole);
    }
    ctx.layer_painter(layer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Color32, RawInput, Shape, pos2, vec2};

    /// RC-SPLIT-TABS-2.1, RC-DIAGRAM-CANVAS-5.3: what is painted over a zoomed scene lands where the
    /// scene paints the same place, and the pointer is read there.
    #[test]
    fn a_painter_over_a_scene_shares_its_coordinates() {
        let ctx = Context::default();
        let spot = Rect::from_min_size(pos2(10.0, 20.0), vec2(30.0, 10.0));
        let mut read = Pos2::ZERO;
        let mut painted = Vec::new();
        for _ in 0..3 {
            let mut scene = Rect::from_min_size(Pos2::ZERO, vec2(100.0, 50.0));
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(200.0, 100.0))),
                ..RawInput::default()
            };
            let mut out =
                ctx.run_ui(input, |ui| {
                    let _ =
                        egui::Scene::new()
                            .zoom_range(0.5..=4.0)
                            .show(ui, &mut scene, |ui| {
                                ui.allocate_space(vec2(100.0, 50.0));
                                ui.painter().rect_filled(spot, 0.0, Color32::RED);
                                painter_over(ui, Order::Foreground, Id::unique("over"))
                                    .rect_filled(spot, 0.0, Color32::BLUE);
                                read = ui.ctx().layer_transform_to_global(ui.layer_id()).map_or(
                                    Pos2::ZERO,
                                    |to_global| {
                                        in_layer(ui.ctx(), ui.layer_id(), to_global * spot.center())
                                    },
                                );
                            });
                });
            out.textures_delta.clear();
            painted = out
                .shapes
                .iter()
                .filter_map(|clipped| {
                    let Shape::Rect(shape) = &clipped.shape else {
                        return None;
                    };
                    let ours = [Color32::RED, Color32::BLUE].contains(&shape.fill);
                    ours.then_some((shape.fill, shape.rect))
                })
                .collect();
        }
        let [(under, below), (over, above)] = painted.as_slice() else {
            panic!("two rectangles, not {painted:?}");
        };
        assert_eq!((*under, *over), (Color32::RED, Color32::BLUE));
        assert!(
            (below.min - above.min).length() < 0.1,
            "{below:?} {above:?}"
        );
        assert!(
            (below.max - above.max).length() < 0.1,
            "{below:?} {above:?}"
        );
        assert!(below.width() > spot.width() * 1.5, "zoomed: {below:?}");
        assert!((read - spot.center()).length() < 0.1, "{read:?}");
    }
}
