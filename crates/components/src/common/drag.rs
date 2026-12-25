//! Drags by the primary button alone (RC-FOCUS-3).
//!
//! egui starts a drag with any button, moves its `press_origin` on every press and ends the drag
//! when any button goes up. [`primary`] gives a response whose drag begins with the primary button
//! only and lasts until that button is up, whatever the others do; [`origin`] is where it began.
//! Every `interact` that drags something goes through it before anything reads `dragged`,
//! `drag_started` or `drag_stopped`. [`held`] is the same for a track that follows the pointer from
//! the press on.

use egui::{Context, Id, Key, PointerButton, Pos2, Response, Vec2, response::Flags};

use super::{layer::in_layer, memory};

/// The press or drag the primary button holds.
#[derive(Clone, Copy)]
struct Held {
    id: Id,
    /// On the screen, so that a canvas that zooms or moves meanwhile keeps it.
    origin: Pos2,
    /// The passes it began and ended in: a second look in the same pass gets the same answer.
    began: u64,
    ended: Option<u64>,
}

/// The pointer's buttons this frame.
struct Buttons {
    /// The primary button is down and did not go up this frame.
    primary: bool,
    primary_released: bool,
    /// Another button is down.
    other: bool,
    /// Another button went up.
    other_released: bool,
    escape: bool,
    origin: Option<Pos2>,
    latest: Option<Pos2>,
}

const OTHERS: [PointerButton; 4] = [
    PointerButton::Secondary,
    PointerButton::Middle,
    PointerButton::Extra1,
    PointerButton::Extra2,
];

fn buttons(ctx: &Context) -> Buttons {
    ctx.input(|input| {
        let pointer = &input.pointer;
        Buttons {
            primary: pointer.primary_down() && !pointer.primary_released(),
            primary_released: pointer.primary_released(),
            other: OTHERS.iter().any(|&button| pointer.button_down(button)),
            other_released: OTHERS.iter().any(|&button| pointer.button_released(button)),
            escape: input.key_pressed(Key::Escape),
            origin: pointer.press_origin(),
            latest: pointer.interact_pos(),
        }
    })
}

fn drag_slot() -> Id {
    Id::unique("rusty-primary-drag")
}

/// `response` with the drag of the primary button alone: another button starts none, and a press
/// or release of another button during it neither moves its start nor ends it.
pub(crate) fn primary(mut response: Response) -> Response {
    let drag = Flags::DRAG_STARTED | Flags::DRAGGED | Flags::DRAG_STOPPED;
    let ctx = response.ctx.clone();
    let held = memory::load::<Option<Held>>(&ctx, drag_slot())
        .flatten()
        .filter(|held| held.id == response.id);
    if held.is_none() && !response.flags.intersects(drag) {
        return response;
    }
    let pass = ctx.cumulative_pass_nr();
    let buttons = buttons(&ctx);
    let asked = response.flags;
    response.flags.remove(drag);
    let store = |held| memory::store(&ctx, drag_slot(), Some(held));
    if let Some(mut held) = held {
        // A widget that went away during its drag missed the release.
        let missed = !buttons.primary
            && !buttons.primary_released
            && !buttons.escape
            && !asked.contains(Flags::DRAG_STOPPED);
        let replaced = !buttons.other && ctx.dragged_id().is_some_and(|id| id != held.id);
        if held.ended.is_some_and(|ended| ended != pass) || missed || replaced {
            // An older drag of the same widget: a new one may begin.
            memory::store(&ctx, drag_slot(), None::<Held>);
        } else {
            let ends = held.ended.is_some()
                || !buttons.primary
                || buttons.escape
                || !response.enabled()
                || (asked.contains(Flags::DRAG_STOPPED) && !buttons.other_released);
            if ends {
                held.ended = Some(pass);
                store(held);
                response.flags.insert(Flags::DRAG_STOPPED);
            } else {
                response.flags.insert(Flags::DRAGGED | Flags::HOVERED);
                response.flags.set(Flags::DRAG_STARTED, held.began == pass);
            }
            place(&mut response, buttons.latest);
            return response;
        }
    }
    if asked.contains(Flags::DRAG_STARTED) && buttons.primary && !buttons.other {
        begin(&response);
        response.flags.insert(Flags::DRAG_STARTED | Flags::DRAGGED);
    }
    response
}

