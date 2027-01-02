//! Overlays: disclosure, popover, hover card, dialog, drawer, toast, loading overlay and tour, and
//! what they share: placement against an anchor, the arrow, the order in which open overlays hear
//! Escape, and focus that moves in, stays in and returns (`specs/OVERLAY.md`).

pub(crate) mod announcer;
pub(crate) mod backdrop;
pub(crate) mod dialog;
pub(crate) mod disclosure;
pub(crate) mod draft;
pub(crate) mod drawer;
pub(crate) mod hover_card;
pub(crate) mod keeper;
pub(crate) mod loading;
pub(crate) mod popover;
pub(crate) mod toast;
pub(crate) mod tour;
pub(crate) mod unsaved;

use crate::common::access::{accesskit_node, widget_info};
use crate::common::memory;
use crate::common::press::{pressed_at, pressed_on};
use egui::{
    Area, Color32, Context, FocusDirection, Frame, Id, InnerResponse, Key, LayerId, Margin,
    Modifiers, Order, Rect, Response, Sense, Shape, Stroke, Ui, UiBuilder, Vec2, WidgetInfo,
    accesskit::Role, emath::GuiRounding as _, pos2, vec2,
};
use rusty_theme::Theme;

/// The side of its anchor a floating panel opens on (`Placement` in ui-components).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Side {
    /// Above the anchor.
    Top,
    /// Below the anchor: the default.
    #[default]
    Bottom,
    /// Before the anchor in reading order (left in left-to-right text).
    Start,
    /// After the anchor in reading order (right in left-to-right text).
    End,
}

impl Side {
    fn opposite(self) -> Self {
        match self {
            Self::Top => Self::Bottom,
            Self::Bottom => Self::Top,
            Self::Start => Self::End,
            Self::End => Self::Start,
        }
    }

    fn is_vertical(self) -> bool {
        matches!(self, Self::Top | Self::Bottom)
    }
}

/// Where along its side a floating panel lines up with the anchor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PlacementAlign {
    /// Centred on the anchor: the default.
    #[default]
    Center,
    /// Its start edge on the anchor's start edge.
    Start,
    /// Its end edge on the anchor's end edge.
    End,
}

/// A side and an alignment, such as `bottom start` (`Placement` in ui-components).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Placement {
    /// The side of the anchor.
    pub side: Side,
    /// The alignment along that side.
    pub align: PlacementAlign,
}

impl Placement {
    /// `bottom`, the default.
    pub const BOTTOM: Self = Self::new(Side::Bottom);
    /// `top`.
    pub const TOP: Self = Self::new(Side::Top);
    /// `start`.
    pub const START: Self = Self::new(Side::Start);
    /// `end`.
    pub const END: Self = Self::new(Side::End);

    /// `side`, centred.
    pub const fn new(side: Side) -> Self {
        Self {
            side,
            align: PlacementAlign::Center,
        }
    }

    /// The same side with another alignment, such as `Placement::BOTTOM.align(PlacementAlign::Start)`.
    #[must_use]
    pub const fn align(mut self, align: PlacementAlign) -> Self {
        self.align = align;
        self
    }
}

/// A viewport edge for a drawer or a sheet (`OverlayEdge` in ui-components).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Edge {
    /// The reading-order start edge (left in left-to-right text).
    Start,
    /// The reading-order end edge (right in left-to-right text): the default.
    #[default]
    End,
    /// The left edge.
    Left,
    /// The right edge.
    Right,
    /// The top edge.
    Top,
    /// The bottom edge.
    Bottom,
}

impl Edge {
    /// The physical edge, as `data-side` publishes it (`left`, `right`, `top` or `bottom`).
    #[must_use]
    pub fn physical(self) -> Self {
        match self {
            Self::Start => Self::Left,
            Self::End => Self::Right,
            other @ (Self::Left | Self::Right | Self::Top | Self::Bottom) => other,
        }
    }

    /// The physical edge's name.
    pub fn name(self) -> &'static str {
        match self.physical() {
            Self::Left => "left",
            Self::Top => "top",
            Self::Bottom => "bottom",
            Self::Start | Self::End | Self::Right => "right",
        }
    }

    pub(crate) fn is_horizontal(self) -> bool {
        matches!(self.physical(), Self::Left | Self::Right)
    }
}

/// `--ref-raised` panel with the border, `--ref-radius-lg` and the shadow: popovers, hover cards
/// and tours (`.ui-popover`).
pub(crate) fn panel_frame(theme: &Theme, padding: Margin) -> Frame {
    crate::common::raised_frame(theme, rusty_theme::radius(theme.tokens.radius_lg), padding)
}

