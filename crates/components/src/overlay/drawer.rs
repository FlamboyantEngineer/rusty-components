//! Drawer (`specs/DRAWER.md`).

use crate::common::access::widget_info;
use crate::strings;
use egui::{
    Context, CornerRadius, Id, Margin, Order, Rect, ScrollArea, Sense, Stroke, Ui, UiBuilder,
    accesskit::Role, pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use super::{
    Close, CloseReason, Edge, Focus, InitialFocus, blocking_layer, stack_touch, take_escape,
};
use crate::{Button, Glyph, Variant};

/// A drawer's size beside its edge (`data-size`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DrawerSize {
    /// 320 px wide, or 30% of the viewport high.
    Sm,
    /// 400 px wide, or 50% high: the default.
    #[default]
    Md,
    /// 560 px wide, or 80% high.
    Lg,
}

impl DrawerSize {
    /// Every size.
    pub const ALL: [Self; 3] = [Self::Sm, Self::Md, Self::Lg];

    /// The size's name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Sm => "sm",
            Self::Md => "md",
            Self::Lg => "lg",
        }
    }
}

/// What a drawer reports.
#[derive(Debug)]
pub struct DrawerResponse<R> {
    /// Why it closed this pass, if it did (`onOpenChange(false)`).
    pub closed: Option<CloseReason>,
    /// What the content returned, while drawn.
    pub inner: Option<R>,
}

type Slot<'a> = Box<dyn FnOnce(&mut Ui, &mut Close) + 'a>;

/// A panel that slides in from a viewport edge over a page it blocks: a title, an optional close
/// button, a body and a footer (RC-DRAWER-1).
#[must_use = "show it with `.show(ctx, &mut open, |ui, close| …)`"]
pub struct Drawer<'a> {
    id: Id,
    title: Option<String>,
    side: Edge,
    size: DrawerSize,
    close_button: bool,
    footer: Option<Slot<'a>>,
    dismiss: bool,
    escape_dismiss: bool,
    outside_dismiss: bool,
}

impl<'a> Drawer<'a> {
    /// A drawer keyed by `id_salt`.
    pub fn new(id_salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        Self {
            id: Id::unique(id_salt),
            title: None,
            side: Edge::End,
            size: DrawerSize::Md,
            close_button: false,
            footer: None,
            dismiss: true,
            escape_dismiss: true,
            outside_dismiss: true,
        }
    }

    /// The title: a heading that names the drawer (RC-DRAWER-4.1).
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// The edge it rests against and slides in from (RC-DRAWER-1.2).
    pub fn side(mut self, side: Edge) -> Self {
        self.side = side;
        self
    }

    /// Its width beside a side edge or its height against the top or bottom (RC-DRAWER-1.3).
    pub fn size(mut self, size: DrawerSize) -> Self {
        self.size = size;
        self
    }

    /// Adds a close button at the end of the header.
    pub fn show_close_button(mut self, show: bool) -> Self {
        self.close_button = show;
        self
    }

    /// The footer, after the body (RC-DRAWER-4.2).
    pub fn footer(mut self, footer: impl FnOnce(&mut Ui, &mut Close) + 'a) -> Self {
        self.footer = Some(Box::new(footer));
        self
    }

    /// Refuses Escape, outside presses and swiping, and disables the close button; the content
    /// can still close it (RC-DRAWER-2.4).
    pub fn dismiss_disabled(mut self, disabled: bool) -> Self {
        self.dismiss = !disabled;
        self
    }

    /// Ignores Escape.
    pub fn escape_dismiss_disabled(mut self, disabled: bool) -> Self {
        self.escape_dismiss = !disabled;
        self
    }

    /// Ignores presses outside the panel.
    pub fn outside_dismiss_disabled(mut self, disabled: bool) -> Self {
        self.outside_dismiss = !disabled;
        self
    }

    /// Shows the drawer while `open` (sliding in), and while it slides out after closing.
    pub fn show<R>(
        self,
        ctx: &Context,
        open: &mut bool,
        content: impl FnOnce(&mut Ui, &mut Close) -> R,
    ) -> DrawerResponse<R> {
        let mut content = Some(content);
        let mut inner = None;
        let shown = self.show_dyn(ctx, open, &mut |ui, close| {
            inner = content.take().map(|content| content(ui, close));
        });
        DrawerResponse {
            closed: shown.closed,
            inner: shown.inner.and(inner),
        }
    }

