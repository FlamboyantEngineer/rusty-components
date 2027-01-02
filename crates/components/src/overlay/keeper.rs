//! What open overlays need once a pass is over: focus that goes back when one of them went away,
//! and a page behind a modal one that assistive technology passes over (RC-OVERLAY-3).

use std::collections::HashMap;

use egui::{
    Context, Id, LayerId, Ui,
    accesskit::{Action, NodeId},
};

use super::{Focus, backdrop::layers_below};
use crate::common::access::accesskit_node;
use crate::common::{focus_in_place, memory, reveal::takes_focus};

/// How many passes a closed overlay's opener is asked for again: egui may run a pass twice with the
/// Escape that dropped focus, and a dialog beneath takes focus only once the closed one is no
/// longer the top modal layer.
const RETRIES: u64 = 3;

/// How many controls around an opener are noted on each side: enough to pass a removed row's other
/// buttons.
const NEIGHBOURS: usize = 8;

/// Where focus goes once an overlay closed.
#[derive(Clone, Debug)]
struct Back {
    opener: Id,
    /// The controls around the opener, for one that is gone ([`neighbours`]).
    neighbours: Vec<Id>,
    /// The pass its overlay closed in.
    closed: u64,
}

/// What this viewport's overlays leave for the end of the pass.
#[derive(Clone, Debug, Default)]
struct Kept {
    /// The focus of the overlays that are open, in the order they opened.
    open: Vec<Id>,
    /// The opener focus goes back to.
    back: Option<Back>,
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

/// The controls around `widget` in its layer as last drawn: those after it, nearest first, then
/// those before it, nearest first.
pub(super) fn neighbours(ctx: &Context, widget: Id) -> Vec<Id> {
    ctx.viewport(|viewport| around(&viewport.prev_pass.widgets, widget))
}

fn around(widgets: &egui::WidgetRects, widget: Id) -> Vec<Id> {
    let Some((layer, _)) = widgets.order(widget) else {
        return Vec::new();
    };
    let ids = |found: &mut dyn Iterator<Item = &egui::WidgetRect>| -> Vec<Id> {
        found
            .filter(|found| takes_focus(found))
            .map(|found| found.id)
            .take(NEIGHBOURS)
            .collect()
    };
    let drawn: Vec<_> = widgets.get_layer(layer).collect();
    let (before, after) = drawn.split_at(
        drawn
            .iter()
            .position(|drawn| drawn.id == widget)
            .unwrap_or_default(),
    );
    let mut found = ids(&mut after.iter().copied().skip(1));
    found.extend(ids(&mut before.iter().copied().rev()));
    found
}

/// Gives focus back to `opener` where it stands, without scrolling to it, and again while nothing
/// takes it in the next passes; an opener that cannot take it hands it to its neighbour
/// (RC-OVERLAY-3.3, RC-FOCUS-1.3).
pub(crate) fn give_back(ctx: &Context, opener: Id) {
    give_back_near(ctx, opener, neighbours(ctx, opener));
}

/// [`give_back`] with the opener's [`neighbours`] noted as the overlay opened.
pub(super) fn give_back_near(ctx: &Context, opener: Id, neighbours: Vec<Id>) {
    install(ctx);
    let pass = ctx.cumulative_pass_nr();
    // Asking again for the widget that has it would take its focus ring away.
    if ctx.memory(egui::Memory::focused) != Some(opener) {
        focus_in_place(ctx, opener);
    }
    kept(ctx, |kept| {
        kept.back = Some(Back {
            opener,
            neighbours,
            closed: pass,
        });
    });
}

/// Whether an overlay that closed is giving focus back to `widget`: the reader did not go there.
pub(crate) fn gives_back(ctx: &Context, widget: Id) -> bool {
    memory::load::<Kept>(ctx, kept_id(ctx))
        .and_then(|kept| kept.back)
        .is_some_and(|back| back.opener == widget)
}

/// Notes that `layer` blocks what is beneath it in this pass.
pub(super) fn modal(ctx: &Context, layer: LayerId) {
    install(ctx);
    kept(ctx, |kept| kept.modal.push(layer));
}

/// Whether `layer` blocks what is beneath it in this pass.
pub(super) fn is_modal(ctx: &Context, layer: LayerId) -> bool {
    memory::load::<Kept>(ctx, kept_id(ctx)).is_some_and(|kept| kept.modal.contains(&layer))
}

/// The focusable widget the pointer clicked in this pass or the one before: what opened an overlay,
/// since a click in egui gives focus to few widgets (RC-OVERLAY-3.3).
pub(crate) fn clicked(ctx: &Context) -> Option<Id> {
    let pass = ctx.cumulative_pass_nr();
    ctx.viewport(|viewport| viewport.interact_widgets.clicked)
        .or_else(|| {
            let (clicked, at) = memory::load::<Kept>(ctx, kept_id(ctx))?.clicked?;
            (at + 1 >= pass).then_some(clicked)
        })
        .filter(|id| {
            let ignored = memory::load::<Kept>(ctx, kept_id(ctx));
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
        let Some(state) = memory::load::<Kept>(&ctx, kept_id(&ctx)) else {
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

/// Asks again for the widget focus goes back to while nothing has it, and at last for the control
/// beside it.
fn settle_back(ctx: &Context, pass: u64) {
    let Some(back) = kept(ctx, |kept| kept.back.clone()) else {
        return;
    };
    let focused = ctx.memory(egui::Memory::focused);
    // It keeps being asked for a few passes, also once it has focus: an application may disable it
    // a pass or two after the overlay closed. One drawn no more or disabled, focus elsewhere, or a
    // press ends that.
    let pressed = ctx.input(|input| input.pointer.any_pressed());
    let opener_takes = ctx.viewport(|viewport| {
        let opener = viewport.this_pass.widgets.get(back.opener);
        opener.is_some_and(takes_focus)
    });
    let settling = pass == back.closed
        || pass <= back.closed + RETRIES
            && !pressed
            && opener_takes
            && focused.is_none_or(|focused| focused == back.opener);
    if !settling {
        kept(ctx, |kept| kept.back = None);
    }
    let next = if settling {
        Some(back.opener)
    } else {
        nearest(ctx, &back).filter(|_| !pressed)
    };
    // egui takes focus from a widget that is gone only after this.
    let lost = focused.is_none() || focused == Some(back.opener) && !opener_takes;
    if lost && let Some(next) = next.filter(|next| focused != Some(*next)) {
        if next == back.opener {
            focus_in_place(ctx, next);
        } else {
            ctx.memory_mut(|memory| memory.request_focus(next));
        }
        ctx.request_repaint();
    }
}

/// The control that takes the focus an opener cannot: the next one after it that can, else the
/// nearest before it. An opener still drawn says itself what stands around it now.
fn nearest(ctx: &Context, back: &Back) -> Option<Id> {
    ctx.viewport(|viewport| {
        let widgets = &viewport.this_pass.widgets;
        let now = around(widgets, back.opener);
        let mut near = now.iter().chain(&back.neighbours).copied();
        near.find(|id| widgets.get(*id).is_some_and(takes_focus))
    })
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
