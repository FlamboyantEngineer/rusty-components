//! What open overlays need once a pass is over: focus that goes back when one of them went away,
//! and a page behind a modal one that assistive technology passes over (RC-OVERLAY-3).

use std::collections::HashMap;

use egui::{
    Context, Id, LayerId, Ui,
    accesskit::{Action, NodeId},
};

use super::{Focus, backdrop::layers_below};
use crate::common::access::accesskit_node;

/// How many passes a closed overlay's opener is asked for again: egui may run a pass twice with the
/// Escape that dropped focus, and a dialog beneath takes focus only once the closed one is no
/// longer the top modal layer.
const RETRIES: u64 = 3;

/// What this viewport's overlays leave for the end of the pass.
#[derive(Clone, Debug, Default)]
struct Kept {
    /// The focus of the overlays that are open, in the order they opened.
    open: Vec<Id>,
    /// The opener focus goes back to, and the pass its overlay closed in.
    back: Option<(Id, u64)>,
    /// The modal layers of this pass.
    modal: Vec<LayerId>,
    /// The widget the pointer clicked last, and when.
    clicked: Option<(Id, u64)>,
    /// A clicked widget that is no opener: a row of a menu that closed.
    ignored: Option<Id>,
}

fn kept_id(ctx: &Context) -> Id {
    Id::unique("rusty-components/overlay-keeper").with(ctx.viewport_id())
}

fn kept<R>(ctx: &Context, change: impl FnOnce(&mut Kept) -> R) -> R {
    let id = kept_id(ctx);
    ctx.data_mut(|data| change(data.get_temp_mut_or_default::<Kept>(id)))
}

/// Keeps count of the open overlays from now on; free to call on every pass.
pub(super) fn install(ctx: &Context) {
    if ctx.plugin_opt::<Keeper>().is_none() {
        ctx.add_plugin(Keeper);
    }
}

/// Notes that the overlay with the focus state `focus` opened.
pub(super) fn opened(ctx: &Context, focus: Id) {
    install(ctx);
    kept(ctx, |kept| {
        kept.open.retain(|open| *open != focus);
        kept.open.push(focus);
        // What closed just before does not take focus back from the newly opened one.
        kept.back = None;
    });
}

/// Gives focus back to `opener`, and again while nothing takes it in the next passes.
pub(crate) fn give_back(ctx: &Context, opener: Id) {
    install(ctx);
    let pass = ctx.cumulative_pass_nr();
    // Asking again for the widget that has it would take its focus ring away.
    if ctx.memory(egui::Memory::focused) != Some(opener) {
        ctx.memory_mut(|memory| memory.request_focus(opener));
    }
    kept(ctx, |kept| kept.back = Some((opener, pass)));
}

/// Notes that `layer` blocks what is beneath it in this pass.
pub(super) fn modal(ctx: &Context, layer: LayerId) {
    install(ctx);
    kept(ctx, |kept| kept.modal.push(layer));
}

/// Whether `layer` blocks what is beneath it in this pass.
pub(super) fn is_modal(ctx: &Context, layer: LayerId) -> bool {
    ctx.data(|data| data.get_temp::<Kept>(kept_id(ctx)))
        .is_some_and(|kept| kept.modal.contains(&layer))
}

/// The focusable widget the pointer clicked in this pass or the one before: what opened an overlay,
/// since a click in egui gives focus to few widgets (RC-OVERLAY-3.3).
pub(crate) fn clicked(ctx: &Context) -> Option<Id> {
    let pass = ctx.cumulative_pass_nr();
    ctx.viewport(|viewport| viewport.interact_widgets.clicked)
        .or_else(|| {
            let (clicked, at) = ctx
                .data(|data| data.get_temp::<Kept>(kept_id(ctx)))?
                .clicked?;
            (at + 1 >= pass).then_some(clicked)
        })
        .filter(|id| {
            let ignored = ctx.data(|data| data.get_temp::<Kept>(kept_id(ctx)));
            ignored.is_none_or(|kept| kept.ignored != Some(*id))
        })
        .filter(|id| {
            ctx.read_response(*id)
                .is_some_and(|response| response.sense.is_focusable())
        })
}

/// Leaves a click on `widget` out of [`clicked`]: it goes away, and its menu's trigger opened what
/// it opens.
pub(crate) fn ignore_click(ctx: &Context, widget: Id) {
    kept(ctx, |kept| kept.ignored = Some(widget));
}

struct Keeper;

