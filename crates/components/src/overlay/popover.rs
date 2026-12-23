//! Popover (`specs/POPOVER.md`).

use crate::common::access::accesskit_node;
use crate::common::layer::in_layer;
use crate::strings;
use egui::{Color32, Context, Id, Margin, Order, Rect, Response, Ui, accesskit::Role};
use rusty_theme::Theme;

use super::{
    Close, CloseReason, Float, Focus, InitialFocus, Placement, Side, blocking_layer, panel_frame,
    stack_touch, take_escape, title_row,
};

/// `POPOVER_OFFSET`: the gap between the trigger and the panel.
pub const POPOVER_OFFSET: f32 = 8.0;
/// `POPOVER_ARROW_OFFSET`: the gap with an arrow, whose tip then meets the trigger.
pub const POPOVER_ARROW_OFFSET: f32 = 7.0;

/// What a popover reports.
#[derive(Debug)]
pub struct PopoverResponse<R> {
    /// Whether it is open after this pass.
    pub open: bool,
    /// Why it closed this pass, if it did (`onOpenChange(false)`).
    pub closed: Option<CloseReason>,
    /// Whether it opened this pass.
    pub opened: bool,
    /// The side it opened on (`data-placement`), while open.
    pub placement: Option<Side>,
    /// What the content returned, while open.
    pub inner: Option<R>,
}

/// A dialog that floats against its trigger: an optional title and close button, then the
/// content (RC-POPOVER-1).
#[must_use = "show it with `.show(&trigger, |ui, close| …)`"]
pub struct Popover {
    id: Id,
    title: Option<String>,
    label: Option<String>,
    close_button: bool,
    placement: Placement,
    offset: Option<f32>,
    cross_offset: f32,
    flip: bool,
    arrow: bool,
    non_modal: bool,
    escape_dismiss: bool,
    match_trigger_width: bool,
    flush: bool,
    initial_focus: InitialFocus,
}

impl Popover {
    /// A popover keyed by `id_salt`.
    pub fn new(id_salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        Self {
            id: Id::unique(id_salt),
            title: None,
            label: None,
            close_button: false,
            placement: Placement::BOTTOM,
            offset: None,
            cross_offset: 0.0,
            flip: true,
            arrow: false,
            non_modal: false,
            escape_dismiss: true,
            match_trigger_width: false,
            flush: false,
            initial_focus: InitialFocus::Dialog,
        }
    }

    /// The title: the dialog's heading, which names it (RC-POPOVER-3.1).
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Names a popover without a title (`aria-label`).
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Adds a close button at the end of the header (RC-POPOVER-3.2).
    pub fn show_close_button(mut self, show: bool) -> Self {
        self.close_button = show;
        self
    }

    /// The side and alignment against the trigger (RC-POPOVER-1.3).
    pub fn placement(mut self, placement: Placement) -> Self {
        self.placement = placement;
        self
    }

    /// The distance from the trigger.
    pub fn offset(mut self, offset: f32) -> Self {
        self.offset = Some(offset).filter(|offset| offset.is_finite());
        self
    }

    /// The shift along the side.
    pub fn cross_offset(mut self, offset: f32) -> Self {
        self.cross_offset = if offset.is_finite() { offset } else { 0.0 };
        self
    }

    /// Whether it flips to the opposite side when it does not fit (on by default).
    pub fn should_flip(mut self, flip: bool) -> Self {
        self.flip = flip;
        self
    }

    /// Draws an arrow pointing at the trigger (RC-POPOVER-1.4).
    pub fn show_arrow(mut self, arrow: bool) -> Self {
        self.arrow = arrow;
        self
    }

    /// Leaves the page usable: no focus trap, outside presses go through, and it closes when focus
    /// leaves both it and its trigger (RC-POPOVER-2.3).
    pub fn non_modal(mut self, non_modal: bool) -> Self {
        self.non_modal = non_modal;
        self
    }

    /// Ignores Escape (`isEscapeDismissDisabled`).
    pub fn escape_dismiss_disabled(mut self, disabled: bool) -> Self {
        self.escape_dismiss = !disabled;
        self
    }

    /// Makes the panel as wide as its trigger (RC-POPOVER-1.6).
    pub fn match_trigger_width(mut self, matched: bool) -> Self {
        self.match_trigger_width = matched;
        self
    }

    /// Lays the content against the panel's border, without the body's padding, for content
    /// that lays out its own margins, such as a picker (RC-POPOVER-1.7).
    pub fn flush(mut self, flush: bool) -> Self {
        self.flush = flush;
        self
    }

    /// Where focus goes when it opens: the panel itself by default, or its first focusable
    /// element with [`InitialFocus::First`] (RC-POPOVER-2.4).
    pub fn initial_focus(mut self, initial: InitialFocus) -> Self {
        self.initial_focus = initial;
        self
    }

