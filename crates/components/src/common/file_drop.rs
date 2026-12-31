//! Which widget of a page takes the files dragged over it or dropped on it. A browser delivers a
//! drop to the element under the pointer; egui hands every widget the same list of files, so the
//! widgets that take files register here and at most one of them is the target
//! (RC-FILE-UPLOAD-2.9).
//!
//! Backends report no pointer position during a system drag, and the pointer has often left the
//! window to fetch the file: the target is then the place the pointer was over when it was last
//! seen, else the only one in sight that takes files, else the one holding focus, else the one the
//! pointer was over before. A place that asks for files only when it was pointed at is the target
//! in the first case alone.

use std::cmp::Ordering;

use crate::common::memory;

use egui::{Context, Id, LayerId, Pos2, Rect, Ui};

use super::layer::{on_screen, on_top};

/// A widget that takes files.
#[derive(Clone, Copy, Debug)]
struct Zone {
    id: Id,
    layer: LayerId,
    /// The part of it in sight, in screen coordinates.
    visible: Rect,
    /// The pass that drew it last.
    pass: u64,
    /// How many places that pass had registered before it. What a zone holds is drawn before the
    /// zone itself, so of two that cover the same area the inner one has the lower number.
    order: usize,
    /// It takes files only under the pointer, or where the pointer was last seen.
    only_pointed: bool,
}

#[derive(Clone, Debug, Default)]
struct Zones {
    places: Vec<Zone>,
    /// The zone the pointer was last over.
    last_over: Option<Id>,
    /// The zone under the pointer where it was last seen; none when that was beside them.
    pointed: Option<Id>,
    /// The last pass in which a zone was the target of files dragged over the window.
    hovered: Option<u64>,
    /// The last pass whose dropped files a zone took.
    taken: Option<u64>,
}

fn zones_id(ctx: &Context) -> Id {
    Id::unique("rusty-components/file-zones").with(ctx.viewport_id())
}

/// Registers the widget `id`, drawn at `rect`, as one that takes files, and says whether it is
/// the one a drag over the page or a drop on it goes to. Call it every pass it takes files.
pub(crate) fn is_file_target(ui: &Ui, id: Id, rect: Rect) -> bool {
    is_target(ui, id, rect, false)
}

/// [`is_file_target`] for a widget that leaves a drop to the rest of the window unless it is, or
/// was last, pointed at (RC-FILE-UPLOAD-4.4).
pub(crate) fn is_pointed_file_target(ui: &Ui, id: Id, rect: Rect) -> bool {
    is_target(ui, id, rect, true)
}

fn is_target(ui: &Ui, id: Id, rect: Rect, only_pointed: bool) -> bool {
    let ctx = ui.ctx();
    let layer = ui.layer_id();
    let visible = on_screen(ctx, layer, rect.intersect(ui.clip_rect()));
    let pass = ctx.cumulative_pass_nr();
    let zones_id = zones_id(ctx);
    let mut page: Zones = memory::load(ctx, zones_id).unwrap_or_default();
    // A place that asks twice in a pass keeps its number.
    let order = page
        .places
        .iter()
        .find(|zone| zone.id == id && zone.pass == pass)
        .map_or_else(
            || page.places.iter().filter(|zone| zone.pass == pass).count(),
            |zone| zone.order,
        );
    // A zone not drawn in the pass before is gone.
    page.places
        .retain(|zone| zone.id != id && zone.pass + 1 >= pass);
    page.places.push(Zone {
        id,
        layer,
        visible,
        pass,
        order,
        only_pointed,
    });
    let pointer = ctx.input(|input| input.pointer.latest_pos());
    let target = match pointer {
        Some(pointer) => {
            let target = zone_at(ctx, &page.places, pointer);
            page.pointed = target;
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
    if is_target && files_over(ctx) {
        page.hovered = Some(pass);
    }
    memory::store(ctx, zones_id, page);
    is_target
}

/// Whether a zone took this pass's dropped files (RC-FILE-UPLOAD-4.3).
pub(crate) fn drop_taken(ctx: &Context) -> bool {
    let page: Option<Zones> = memory::load(ctx, zones_id(ctx));
    page.and_then(|page| page.taken) == Some(ctx.cumulative_pass_nr())
}

/// Whether files are dragged over the window.
pub(crate) fn files_over(ctx: &Context) -> bool {
    ctx.input(|input| !input.raw.hovered_files.is_empty())
}

/// Whether a zone drawn in this pass would take the files dragged over the window.
pub(crate) fn hover_taken(ctx: &Context) -> bool {
    let page: Option<Zones> = memory::load(ctx, zones_id(ctx));
    page.and_then(|page| page.hovered) == Some(ctx.cumulative_pass_nr())
}

/// Takes this pass's dropped files for the window itself, where no zone took them and no modal
/// layer covers the page.
pub(crate) fn take_for_window(ctx: &Context) -> bool {
    if drop_taken(ctx) || !window_takes(ctx) {
        return false;
    }
    let zones_id = zones_id(ctx);
    let mut page: Zones = memory::load(ctx, zones_id).unwrap_or_default();
    page.taken = Some(ctx.cumulative_pass_nr());
    memory::store(ctx, zones_id, page);
    true
}

/// Whether the page is open to files: no modal layer covers it.
pub(crate) fn window_takes(ctx: &Context) -> bool {
    ctx.memory(|memory| memory.allows_interaction(LayerId::background()))
}

/// The zone under the pointer: in sight there, on the layer on top there, the innermost first.
fn zone_at(ctx: &Context, zones: &[Zone], pointer: Pos2) -> Option<Id> {
    zones
        .iter()
        .filter(|zone| zone.visible.contains(pointer) && on_top(ctx, zone.layer, pointer))
        .min_by(|a, b| innermost_first(a, b))
        .map(|zone| zone.id)
}

/// Orders zones around the same place: the smallest in sight first, of two alike the inner one.
/// Every zone that asks gets the same answer, whatever was drawn since.
fn innermost_first(a: &Zone, b: &Zone) -> Ordering {
    a.visible
        .area()
        .total_cmp(&b.visible.area())
        .then(a.order.cmp(&b.order))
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
    if let Some(pointed) = page.pointed
        && candidates.iter().any(|zone| zone.id == pointed)
    {
        return Some(pointed);
    }
    let candidates: Vec<&Zone> = candidates
        .into_iter()
        .filter(|zone| !zone.only_pointed)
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
            .filter(|zone| {
                let rect = on_screen(ctx, focused.layer_id, focused.rect);
                zone.layer == focused.layer_id && zone.visible.contains(rect.center())
            })
            .min_by(|a, b| innermost_first(a, b))
            .map(|zone| zone.id)
    });
    holding_focus.or_else(|| {
        page.last_over
            .filter(|last| candidates.iter().any(|zone| zone.id == *last))
    })
}
