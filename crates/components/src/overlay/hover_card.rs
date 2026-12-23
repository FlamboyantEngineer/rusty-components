//! Hover card (`specs/HOVER-CARD.md`).

use crate::common::access::accesskit_node;
use std::time::Duration;

use egui::{Id, Margin, Order, Rect, Response, Ui, accesskit::Role};
use rusty_theme::Theme;

use super::{Float, Focus, InitialFocus, Placement, Side, panel_frame, stack_touch, take_escape};
use crate::common::focus_visible;

/// The default opening delay, in milliseconds.
pub const HOVER_CARD_DELAY: u64 = 600;
/// The default closing delay, in milliseconds.
pub const HOVER_CARD_CLOSE_DELAY: u64 = 200;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    Closed,
    Opening(f64),
    Open,
    Closing(f64),
    /// Closed by Escape: stays closed until the pointer and focus leave the trigger.
    Dismissed,
}

/// The cards' shared state: the open one, and until when a neighbour opens without the delay.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Shared {
    current: Option<Id>,
    warm_until: f64,
}

fn shared_id() -> Id {
    Id::unique("rusty-components/hover-card")
}

/// What a hover card reports.
#[derive(Debug)]
pub struct HoverCardResponse<R> {
    /// Whether the card shows after this pass.
    pub open: bool,
    /// Whether it opened or closed this pass (`onOpenChange`).
    pub changed: bool,
    /// The side it opened on, while open.
    pub placement: Option<Side>,
    /// What the content returned, while open.
    pub inner: Option<R>,
}

/// Extra content about a trigger, shown while the pointer rests on it or keyboard focus reaches
/// it; the reader may move into it (RC-HOVER-CARD-1).
#[must_use = "show it with `.show(&trigger, |ui| …)`"]
pub struct HoverCard {
    id: Id,
    delay: u64,
    close_delay: u64,
    placement: Placement,
    offset: f32,
    arrow: bool,
    enabled: bool,
    held: bool,
    label: Option<String>,
}

impl HoverCard {
    /// A hover card keyed by `id_salt` within its trigger.
    pub fn new(id_salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        Self {
            id: Id::unique(id_salt),
            delay: HOVER_CARD_DELAY,
            close_delay: HOVER_CARD_CLOSE_DELAY,
            placement: Placement::BOTTOM,
            offset: super::popover::POPOVER_OFFSET,
            arrow: false,
            enabled: true,
            held: false,
            label: None,
        }
    }

    /// Keeps the card open, without the delay, whatever the pointer does, as a press on a trigger
    /// with nothing else to do holds it (ui-components' controlled `isOpen`); Escape still closes
    /// it, which the response's `open` reports (RC-HOVER-CARD-1.5).
    pub fn held(mut self, held: bool) -> Self {
        self.held = held;
        self
    }

    /// Milliseconds the pointer rests or focus stays before the card opens (600 by default).
    pub fn delay(mut self, delay: u64) -> Self {
        self.delay = delay;
        self
    }

    /// Milliseconds after the pointer and focus left before it closes (200 by default).
    pub fn close_delay(mut self, delay: u64) -> Self {
        self.close_delay = delay;
        self
    }

    /// The side and alignment against the trigger (RC-HOVER-CARD-2.2).
    pub fn placement(mut self, placement: Placement) -> Self {
        self.placement = placement;
        self
    }

    /// The distance from the trigger.
    pub fn offset(mut self, offset: f32) -> Self {
        self.offset = offset;
        self
    }

    /// Draws an arrow pointing at the trigger.
    pub fn show_arrow(mut self, arrow: bool) -> Self {
        self.arrow = arrow;
        if arrow {
            self.offset = super::popover::POPOVER_ARROW_OFFSET;
        }
        self
    }