#[expect(
    clippy::too_many_arguments,
    reason = "a drawing step of one pass, split out for length: its arguments are that pass's state, not an API"
)]
/// The panel's place against `anchor`: its side, flipped to the opposite one when it does not fit
/// and `flip` is on and that one fits or has more room; then shifted to keep `padding` inside
/// `container` (RC-OVERLAY-1.1). A panel taller than its side is cut to it: its content scrolls
/// (RC-OVERLAY-1.5).
pub(crate) fn place(
    anchor: Rect,
    size: Vec2,
    placement: Placement,
    offset: f32,
    cross_offset: f32,
    container: Rect,
    padding: f32,
    flip: bool,
) -> (Rect, Side) {
    let room = container.shrink(padding);
    let fits = |side: Side| match side {
        Side::Top => anchor.top() - offset - size.y >= room.top(),
        Side::Bottom => anchor.bottom() + offset + size.y <= room.bottom(),
        Side::Start => anchor.left() - offset - size.x >= room.left(),
        Side::End => anchor.right() + offset + size.x <= room.right(),
    };
    let mut chosen = placement.side;
    if flip
        && !fits(chosen)
        && (fits(chosen.opposite())
            || side_room(anchor, chosen.opposite(), offset, room)
                > side_room(anchor, chosen, offset, room))
    {
        chosen = chosen.opposite();
    }
    let size = vec2(
        size.x,
        size.y
            .min(height_room(anchor, placement.side, offset, room, flip)),
    );
    let cross = |start: f32, end: f32, length: f32| match placement.align {
        PlacementAlign::Center => f32::midpoint(start, end) - length / 2.0,
        PlacementAlign::Start => start,
        PlacementAlign::End => end - length,
    } + cross_offset;
    let min = match chosen {
        Side::Top => pos2(
            cross(anchor.left(), anchor.right(), size.x),
            anchor.top() - offset - size.y,
        ),
        Side::Bottom => pos2(
            cross(anchor.left(), anchor.right(), size.x),
            anchor.bottom() + offset,
        ),
        Side::Start => pos2(
            anchor.left() - offset - size.x,
            cross(anchor.top(), anchor.bottom(), size.y),
        ),
        Side::End => pos2(
            anchor.right() + offset,
            cross(anchor.top(), anchor.bottom(), size.y),
        ),
    };
    let clamp = |value: f32, low: f32, high: f32| {
        if high < low {
            low
        } else {
            value.clamp(low, high)
        }
    };
    // Along its side it stays in the room too, over the anchor if need be, while the anchor shows; a
    // panel whose anchor was scrolled away leaves with it.
    let shows = anchor.intersects(container);
    let x = clamp(min.x, room.left(), room.right() - size.x);
    let y = clamp(min.y, room.top(), room.bottom() - size.y);
    let min = match (chosen.is_vertical(), shows) {
        (_, true) => pos2(x, y),
        (true, false) => pos2(x, min.y),
        (false, false) => pos2(min.x, y),
    };
    (Rect::from_min_size(min, size), chosen)
}

/// The least height a panel is cut to, about three rows: with less room it covers its anchor.
const LEAST_HEIGHT: f32 = 96.0;

/// How far `room` reaches from `anchor` on `side`, `offset` away from it.
fn side_room(anchor: Rect, side: Side, offset: f32, room: Rect) -> f32 {
    match side {
        Side::Top => anchor.top() - room.top() - offset,
        Side::Bottom => room.bottom() - anchor.bottom() - offset,
        Side::Start => anchor.left() - room.left() - offset,
        Side::End => room.right() - anchor.right() - offset,
    }
}

/// The greatest height of a panel on `side` of `anchor` inside `room`: that side's, or the larger
/// of it and the opposite one's when the panel may flip to it (RC-OVERLAY-1.5).
fn height_room(anchor: Rect, side: Side, offset: f32, room: Rect, flip: bool) -> f32 {
    if !side.is_vertical() {
        return room.height().max(0.0);
    }
    let own = side_room(anchor, side, offset, room);
    let height = if flip {
        own.max(side_room(anchor, side.opposite(), offset, room))
    } else {
        own
    };
    height.max(LEAST_HEIGHT.min(room.height().max(0.0)))
}

/// The height a panel's content may still take below the cursor before the panel leaves its room,
/// for a list that scrolls inside the panel (RC-OVERLAY-1.5).
pub(crate) fn height_left(ui: &Ui) -> f32 {
    (ui.max_rect().bottom() - ui.cursor().top()).max(ui.spacing().interact_size.y)
}

/// The half-diagonal of the arrow's 9 px square turned on its corner (`.ui-popover__arrow`).
const ARROW: f32 = 6.4;

/// Paints the arrow on `panel`'s edge that faces `anchor` on `side`, pointing at the anchor's
/// centre and kept clear of the panel's rounded corners (RC-OVERLAY-1.2).
pub(crate) fn paint_arrow(ui: &Ui, panel: Rect, anchor: Rect, side: Side, theme: &Theme) {
    let inset = theme.tokens.radius_lg + ARROW;
    let (tip, base_a, base_b) = match side {
        Side::Bottom | Side::Top => {
            let x = anchor.center().x.clamp(
                panel.left() + inset,
                (panel.right() - inset).max(panel.left() + inset),
            );
            let edge = if side == Side::Bottom {
                panel.top()
            } else {
                panel.bottom()
            };
            let out = if side == Side::Bottom { -1.0 } else { 1.0 };
            (
                pos2(x, edge + out * ARROW),
                pos2(x - ARROW, edge),
                pos2(x + ARROW, edge),
            )
        }
        Side::End | Side::Start => {
            let y = anchor.center().y.clamp(
                panel.top() + inset,
                (panel.bottom() - inset).max(panel.top() + inset),
            );
            let edge = if side == Side::End {
                panel.left()
            } else {
                panel.right()
            };
            let out = if side == Side::End { -1.0 } else { 1.0 };
            (
                pos2(edge + out * ARROW, y),
                pos2(edge, y - ARROW),
                pos2(edge, y + ARROW),
            )
        }
    };
    let painter = ui.painter();
    // The base sits half a pixel inside the panel so it covers the panel's border there.
    let inward = (panel.center() - tip).normalized() * 1.0;
    painter.add(Shape::convex_polygon(
        vec![tip, base_b + inward, base_a + inward],
        theme.raised(),
        Stroke::NONE,
    ));
    let stroke = Stroke::new(1.0, theme.border());
    painter.line_segment([base_a, tip], stroke);
    painter.line_segment([tip, base_b], stroke);
}

/// The open overlays in the order they opened, so Escape reaches only the newest (RC-OVERLAY-2.1).
#[derive(Clone, Debug, Default)]
struct Stack {
    entries: Vec<(Id, u64, u64)>,
    next: u64,
}

