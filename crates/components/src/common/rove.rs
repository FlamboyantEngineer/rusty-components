//! A bar of controls that is one Tab stop: the arrow keys move between its controls and Tab leaves
//! it (RC-FOCUS-1.6), as React Aria's toolbar does.
//!
//! The controls may be the caller's own. egui lets no container take a widget out of the Tab
//! order, so the bar holds Tab and the arrows on the control that has focus and moves the focus
//! itself once everything in it drew. A control with a use of its own for the arrows (a text
//! field, a slider, a group of radios) keeps them, and Tab goes on from it to the next control of
//! the bar, so nothing in the bar is out of reach.

use egui::{
    Context, EventFilter, FocusDirection, Id, Key, LayerId, Modifiers, PointerButton, Response, Ui,
};

use crate::fit::{Arrows, Step, hold_arrows_along, step_pressed, step_target};

use super::{
    memory,
    reveal::{self, Turn, focus_by_key},
};

/// Leaves focus on `item`, a tab, a radio or another item of a group, when a press chose it, so
/// that the arrows and Tab go on from there (RC-FOCUS-1.9). egui takes focus away at a click and
/// gives none to what was clicked. A press takes the ring of the keyboard away as well. Plain
/// buttons do not call it.
pub(crate) fn focus_clicked(item: &Response) {
    if item.clicked_by(PointerButton::Primary) {
        item.request_focus();
    }
}

/// How the keys move focus along a group that is one Tab stop and draws its items itself: tabs,
/// radios, launchers.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Group {
    pub(crate) arrows: Arrows,
    /// Whether the arrows go round at the ends.
    pub(crate) wraps: bool,
    /// Whether Home and End go to the first and the last item.
    pub(crate) ends: bool,
}

impl Group {
    /// A group of radios: every arrow, round and round.
    pub(crate) const RADIOS: Self = Self {
        arrows: Arrows::Both,
        wraps: true,
        ends: false,
    };

    /// A line of items that stops at its ends, which Home and End reach.
    pub(crate) fn line(arrows: Arrows) -> Self {
        Self {
            arrows,
            wraps: false,
            ends: true,
        }
    }

    /// Keeps the group's arrows with its item `focused`, at `from` of `count`, and says which
    /// item the key of this pass moves to, passing over those `usable` refuses: `focused` itself
    /// where it is the only one.
    pub(crate) fn target(
        self,
        ui: &Ui,
        focused: Id,
        from: usize,
        count: usize,
        usable: impl Fn(usize) -> bool,
    ) -> Option<usize> {
        hold_arrows_along(ui, focused, self.arrows);
        let step = step_pressed(ui, self.arrows, false)?;
        let round = match step {
            Step::Next => Step::First,
            Step::Previous => Step::Last,
            Step::First | Step::Last if !self.ends => return None,
            Step::First | Step::Last => step,
        };
        step_target(step, from, count, &usable).or_else(|| {
            self.wraps
                .then(|| step_target(round, from, count, &usable))
                .flatten()
        })
    }
}

/// How the keys move along a bar.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Rove {
    /// Whether the arrows go round at the ends, and Home and End to the first and last control.
    pub(crate) wraps: bool,
}

/// What a bar keeps between passes.
#[derive(Clone, Debug, Default, PartialEq)]
struct Kept {
    /// The control that had focus last: where Tab comes back in.
    stop: Option<Id>,
    /// Whether focus was in the bar when it last drew.
    inside: bool,
    /// Where the caret stood in the text control with focus.
    caret: Option<usize>,
    /// Controls seen to use the arrows themselves.
    claims: Vec<Id>,
}

/// A bar being drawn.
#[must_use = "end it once its controls drew"]
pub(crate) struct Bar {
    id: Id,
    layer: LayerId,
    /// How many widgets the layer held before the bar's.
    start: usize,
    /// Whether Left or Right was pressed when the bar began.
    arrow: bool,
    rove: Rove,
    /// The layer whose first or last control Tab goes on to where nothing follows the bar.
    beyond: LayerId,
}