/// Starts the drag of `response` for the primary button, or the finger, that is down.
/// [`primary`] calls it for a drag egui starts; a long press starts one itself.
pub(crate) fn begin(response: &Response) {
    let ctx = &response.ctx;
    let held = Held {
        id: response.id,
        origin: buttons(ctx).origin.unwrap_or_else(|| {
            let center = response.rect.center();
            ctx.layer_transform_to_global(response.layer_id)
                .map_or(center, |transform| transform * center)
        }),
        began: ctx.cumulative_pass_nr(),
        ended: None,
    };
    memory::store(ctx, drag_slot(), Some(held));
}

/// Where the drag of `response` began, in its layer.
pub(crate) fn origin(response: &Response) -> Option<Pos2> {
    memory::load::<Option<Held>>(&response.ctx, drag_slot())
        .flatten()
        .filter(|held| held.id == response.id)
        .map(|held| in_layer(&response.ctx, response.layer_id, held.origin))
}

/// How far the pointer is from where the drag of `response` began, in its layer, or `None` while it
/// is outside the window, where nothing tells its place: what is dragged then stays where it is.
pub(crate) fn travel(response: &Response) -> Option<Vec2> {
    let now = response.ctx.input(|input| input.pointer.interact_pos())?;
    Some(in_layer(&response.ctx, response.layer_id, now) - origin(response)?)
}

/// Whether the primary button still drags the widget `id`, up to the pass that lets go of it.
pub(crate) fn lasts(ctx: &Context, id: Id) -> bool {
    let pass = ctx.cumulative_pass_nr();
    memory::load::<Option<Held>>(ctx, drag_slot())
        .flatten()
        .is_some_and(|held| held.id == id && held.ended.is_none_or(|ended| ended == pass))
        && ctx.input(|input| input.pointer.primary_down() || input.pointer.primary_released())
}

/// Whether no drag can be under way: no button is down and none went up in this pass. A widget
/// that was not drawn while its drag was let go never saw it stop, so each one that remembers a
/// drag forgets it, without a move, when this holds (RC-FOCUS-3.3), and so does one that is
/// disabled in the middle of it (RC-FOCUS-3.4).
pub(crate) fn over(ui: &egui::Ui) -> bool {
    !ui.is_enabled() || !ui.input(|input| input.pointer.any_down() || input.pointer.any_released())
}

/// Where the primary button holds a track, from the press to the release, in the track's layer.
pub(crate) fn held(response: &Response) -> Option<Pos2> {
    let slot = Id::unique("rusty-primary-hold");
    let ctx = &response.ctx;
    let ours = memory::load::<Option<Id>>(ctx, slot).flatten() == Some(response.id);
    let down = response.is_pointer_button_down_on();
    if !ours && !down && !response.clicked() {
        return None;
    }
    let buttons = buttons(ctx);
    let begins = down && buttons.primary && !buttons.other;
    let holds = response.enabled() && buttons.primary && (ours || begins);
    if holds != ours {
        memory::store(ctx, slot, holds.then_some(response.id));
    }
    if holds || response.clicked() {
        let mut placed = response.clone();
        place(&mut placed, buttons.latest);
        placed.interact_pointer_pos()
    } else {
        None
    }
}

/// Gives `response` the pointer's place where egui, which let go of the widget, gives none.
fn place(response: &mut Response, pointer: Option<Pos2>) {
    if response.interact_pointer_pos().is_none()
        && let Some(pointer) = pointer
    {
        response.interact_pointer_pos_or_nan = in_layer(&response.ctx, response.layer_id, pointer);
    }
}