    /// `false` opens nothing and closes an open card (`isDisabled`).
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Names the card (`aria-label`).
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Shows the card against `trigger` while it is open; `content` draws the card's content.
    pub fn show<R>(
        self,
        trigger: &Response,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> HoverCardResponse<R> {
        let mut content = Some(content);
        let mut inner = None;
        let shown = self.show_dyn(trigger, &mut |ui| {
            inner = content.take().map(|content| content(ui));
        });
        HoverCardResponse {
            open: shown.open,
            changed: shown.changed,
            placement: shown.placement,
            inner: shown.inner.and(inner),
        }
    }

    /// [`HoverCard::show`]'s body, compiled once.
    fn show_dyn(
        self,
        trigger: &Response,
        content: &mut dyn FnMut(&mut Ui),
    ) -> HoverCardResponse<()> {
        let ctx = trigger.ctx.clone();
        let id = trigger.id.with(self.id);
        let phase_id = id.with("phase");
        let card_rect_id = id.with("card-rect");
        let now = ctx.input(|input| input.time);
        // An open card goes with its trigger (RC-HOVER-CARD-1.6).
        let drawn = |card: Id| Focus::new(card).seen(&ctx).is_some();
        let mut phase = ctx
            .data(|data| data.get_temp::<Phase>(phase_id))
            .filter(|phase| !matches!(phase, Phase::Open | Phase::Closing(_)) || drawn(id))
            .unwrap_or(Phase::Closed);
        let mut shared = ctx
            .data(|data| data.get_temp::<Shared>(shared_id()))
            .unwrap_or_default();
        shared.current = shared.current.filter(|card| drawn(*card));
        let was_open = matches!(phase, Phase::Open | Phase::Closing(_));
        let card_rect = ctx.data(|data| data.get_temp::<Rect>(card_rect_id));
        let pointer = ctx.pointer_hover_pos();
        let on_card = was_open
            && pointer
                .zip(card_rect)
                .is_some_and(|(pos, rect)| rect.contains(pos));
        let on_trigger = trigger.hovered() || focus_visible(trigger);
        let focus_in_card = was_open
            && ctx.memory(egui::Memory::focused).is_some_and(|focused| {
                ctx.read_response(focused)
                    .is_some_and(|response| response.layer_id.id == id.with("card"))
            });
        let interested = on_trigger || on_card || focus_in_card || self.held;
        let delay = self.delay as f64 / 1000.0;
        let close_delay = self.close_delay as f64 / 1000.0;
        // Another card opened since: this one gives way, as one card is open at a time.
        if was_open && shared.current.is_some_and(|current| current != id) {
            phase = Phase::Closed;
        }
        phase = match phase {
            _ if !self.enabled => Phase::Closed,
            Phase::Closed | Phase::Opening(_) | Phase::Closing(_) if self.held => Phase::Open,
            Phase::Dismissed if on_trigger => Phase::Dismissed,
            Phase::Dismissed => Phase::Closed,
            // Another card is open, or one closed moments ago: this one shows at once
            // (RC-HOVER-CARD-1.2).
            Phase::Opening(_) if on_trigger && shared.current.is_some_and(|other| other != id) => {
                Phase::Open
            }
            Phase::Closed if on_trigger => {
                if now < shared.warm_until || shared.current.is_some_and(|other| other != id) {
                    Phase::Open
                } else {
                    Phase::Opening(now)
                }
            }
            Phase::Opening(_) if !on_trigger => Phase::Closed,
            Phase::Opening(at) if now - at >= delay => Phase::Open,
            Phase::Open if !interested => Phase::Closing(now),
            Phase::Closing(_) if interested => Phase::Open,
            Phase::Closing(at) if now - at >= close_delay => Phase::Closed,
            other @ (Phase::Closed | Phase::Opening(_) | Phase::Open | Phase::Closing(_)) => other,
        };
        match phase {
            Phase::Opening(at) => ctx.request_repaint_after(secs(at + delay - now)),
            Phase::Closing(at) => ctx.request_repaint_after(secs(at + close_delay - now)),
            Phase::Closed | Phase::Open | Phase::Dismissed => {}
        }
        let mut open = matches!(phase, Phase::Open | Phase::Closing(_));
        if open {
            shared.current = Some(id);
            stack_touch(&ctx, id.with("card"));
        }
        let theme = Theme::of_ctx(&ctx);
        let mut inner = None;
        let mut placement = None;
        if open {
            let focus = Focus::new(id);
            focus.open(&ctx);
            let label = self.label.clone().unwrap_or_default();
            let float = Float {
                anchor: Some(crate::common::layer::on_screen(
                    &ctx,
                    trigger.layer_id,
                    trigger.rect,
                )),
                placement: self.placement,
                offset: self.offset,
                cross_offset: 0.0,
                flip: true,
                arrow: self.arrow,
                // `.ui-hover-card`: at most 300 px wide, padding 12px.
                max_width: 300.0,
                min_width: 0.0,
                frame: panel_frame(&theme, Margin::same(12)),
            };
            let ((), rect, side, _) = float.show(&ctx, id.with("card"), Order::Foreground, |ui| {
                focus.anchor(ui, Role::Dialog, &label, InitialFocus::None);
                content(ui);
            });
            ctx.data_mut(|data| data.insert_temp(card_rect_id, rect));
            inner = Some(());
            placement = side;
            if take_escape(&ctx, id.with("card")) {
                phase = Phase::Dismissed;
                open = false;
                // Escape from inside the card returns focus to the trigger.
                if focus_in_card {
                    trigger.request_focus();
                }
            }
        }
        if was_open && !open {
            shared.warm_until = now + (self.close_delay.max(500) as f64 / 1000.0);
            if shared.current == Some(id) {
                shared.current = None;
            }
            Focus::new(id).close(&ctx);
            ctx.data_mut(|data| data.remove::<Rect>(card_rect_id));
        }
        if open {
            accesskit_node(&ctx, trigger.id, &mut |node| {
                node.set_expanded(true);
            });
        }
        // At rest (closed, nothing changing) the card writes nothing.
        crate::common::memory::store_if_changed(&ctx, phase_id, phase);
        crate::common::memory::store_if_changed(&ctx, shared_id(), shared);
        HoverCardResponse {
            open,
            changed: open != was_open,
            placement,
            inner,
        }
    }
}

fn secs(seconds: f64) -> Duration {
    Duration::from_secs_f64(seconds.max(0.0))
}