impl Stack {
    /// Whether `id` is the newest open overlay.
    fn is_top(&self, id: Id) -> bool {
        let newest = self.entries.iter().max_by_key(|(_, order, _)| *order);
        newest.is_some_and(|(top, _, _)| *top == id)
    }
}

fn stack_id() -> Id {
    Id::unique("rusty-components/overlay-stack")
}

/// Notes that the overlay `id` is open this pass; returns whether it is the newest open overlay.
pub(crate) fn stack_touch(ctx: &Context, id: Id) -> bool {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|data| {
        let stack = data.get_temp_mut_or_default::<Stack>(stack_id());
        stack.entries.retain(|(_, _, seen)| *seen + 1 >= pass);
        if let Some(entry) = stack.entries.iter_mut().find(|(entry, _, _)| *entry == id) {
            entry.2 = pass;
        } else {
            stack.next += 1;
            stack.entries.push((id, stack.next, pass));
        }
        stack.is_top(id)
    })
}

/// Takes an Escape pressed this pass for the overlay `id`: only when it is the newest open overlay,
/// no menu or select of egui is open in it, no widget drawn before took the key, and it ended no
/// drag: egui stops the dragged widget on the pass of the Escape (RC-OVERLAY-2.1).
pub(crate) fn take_escape(ctx: &Context, id: Id) -> bool {
    is_newest(ctx, id)
        && ctx.drag_stopped_id().or(ctx.dragged_id()).is_none()
        && !egui::Popup::is_any_open(ctx)
        && !ctx.input(|input| {
            input
                .events
                .iter()
                .any(|event| matches!(event, egui::Event::Ime(_)))
        })
        && ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape))
}

/// Whether `id` is the newest open overlay.
fn is_newest(ctx: &Context, id: Id) -> bool {
    ctx.data(|data| {
        data.get_temp::<Stack>(stack_id())
            .is_some_and(|stack| stack.is_top(id))
    })
}

/// Closes the overlay `id` at the end of its pass for the first reason that holds: its content
/// asked, its close button was pressed, Escape where `escape` allows it, or `left`. One that stays
/// open keeps its focus through an Escape it refused.
pub(crate) fn settle(
    ctx: &Context,
    id: Id,
    focus: &Focus,
    open: &mut bool,
    [content, button]: [bool; 2],
    escape: bool,
    left: Option<CloseReason>,
) -> Option<CloseReason> {
    let reason = if content {
        Some(CloseReason::Content)
    } else if button {
        Some(CloseReason::CloseButton)
    } else if escape && take_escape(ctx, id) {
        Some(CloseReason::Escape)
    } else {
        left
    };
    if reason.is_some() {
        *open = false;
        focus.close(ctx);
        ctx.request_repaint();
    } else if is_newest(ctx, id) {
        focus.keep_through_escape(ctx);
    }
    reason
}

/// What an overlay remembers about focus between opening and closing.
#[derive(Clone, Debug)]
struct FocusState {
    /// What had focus before the opening.
    before: Option<Id>,
    opener: Option<Id>,
    /// The controls around the opener, should it go away meanwhile.
    neighbours: Vec<Id>,
    by_pointer: bool,
    stage: u8,
    /// The layer the overlay draws on, once it did.
    layer: Option<LayerId>,
    /// The widget of that layer that had focus as this pass began, or that an Escape of this pass
    /// took it from.
    inside: Option<Id>,
    /// The overlay's own stop held focus last, and nothing took it since.
    anchored: bool,
    /// The last pass the overlay showed in.
    seen: u64,
}

/// How focus enters an overlay when it opens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InitialFocus {
    /// The first focusable element of the body, then of the footer, then of the header: the
    /// default for dialogs.
    #[default]
    First,
    /// The overlay's own dialog element.
    Dialog,
    /// Leave focus where it is (hover cards).
    None,
}

/// Focus handling of one open overlay: where it came from, moving in on open, and returning when
/// it closes (RC-OVERLAY-3).
pub(crate) struct Focus {
    id: Id,
}

impl Focus {
    pub(crate) fn new(id: Id) -> Self {
        Self {
            id: id.with("focus"),
        }
    }

    /// The focus handling whose state is kept under `id`.
    fn of(id: Id) -> Self {
        Self { id }
    }

    /// Records the opener the first pass the overlay shows: the widget the pointer clicked, or the
    /// one with focus. Called on every pass the overlay is open; one it misses closes the overlay
    /// (RC-OVERLAY-3.5).
    pub(crate) fn open(&self, ctx: &Context) -> bool {
        self.start(ctx, true)
    }

    /// [`Focus::open`] for a part of an open overlay, such as a tour's step: closing it returns
    /// focus nowhere, which is the overlay's to do.
    pub(crate) fn open_part(&self, ctx: &Context) -> bool {
        self.start(ctx, false)
    }

    fn start(&self, ctx: &Context, returns: bool) -> bool {
        let pass = ctx.cumulative_pass_nr();
        let state = memory::load::<FocusState>(ctx, self.id);
        if let Some(mut state) = state.filter(|state| state.seen + 1 >= pass) {
            state.seen = pass;
            state.inside = match ctx.memory(egui::Memory::focused) {
                Some(focused) => Some(focused).filter(|focused| {
                    ctx.read_response(*focused)
                        .is_some_and(|response| Some(response.layer_id) == state.layer)
                }),
                // egui took focus from its widget before the pass began.
                None if ctx.input(|input| input.key_pressed(Key::Escape)) => state.inside,
                None => None,
            };
            memory::store(ctx, self.id, state);
            return false;
        }
        let before = ctx.memory(egui::Memory::focused);
        let clicked = keeper::clicked(ctx);
        let by_pointer = (before.is_none() && clicked.is_some())
            || ctx.input(|input| {
                input.pointer.any_click() || input.pointer.any_pressed() || input.pointer.any_down()
            });
        let opener = clicked.or(before).filter(|_| returns);
        let state = FocusState {
            before,
            opener,
            neighbours: opener.map_or_else(Vec::new, |opener| keeper::neighbours(ctx, opener)),
            by_pointer,
            stage: 0,
            layer: None,
            inside: None,
            anchored: false,
            seen: pass,
        };
        memory::store(ctx, self.id, state);
        keeper::opened(ctx, self.id);
        true
    }

