//! Hover card (`specs/HOVER-CARD.md`).

use crate::common::memory;
use crate::common::{access::accesskit_node, setters};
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
    /// Closed by Escape or by another card: stays closed until the pointer and focus leave the
    /// trigger, or it is held anew, having been let go since if it was `held`.
    Dismissed {
        held: bool,
    },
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
    offset: Option<f32>,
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
            offset: None,
            arrow: false,
            enabled: true,
            held: false,
            label: None,
        }
    }

    setters! {
        /// Keeps the card open, without the delay, whatever the pointer does, as a press on a trigger
        /// with nothing else to do holds it (ui-components' controlled `isOpen`); Escape still closes
        /// it, which the response's `open` reports (RC-HOVER-CARD-1.5).
        held(held: bool) = held;
        /// Milliseconds the pointer rests or focus stays before the card opens (600 by default).
        delay(delay: u64) = delay;
        /// Milliseconds after the pointer and focus left before it closes (200 by default).
        close_delay(delay: u64) = delay;
        /// The side and alignment against the trigger (RC-HOVER-CARD-2.2).
        placement(placement: Placement) = placement;
        /// Draws an arrow pointing at the trigger.
        show_arrow(arrow: bool) => arrow = arrow;
    }

    /// The distance from the trigger.
    pub fn offset(mut self, offset: f32) -> Self {
        self.offset = Some(offset).filter(|offset| offset.is_finite());
        self
    }

    setters! {
        /// `false` opens nothing and closes an open card (`isDisabled`).
        enabled(enabled: bool) = enabled;
        /// Names the card (`aria-label`).
        label(label: impl Into<String>) = Some(label.into());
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

    /// The phase that follows `phase` at `now`: `interested` while anything keeps the card open,
    /// `neighbour` while another card is open.
    fn next_phase(
        &self,
        phase: Phase,
        on_trigger: bool,
        interested: bool,
        neighbour: bool,
        now: f64,
        warm_until: f64,
    ) -> Phase {
        let delay = self.delay as f64 / 1000.0;
        let close_delay = self.close_delay as f64 / 1000.0;
        match phase {
            _ if !self.enabled => Phase::Closed,
            Phase::Dismissed { held: true } if self.held => phase,
            Phase::Closed
            | Phase::Opening(_)
            | Phase::Closing(_)
            | Phase::Dismissed { held: false }
                if self.held =>
            {
                Phase::Open
            }
            Phase::Dismissed { .. } if on_trigger => Phase::Dismissed { held: false },
            Phase::Dismissed { .. } => Phase::Closed,
            // Another card is open, or one closed moments ago: this one shows at once
            // (RC-HOVER-CARD-1.2).
            Phase::Opening(_) if on_trigger && neighbour => Phase::Open,
            Phase::Closed if on_trigger => {
                if now < warm_until || neighbour {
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
        let mut phase = memory::load::<Phase>(&ctx, phase_id)
            .filter(|phase| !matches!(phase, Phase::Open | Phase::Closing(_)) || drawn(id))
            .unwrap_or(Phase::Closed);
        let mut shared = memory::load::<Shared>(&ctx, shared_id()).unwrap_or_default();
        shared.current = shared.current.filter(|card| drawn(*card));
        let was_open = matches!(phase, Phase::Open | Phase::Closing(_));
        let card_rect = memory::load::<Rect>(&ctx, card_rect_id);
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
            phase = Phase::Dismissed { held: self.held };
        }
        let neighbour = shared.current.is_some_and(|other| other != id);
        phase = self.next_phase(
            phase,
            on_trigger,
            interested,
            neighbour,
            now,
            shared.warm_until,
        );
        match phase {
            Phase::Opening(at) => ctx.request_repaint_after(secs(at + delay - now)),
            Phase::Closing(at) => ctx.request_repaint_after(secs(at + close_delay - now)),
            Phase::Closed | Phase::Open | Phase::Dismissed { .. } => {}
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
                offset: self.offset.unwrap_or(if self.arrow {
                    super::popover::POPOVER_ARROW_OFFSET
                } else {
                    super::popover::POPOVER_OFFSET
                }),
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
            memory::store(&ctx, card_rect_id, rect);
            inner = Some(());
            placement = side;
            if take_escape(&ctx, id.with("card")) {
                phase = Phase::Dismissed { held: self.held };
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