/// Notes that `control`, which has focus, uses the arrow keys itself, for the bar it may stand in.
pub(crate) fn keep_arrows(ctx: &Context, control: Id) {
    memory::store(ctx, claim_id(ctx), Claim(control, ctx.cumulative_pass_nr()));
}

/// Whether the control with focus uses Left and Right itself: a text field, a slider or grip, or
/// one that called [`keep_arrows`] in this pass. Ask once the controls drew.
pub(crate) fn uses_arrows(ctx: &Context) -> bool {
    let Some(focused) = ctx.memory(egui::Memory::focused) else {
        return false;
    };
    ctx.text_edit_focused()
        || ctx
            .read_response(focused)
            .is_some_and(|response| response.sense.senses_drag())
        || memory::load::<Claim>(ctx, claim_id(ctx))
            == Some(Claim(focused, ctx.cumulative_pass_nr()))
}

/// The control that called [`keep_arrows`], and the pass it did in.
#[derive(Clone, Copy, PartialEq)]
struct Claim(Id, u64);

fn claim_id(ctx: &Context) -> Id {
    Id::unique(("rusty-components/arrow-claim", ctx.viewport_id()))
}

fn pressed(ctx: &Context, key: Key) -> bool {
    ctx.input(|input| !input.modifiers.any() && input.key_pressed(key))
}

/// Whether Left or Right was pressed in this pass and no control consumed it.
fn sideways(ctx: &Context) -> bool {
    pressed(ctx, Key::ArrowLeft) || pressed(ctx, Key::ArrowRight)
}

/// Begins the bar `id`: call it before its controls draw.
pub(crate) fn begin(ui: &Ui, id: Id, rove: Rove) -> Bar {
    let ctx = ui.ctx();
    let layer = ui.layer_id();
    Bar {
        id: id.with("rove"),
        layer,
        start: ctx.viewport(|viewport| viewport.this_pass.widgets.get_layer(layer).count()),
        arrow: sideways(ctx),
        rove,
        beyond: layer,
    }
}

/// A control of a bar that takes focus.
#[derive(Clone, Copy)]
struct Control {
    id: Id,
    /// A slider, a text field or a grip, by its sense for drags.
    drags: bool,
}

impl Bar {
    /// Lets Tab go on to the controls of `layer`, for a bar that floats over them on a layer of
    /// its own.
    pub(crate) fn leaving_to(mut self, layer: LayerId) -> Self {
        self.beyond = layer;
        self
    }

    /// Moves the focus the keys of this pass ask for: call it once the bar's controls drew.
    pub(crate) fn end(self, ui: &Ui) {
        let ctx = ui.ctx();
        let before: Kept = memory::load(ctx, self.id).unwrap_or_default();
        let focused = ctx.memory(egui::Memory::focused);
        if focused.is_none() && !before.inside {
            return;
        }
        let (previous, controls) = self.controls(ctx);
        let at = focused.and_then(|id| controls.iter().position(|control| control.id == id));
        let mut kept = before.clone();
        kept.claims
            .retain(|id| controls.iter().any(|control| control.id == *id));
        kept.inside = at.is_some();
        if self.arrow
            && before.inside
            && let Some(was) = before.stop
            && (kept.inside && focused != Some(was) || !sideways(ctx))
            && !kept.claims.contains(&was)
        {
            kept.claims.push(was);
        }
        if let Some(at) = at {
            kept = self.moved(ctx, &controls, at, previous, kept);
        }
        memory::store_if_changed(ctx, self.id, kept);
    }

    /// The control before the bar and the bar's own, in Tab order.
    fn controls(&self, ctx: &Context) -> (Option<Id>, Vec<Control>) {
        ctx.viewport(|viewport| {
            let mut previous = None;
            let mut controls = Vec::new();
            let widgets = viewport.this_pass.widgets.get_layer(self.layer);
            for (index, widget) in widgets.enumerate() {
                if !widget.enabled || !widget.sense.is_focusable() {
                    continue;
                }
                if index < self.start {
                    previous = Some(widget.id);
                } else {
                    controls.push(Control {
                        id: widget.id,
                        drags: widget.sense.senses_drag(),
                    });
                }
            }
            (previous, controls)
        })
    }