    /// Gives focus back to the overlay's widget that an Escape nobody took dropped it from: egui
    /// lets go of focus on every Escape, where a browser leaves it.
    pub(crate) fn keep_through_escape(&self, ctx: &Context) {
        let unused = ctx.input(|input| input.key_pressed(Key::Escape))
            && !egui::Popup::is_any_open(ctx)
            && ctx.memory(|memory| memory.focused().is_none());
        if unused
            && let Some(inside) =
                memory::load::<FocusState>(ctx, self.id).and_then(|state| state.inside)
        {
            ctx.memory_mut(|memory| memory.request_focus(inside));
        }
    }

    /// The overlay's own focus stop, which holds focus while the overlay opens.
    pub(crate) fn anchor_id(&self) -> Id {
        self.id.with("dialog")
    }

    /// The last pass the overlay showed in, while it is open.
    fn seen(&self, ctx: &Context) -> Option<u64> {
        memory::load::<FocusState>(ctx, self.id).map(|state| state.seen)
    }

    /// Notes that the overlay draws in `ui`, for one that draws no [`Focus::anchor`] itself.
    pub(crate) fn draws_in(&self, ui: &Ui) {
        ui.data_mut(|data| {
            if let Some(mut state) = data.get_temp::<FocusState>(self.id) {
                state.layer = Some(ui.layer_id());
                data.insert_temp(self.id, state);
            }
        });
    }

    /// Moves focus into the open overlay as on its opening, after something outside took it.
    pub(crate) fn move_in_again(&self, ctx: &Context) {
        if let Some(mut state) = memory::load::<FocusState>(ctx, self.id) {
            state.before = ctx.memory(egui::Memory::focused);
            state.by_pointer = true;
            state.stage = 1;
            memory::store(ctx, self.id, state);
            ctx.request_repaint();
        }
    }

    /// Whether focus has moved, into the overlay or elsewhere, since it opened.
    pub(crate) fn moved(&self, ctx: &Context) -> bool {
        let focused = ctx.memory(egui::Memory::focused);
        memory::load::<FocusState>(ctx, self.id)
            .is_some_and(|state| state.stage >= 2 || state.before != focused)
    }

    /// Names the layer `ui` draws on as the overlay's dialog node (see [`describe`]), and adds the
    /// overlay's own focus stop, of no size, at the current place in `ui`. Focus moves through it
    /// on open, so with [`InitialFocus::First`] the next stop (the body's first) takes it.
    pub(crate) fn anchor(&self, ui: &Ui, role: Role, label: &str, initial: InitialFocus) {
        let anchor_id = self.anchor_id();
        let state = memory::load::<FocusState>(ui.ctx(), self.id);
        // Focus moves on through the anchor: asked before the anchor registers, egui hands focus
        // to the next stop that registers after it.
        if let Some(state) = &state
            && state.stage == 2
            && ui.memory(|memory| memory.has_focus(anchor_id))
        {
            ui.memory_mut(|memory| memory.move_focus(FocusDirection::Next));
        }
        let rect = Rect::from_min_size(ui.cursor().min, Vec2::ZERO);
        // A stop only while the overlay opens and until focus has gone on from it, as an element
        // focused by program is in a page (RC-OVERLAY-3.2).
        let opening = initial != InitialFocus::None && state.as_ref().is_some_and(|s| s.stage < 3);
        let held = match ui.memory(egui::Memory::focused) {
            Some(focused) => focused == anchor_id,
            None => state.as_ref().is_some_and(|state| state.anchored),
        };
        let sense = if opening || held {
            Sense::FOCUSABLE
        } else {
            Sense::hover()
        };
        let response = ui.interact(rect, anchor_id, sense);
        widget_info(&response, &|| {
            WidgetInfo::labeled(Role::GenericContainer, true, label)
        });
        describe(ui, role, label);
        let Some(mut state) = state else {
            return;
        };
        state.layer = Some(ui.layer_id());
        state.anchored = held;
        match (initial, state.stage) {
            (InitialFocus::None, _) => {}
            // The first pass: blocking starts with the next pass, so ask for the anchor then.
            (_, 0) => {
                state.stage = 1;
                ui.ctx().request_repaint();
            }
            (_, 1) => {
                response.request_focus();
                state.stage = if initial == InitialFocus::First { 2 } else { 4 };
                ui.ctx().request_repaint();
            }
            (_, 2) => {
                state.stage = 3;
                ui.ctx().request_repaint();
            }
            (_, 3) => {
                // A pointer opened the overlay: no keyboard ring on the element focus landed on.
                if state.by_pointer
                    && let Some(focused) = ui.memory(egui::Memory::focused)
                {
                    ui.memory_mut(|memory| memory.request_focus(focused));
                }
                state.stage = 4;
            }
            _ => {}
        }
        memory::store(ui.ctx(), self.id, state);
    }