    /// Shows the popover against `trigger` (`PopoverTrigger`): a click on the trigger opens it, a
    /// second closes it, and its open state lives in egui's memory.
    pub fn show<R>(
        self,
        trigger: &Response,
        content: impl FnOnce(&mut Ui, &mut Close) -> R,
    ) -> PopoverResponse<R> {
        let state = trigger.id.with(self.id).with("open");
        let ctx = trigger.ctx.clone();
        let pass = ctx.cumulative_pass_nr();
        let kept = ctx.data(|data| data.get_temp::<(bool, u64)>(state));
        // A trigger that went away with its page took its popover along (RC-POPOVER-1.8).
        let mut open = kept.is_some_and(|(open, seen)| open && seen + 1 >= pass);
        let response = self.show_open(&ctx, &mut open, Some(trigger), trigger.rect, content);
        ctx.data_mut(|data| data.insert_temp(state, (open, pass)));
        response
    }

    /// Shows the popover while `open`, against `anchor` (a controlled popover with a custom
    /// anchor, RC-POPOVER-1.2); `trigger`, when given, toggles it.
    pub fn show_open<R>(
        self,
        ctx: &Context,
        open: &mut bool,
        trigger: Option<&Response>,
        anchor: Rect,
        content: impl FnOnce(&mut Ui, &mut Close) -> R,
    ) -> PopoverResponse<R> {
        let mut content = Some(content);
        let mut inner = None;
        let shown = self.show_open_dyn(ctx, open, trigger, anchor, &mut |ui, close| {
            inner = content.take().map(|content| content(ui, close));
        });
        PopoverResponse {
            open: shown.open,
            closed: shown.closed,
            opened: shown.opened,
            placement: shown.placement,
            inner: shown.inner.and(inner),
        }
    }

    /// [`Popover::show_open`]'s body, compiled once.
    fn show_open_dyn(
        self,
        ctx: &Context,
        open: &mut bool,
        trigger: Option<&Response>,
        anchor: Rect,
        content: &mut dyn FnMut(&mut Ui, &mut Close),
    ) -> PopoverResponse<()> {
        let id = trigger.map_or(self.id, |trigger| trigger.id.with(self.id));
        let focus = Focus::new(id);
        let mut opened = false;
        // The trigger says that it opens a dialog and whether that is open (RC-POPOVER-1.9).
        if let Some(trigger) = trigger {
            let expanded = *open;
            accesskit_node(ctx, trigger.id, &mut |node| {
                node.set_expanded(expanded);
                node.set_has_popup(egui::accesskit::HasPopup::Dialog);
            });
        }
        // The popover of a trigger that was disabled, by itself or by the region around it, goes
        // with it (RC-POPOVER-2.5).
        if *open && trigger.is_some_and(|trigger| !trigger.enabled()) {
            *open = false;
            focus.close(ctx);
            return closed(Some(CloseReason::Trigger));
        }
        if let Some(trigger) = trigger
            && trigger.clicked()
        {
            // A modal popover's backdrop takes the second press, so a click here opens it;
            // a non-modal one toggles.
            if *open {
                *open = false;
                focus.close(ctx);
                return closed(Some(CloseReason::Trigger));
            }
            *open = true;
        }
        if !*open {
            focus.close(ctx);
            return closed(None);
        }
        if focus.open(ctx) {
            opened = true;
        }
        stack_touch(ctx, id);
        let theme = Theme::of_ctx(ctx);
        let arrow = self.arrow;
        let float = Float {
            anchor: Some(anchor),
            placement: self.placement,
            offset: self.offset.unwrap_or(if arrow {
                POPOVER_ARROW_OFFSET
            } else {
                POPOVER_OFFSET
            }),
            cross_offset: self.cross_offset,
            flip: self.flip,
            arrow,
            // `.ui-popover`: at most 320 px wide.
            max_width: if self.match_trigger_width {
                anchor.width()
            } else {
                320.0
            },
            min_width: if self.match_trigger_width {
                anchor.width()
            } else {
                0.0
            },
            frame: panel_frame(&theme, Margin::ZERO),
        };
        let mut close = Close::default();
        let mut close_clicked = false;
        let name = self
            .title
            .clone()
            .or_else(|| self.label.clone())
            .unwrap_or_default();
        let title = self.title.clone();
        let close_button = self.close_button;
        let flush = self.flush;
        let initial_focus = self.initial_focus;
        let body_width_id = id.with("body-width");
        let body_width = ctx.data(|data| data.get_temp::<f32>(body_width_id));
        let mut body = |ui: &mut Ui, close: &mut Close, close_clicked: &mut bool| {
            focus.anchor(ui, Role::Dialog, &name, initial_focus);
            if title.is_some() || close_button {
                // `.ui-popover__header`: padding 10px 12px 0.
                egui::Frame::new()
                    .inner_margin(Margin {
                        left: 12,
                        right: 12,
                        top: 10,
                        bottom: 0,
                    })
                    .show(ui, |ui| {
                        // The header spans the body's width, like the panel's flex row, and no
                        // more: the panel fits its content.
                        if let Some(width) = body_width {
                            let title_width = title.as_deref().map_or(0.0, |title| {
                                crate::common::galley(
                                    ui,
                                    title,
                                    theme.font(theme.tokens.font_size, rusty_theme::Weight::Strong),
                                )
                                .size()
                                .x
                            });
                            ui.set_max_width((width - 24.0).max(title_width + 40.0));
                        }
                        *close_clicked = title_row(
                            ui,
                            title.as_deref().unwrap_or(""),
                            theme.tokens.font_size,
                            close_button.then_some((strings::CLOSE, true)),
                            None,
                        );
                    });
            }
            let top = if title.is_some() || close_button {
                8
            } else {
                12
            };
            // `.ui-popover__body`: padding 8px 12px 12px (12 px on top without a header).
            let inner = egui::Frame::new()
                .inner_margin(if flush {
                    Margin::ZERO
                } else {
                    Margin {
                        left: 12,
                        right: 12,
                        top,
                        bottom: 12,
                    }
                })
                .show(ui, |ui| content(ui, close));
            ui.data_mut(|data| data.insert_temp(body_width_id, inner.response.rect.width()));
        };
        let (side, layer, outside) = if self.non_modal {
            let ((), _, side, layer) = float.show(ctx, id, Order::Foreground, |ui| {
                body(ui, &mut close, &mut close_clicked);
            });
            (side, layer, false)
        } else {
            let (rect, side, known) = float.place(ctx, id);
            let (layer_response, outside) = blocking_layer(
                ctx,
                id.with("layer"),
                Order::Foreground,
                Color32::TRANSPARENT,
                true,
                |ui, _| {
                    float.draw(ui, id, rect, side, known, |ui| {
                        body(ui, &mut close, &mut close_clicked);
                    });
                },
            );
            (side, layer_response.response.layer_id, outside)
        };
        let mut reason = None;
        if close.is_requested() {
            reason = Some(CloseReason::Content);
        } else if close_clicked {
            reason = Some(CloseReason::CloseButton);
        } else if self.escape_dismiss && take_escape(ctx, id) {
            reason = Some(CloseReason::Escape);
        } else if outside {
            reason = Some(CloseReason::Outside);
        } else if self.non_modal && !opened {
            // Until focus has moved in it is still where it was before the opening.
            if focus.moved(ctx) && focus_left(ctx, layer, trigger)
                || trigger.is_some_and(super::out_of_sight)
            {
                reason = Some(CloseReason::Trigger);
            } else if pressed_outside(ctx, layer, trigger) {
                reason = Some(CloseReason::Outside);
            }
        }
        if let Some(reason) = reason {
            *open = false;
            focus.close(ctx);
            ctx.request_repaint();
            return PopoverResponse {
                open: false,
                closed: Some(reason),
                opened,
                placement: None,
                inner: Some(()),
            };
        }
        PopoverResponse {
            open: true,
            closed: None,
            opened,
            placement: side,
            inner: Some(()),
        }
    }
}

