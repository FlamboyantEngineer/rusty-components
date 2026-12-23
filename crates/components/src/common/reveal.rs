//! Scrolling to what takes focus (RC-FOCUS-1.3).

use egui::{Context, Event, FocusDirection, Id, Rect, Response, Ui};

use super::memory;

/// How long, in seconds, a press or a key stands behind what takes focus: a menu that fades out
/// before it hands focus on, or a row that appears a few frames after the press on Add.
const ACTED_FOR: f64 = 1.0;

/// Scrolls the views around the widget so it shows, once when it takes focus, as a browser does
/// (RC-FOCUS-1.3). [`super::focus_visible`] and the helpers in [`super::access`] call it, so a
/// widget needs it only when it uses neither before it knows whether it is on screen.
pub(crate) fn reveal_focus(response: &Response) {
    reveal_focus_at(response, response.rect);
}

/// The widget that took focus without scrolling into view.
#[derive(Clone, Copy)]
struct InPlace(Id);

fn in_place_id(ctx: &Context) -> Id {
    Id::unique(("rusty-components/focus-in-place", ctx.viewport_id()))
}

/// Gives `id` focus without scrolling to it (`focus({ preventScroll: true })`), for a view that
/// places its own content.
#[cfg(feature = "conversation")]
pub(crate) fn focus_in_place(ctx: &Context, id: Id) {
    let kept = in_place_id(ctx);
    ctx.data_mut(|data| data.insert_temp(kept, InPlace(id)));
    ctx.memory_mut(|memory| memory.request_focus(id));
}

/// [`reveal_focus`] for a widget drawn in a larger box, such as the frame around a text edit.
pub(crate) fn reveal_focus_at(response: &Response, rect: Rect) {
    #[derive(Clone, Copy, PartialEq)]
    struct Revealed(Id);

    let ctx = &response.ctx;
    if ctx.plugin_opt::<Watcher>().is_none() {
        ctx.add_plugin(Watcher);
    }
    if !response.has_focus() {
        return;
    }
    let key = Id::unique(("rusty-components/revealed-focus", ctx.viewport_id()));
    let moved_here = memory::store_if_changed(ctx, key, Revealed(response.id));
    let kept = in_place_id(ctx);
    match ctx.data(|data| data.get_temp::<InPlace>(kept)) {
        Some(InPlace(id)) if id == response.id => return,
        Some(_) if moved_here => ctx.data_mut(|data| data.remove::<InPlace>(kept)),
        _ => {}
    }
    // A press focuses what is under the pointer already: moving it away would be a surprise.
    let pressed =
        response.contains_pointer() && response.focused_via() == Some(FocusDirection::None);
    if !(moved_here || response.gained_focus())
        || pressed
        || !rect.is_finite()
        || took_focus_itself(ctx, response.id)
    {
        return;
    }
    let animation = if crate::motion::reduced(ctx) {
        egui::style::ScrollAnimation::none()
    } else {
        ctx.global_style().scroll_animation
    };
    response
        .clone()
        .with_new_rect(rect)
        .scroll_to_me_animation(None, animation);
}

/// Who has focus at the end of a pass, and how it got there.
#[derive(Clone, Copy, Debug, Default)]
struct Watched {
    focused: Option<Id>,
    /// It took focus as it first appeared, with nothing the reader did behind it.
    itself: bool,
    /// When the reader last pressed a key, a button or the screen.
    acted: Option<f64>,
}

fn watched_id(ctx: &Context) -> Id {
    Id::unique(("rusty-components/watched-focus", ctx.viewport_id()))
}

/// Whether `id`, which just took focus, did so by itself as it first appeared: a page that opens
/// with a focused field stays at its top.
fn took_focus_itself(ctx: &Context, id: Id) -> bool {
    let watched = memory::load::<Watched>(ctx, watched_id(ctx)).unwrap_or_default();
    if watched.focused == Some(id) {
        watched.itself
    } else {
        appeared(ctx, id) && !acted_lately(ctx, acted(ctx, watched.acted))
    }
}

/// Whether the last pass did not draw `id`.
fn appeared(ctx: &Context, id: Id) -> bool {
    ctx.viewport(|viewport| viewport.prev_pass.widgets.get(id).is_none())
}

/// When the reader last acted: now, when this pass brought a press or a key, else `before`.
fn acted(ctx: &Context, before: Option<f64>) -> Option<f64> {
    ctx.input(|input| {
        let acts = input.events.iter().any(|event| {
            matches!(
                event,
                Event::Key { pressed: true, .. }
                    | Event::Text(_)
                    | Event::Paste(_)
                    | Event::Cut
                    | Event::Copy
                    | Event::Ime(_)
                    | Event::PointerButton { .. }
                    | Event::Touch { .. }
                    | Event::AccessKitActionRequest(_)
            )
        });
        if acts { Some(input.time) } else { before }
    })
}

fn acted_lately(ctx: &Context, acted: Option<f64>) -> bool {
    acted.is_some_and(|acted| ctx.input(|input| input.time) - acted <= ACTED_FOR)
}

/// Notes at the end of each pass where focus went.
struct Watcher;

impl egui::Plugin for Watcher {
    fn debug_name(&self) -> &'static str {
        "rusty-components focus watcher"
    }

    fn on_end_pass(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx();
        let key = watched_id(ctx);
        let before = memory::load::<Watched>(ctx, key).unwrap_or_default();
        let acted = acted(ctx, before.acted);
        let focused = ctx.memory(egui::Memory::focused);
        let itself = if focused == before.focused {
            before.itself
        } else {
            focused.is_some_and(|id| appeared(ctx, id)) && !acted_lately(ctx, acted)
        };
        let now = Watched {
            focused,
            itself,
            acted,
        };
        memory::store(ctx, key, now);
    }
}