    /// Returns focus to the opener when the overlay has closed, if focus was still inside the
    /// overlay or nowhere, and forgets the opening (RC-OVERLAY-3.3).
    pub(crate) fn close(&self, ctx: &Context) {
        // From here on the click that will open it is remembered.
        keeper::install(ctx);
        // A closed overlay reads its state and finds none: no write lock while it stays closed.
        let state = memory::load::<FocusState>(ctx, self.id);
        let Some(state) = state else {
            return;
        };
        ctx.data_mut(|data| data.remove::<FocusState>(self.id));
        let focused = ctx.memory(egui::Memory::focused);
        let inside = match (focused, state.layer) {
            (None, _) => true,
            (Some(focused), Some(layer)) => ctx
                .read_response(focused)
                .is_none_or(|response| response.layer_id == layer),
            (Some(_), None) => false,
        };
        if inside && let Some(opener) = state.opener {
            keeper::give_back_near(ctx, opener, state.neighbours);
        }
    }
}

/// Notes at the end of a pass whether the widget keeping its own list or panel under `id` leaves
/// it open: [`left_open`] tells the next pass whether the widget was gone in between.
pub(crate) fn note_open(ctx: &Context, id: Id, open: bool) {
    if open {
        let pass = ctx.cumulative_pass_nr();
        memory::store(ctx, id.with("open-pass"), pass);
    }
}

/// Whether the list or panel kept open under `id` was left behind: its widget was not drawn in the
/// last pass, as its page changed, so it is closed (RC-OVERLAY-3.6).
pub(crate) fn left_open(ctx: &Context, id: Id) -> bool {
    memory::load::<u64>(ctx, id.with("open-pass"))
        .is_none_or(|seen| seen + 1 < ctx.cumulative_pass_nr())
}

/// Makes the node of the layer `ui` draws on, which holds everything the overlay draws, the dialog
/// assistive technology is told about: its `role`, its name and whether it is modal
/// (RC-OVERLAY-3.4).
pub(crate) fn describe(ui: &Ui, role: Role, label: &str) {
    let modal = keeper::is_modal(ui.ctx(), ui.layer_id());
    accesskit_node(ui.ctx(), ui.layer_id().id, &mut |node| {
        node.set_role(role);
        if !label.is_empty() {
            node.set_label(label);
        }
        if modal {
            node.set_modal();
        }
    });
}

/// Keeps keyboard focus inside `layer` and blocks the layers beneath it: Tab and Shift+Tab cycle
/// through its focus stops and pointer presses land on it (RC-OVERLAY-3.2).
pub(crate) fn trap_focus(ctx: &Context, layer: LayerId) {
    ctx.memory_mut(|memory| memory.set_modal_layer(layer));
    keeper::modal(ctx, layer);
}

/// A full-viewport layer of `order` for a blocking overlay: a backdrop painted with `scrim` that
/// takes presses outside the panel, and the content on top. Returns the content's result and
/// whether the backdrop was clicked.
#[expect(
    clippy::expect_used,
    reason = "blocking_layer_dyn calls the content closure exactly once"
)]
pub(crate) fn blocking_layer<R>(
    ctx: &Context,
    id: Id,
    order: Order,
    scrim: Color32,
    block: bool,
    content: impl FnOnce(&mut Ui, Rect) -> R,
) -> (InnerResponse<R>, bool) {
    let mut content = Some(content);
    let mut inner = None;
    let (response, clicked) = blocking_layer_dyn(ctx, id, order, scrim, block, &mut |ui, rect| {
        inner = content.take().map(|content| content(ui, rect));
    });
    let inner = inner.expect("an area always draws its content");
    (InnerResponse::new(inner, response), clicked)
}

/// [`blocking_layer`]'s body, compiled once.
fn blocking_layer_dyn(
    ctx: &Context,
    id: Id,
    order: Order,
    scrim: Color32,
    block: bool,
    content: &mut dyn FnMut(&mut Ui, Rect),
) -> (Response, bool) {
    let screen = ctx.content_rect();
    let area = Area::new(id)
        .order(order)
        .fixed_pos(screen.min)
        .constrain(false)
        .kind(egui::UiKind::Modal);
    let area_layer = area.layer();
    if block {
        trap_focus(ctx, area_layer);
    }
    let mut clicked = false;
    let inner = area.show(ctx, |ui| {
        ui.set_min_size(screen.size());
        if scrim != Color32::TRANSPARENT {
            ui.painter().rect_filled(screen, 0.0, scrim);
        }
        if block {
            let backdrop = ui.interact(screen, id.with("backdrop"), Sense::CLICK | Sense::DRAG);
            clicked = backdrop.clicked();
        }
        let mut child = ui.new_child(UiBuilder::new().max_rect(screen));
        content(&mut child, screen);
    });
    if block {
        raise_newest(ctx, area_layer);
    }
    (inner.response, clicked)
}

/// Lifts the newest overlay's layer `own` over an older overlay that lies on it. egui keeps the
/// order of two layers that come to the top in one pass: the dialog a press went to, and the
/// question or the list that opens over it again at that press (RC-OVERLAY-3.2).
fn raise_newest(ctx: &Context, own: LayerId) {
    // A dialog draws on a layer of its own id, a floating panel on the overlay's.
    let layers = |id: Id| [id, id.with("layer")].map(|id| LayerId::new(own.order, id));
    let others: Vec<LayerId> = ctx.data(|data| {
        let stack = data.get_temp::<Stack>(stack_id()).unwrap_or_default();
        let ids = || stack.entries.iter().map(|(id, _, _)| *id);
        if ids().any(|id| layers(id).contains(&own) && stack.is_top(id)) {
            ids()
                .flat_map(layers)
                .filter(|other| *other != own)
                .collect()
        } else {
            Vec::new()
        }
    });
    let covered = !others.is_empty()
        && ctx.memory(|memory| {
            memory
                .layer_ids()
                .skip_while(|layer| *layer != own)
                .any(|layer| others.contains(&layer))
        });
    if covered {
        ctx.move_to_top(own);
        ctx.request_repaint();
    }
}