    /// [`Drawer::show`]'s body, compiled once.
    fn show_dyn(
        self,
        ctx: &Context,
        open: &mut bool,
        content: &mut dyn FnMut(&mut Ui, &mut Close),
    ) -> DrawerResponse<()> {
        let id = self.id;
        let theme = Theme::of_ctx(ctx);
        let focus = Focus::new(id);
        let shown = crate::motion::toggle(
            ctx,
            id.with("slide"),
            *open,
            theme.tokens.duration,
            crate::motion::Ease::Out,
        );
        let layer_id = id.with("layer");
        if !*open && shown <= 0.0 {
            focus.close(ctx);
            return DrawerResponse {
                closed: None,
                inner: None,
            };
        }
        if *open {
            focus.open(ctx);
            stack_touch(ctx, id);
        }
        let screen = ctx.content_rect();
        let side = self.side.physical();
        let rest = rest_rect(screen, side, self.size);
        let drag_id = id.with("drag");
        let mut drag = ctx
            .data(|data| data.get_temp::<f32>(drag_id))
            .unwrap_or(0.0);
        // A swipe the host closed the drawer under never reports that it stopped.
        if drag > 0.0
            && !ctx.input(|input| input.pointer.primary_down() || input.pointer.primary_released())
        {
            drag = 0.0;
            ctx.data_mut(|data| data.insert_temp(drag_id, drag));
        }
        let travel = if side.is_horizontal() {
            rest.width()
        } else {
            rest.height()
        };
        // Slid out by what is hidden of it: the slide, and a swipe toward its edge.
        let hidden = (1.0 - shown) * travel + drag.max(0.0);
        let outward = match side {
            Edge::Left => vec2(-1.0, 0.0),
            Edge::Top => vec2(0.0, -1.0),
            Edge::Bottom => vec2(0.0, 1.0),
            Edge::Start | Edge::End | Edge::Right => vec2(1.0, 0.0),
        };
        let panel = rest.translate(outward * hidden);
        let scrim = theme.tokens.scrim.color().gamma_multiply(shown);
        let mut close = Close::default();
        let mut close_clicked = false;
        let mut swiped = false;
        let interactive = *open;
        let name = self.title.clone().unwrap_or_default();
        let dismiss = self.dismiss;
        let escape_dismiss = self.escape_dismiss;
        let outside_dismiss = self.outside_dismiss;
        let (_, outside) = blocking_layer(
            ctx,
            layer_id,
            Order::Foreground,
            scrim,
            interactive,
            |ui, _| {
                let swipe = ui.interact(panel, id.with("panel"), Sense::CLICK | Sense::DRAG);
                let swipe = crate::common::drag::primary(swipe);
                if interactive && dismiss {
                    if swipe.dragged() {
                        let delta = swipe.drag_delta().dot(outward);
                        ui.data_mut(|data| data.insert_temp(drag_id, (drag + delta).max(0.0)));
                    }
                    if swipe.drag_stopped() {
                        // Released past a third of itself toward its edge: it leaves (RC-DRAWER-2.3).
                        swiped = drag > travel / 3.0;
                        ui.data_mut(|data| data.insert_temp(drag_id, 0.0_f32));
                    }
                }
                let corner = rusty_theme::radius(theme.tokens.radius_lg).nw;
                let radius = match side {
                    Edge::Top => CornerRadius {
                        sw: corner,
                        se: corner,
                        ..CornerRadius::ZERO
                    },
                    Edge::Bottom => CornerRadius {
                        nw: corner,
                        ne: corner,
                        ..CornerRadius::ZERO
                    },
                    Edge::Start | Edge::End | Edge::Left | Edge::Right => CornerRadius::ZERO,
                };
                let painter = ui.painter();
                painter.add(rusty_theme::shadow(&theme).as_shape(panel, radius));
                painter.rect_filled(panel, radius, theme.raised());
                // `.ui-drawer__panel`: a 1 px border on its inner side.
                let stroke = Stroke::new(1.0, theme.border());
                match side {
                    Edge::Left => painter.vline(panel.right(), panel.y_range(), stroke),
                    Edge::Top => painter.hline(panel.x_range(), panel.bottom(), stroke),
                    Edge::Bottom => painter.hline(panel.x_range(), panel.top(), stroke),
                    Edge::Start | Edge::End | Edge::Right => {
                        painter.vline(panel.left(), panel.y_range(), stroke)
                    }
                };
                let mut child = ui.new_child(
                    UiBuilder::new()
                        .id_salt(id.with("panel-ui"))
                        .max_rect(panel)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                child.set_clip_rect(panel.intersect(ui.clip_rect()));
                if !interactive {
                    child.disable();
                }
                self.panel(
                    &mut child,
                    &focus,
                    &name,
                    &mut close,
                    &mut close_clicked,
                    content,
                );
            },
        );
        let mut closed = None;
        if *open {
            if close.is_requested() {
                closed = Some(CloseReason::Content);
            } else if close_clicked {
                closed = Some(CloseReason::CloseButton);
            } else if dismiss && escape_dismiss && take_escape(ctx, id) {
                closed = Some(CloseReason::Escape);
            } else if dismiss && outside_dismiss && outside || swiped {
                closed = Some(CloseReason::Outside);
            }
            if closed.is_some() {
                *open = false;
                focus.close(ctx);
                ctx.request_repaint();
            }
        }
        DrawerResponse {
            closed,
            inner: Some(()),
        }
    }

    fn panel(
        self,
        ui: &mut Ui,
        focus: &Focus,
        name: &str,
        close: &mut Close,
        close_clicked: &mut bool,
        content: &mut dyn FnMut(&mut Ui, &mut Close),
    ) {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let panel = ui.max_rect();
        if self.title.is_some() || self.close_button {
            // `.ui-drawer__header`: padding 16px 16px 8px, gap 12px.
            egui::Frame::new()
                .inner_margin(Margin {
                    left: 16,
                    right: 16,
                    top: 16,
                    bottom: 8,
                })
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        if let Some(title) = &self.title {
                            let response = ui.add(
                                egui::Label::new(
                                    egui::RichText::new(title)
                                        .font(theme.font(tokens.font_size_lg, Weight::Strong))
                                        .color(theme.text()),
                                )
                                .wrap(),
                            );
                            widget_info(&response, &|| {
                                egui::WidgetInfo::labeled(Role::Heading, true, title)
                            });
                        }
                        if self.close_button {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    *close_clicked = ui
                                        .add(
                                            Button::icon(Glyph::XMark, strings::CLOSE)
                                                .variant(Variant::Ghost)
                                                .size(Size::Sm)
                                                .enabled(self.dismiss),
                                        )
                                        .clicked();
                                },
                            );
                        }
                    });
                });
        }
        focus.anchor(ui, Role::Dialog, name, InitialFocus::Dialog);
        let footer_id = self.id.with("footer-height");
        let footer_height = ui
            .data(|data| data.get_temp::<f32>(footer_id))
            .unwrap_or(0.0);
        let body_height = (panel.bottom() - ui.cursor().min.y - footer_height).max(0.0);
        // `.ui-drawer__body`: padding 8px 16px 16px, scrolling.
        ScrollArea::vertical()
            .id_salt(self.id.with("body"))
            .max_height(body_height)
            .min_scrolled_height(body_height)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Frame::new()
                    .inner_margin(Margin {
                        left: 16,
                        right: 16,
                        top: 8,
                        bottom: 16,
                    })
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        content(ui, close);
                    });
            });
        if let Some(footer) = self.footer {
            let top = ui.cursor().min.y;
            ui.painter()
                .hline(panel.x_range(), top, Stroke::new(1.0, theme.border()));
            // `.ui-drawer__footer`: padding 12px 16px, gap 8px, at the end.
            egui::Frame::new()
                .inner_margin(Margin::symmetric(16, 12))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        footer(ui, close);
                    });
                });
            let height = ui.min_rect().bottom() - top;
            ui.data_mut(|data| data.insert_temp(footer_id, height));
        }
    }
}

/// Where the panel rests: against its edge at its size (`.ui-drawer__panel`): 320, 400 or 560 px
/// wide and 48 px short of the viewport, or 30, 50 or 80 percent of it high.
fn rest_rect(screen: Rect, edge: Edge, extent: DrawerSize) -> Rect {
    if edge.is_horizontal() {
        let base: f32 = match extent {
            DrawerSize::Sm => 320.0,
            DrawerSize::Md => 400.0,
            DrawerSize::Lg => 560.0,
        };
        let width = base.min(screen.width() - 48.0).max(0.0);
        if edge == Edge::Left {
            Rect::from_min_size(screen.min, vec2(width, screen.height()))
        } else {
            Rect::from_min_size(
                pos2(screen.right() - width, screen.top()),
                vec2(width, screen.height()),
            )
        }
    } else {
        let height = screen.height()
            * match extent {
                DrawerSize::Sm => 0.3,
                DrawerSize::Md => 0.5,
                DrawerSize::Lg => 0.8,
            };
        if edge == Edge::Top {
            Rect::from_min_size(screen.min, vec2(screen.width(), height))
        } else {
            Rect::from_min_size(
                pos2(screen.left(), screen.bottom() - height),
                vec2(screen.width(), height),
            )
        }
    }
}
