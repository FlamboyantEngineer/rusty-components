//! Which widget of a page takes the files dragged over it or dropped on it. A browser delivers a
//! drop to the element under the pointer; egui hands every widget the same list of files, so the
//! widgets that take files register here and at most one of them is the target
//! (RC-FILE-UPLOAD-2.9).
//!
//! Backends report no pointer position during a system drag, and the pointer has often left the
//! window to fetch the file: the target is then the only place in sight that takes files, else
//! the one holding focus, else the one the pointer was last over.

use egui::{Context, Id, LayerId, Pos2, Rect, Ui};

use super::layer::on_top;

/// A widget that takes files.
#[derive(Clone, Copy, Debug)]
struct Zone {
    id: Id,
    layer: LayerId,
    /// The part of it in sight, in screen coordinates.
    visible: Rect,
    /// The pass that drew it last.
    pass: u64,
}

#[derive(Clone, Debug, Default)]
struct Zones {
    places: Vec<Zone>,
    /// The zone the pointer was last over.
    last_over: Option<Id>,
    /// The last pass whose dropped files a zone took.
    taken: Option<u64>,
}

fn zones_id(ctx: &Context) -> Id {
    Id::unique("rusty-components/file-zones").with(ctx.viewport_id())
}

/// Registers the widget `id`, drawn at `rect`, as one that takes files, and says whether it is
/// the one a drag over the page or a drop on it goes to. Call it every pass it takes files.
pub(crate) fn is_file_target(ui: &Ui, id: Id, rect: Rect) -> bool {
    let ctx = ui.ctx();
    let layer = ui.layer_id();
    let clipped = rect.intersect(ui.clip_rect());
    let visible = ctx
        .layer_transform_to_global(layer)
        .map_or(clipped, |to_global| to_global * clipped);
    let pass = ctx.cumulative_pass_nr();
    let zones_id = zones_id(ctx);
    let mut page: Zones = ctx.data(|data| data.get_temp(zones_id)).unwrap_or_default();
    // A zone not drawn in the pass before is gone.
    page.places
        .retain(|zone| zone.id != id && zone.pass + 1 >= pass);
    page.places.push(Zone {
        id,
        layer,
        visible,
        pass,
    });
    let pointer = ctx.input(|input| input.pointer.latest_pos());
    let target = match pointer {
        Some(pointer) => {
            let target = zone_at(ctx, &page.places, pointer);
            if target.is_some() {
                page.last_over = target;
            }
            target
        }
        None => zone_without_pointer(ctx, &page),
    };
    let is_target = target == Some(id);
    if is_target && ctx.input(|input| !input.raw.dropped_files.is_empty()) {
        page.taken = Some(pass);
    }
    ctx.data_mut(|data| data.insert_temp(zones_id, page));
    is_target
}

/// Whether a zone took this pass's dropped files (RC-FILE-UPLOAD-4.3).
pub(crate) fn drop_taken(ctx: &Context) -> bool {
    let page: Option<Zones> = ctx.data(|data| data.get_temp(zones_id(ctx)));
    page.and_then(|page| page.taken) == Some(ctx.cumulative_pass_nr())
}

/// The zone under the pointer: in sight there, on the layer on top there, the innermost first.
fn zone_at(ctx: &Context, zones: &[Zone], pointer: Pos2) -> Option<Id> {
    zones
        .iter()
        .filter(|zone| zone.visible.contains(pointer) && on_top(ctx, zone.layer, pointer))
        .min_by(|a, b| a.visible.area().total_cmp(&b.visible.area()))
        .map(|zone| zone.id)
}

/// The zone that takes a drop whose place egui does not know; none while several could and
/// nothing tells them apart. A zone behind an open modal never takes it.
fn zone_without_pointer(ctx: &Context, page: &Zones) -> Option<Id> {
    let candidates: Vec<&Zone> = page
        .places
        .iter()
        .filter(|zone| {
            zone.visible.is_positive() && ctx.memory(|memory| memory.allows_interaction(zone.layer))
        })
        .collect();
    if let [only] = candidates.as_slice() {
        return Some(only.id);
    }
    let focused = ctx
        .memory(egui::Memory::focused)
        .and_then(|focused| ctx.read_response(focused));
    let holding_focus = focused.and_then(|focused| {
        candidates
            .iter()
            .find(|zone| {
                let rect = ctx
                    .layer_transform_to_global(focused.layer_id)
                    .map_or(focused.rect, |to_global| to_global * focused.rect);
                zone.layer == focused.layer_id && zone.visible.contains(rect.center())
            })
            .map(|zone| zone.id)
    });
    holding_focus.or_else(|| {
        page.last_over
            .filter(|last| candidates.iter().any(|zone| zone.id == *last))
    })
}