/// Lifts the layer `menu` over the one that holds its trigger, which a press on the trigger brought
/// to the top in the pass the menu opened in ([`raise_newest`], RC-MENU-1.3).
pub(crate) fn keep_over(ctx: &Context, menu: LayerId, trigger: LayerId) {
    if menu == trigger || menu.order != trigger.order {
        return;
    }
    let under = over(ctx, trigger, menu);
    // A press lifts what it lands on, perhaps what holds the trigger: the menu goes up with it.
    if under || ctx.input(|input| input.pointer.any_pressed()) {
        ctx.move_to_top(menu);
    }
    if under {
        ctx.request_repaint();
    }
}

/// Reads the size an overlay drew at last pass.
pub(crate) fn remembered_size(ctx: &Context, id: Id) -> Option<Vec2> {
    memory::load::<Vec2>(ctx, id.with("size"))
}

/// Keeps the size an overlay drew at, for placing it next pass.
pub(crate) fn remember_size(ctx: &Context, id: Id, size: Vec2) {
    let old = remembered_size(ctx, id);
    memory::store(ctx, id.with("size"), size);
    if old.is_none_or(|old| (old - size).length() > 0.5) {
        ctx.request_repaint();
    }
}

/// A floating panel's options: what it is placed against and how it draws.
pub(crate) struct Float {
    /// The anchor on the screen: a widget's rectangle goes through
    /// [`on_screen`](crate::common::layer::on_screen) first.
    pub anchor: Option<Rect>,
    pub placement: Placement,
    pub offset: f32,
    pub cross_offset: f32,
    pub flip: bool,
    pub arrow: bool,
    pub max_width: f32,
    pub min_width: f32,
    pub frame: Frame,
}

/// What a panel keeps clear of the window's edge (React Aria's `containerPadding`).
const PADDING: f32 = 12.0;

impl Float {
    /// The panel's greatest height (RC-OVERLAY-1.5).
    fn room(&self, ctx: &Context) -> f32 {
        let room = ctx.content_rect().shrink(PADDING);
        self.anchor.map_or(room.height().max(0.0), |anchor| {
            height_room(anchor, self.placement.side, self.offset, room, self.flip)
        })
    }

    /// Where the panel goes this pass, from the size it drew at last pass: its rectangle, its
    /// resolved side (none without an anchor: centred on the screen) and whether the size was
    /// known (RC-OVERLAY-1.1).
    pub(crate) fn place(&self, ctx: &Context, id: Id) -> (Rect, Option<Side>, bool) {
        let screen = ctx.content_rect();
        let known = remembered_size(ctx, id);
        let extent = known.unwrap_or(vec2(self.max_width, 120.0));
        let (rect, side) = if let Some(anchor) = self.anchor {
            let (rect, side) = place(
                anchor,
                extent,
                self.placement,
                self.offset,
                self.cross_offset,
                screen,
                PADDING,
                self.flip,
            );
            (rect, Some(side))
        } else {
            let extent = extent.min(vec2(f32::INFINITY, self.room(ctx)));
            (Rect::from_center_size(screen.center(), extent), None)
        };
        // On whole pixels: from a fractional corner the drawn panel rounds to another size, which
        // moved an end-aligned or centred panel on every pass (RC-OVERLAY-1.1).
        let min = rect.min.round_to_pixels(ctx.pixels_per_point());
        (rect.translate(min - rect.min), side, known.is_some())
    }

