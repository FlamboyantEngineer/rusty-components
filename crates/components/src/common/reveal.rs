//! Scrolling to what takes focus (RC-FOCUS-1.3), and focus that a widget moves for a key of the
//! reader ([`focus_by_key`]).

use std::ops::Range;

use egui::{
    Context, Event, FocusDirection, Id, LayerId, Rect, Response, ScrollArea, Ui, Vec2,
    scroll_area::ScrollAreaOutput, style::ScrollAnimation,
};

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
pub(crate) fn focus_in_place(ctx: &Context, id: Id) {
    let kept = in_place_id(ctx);
    memory::store(ctx, kept, InPlace(id));
    ctx.memory_mut(|memory| memory.request_focus(id));
}

/// Whether `id` took focus with [`focus_in_place`], and no other widget took it since.
pub(crate) fn focused_in_place(ctx: &Context, id: Id) -> bool {
    let kept = in_place_id(ctx);
    memory::load::<InPlace>(ctx, kept).is_some_and(|InPlace(focused)| focused == id)
}

/// [`reveal_focus`] for a widget drawn in a larger box, such as the frame around a text edit.
pub(crate) fn reveal_focus_at(response: &Response, rect: Rect) {
    #[derive(Clone, Copy, PartialEq)]
    struct Revealed(Id);

    let ctx = &response.ctx;
    install(ctx);
    if !response.has_focus() {
        return;
    }
    let key = Id::unique(("rusty-components/revealed-focus", ctx.viewport_id()));
    let moved_here = memory::store_if_changed(ctx, key, Revealed(response.id));
    let kept = in_place_id(ctx);
    match memory::load::<InPlace>(ctx, kept) {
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
        ScrollAnimation::none()
    } else {
        ctx.global_style().scroll_animation
    };
    ask(ctx, Some(Asked { rect, animation }));
    response
        .clone()
        .with_new_rect(rect)
        .scroll_to_me_animation(None, animation);
}

/// The place [`reveal_focus_at`] asked the scroll area around it to show.
#[derive(Clone, Copy)]
struct Asked {
    rect: Rect,
    animation: ScrollAnimation,
}

/// Keeps what was asked for in this pass, or forgets it, and answers what was kept before.
fn ask(ctx: &Context, asked: Option<Asked>) -> Option<Asked> {
    let key = Id::unique(("rusty-components/asked-reveal", ctx.viewport_id()));
    ctx.data_mut(|data| {
        std::mem::replace(data.get_temp_mut_or_default::<Option<Asked>>(key), asked)
    })
}