    fn moved(
        &self,
        ctx: &Context,
        controls: &[Control],
        at: usize,
        previous: Option<Id>,
        mut kept: Kept,
    ) -> Kept {
        let Some(&control) = controls.get(at) else {
            return kept;
        };
        let entered = memory::load::<Kept>(ctx, self.id).is_none_or(|before| !before.inside);
        // Tab comes back in at the control focus was on last.
        if entered && tabbed_in(ctx) {
            let stop = kept
                .stop
                .filter(|stop| controls.iter().any(|control| control.id == *stop));
            if let Some(stop) = stop
                && stop != control.id
            {
                focus_by_key(ctx, stop);
                kept.caret = None;
                return kept;
            }
        }
        let same = kept.stop == Some(control.id) && !entered;
        kept.stop = Some(control.id);
        let caret = caret(ctx, control.id);
        // An arrow that leaves the caret where it was points out of the text.
        let out_of_text = caret.is_some() && caret == kept.caret;
        kept.caret = caret;
        // The key of this pass brought focus here.
        if !same {
            return kept;
        }
        let claims = control.drags
            || kept.claims.contains(&control.id)
            || memory::load::<Claim>(ctx, claim_id(ctx))
                == Some(Claim(control.id, ctx.cumulative_pass_nr()));
        if claims && !out_of_text {
            return kept;
        }
        let target = self.target(ctx, controls.len(), at);
        if let Some(target) = target.and_then(|target| controls.get(target)) {
            focus_by_key(ctx, target.id);
            kept.stop = Some(target.id);
            kept.caret = None;
            return kept;
        }
        if claims {
            return kept;
        }
        ctx.memory_mut(|memory| {
            memory.set_focus_lock_filter(
                control.id,
                EventFilter {
                    tab: true,
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    escape: false,
                },
            );
        });
        let consume = |modifiers| ctx.input_mut(|input| input.consume_key(modifiers, Key::Tab));
        if consume(Modifiers::SHIFT) {
            kept.inside = false;
            if let Some(previous) = previous {
                focus_by_key(ctx, previous);
            } else {
                ctx.memory_mut(|memory| memory.surrender_focus(control.id));
                reveal::turn(ctx, self.beyond, Turn::Back);
            }
        } else if consume(Modifiers::NONE) {
            kept.inside = false;
            ctx.memory_mut(|memory| {
                memory.surrender_focus(control.id);
                // The next control that draws takes it.
                memory.move_focus(FocusDirection::Next);
            });
            reveal::turn(ctx, self.beyond, Turn::Forward);
        }
        kept
    }

    /// The control the pressed key moves to from the one `at`.
    fn target(&self, ctx: &Context, count: usize, at: usize) -> Option<usize> {
        let last = count - 1;
        let consume =
            |key| ctx.input_mut(|input| super::keys::take_exact(input, Modifiers::NONE, key));
        let target = if consume(Key::ArrowRight) {
            match at {
                at if at < last => at + 1,
                _ if self.rove.wraps => 0,
                _ => at,
            }
        } else if consume(Key::ArrowLeft) {
            match at {
                0 if self.rove.wraps => last,
                0 => 0,
                at => at - 1,
            }
        } else if self.rove.wraps && consume(Key::Home) {
            0
        } else if self.rove.wraps && consume(Key::End) {
            last
        } else {
            return None;
        };
        (target != at).then_some(target)
    }
}

/// Whether Tab brought focus to where it is, in this pass or the one before.
fn tabbed_in(ctx: &Context) -> bool {
    ctx.memory(egui::Memory::focused_via)
        .is_some_and(|via| matches!(via, FocusDirection::Next | FocusDirection::Previous))
        || reveal::keyed_to(ctx, ctx.memory(egui::Memory::focused))
}

/// Where the caret stands in the text control `id`; none while text is selected.
fn caret(ctx: &Context, id: Id) -> Option<usize> {
    let range = egui::TextEdit::load_state(ctx, id)?.cursor.char_range()?;
    range.is_empty().then_some(range.primary.index.0)
}