    /// Draws the panel at `rect` inside `ui` (a layer of its own or a blocking layer), invisible
    /// on the pass its size is still unknown. Returns the content's result and the drawn
    /// rectangle.
    #[expect(
        clippy::expect_used,
        reason = "draw_dyn calls the content closure exactly once"
    )]
    pub(crate) fn draw<R>(
        self,
        ui: &mut Ui,
        id: Id,
        rect: Rect,
        side: Option<Side>,
        known: bool,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> (R, Rect) {
        let mut content = Some(content);
        let mut inner = None;
        let drawn = self.draw_dyn(ui, id, (rect, side, known), &mut |ui| {
            inner = content.take().map(|content| content(ui));
        });
        (inner.expect("a frame always draws its content"), drawn)
    }

    /// [`Float::draw`]'s body, compiled once. Returns the drawn rectangle.
    fn draw_dyn(
        self,
        ui: &mut Ui,
        id: Id,
        (rect, side, known): (Rect, Option<Side>, bool),
        content: &mut dyn FnMut(&mut Ui),
    ) -> Rect {
        let theme = Theme::of(ui);
        // The panel takes presses on its own background, so they never reach a backdrop.
        ui.interact(rect, id.with("panel"), Sense::CLICK | Sense::DRAG);
        let room = self.room(ui.ctx());
        let max = Rect::from_min_size(rect.min, vec2(self.max_width, room));
        // Content taller than the room scrolls. A list that scrolls by itself never gets there: it
        // takes the height left to it ([`height_left`]).
        let scrolls = remembered_size(ui.ctx(), id).is_some_and(|size| size.y > room + 0.5);
        let padding = self.frame.total_margin().sum();
        let mut child = ui.new_child(crate::common::column_in(max).id_salt(id.with("float")));
        if known {
            // `[data-entering] { animation: ref-fade var(--ref-duration-fast) ease-out }`: the
            // panel fades in from its first visible pass (RC-OVERLAY-1.3).
            child.multiply_opacity(fade(ui.ctx(), id));
        } else {
            child.set_invisible();
        }
        let min_width = self.min_width;
        // The content keeps its ids when it starts or stops to scroll: with new ones a widget
        // focused as the panel opened would lose the keyboard (RC-OVERLAY-1.5).
        let mut content = |ui: &mut Ui| {
            let builder = UiBuilder::new().scope_id(id.with("content"));
            ui.scope_builder(builder, |ui| content(ui));
        };
        let inner = self.frame.show(&mut child, |ui| {
            ui.set_min_width((min_width - padding.x).max(0.0));
            if !scrolls {
                content(ui);
                return None;
            }
            let scroll = egui::ScrollArea::vertical()
                .id_salt(id.with("scroll"))
                .max_height((room - padding.y).max(0.0))
                .show(ui, |ui| {
                    content(ui);
                    follow_focus(ui, id);
                });
            Some(scroll.content_size.y + padding.y)
        });
        let drawn = inner.response.rect;
        if known
            && self.arrow
            && let (Some(anchor), Some(side)) = (self.anchor, side)
        {
            paint_arrow(&child, drawn, anchor, side, &theme);
        }
        // Its height is what its content needs, so it stops scrolling once that fits again.
        let height = inner.inner.unwrap_or(drawn.height());
        let placed = self.place(ui.ctx(), id).0.min;
        remember_size(ui.ctx(), id, vec2(drawn.width(), height));
        // Grown or shrunk, a panel above its anchor or centred stands elsewhere: it is drawn there
        // before this frame shows (RC-OVERLAY-1.6).
        if known && (self.place(ui.ctx(), id).0.min - placed).length() > 0.5 {
            ui.ctx().request_discard("overlay size changed");
        }
        drawn
    }

    /// Shows the panel on a layer of its own of `order`, which blocks nothing. It joins the open
    /// overlays under `id`, so an overlay around its anchor leaves Escape to its owner
    /// (RC-OVERLAY-2.1). Returns the content's result, the drawn rectangle, the resolved side and
    /// the layer.
    pub(crate) fn show<R>(
        self,
        ctx: &Context,
        id: Id,
        order: Order,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> (R, Rect, Option<Side>, LayerId) {
        stack_touch(ctx, id);
        self.show_beside(ctx, id, order, content)
    }

    /// [`Float::show`] for a panel that stays while the reader works beside it, such as a toolbar
    /// over a selection: Escape belongs to what is around it.
    #[expect(
        clippy::expect_used,
        reason = "show_dyn calls the content closure exactly once"
    )]
    pub(crate) fn show_beside<R>(
        self,
        ctx: &Context,
        id: Id,
        order: Order,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> (R, Rect, Option<Side>, LayerId) {
        let mut content = Some(content);
        let mut inner = None;
        let (drawn, side, layer) = self.show_dyn(ctx, id, order, &mut |ui| {
            inner = content.take().map(|content| content(ui));
        });
        let inner = inner.expect("an area always draws its content");
        (inner, drawn, side, layer)
    }

    /// [`Float::show`]'s body, compiled once.
    fn show_dyn(
        self,
        ctx: &Context,
        id: Id,
        order: Order,
        content: &mut dyn FnMut(&mut Ui),
    ) -> (Rect, Option<Side>, LayerId) {
        let (rect, side, known) = self.place(ctx, id);
        let area = Area::new(id)
            .order(order)
            .fixed_pos(rect.min)
            .constrain(false);
        let layer = area.layer();
        let inner = area.show(ctx, |ui| {
            let local = Rect::from_min_size(ui.max_rect().min, rect.size());
            let drawn = self.draw_dyn(ui, id, (local, side, known), content);
            // The panel draws in a child that takes no room, so the area learns its size here:
            // egui finds the layer under the pointer by its areas' rectangles, and a scroll
            // area inside takes the wheel only on the top layer (RC-OVERLAY-1.4).
            ui.expand_to_include_rect(drawn);
            drawn
        });
        raise_newest(ctx, layer);
        (inner.inner, side, layer)
    }
}

/// Scrolls the element that just took keyboard focus into view inside a panel that scrolls.
fn follow_focus(ui: &Ui, id: Id) {
    let focused = ui.memory(egui::Memory::focused);
    let seen = id.with("scroll-focus");
    let last = memory::load::<Option<Id>>(ui.ctx(), seen).flatten();
    if focused == last {
        return;
    }
    memory::store(ui.ctx(), seen, focused);
    if let Some(focused) = focused
        && !crate::common::focused_in_place(ui.ctx(), focused)
        && let Some(response) = ui.ctx().read_response(focused)
        && response.layer_id == ui.layer_id()
        && response.rect.height() > 0.0
    {
        ui.scroll_to_rect(response.rect, None);
    }
}

/// What an [`abandoned`] popup knew of the keyboard in the pass before.
#[derive(Clone, Copy)]
struct Watched {
    pass: u64,
    focused: Option<Id>,
    /// Tab was pressed since focus last moved.
    tabbed: bool,
}

/// Whether the keyboard moved, since the pass before, to a widget that is neither one of `own`
/// nor on one of the popup's foreground `layers` (its own first). Focus that was elsewhere when
/// the popup opened has not left it. `by_tab` counts only a move made with Tab: a menu, whose
/// host may focus the row it opened on. Call it once in each pass the popup is open.
pub(crate) fn focus_moved_out(ctx: &Context, layers: &[Id], own: &[Id], by_tab: bool) -> bool {
    let Some(popup) = layers.first() else {
        return false;
    };
    let pass = ctx.cumulative_pass_nr();
    let key = popup.with("keyboard");
    let focused = ctx.memory(egui::Memory::focused);
    let before = memory::load::<Watched>(ctx, key).filter(|watched| watched.pass + 1 >= pass);
    let layer = focused.and_then(|focused| Some(ctx.read_response(focused)?.layer_id));
    let tabbed = ctx.input(|input| input.key_pressed(Key::Tab))
        || before.is_some_and(|watched| watched.tabbed);
    let moved = before.is_some_and(|watched| watched.focused != focused);
    // Focus asked for this pass is on a widget not drawn yet: look again next pass.
    let unknown = focused.is_some() && layer.is_none();
    let settled = moved && focused.is_some() && !unknown;
    ctx.data_mut(|data| {
        data.insert_temp(
            key,
            Watched {
                pass,
                focused: match before {
                    Some(watched) if unknown => watched.focused,
                    _ => focused,
                },
                tabbed: tabbed && !settled,
            },
        );
    });
    let inside = |layer: LayerId| layer.order == Order::Foreground && layers.contains(&layer.id);
    settled
        && (tabbed || !by_tab)
        && layer.is_some_and(|layer| !inside(layer))
        && focused.is_some_and(|focused| !own.contains(&focused))
}