fn closed<R>(reason: Option<CloseReason>) -> PopoverResponse<R> {
    PopoverResponse {
        open: false,
        closed: reason,
        opened: false,
        placement: None,
        inner: None,
    }
}

/// Whether a press this pass landed on neither the popover, a layer over it (a list opened inside)
/// nor its trigger. The page keeps the press: in the browser it moves focus out, which closes the
/// popover, while in egui a press focuses little but text fields (RC-POPOVER-2.3).
fn pressed_outside(ctx: &Context, layer: egui::LayerId, trigger: Option<&Response>) -> bool {
    let Some(pos) = ctx.input(|input| {
        input
            .pointer
            .any_pressed()
            .then(|| input.pointer.interact_pos())
            .flatten()
    }) else {
        return false;
    };
    if trigger.is_some_and(|trigger| {
        trigger
            .interact_rect
            .contains(in_layer(ctx, trigger.layer_id, pos))
    }) {
        return false;
    }
    ctx.layer_id_at(pos)
        .is_none_or(|at| at != layer && !over(ctx, at, layer))
}

/// Whether `upper` lies above `lower` on the screen.
fn over(ctx: &Context, upper: egui::LayerId, lower: egui::LayerId) -> bool {
    let order: Vec<egui::LayerId> = ctx.memory(|memory| memory.layer_ids().collect());
    let place = |layer| order.iter().position(|id| *id == layer);
    place(upper) > place(lower)
}

/// Whether keyboard focus is on a widget outside the popover's layer and its trigger.
fn focus_left(ctx: &Context, layer: egui::LayerId, trigger: Option<&Response>) -> bool {
    let Some(focused) = ctx.memory(egui::Memory::focused) else {
        return false;
    };
    if trigger.is_some_and(|trigger| trigger.id == focused) {
        return false;
    }
    // A list opened inside may hold focus on its own layer above; a dialog that took it is outside.
    ctx.read_response(focused).is_some_and(|response| {
        let at = response.layer_id;
        at != layer
            && (!over(ctx, at, layer) || ctx.memory(egui::Memory::top_modal_layer) == Some(at))
    })
}