/// A scroll area of a widget's own that stands in a page. egui's area takes every place asked for
/// inside it, also one it has no way to scroll to; these show the area and hand a control that
/// took focus inside on to the views around the widget (RC-FOCUS-1.3).
pub(crate) trait RevealingScroll: Sized {
    /// [`ScrollArea::show`].
    fn show_revealing<R>(
        self,
        ui: &mut Ui,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> ScrollAreaOutput<R>;

    /// [`ScrollArea::show_viewport`].
    #[cfg(feature = "data-views")]
    fn show_viewport_revealing<R>(
        self,
        ui: &mut Ui,
        content: impl FnOnce(&mut Ui, Rect) -> R,
    ) -> ScrollAreaOutput<R>;

    /// [`ScrollArea::show_rows`].
    fn show_rows_revealing<R>(
        self,
        ui: &mut Ui,
        height: f32,
        rows: usize,
        content: impl FnOnce(&mut Ui, Range<usize>) -> R,
    ) -> ScrollAreaOutput<R>;
}

impl RevealingScroll for ScrollArea {
    fn show_revealing<R>(
        self,
        ui: &mut Ui,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> ScrollAreaOutput<R> {
        let before = ask(ui.ctx(), None);
        let output = self.show(ui, content);
        pass_on(ui, view_of(ui, &output), before);
        output
    }

    #[cfg(feature = "data-views")]
    fn show_viewport_revealing<R>(
        self,
        ui: &mut Ui,
        content: impl FnOnce(&mut Ui, Rect) -> R,
    ) -> ScrollAreaOutput<R> {
        let before = ask(ui.ctx(), None);
        let output = self.show_viewport(ui, content);
        pass_on(ui, view_of(ui, &output), before);
        output
    }

    fn show_rows_revealing<R>(
        self,
        ui: &mut Ui,
        height: f32,
        rows: usize,
        content: impl FnOnce(&mut Ui, Range<usize>) -> R,
    ) -> ScrollAreaOutput<R> {
        let before = ask(ui.ctx(), None);
        let output = self.show_rows(ui, height, rows, content);
        pass_on(ui, view_of(ui, &output), before);
        output
    }
}

/// Where the content of the area just shown in `ui` is in view. Along an axis that does not scroll
/// the area grows with its content, which egui's `inner_rect` leaves out: that ends with the room
/// left in the page.
fn view_of<R>(ui: &Ui, output: &ScrollAreaOutput<R>) -> Rect {
    let view = output.inner_rect;
    let grown = (view.min + output.content_size).min(ui.min_rect().max);
    Rect::from_min_max(view.min, view.max.max(grown))
}

/// Asks the views around `ui` for what was asked for inside the area just shown, where that area
/// leaves it in its `view`; with nothing asked for, what was asked `before` the area stands.
fn pass_on(ui: &Ui, view: Rect, before: Option<Asked>) {
    let inside = ask(ui.ctx(), None).map(|asked| Asked {
        rect: moved_into(asked.rect, view),
        ..asked
    });
    if let Some(Asked { rect, animation }) = inside {
        ui.scroll_to_rect_animation(rect, None, animation);
    }
    ask(ui.ctx(), inside.or(before));
}

/// `rect` where the scroll to it leaves it: moved the least way into `view`.
fn moved_into(rect: Rect, view: Rect) -> Rect {
    let shift = |start: f32, end: f32, from: f32, to: f32| {
        if end - start > to - from || start < from {
            from - start
        } else {
            (to - end).min(0.0)
        }
    };
    let moved = rect.translate(Vec2::new(
        shift(rect.left(), rect.right(), view.left(), view.right()),
        shift(rect.top(), rect.bottom(), view.top(), view.bottom()),
    ));
    moved.intersect(view)
}

/// Who has focus at the end of a pass, and how it got there.
#[derive(Clone, Copy, Debug, Default)]
struct Watched {
    focused: Option<Id>,
    /// It took focus as it first appeared, with nothing the reader did behind it.
    itself: bool,
    /// When the reader last pressed a key, a button or the screen.
    acted: Option<f64>,
    /// The widget [`focus_by_key`] moved focus to, until focus or a press goes elsewhere.
    keyed: Option<Id>,
    /// Whether a key was the reader's last input, rather than a press.
    by_key: bool,
    /// The widget that took focus while a key was the last input, until focus or a press goes
    /// elsewhere: the browser's own rule for `:focus-visible` (RC-FOCUS-1.1).
    ringed: Option<Id>,
    /// Focus that left its layer's last (or first) control by Tab in this pass.
    turned: Option<(LayerId, Turn)>,
}

/// The way Tab leaves a layer's controls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Turn {
    /// Past the last control: on to the first.
    Forward,
    /// Before the first control: on to the last.
    Back,
}

fn install(ctx: &Context) {
    if ctx.plugin_opt::<Watcher>().is_none() {
        ctx.add_plugin(Watcher);
    }
}

fn change(ctx: &Context, change: impl FnOnce(&mut Watched)) {
    install(ctx);
    let key = watched_id(ctx);
    ctx.data_mut(|data| change(data.get_temp_mut_or_default::<Watched>(key)));
}

/// Moves focus to `id` for a key the reader pressed, so it shows its ring (RC-FOCUS-1.1); egui
/// tells focus asked for by a widget from its own moves by key.
pub(crate) fn focus_by_key(ctx: &Context, id: Id) {
    ctx.memory_mut(|memory| {
        memory.request_focus(id);
        // Not egui's own move by the same key as well.
        memory.move_focus(FocusDirection::None);
    });
    change(ctx, |watched| watched.keyed = Some(id));
}

/// Whether a key moved focus to the widget that has it, however the widget asked for it.
pub(super) fn keyed(response: &Response) -> bool {
    response.has_focus()
        && memory::load::<Watched>(&response.ctx, watched_id(&response.ctx))
            .is_some_and(|watched| [watched.keyed, watched.ringed].contains(&Some(response.id)))
}

/// Whether [`focus_by_key`] moved focus to `focused`, the widget that has it.
pub(super) fn keyed_to(ctx: &Context, focused: Option<Id>) -> bool {
    focused.is_some()
        && memory::load::<Watched>(ctx, watched_id(ctx))
            .is_some_and(|watched| watched.keyed == focused)
}

/// Gives focus to the first (or last) control of `layer` at the end of the pass, when nothing took
/// it until then.
pub(crate) fn turn(ctx: &Context, layer: LayerId, turn: Turn) {
    change(ctx, |watched| watched.turned = Some((layer, turn)));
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

/// Whether the reader's last input of this pass is a key rather than a press; none without either.
#[expect(clippy::wildcard_enum_match_arm, reason = "egui adds input events")]
fn by_key(ctx: &Context) -> Option<bool> {
    ctx.input(|input| {
        input.events.iter().rev().find_map(|event| match event {
            Event::Key { pressed: true, .. } => Some(true),
            Event::PointerButton { .. } | Event::Touch { .. } => Some(false),
            _ => None,
        })
    })
}

/// Whether Tab, or focus handed on, may land on `widget`.
pub(crate) fn takes_focus(widget: &egui::WidgetRect) -> bool {
    widget.enabled && widget.sense.is_focusable()
}

/// The first (or last) control of `layer` that takes focus.
fn end_of(ctx: &Context, layer: LayerId, turn: Turn) -> Option<Id> {
    ctx.viewport(|viewport| {
        let mut controls = viewport
            .this_pass
            .widgets
            .get_layer(layer)
            .filter(|widget| takes_focus(widget))
            .map(|widget| widget.id);
        match turn {
            Turn::Forward => controls.next(),
            Turn::Back => controls.last(),
        }
    })
}

/// Notes at the end of each pass where focus went.
struct Watcher;

impl egui::Plugin for Watcher {
    fn debug_name(&self) -> &'static str {
        "rusty-components focus watcher"
    }

    // Before the widgets, which take the keys they use out of the input.
    fn on_begin_pass(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx();
        if let Some(by_key) = by_key(ctx) {
            change(ctx, |watched| watched.by_key = by_key);
        }
    }

    fn on_end_pass(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx();
        let key = watched_id(ctx);
        let mut before = memory::load::<Watched>(ctx, key).unwrap_or_default();
        if let Some((layer, turn)) = before.turned
            && ctx.memory(|memory| memory.focused().is_none())
            && let Some(next) = end_of(ctx, layer, turn)
        {
            ctx.memory_mut(|memory| memory.request_focus(next));
            before.keyed = Some(next);
            ctx.request_repaint();
        }
        let acted = acted(ctx, before.acted);
        let focused = ctx.memory(egui::Memory::focused);
        let pressed = ctx.input(|input| input.pointer.any_pressed());
        let itself = if focused == before.focused {
            before.itself
        } else {
            focused.is_some_and(|id| appeared(ctx, id)) && !acted_lately(ctx, acted)
        };
        let stays = |id: &Id| focused == Some(*id) && !pressed;
        let ringed = if focused != before.focused && before.by_key {
            focused
        } else {
            before.ringed.filter(stays)
        };
        if ringed != before.ringed {
            ctx.request_repaint();
        }
        let now = Watched {
            focused,
            itself,
            acted,
            keyed: before.keyed.filter(stays),
            by_key: before.by_key,
            ringed,
            turned: None,
        };
        memory::store(ctx, key, now);
    }
}