/// Whether a press this pass landed on neither `layer` nor a layer over it, such as a list opened
/// inside.
pub(crate) fn pressed_beyond(ctx: &Context, layer: LayerId) -> bool {
    pressed_at(ctx).is_some_and(|pos| {
        ctx.layer_id_at(pos)
            .is_none_or(|at| at != layer && !over(ctx, at, layer))
    })
}

/// Whether `upper` lies above `lower` on the screen.
pub(crate) fn over(ctx: &Context, upper: LayerId, lower: LayerId) -> bool {
    let order: Vec<LayerId> = ctx.memory(|memory| memory.layer_ids().collect());
    let place = |layer| order.iter().position(|id| *id == layer);
    place(upper) > place(lower)
}

/// Whether the focus of a widget on `at` is within the panel on `layer`: a list opened inside may
/// hold it on its own layer above; a dialog that took it is outside.
pub(crate) fn within(ctx: &Context, at: LayerId, layer: LayerId) -> bool {
    at == layer || over(ctx, at, layer) && ctx.memory(egui::Memory::top_modal_layer) != Some(at)
}

/// Whether `trigger` is drawn wholly outside what its Ui shows, such as scrolled away.
pub(crate) fn out_of_sight(trigger: &Response) -> bool {
    trigger.rect.is_positive() && !trigger.interact_rect.is_positive()
}

/// Whether an open list or calendar of a field closes by itself (RC-OVERLAY-1.7): the keyboard
/// went to a widget that is neither `own` nor on the popup's `layers`, or `trigger` is out of
/// sight. The value says whether the keyboard was in the popup, so that it belongs on the
/// trigger now. Call it once in each pass the popup is open.
fn abandoned(trigger: &Response, layers: &[Id], own: &[Id]) -> Option<bool> {
    let ctx = &trigger.ctx;
    if focus_moved_out(ctx, layers, own, false) {
        ctx.request_repaint();
        return Some(false);
    }
    out_of_sight(trigger).then(|| {
        ctx.request_repaint();
        ctx.memory(egui::Memory::focused)
            .and_then(|focused| ctx.read_response(focused))
            .is_some_and(|response| layers.contains(&response.layer_id.id))
    })
}

/// Whether the open popup of a field was left (RC-OVERLAY-1.7): by a press that landed neither
/// in it (`inside`) nor on the `kept` parts of the field, on the layer of `trigger`, or because it
/// is [`abandoned`]. The value says whether the trigger takes the focus back.
pub(crate) fn left_popup(
    trigger: &Response,
    (inside, kept): (bool, &[Rect]),
    layers: &[Id],
    own: &[Id],
) -> Option<bool> {
    if !inside && pressed_on(&trigger.ctx, trigger.layer_id, kept) == Some(false) {
        return Some(false);
    }
    abandoned(trigger, layers, own)
}

/// The close button of a panel's header; returns whether it was clicked.
pub(crate) fn close_button(ui: &mut Ui, enabled: bool) -> bool {
    ui.add(
        crate::Button::icon(crate::Glyph::XMark, crate::strings::CLOSE)
            .variant(crate::Variant::Ghost)
            .size(rusty_theme::Size::Sm)
            .enabled(enabled),
    )
    .clicked()
}

/// Paints the panel's title row: strong text at `font_size`, an optional close button at the end.
/// Returns whether the close button was clicked.
pub(crate) fn title_row(ui: &mut Ui, title: &str, font_size: f32, close: bool) -> bool {
    let theme = Theme::of(ui);
    let mut clicked = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let font = theme.font(font_size, rusty_theme::Weight::Strong);
        let reserve = if close { 32.0 } else { 0.0 };
        ui.allocate_ui_with_layout(
            vec2((ui.available_width() - reserve).max(40.0), 0.0),
            egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true),
            |ui| {
                ui.add(crate::heading::Heading::new(title, 2).font(font));
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            clicked = close && close_button(ui, true);
        });
    });
    clicked
}

/// How far an opening overlay is through its fade in, 0 to 1 over `--ref-duration-fast`, easing
/// out (`[data-entering] { animation: ref-fade-in }`, RC-OVERLAY-1.3).
pub(crate) fn fade(ctx: &Context, id: Id) -> f32 {
    let theme = Theme::of_ctx(ctx);
    crate::motion::enter(
        ctx,
        id.with("fade"),
        theme.tokens.duration_fast,
        crate::motion::Ease::Out,
    )
}

/// Handed to an overlay's content so it can close this opening of the overlay (`close` in
/// ui-components).
#[derive(Debug, Default)]
pub struct Close {
    requested: bool,
}

impl Close {
    /// Closes the overlay at the end of this pass.
    pub fn close(&mut self) {
        self.requested = true;
    }

    /// Whether the content asked to close.
    pub fn is_requested(&self) -> bool {
        self.requested
    }
}

/// Why an overlay closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseReason {
    /// Escape.
    Escape,
    /// A press outside it.
    Outside,
    /// Its close button, Cancel or a dismiss button.
    CloseButton,
    /// Its content called [`Close::close`] or ran an action that closes it.
    Content,
    /// Focus left it (non-modal popovers), or its trigger toggled it.
    Trigger,
}