impl egui::Plugin for Keeper {
    fn debug_name(&self) -> &'static str {
        "rusty-components overlay keeper"
    }

    fn on_end_pass(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let pass = ctx.cumulative_pass_nr();
        if let Some(clicked) = ctx.viewport(|viewport| viewport.interact_widgets.clicked) {
            kept(&ctx, |kept| kept.clicked = Some((clicked, pass)));
        }
        let Some(state) = ctx.data(|data| data.get_temp::<Kept>(kept_id(&ctx))) else {
            return;
        };
        close_undrawn(&ctx, &state.open, pass);
        settle_back(&ctx, pass);
        if !state.modal.is_empty() {
            hide_beneath(&ctx, &state.modal);
            kept(&ctx, |kept| kept.modal.clear());
        }
    }
}

/// Closes the overlays that were not drawn in this pass nor the one before: their host stopped
/// showing them instead of closing them (RC-OVERLAY-3.5).
fn close_undrawn(ctx: &Context, open: &[Id], pass: u64) {
    // The newest first, so focus ends at what opened the oldest.
    for id in open.iter().rev() {
        let focus = Focus::of(*id);
        match focus.seen(ctx) {
            Some(seen) if seen == pass => continue,
            Some(seen) if seen + 1 == pass => {
                ctx.request_repaint();
                continue;
            }
            Some(_) => focus.close(ctx),
            None => {}
        }
        kept(ctx, |kept| kept.open.retain(|open| open != id));
    }
}

/// Asks again for the widget focus goes back to while nothing has it.
fn settle_back(ctx: &Context, pass: u64) {
    let Some((opener, closed)) = kept(ctx, |kept| kept.back) else {
        return;
    };
    let focused = ctx.memory(egui::Memory::focused);
    if focused.is_none() && pass <= closed + RETRIES {
        ctx.memory_mut(|memory| memory.request_focus(opener));
        ctx.request_repaint();
    } else if pass > closed {
        // It kept focus for a pass, or something else has it.
        kept(ctx, |kept| kept.back = None);
    }
}

/// A widget's place in the accessibility tree.
struct Place {
    id: Id,
    live: bool,
    acts: bool,
    children: Vec<NodeId>,
}

/// Hides what lies beneath the top modal layer from assistive technology, as `aria-modal` and
/// React Aria's `ariaHideOutside` do; messages in live regions are still read (RC-OVERLAY-3.4).
fn hide_beneath(ctx: &Context, modal: &[LayerId]) {
    let mut roots = None;
    accesskit_node(ctx, egui::accesskit_root_id(), &mut |node| {
        roots = Some(node.children().to_vec());
    });
    // Nothing builds the tree: nobody listens.
    let Some(roots) = roots else {
        return;
    };
    let top = ctx.memory(|memory| {
        memory
            .layer_ids()
            .filter(|layer| modal.contains(layer))
            .last()
    });
    let Some(top) = top else {
        return;
    };
    let beneath = layers_below(ctx, top);
    let widgets: Vec<Id> = ctx.viewport(|viewport| {
        beneath
            .iter()
            .flat_map(|layer| viewport.this_pass.widgets.get_layer(*layer))
            .map(|widget| widget.id)
            .collect()
    });
    let mut places = HashMap::new();
    for id in widgets {
        if !ctx.has_accesskit_node(id) {
            continue;
        }
        accesskit_node(ctx, id, &mut |node| {
            let place = Place {
                id,
                live: node.live().is_some(),
                acts: node.supports_action(Action::Click) || node.supports_action(Action::Focus),
                children: node.children().to_vec(),
            };
            places.insert(id.accesskit_id(), place);
        });
    }
    for root in roots {
        hide(ctx, &places, root);
    }
}

fn hide(ctx: &Context, places: &HashMap<NodeId, Place>, node: NodeId) {
    let Some(place) = places.get(&node) else {
        return;
    };
    if speaks(places, node) {
        if !place.live {
            for child in &place.children {
                hide(ctx, places, *child);
            }
        }
    } else {
        accesskit_node(ctx, place.id, &mut egui::accesskit::Node::set_hidden);
    }
}

/// Whether `node` is or holds a live region of messages only.
fn speaks(places: &HashMap<NodeId, Place>, node: NodeId) -> bool {
    places.get(&node).is_some_and(|place| {
        (place.live && !acts(places, node))
            || place.children.iter().any(|child| speaks(places, *child))
    })
}

/// Whether the reader can press or focus something in `node`.
fn acts(places: &HashMap<NodeId, Place>, node: NodeId) -> bool {
    places
        .get(&node)
        .is_some_and(|place| place.acts || place.children.iter().any(|child| acts(places, *child)))
}
