//! Dialog, sheet and confirmation dialog (`specs/DIALOG.md`).

use crate::common::access::{accesskit_node, info_labeled, widget_info};
use crate::strings;
use egui::{
    Align2, Area, Color32, Context, Id, Key, Margin, Modifiers, Order, Rect, Response, ScrollArea,
    Sense, Stroke, Ui, UiBuilder, accesskit::Role, pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use super::{
    CloseReason, Edge, Focus, InitialFocus, blocking_layer, fade, muted_text, stack_touch,
    take_escape,
};
use crate::{Button, Glyph, Tone, Variant};

/// A dialog's width (`data-size`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DialogSize {
    /// 400 px.
    Sm,
    /// 560 px: the default.
    #[default]
    Md,
    /// 800 px.
    Lg,
    /// 1120 px.
    Xl,
    /// The viewport less 16 px per side.
    Full,
}

impl DialogSize {
    /// Every size.
    pub const ALL: [Self; 5] = [Self::Sm, Self::Md, Self::Lg, Self::Xl, Self::Full];

    /// The size's name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Sm => "sm",
            Self::Md => "md",
            Self::Lg => "lg",
            Self::Xl => "xl",
            Self::Full => "full",
        }
    }

    // `.ui-dialog[data-size]`: the panel widths of the reference sheet.
    fn width(self) -> f32 {
        match self {
            Self::Sm => 400.0,
            Self::Md => 560.0,
            Self::Lg => 800.0,
            Self::Xl => 1120.0,
            Self::Full => f32::INFINITY,
        }
    }
}

/// How the body lays out its content (`bodyLayout`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BodyLayout {
    /// The body scrolls its content: the default.
    #[default]
    Block,
    /// The body is a 12 px-gapped column whose content may take the remaining height.
    Column,
}

/// One of the built-in footer actions.
#[derive(Clone, Debug)]
pub struct DialogAction {
    label: String,
    variant: Option<Variant>,
    enabled: bool,
    pending: bool,
}

impl DialogAction {
    /// An action labelled `label`.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            variant: None,
            enabled: true,
            pending: false,
        }
    }

    /// Overrides the default variant (primary, destructive for danger; secondary).
    #[must_use]
    pub fn variant(mut self, variant: Variant) -> Self {
        self.variant = Some(variant);
        self
    }

    /// Disables the action: it never runs (`isDisabled`).
    #[must_use]
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Holds the action pending while its work runs: a spinner, presses refused, the other
    /// action disabled meanwhile (RC-DIALOG-5.2).
    #[must_use]
    pub fn pending(mut self, pending: bool) -> Self {
        self.pending = pending;
        self
    }
}

/// Which footer action the reader ran.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogActionKind {
    /// The primary action, by press or Control+Enter.
    Primary,
    /// The secondary action.
    Secondary,
    /// Cancel, which also closes the dialog.
    Cancel,
}

/// What a dialog's content can ask of it.
#[derive(Debug, Default)]
pub struct DialogControl {
    close: bool,
    run_primary: bool,
}

impl DialogControl {
    /// Closes this opening of the dialog.
    pub fn close(&mut self) {
        self.close = true;
    }

    /// Runs the primary action as a press would, when it could run (`runPrimaryAction`,
    /// RC-DIALOG-6.3).
    pub fn run_primary_action(&mut self) {
        self.run_primary = true;
    }
}

/// What a dialog reports.
#[derive(Debug)]
pub struct DialogResponse<R> {
    /// The action the reader ran this pass.
    pub action: Option<DialogActionKind>,
    /// Why it closed this pass, if it did (`onOpenChange(false)`).
    pub closed: Option<CloseReason>,
    /// What the content returned, while open.
    pub inner: Option<R>,
}

type Slot<'a> = Box<dyn FnOnce(&mut Ui) + 'a>;

/// Where focus starts in a dialog.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DialogFocus {
    /// The first focusable element of the body, then of the footer, then of the header.
    #[default]
    First,
    /// The dialog element.
    Dialog,
    /// Cancel: the safe choice of a decision.
    Cancel,
    /// The primary action.
    Primary,
}

/// A blocking dialog: header, body and an action bar, over a page it blocks; or, with
/// [`Dialog::non_modal`], floating over a page it leaves usable; or, with [`Dialog::sheet`],
/// against a viewport edge (RC-DIALOG-1).
#[must_use = "show it with `.show(ctx, &mut open, |ui, control| …)`"]
pub struct Dialog<'a> {
    id: Id,
    title: Option<String>,
    description: Option<String>,
    label: Option<String>,
    size: DialogSize,
    tone: Tone,
    body_layout: BodyLayout,
    close_button: bool,
    header_actions: Option<Slot<'a>>,
    footer_content: Option<Slot<'a>>,
    primary: Option<DialogAction>,
    secondary: Option<DialogAction>,
    cancel: CancelSlot,
    status: Option<String>,
    error: Option<String>,
    dismiss: bool,
    escape_dismiss: bool,
    outside_dismiss: bool,
    non_modal: bool,
    side: Option<Edge>,
    focus: DialogFocus,
    alert: bool,
    icon: Option<Glyph>,
    icon_set: bool,
    fill: Option<f32>,
}

impl<'a> Dialog<'a> {
    /// A dialog keyed by `id_salt`.
    pub fn new(id_salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        Self {
            id: Id::unique(id_salt),
            title: None,
            description: None,
            label: None,
            size: DialogSize::Md,
            tone: Tone::Neutral,
            body_layout: BodyLayout::Block,
            close_button: false,
            header_actions: None,
            footer_content: None,
            primary: None,
            secondary: None,
            cancel: CancelSlot::Default,
            status: None,
            error: None,
            dismiss: true,
            escape_dismiss: true,
            outside_dismiss: true,
            non_modal: false,
            side: None,
            focus: DialogFocus::First,
            alert: false,
            icon: None,
            icon_set: false,
            fill: None,
        }
    }

    /// Makes the panel `height` pixels tall (less where the viewport is shorter) and hands the
    /// body the height the header and footer leave, without padding or scrolling: for content
    /// that lays out and scrolls its own parts, as the settings dialog does.
    pub(crate) fn fill_body(mut self, height: f32) -> Self {
        self.fill = Some(height);
        self
    }

    /// The title: a heading that names the dialog (RC-DIALOG-4.1).
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Muted text under the title that describes the dialog.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Names a dialog without a title (`aria-label`).
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// The width (RC-DIALOG-1.4).
    pub fn size(mut self, size: DialogSize) -> Self {
        self.size = size;
        self
    }

    /// The tone: danger for a destructive decision, info, success or warning for news. Every
    /// tone but neutral tints the border; danger makes the primary action destructive.
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// How the body lays out its content.
    pub fn body_layout(mut self, layout: BodyLayout) -> Self {
        self.body_layout = layout;
        self
    }

    /// Adds a close button at the end of the header (RC-DIALOG-4.2).
    pub fn show_close_button(mut self, show: bool) -> Self {
        self.close_button = show;
        self
    }

    /// Controls at the end of the header row, after the title.
    pub fn header_actions(mut self, actions: impl FnOnce(&mut Ui) + 'a) -> Self {
        self.header_actions = Some(Box::new(actions));
        self
    }

    /// Content at the start of the footer, before the actions.
    pub fn footer_content(mut self, content: impl FnOnce(&mut Ui) + 'a) -> Self {
        self.footer_content = Some(Box::new(content));
        self
    }

    /// The primary action, rightmost in the footer (RC-DIALOG-5.1).
    pub fn primary_action(mut self, action: DialogAction) -> Self {
        self.primary = Some(action);
        self
    }

    /// The secondary action, between Cancel and the primary action.
    pub fn secondary_action(mut self, action: DialogAction) -> Self {
        self.secondary = Some(action);
        self
    }

    /// Cancel: `Some(action)` shows it (alone too), `None` hides it. By default it shows with a
    /// primary or secondary action, labelled "Cancel".
    pub fn cancel_action(mut self, action: Option<DialogAction>) -> Self {
        self.cancel = action.map_or(CancelSlot::Hidden, CancelSlot::Shown);
        self
    }

    /// A polite status in the footer (RC-DIALOG-5.5).
    pub fn status(mut self, status: impl Into<String>) -> Self {
        self.status = Some(status.into());
        self
    }

    /// An error in the footer, announced as an alert: an action that failed (RC-DIALOG-5.3).
    pub fn error(mut self, error: Option<impl Into<String>>) -> Self {
        self.error = error.map(Into::into);
        self
    }

    /// Refuses every way of dismissing it: Cancel and the close button are disabled, Escape and
    /// outside presses ignored; actions and the content can still close it (RC-DIALOG-2.3).
    pub fn dismiss_disabled(mut self, disabled: bool) -> Self {
        self.dismiss = !disabled;
        self
    }

    /// Ignores Escape (`isEscapeDismissDisabled`).
    pub fn escape_dismiss_disabled(mut self, disabled: bool) -> Self {
        self.escape_dismiss = !disabled;
        self
    }

    /// Ignores presses outside it (`isOutsideDismissDisabled`), for drafts and forms.
    pub fn outside_dismiss_disabled(mut self, disabled: bool) -> Self {
        self.outside_dismiss = !disabled;
        self
    }

    /// Floats at the end corner over a page it does not block (RC-DIALOG-8.1).
    pub fn non_modal(mut self, non_modal: bool) -> Self {
        self.non_modal = non_modal;
        self
    }

    /// Places it flush against a viewport edge, as a sheet (RC-DIALOG-8.3).
    pub fn sheet(mut self, side: Edge) -> Self {
        self.side = Some(side);
        self
    }

    /// Where focus starts (RC-DIALOG-3.1).
    pub fn initial_focus(mut self, focus: DialogFocus) -> Self {
        self.focus = focus;
        self
    }

    /// Marks a decision that interrupts the reader (`role="alertdialog"`); outside presses then
    /// leave it open unless allowed again with `outside_dismiss_disabled(false)` after this.
    pub fn alert(mut self, alert: bool) -> Self {
        self.alert = alert;
        if alert {
            self.outside_dismiss = false;
        }
        self
    }

    /// A glyph before the title; by default the tone's glyph for info, success and warning.
    pub fn icon(mut self, icon: Option<Glyph>) -> Self {
        self.icon = icon;
        self.icon_set = true;
        self
    }

    /// Shows the dialog while `open` is true. Closing (Cancel, the close button, Escape, an
    /// outside press, the content) sets it false and reports why.
    pub fn show<R>(
        self,
        ctx: &Context,
        open: &mut bool,
        content: impl FnOnce(&mut Ui, &mut DialogControl) -> R,
    ) -> DialogResponse<R> {
        let mut content = Some(content);
        let mut inner = None;
        let shown = self.show_dyn(ctx, open, &mut |ui, control| {
            inner = content.take().map(|content| content(ui, control));
        });
        DialogResponse {
            action: shown.action,
            closed: shown.closed,
            inner: shown.inner.and(inner),
        }
    }

    /// [`Dialog::show`]'s body, compiled once.
    fn show_dyn(
        self,
        ctx: &Context,
        open: &mut bool,
        content: &mut dyn FnMut(&mut Ui, &mut DialogControl),
    ) -> DialogResponse<()> {
        let id = self.id;
        let focus = Focus::new(id);
        if !*open {
            focus.close(ctx);
            return DialogResponse {
                action: None,
                closed: None,
                inner: None,
            };
        }
        let fresh = focus.open(ctx);
        let pass = ctx.cumulative_pass_nr();
        let opened_id = id.with("opened-pass");
        // Where focus starts is settled as it opens: a button disabled later moves it nowhere.
        if fresh {
            let initial = self.start();
            ctx.data_mut(|data| data.insert_temp(opened_id, (pass, initial)));
        }
        let (opened, initial) = ctx
            .data(|data| data.get_temp::<(u64, InitialFocus)>(opened_id))
            .unwrap_or_default();
        let focus_button = initial == InitialFocus::None && pass == opened + 1;
        let on_top = stack_touch(ctx, id);
        let theme = Theme::of_ctx(ctx);
        let screen = ctx.content_rect();
        let opacity = fade(ctx, id);
        let block = !self.non_modal;
        let scrim = if block {
            theme.tokens.scrim.color().gamma_multiply(opacity)
        } else {
            Color32::TRANSPARENT
        };
        let mut control = DialogControl::default();
        let mut parts = Parts {
            action: None,
            close_clicked: false,
        };
        let primary_ready = self.primary_ready();
        let take_submit = || {
            ctx.input_mut(|input| crate::common::press::take(input, Modifiers::COMMAND, Key::Enter))
        };
        // Taken before the content, so the control that has focus, which egui presses on any
        // Enter, is left alone; a text box reads its keys first (RC-DIALOG-6.1).
        if on_top && self.primary.is_some() && !ctx.text_edit_focused() {
            control.run_primary = take_submit();
        }
        // A pending action holds it open against every dismissal (RC-DIALOG-2.4).
        let dismiss = self.dismissible();
        let escape_dismiss = self.escape_dismiss;
        let outside_dismiss = self.outside_dismiss;
        let size = self.size;
        let edge = self.side;
        let non_modal = self.non_modal;
        let layer_id = id.with("layer");
        let draw = |ui: &mut Ui, control: &mut DialogControl, parts: &mut Parts| {
            ui.set_opacity(opacity);
            let panel = panel_rect(ui.ctx(), id, screen, size, edge, non_modal);
            ui.interact(panel, id.with("panel"), Sense::CLICK | Sense::DRAG);
            let mut child = ui.new_child(
                UiBuilder::new()
                    .id_salt(id.with("panel-ui"))
                    .max_rect(panel)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            self.panel(
                &mut child,
                &focus,
                initial,
                focus_button,
                panel,
                control,
                parts,
                content,
            );
            let height = child.min_rect().height();
            remember_height(ui.ctx(), id, height);
            Rect::from_min_size(panel.min, vec2(panel.width(), height.min(panel.height())))
        };
        let outside = if block {
            let (_, outside) =
                blocking_layer(ctx, layer_id, Order::Foreground, scrim, true, |ui, _| {
                    draw(ui, &mut control, &mut parts);
                });
            outside
        } else {
            let area = Area::new(layer_id)
                .order(Order::Foreground)
                .fixed_pos(screen.min)
                .pivot(Align2::LEFT_TOP)
                .constrain(false)
                .interactable(true);
            area.show(ctx, |ui| {
                // The panel draws in a child that takes no room, so the area learns its size here
                // and the pointer finds its layer (RC-OVERLAY-1.4).
                let drawn = draw(ui, &mut control, &mut parts);
                ui.expand_to_include_rect(drawn);
            });
            false
        };
        let top = super::stack_touch(ctx, id);
        if top && primary_ready && take_submit() {
            control.run_primary = true;
        }
        if control.run_primary && primary_ready && parts.action.is_none() {
            parts.action = Some(DialogActionKind::Primary);
        }
        let mut closed = None;
        if control.close {
            closed = Some(CloseReason::Content);
        } else if parts.action == Some(DialogActionKind::Cancel) || parts.close_clicked {
            closed = Some(CloseReason::CloseButton);
        } else if dismiss && escape_dismiss && take_escape(ctx, id) {
            closed = Some(CloseReason::Escape);
        } else if dismiss && outside_dismiss && outside {
            closed = Some(CloseReason::Outside);
        }
        if closed.is_some() {
            *open = false;
            focus.close(ctx);
            ctx.data_mut(|data| data.remove_temp::<(u64, InitialFocus)>(opened_id));
            ctx.request_repaint();
        }
        DialogResponse {
            action: parts.action,
            closed,
            inner: Some(()),
        }
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "a drawing step of one pass, split out for length: its arguments are that pass's state, not an API"
    )]
    fn panel(
        mut self,
        ui: &mut Ui,
        focus: &Focus,
        initial: InitialFocus,
        focus_button: bool,
        panel: Rect,
        control: &mut DialogControl,
        parts: &mut Parts,
        content: &mut dyn FnMut(&mut Ui, &mut DialogControl),
    ) {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let corner = if self.side.is_some() {
            egui::CornerRadius::ZERO
        } else {
            rusty_theme::radius(tokens.radius_lg)
        };
        let border = if self.tone == Tone::Neutral {
            theme.border()
        } else {
            Theme::mix(theme.border(), self.tone.fill(&theme), tokens.tint_border)
        };
        let shadow = rusty_theme::shadow(&theme);
        let height = remembered_height(ui.ctx(), self.id).unwrap_or(panel.height());
        let drawn = Rect::from_min_size(panel.min, vec2(panel.width(), height.min(panel.height())));
        ui.painter().add(shadow.as_shape(drawn, corner));
        ui.painter().rect(
            drawn,
            corner,
            theme.raised(),
            Stroke::new(1.0, border),
            egui::StrokeKind::Inside,
        );
        let name = self
            .title
            .clone()
            .or_else(|| self.label.clone())
            .unwrap_or_default();
        // Header, body and footer meet with no gap: their paddings are the whole space between
        // them (RC-DIALOG-1.2). Each part gets the spacing back inside it.
        let spacing = ui.spacing().clone();
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.spacing_mut().interact_size.y = 0.0;
        // Header: `.ui-dialog__header`, padding 16px 16px 8px.
        let has_header = self.title.is_some() || self.close_button || self.header_actions.is_some();
        if has_header {
            egui::Frame::new()
                .inner_margin(Margin {
                    left: 16,
                    right: 16,
                    top: 16,
                    bottom: 8,
                })
                .show(ui, |ui| {
                    *ui.spacing_mut() = spacing.clone();
                    ui.set_width(ui.available_width());
                    self.header(ui, &theme, parts);
                });
        }
        let role = if self.alert {
            Role::AlertDialog
        } else {
            Role::Dialog
        };
        focus.anchor(ui, role, &name, initial);
        if let Some(description) = &self.description {
            accesskit_node(ui.ctx(), ui.layer_id().id, &mut |node| {
                node.set_description(description.as_str());
            });
        }
        let footer_height = ui
            .data(|data| data.get_temp::<f32>(self.id.with("footer-height")))
            .unwrap_or(0.0);
        let has_footer = self.has_footer();
        if let Some(fill) = self.fill {
            let bottom = (panel.top() + fill).min(panel.bottom());
            let body = (bottom - ui.cursor().min.y - footer_height).max(48.0);
            let width = ui.available_width();
            ui.allocate_ui_with_layout(
                vec2(width, body),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    *ui.spacing_mut() = spacing.clone();
                    ui.set_min_size(vec2(width, body));
                    content(ui, control);
                },
            );
            if has_footer {
                let start = ui.cursor().min.y;
                ui.scope(|ui| {
                    *ui.spacing_mut() = spacing.clone();
                    self.footer(ui, &theme, focus_button, parts);
                });
                let height = ui.min_rect().bottom() - start;
                ui.data_mut(|data| data.insert_temp(self.id.with("footer-height"), height));
            }
            return;
        }
        let body_max = (panel.bottom() - ui.cursor().min.y - footer_height).max(48.0);
        // Body: `.ui-dialog__body`, padding 8px 16px 16px (4px on top under a header).
        let top = if has_header { 4 } else { 16 };
        let column = self.body_layout == BodyLayout::Column;
        ScrollArea::vertical()
            .id_salt(self.id.with("body"))
            .max_height(body_max)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                egui::Frame::new()
                    .inner_margin(Margin {
                        left: 16,
                        right: 16,
                        top,
                        bottom: 16,
                    })
                    .show(ui, |ui| {
                        *ui.spacing_mut() = spacing.clone();
                        ui.set_width(ui.available_width());
                        if column {
                            ui.spacing_mut().item_spacing.y = 12.0;
                        }
                        content(ui, control);
                    });
            });
        if has_footer {
            let start = ui.cursor().min.y;
            ui.scope(|ui| {
                *ui.spacing_mut() = spacing.clone();
                self.footer(ui, &theme, focus_button, parts);
            });
            let height = ui.min_rect().bottom() - start;
            ui.data_mut(|data| data.insert_temp(self.id.with("footer-height"), height));
        }
    }

    fn header(&mut self, ui: &mut Ui, theme: &Theme, parts: &mut Parts) {
        let tokens = theme.tokens;
        let icon = if self.icon_set {
            self.icon
        } else {
            match self.tone {
                Tone::Info => Some(Glyph::InformationCircle),
                Tone::Success => Some(Glyph::CheckCircle),
                Tone::Warning => Some(Glyph::WarningTriangle),
                Tone::Neutral | Tone::Danger => None,
            }
        };
        let tone = self.tone;
        let title = self.title.clone();
        let description = self.description.clone();
        let close_button = self.close_button;
        let dismiss = self.dismissible();
        let actions = self.header_actions.take();
        // The header is as tall as what it holds, not egui's control height: the body starts
        // 8 + 4 px under the title (RC-DIALOG-1.2).
        ui.spacing_mut().interact_size.y = 0.0;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            let reserve =
                if close_button { 36.0 } else { 0.0 } + if actions.is_some() { 120.0 } else { 0.0 };
            ui.allocate_ui_with_layout(
                vec2((ui.available_width() - reserve).max(80.0), 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    if let Some(title) = &title {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            if let Some(icon) = icon {
                                let size = tokens.icon_size_md;
                                let (rect, _) =
                                    ui.allocate_exact_size(egui::Vec2::splat(size), Sense::hover());
                                let color = if tone == Tone::Neutral {
                                    theme.text()
                                } else {
                                    tone.color(theme)
                                };
                                icon.paint(ui.painter(), rect, color);
                            }
                            let response = ui.add(
                                egui::Label::new(
                                    egui::RichText::new(title)
                                        .font(theme.font(tokens.font_size_lg, Weight::Strong))
                                        .color(theme.text()),
                                )
                                .wrap(),
                            );
                            let title = title.clone();
                            widget_info(&response, &|| {
                                egui::WidgetInfo::labeled(Role::Heading, true, &title)
                            });
                        });
                    }
                    if let Some(description) = &description {
                        ui.add_space(2.0);
                        muted_text(ui, description, tokens.font_size);
                    }
                },
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if close_button {
                    parts.close_clicked = ui
                        .add(
                            Button::icon(Glyph::XMark, strings::CLOSE)
                                .variant(Variant::Ghost)
                                .size(Size::Sm)
                                .enabled(dismiss),
                        )
                        .clicked();
                }
                if let Some(actions) = actions {
                    actions(ui);
                }
            });
        });
    }

    /// Where focus starts: without the button it asks for, or with that one disabled, at the first
    /// stop (RC-DIALOG-3.1).
    fn start(&self) -> InitialFocus {
        match self.focus {
            DialogFocus::Dialog => InitialFocus::Dialog,
            DialogFocus::Cancel if self.cancel_ready() => InitialFocus::None,
            DialogFocus::Primary if self.primary_ready() => InitialFocus::None,
            DialogFocus::First | DialogFocus::Cancel | DialogFocus::Primary => InitialFocus::First,
        }
    }

    /// Whether Cancel shows and can be pressed.
    fn cancel_ready(&self) -> bool {
        let shown = match &self.cancel {
            CancelSlot::Shown(cancel) => cancel.enabled,
            CancelSlot::Default => self.primary.is_some() || self.secondary.is_some(),
            CancelSlot::Hidden => false,
        };
        shown && self.dismiss
    }

    /// Whether the reader may dismiss it now: not refused, and no action pending.
    fn dismissible(&self) -> bool {
        let pending = |action: &Option<DialogAction>| action.as_ref().is_some_and(|a| a.pending);
        self.dismiss && !pending(&self.primary) && !pending(&self.secondary)
    }

    /// Whether the primary action shows and can run.
    fn primary_ready(&self) -> bool {
        self.primary
            .as_ref()
            .is_some_and(|action| action.enabled && !action.pending)
    }

    fn has_footer(&self) -> bool {
        self.primary.is_some()
            || self.secondary.is_some()
            || matches!(self.cancel, CancelSlot::Shown(_))
            || self.footer_content.is_some()
            || self.status.is_some()
            || self.error.is_some()
    }

    fn footer(&mut self, ui: &mut Ui, theme: &Theme, focus_button: bool, parts: &mut Parts) {
        let tokens = theme.tokens;
        let top = ui.cursor().min.y;
        let left = ui.max_rect().left();
        let right = ui.max_rect().right();
        ui.painter()
            .hline(left..=right, top, Stroke::new(1.0, theme.border()));
        let cancel = match &self.cancel {
            CancelSlot::Shown(cancel) => Some(cancel.clone()),
            CancelSlot::Default if self.primary.is_some() || self.secondary.is_some() => {
                Some(DialogAction::new(strings::CANCEL))
            }
            CancelSlot::Default | CancelSlot::Hidden => None,
        };
        let primary_pending = self.primary.as_ref().is_some_and(|action| action.pending);
        let secondary_pending = self.secondary.as_ref().is_some_and(|action| action.pending);
        let tone = self.tone;
        let dismiss = self.dismissible();
        let focus = self.focus;
        let footer_content = self.footer_content.take();
        let message = self
            .error
            .clone()
            .map(|error| (error, true))
            .or_else(|| self.status.clone().map(|status| (status, false)));
        let primary = self.primary.clone();
        let secondary = self.secondary.clone();
        // `.ui-dialog__footer`: padding 12px 16px, gaps 8px 12px; actions 72 px wide at least.
        egui::Frame::new()
            .inner_margin(Margin::symmetric(16, 12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(12.0, 8.0);
                    if let Some(content) = footer_content {
                        content(ui);
                    }
                    if let Some((text, alert)) = &message {
                        let color = if *alert {
                            tokens.danger.color()
                        } else {
                            theme.muted()
                        };
                        let response = ui.add(
                            egui::Label::new(
                                egui::RichText::new(text)
                                    .font(theme.font(tokens.font_size_md, Weight::Regular))
                                    .color(color),
                            )
                            .wrap(),
                        );
                        let live = if *alert {
                            egui::accesskit::Live::Assertive
                        } else {
                            egui::accesskit::Live::Polite
                        };
                        let role = if *alert { Role::Alert } else { Role::Status };
                        let text = text.clone();
                        info_labeled(&response, role, true, &text);
                        accesskit_node(ui.ctx(), response.id, &mut |node| {
                            node.set_live(live);
                            node.set_live_atomic();
                        });
                    }
                    // The actions sit at the end but take focus in reading order (Cancel,
                    // secondary, primary), so they are laid out from the start after a space as
                    // wide as the room they left last pass.
                    let row = vec2(ui.available_width(), tokens.control_height_md);
                    let width_id = self.id.with("actions-width");
                    let last: f32 = ui.data(|data| data.get_temp(width_id)).unwrap_or(0.0);
                    let actions = egui::Layout::left_to_right(egui::Align::Center);
                    ui.allocate_ui_with_layout(row, actions, |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        ui.add_space((ui.available_width() - last).max(0.0));
                        let start = ui.cursor().min.x;
                        if let Some(action) = &cancel {
                            let variant = action.variant.unwrap_or(Variant::Secondary);
                            let action = action.clone().enabled(action.enabled && dismiss);
                            let response = action_button(ui, &action, variant, false);
                            if focus_button && focus == DialogFocus::Cancel {
                                response.request_focus();
                            }
                            if response.clicked() && action.enabled {
                                parts.action = Some(DialogActionKind::Cancel);
                            }
                        }
                        if let Some(action) = &secondary {
                            let variant = action.variant.unwrap_or(Variant::Secondary);
                            let response = action_button(ui, action, variant, primary_pending);
                            if response.clicked() && action.enabled && !action.pending {
                                parts.action = Some(DialogActionKind::Secondary);
                            }
                        }
                        if let Some(action) = &primary {
                            let variant = action.variant.unwrap_or(if tone == Tone::Danger {
                                Variant::Destructive
                            } else {
                                Variant::Primary
                            });
                            let response = action_button(ui, action, variant, secondary_pending);
                            if focus_button && focus == DialogFocus::Primary {
                                response.request_focus();
                            }
                            if response.clicked() && action.enabled && !action.pending {
                                parts.action = Some(DialogActionKind::Primary);
                            }
                        }
                        let width = ui.min_rect().right() - start;
                        if (width - last).abs() > 0.5 {
                            ui.data_mut(|data| data.insert_temp(width_id, width));
                            ui.ctx().request_repaint();
                        }
                    });
                });
            });
    }
}

/// Whether Cancel shows: by default with another action, given, or left out.
#[derive(Clone, Debug)]
enum CancelSlot {
    Default,
    Shown(DialogAction),
    Hidden,
}

struct Parts {
    action: Option<DialogActionKind>,
    close_clicked: bool,
}

/// A footer button of size md, at least 72 px wide; disabled while another action runs.
fn action_button(
    ui: &mut Ui,
    action: &DialogAction,
    variant: Variant,
    other_pending: bool,
) -> Response {
    let button = Button::new(action.label.as_str())
        .variant(variant)
        .size(Size::Md)
        .pending(action.pending)
        .enabled(action.enabled && !other_pending)
        .full_width(true);
    // `.ui-dialog__primary`: min-width 72px. A full-width button in a 72 px slot is at least
    // 72 px wide and otherwise as wide as its label.
    let height = Size::Md.control_height(Theme::of(ui).tokens);
    ui.allocate_ui_with_layout(
        vec2(72.0, height),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| ui.add(button),
    )
    .inner
}

/// The panel's rectangle: centred within 16 px of the screen at its size's width (RC-DIALOG-1.4),
/// flush against an edge as a sheet, or at the end corner when non-modal.
fn panel_rect(
    ctx: &Context,
    id: Id,
    screen: Rect,
    size: DialogSize,
    edge: Option<Edge>,
    non_modal: bool,
) -> Rect {
    let height = remembered_height(ctx, id);
    if let Some(edge) = edge {
        let width = size.width().min(screen.width());
        return match edge.physical() {
            Edge::Left => Rect::from_min_size(screen.min, vec2(width, screen.height())),
            Edge::Top => Rect::from_min_size(
                screen.min,
                vec2(screen.width(), height.unwrap_or(screen.height() / 2.0)),
            ),
            Edge::Bottom => {
                let h = height.unwrap_or(screen.height() / 2.0).min(screen.height());
                Rect::from_min_size(
                    pos2(screen.left(), screen.bottom() - h),
                    vec2(screen.width(), h),
                )
            }
            Edge::Start | Edge::End | Edge::Right => Rect::from_min_size(
                pos2(screen.right() - width, screen.top()),
                vec2(width, screen.height()),
            ),
        };
    }
    // `.ui-dialog`: padding 16px; the panel at most 800 px high, `full` filling it.
    let room = screen.shrink(16.0);
    if non_modal {
        // `.ui-dialog[data-non-modal]`: 360 px at the end corner.
        let width = 360.0_f32.min(room.width());
        let h = height.unwrap_or(200.0).min(room.height());
        return Rect::from_min_size(
            pos2(room.right() - width, room.bottom() - h),
            vec2(width, h),
        );
    }
    let width = size.width().min(room.width());
    let max_height = if size == DialogSize::Full || size == DialogSize::Xl {
        room.height()
    } else {
        800.0_f32.min(room.height())
    };
    let h = if size == DialogSize::Full {
        room.height()
    } else {
        height.unwrap_or(240.0).min(max_height)
    };
    let rect = Rect::from_center_size(room.center(), vec2(width, h));
    // Keep the panel's full height limit available to the body.
    Rect::from_min_max(
        pos2(rect.left(), rect.top()),
        pos2(rect.right(), rect.top() + max_height.max(h)).min(room.max),
    )
}

fn remembered_height(ctx: &Context, id: Id) -> Option<f32> {
    ctx.data(|data| data.get_temp::<f32>(id.with("height")))
}

fn remember_height(ctx: &Context, id: Id, height: f32) {
    let old = remembered_height(ctx, id);
    if old.is_none_or(|old| (old - height).abs() > 0.5) {
        crate::common::lay_out_again(ctx, old.is_none(), "a dialog's height");
    }
    ctx.data_mut(|data| data.insert_temp(id.with("height"), height));
}

/// The answer to a confirmation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfirmOutcome {
    /// The reader confirmed.
    Confirm,
    /// The reader chose the third action, such as "Don't save".
    Secondary,
    /// The reader cancelled: Cancel, Escape, or an outside press where allowed.
    Cancel,
}

/// A decision named by its title, its message below, with Cancel and a confirm action
/// (`AlertDialogConfirmation`, RC-DIALOG-21).
#[must_use = "show it with `.show(ctx, &mut open)`"]
pub struct ConfirmDialog<'a> {
    id: Id,
    title: String,
    message: Option<String>,
    tone: Tone,
    confirm_label: String,
    cancel_label: Option<String>,
    secondary_label: Option<String>,
    pending: bool,
    secondary_pending: bool,
    error: Option<String>,
    auto_focus_confirm: bool,
    outside_dismiss: bool,
    icon: Option<Glyph>,
    icon_set: bool,
    extra: Option<Slot<'a>>,
}

impl<'a> ConfirmDialog<'a> {
    /// A confirmation keyed by `id_salt` asking `title`.
    pub fn new(id_salt: impl std::hash::Hash + std::fmt::Debug, title: impl Into<String>) -> Self {
        Self {
            id: Id::unique(id_salt),
            title: title.into(),
            message: None,
            tone: Tone::Neutral,
            confirm_label: "Confirm".to_owned(),
            cancel_label: Some(strings::CANCEL.to_owned()),
            secondary_label: None,
            pending: false,
            secondary_pending: false,
            error: None,
            auto_focus_confirm: false,
            outside_dismiss: false,
            icon: None,
            icon_set: false,
            extra: None,
        }
    }

    /// The message under the title, shown as text.
    pub fn message(mut self, message: impl Into<String>) -> Self {
        self.message = Some(message.into());
        self
    }

    /// `Danger` marks a destructive decision: the confirm action is destructive.
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// The confirm action's label ("Confirm" by default).
    pub fn confirm_label(mut self, label: impl Into<String>) -> Self {
        self.confirm_label = label.into();
        self
    }

    /// Cancel's label; `None` leaves Cancel out, for a dialog that only needs acknowledging
    /// (RC-DIALOG-21.8).
    pub fn cancel_label(mut self, label: Option<impl Into<String>>) -> Self {
        self.cancel_label = label.map(Into::into);
        self
    }

    /// Adds a third action between Cancel and confirm (RC-DIALOG-21.6).
    pub fn secondary_action_label(mut self, label: impl Into<String>) -> Self {
        self.secondary_label = Some(label.into());
        self
    }

    /// Holds the confirm action pending while its work runs.
    pub fn pending(mut self, pending: bool) -> Self {
        self.pending = pending;
        self
    }

    /// Holds the third action pending while its work runs.
    pub fn secondary_pending(mut self, pending: bool) -> Self {
        self.secondary_pending = pending;
        self
    }

    /// The error of a confirm action that failed, in the footer.
    pub fn error(mut self, error: Option<impl Into<String>>) -> Self {
        self.error = error.map(Into::into);
        self
    }

    /// Focuses the confirm action on open instead of Cancel (RC-DIALOG-21.3).
    pub fn auto_focus_confirm(mut self, confirm: bool) -> Self {
        self.auto_focus_confirm = confirm;
        self
    }

    /// Lets an outside press cancel it (off by default).
    pub fn outside_dismiss(mut self, dismiss: bool) -> Self {
        self.outside_dismiss = dismiss;
        self
    }

    /// Replaces the tone's glyph before the title; `None` leaves it out.
    pub fn icon(mut self, icon: Option<Glyph>) -> Self {
        self.icon = icon;
        self.icon_set = true;
        self
    }

    /// More content under the message.
    pub fn content(mut self, content: impl FnOnce(&mut Ui) + 'a) -> Self {
        self.extra = Some(Box::new(content));
        self
    }

    /// Shows the confirmation while `open`; reports the reader's answer the pass they give it and
    /// closes it, except a confirm or third action, which the host closes once its work is done
    /// (or keeps open with [`Self::error`]).
    pub fn show(self, ctx: &Context, open: &mut bool) -> Option<ConfirmOutcome> {
        // Only to acknowledge, the confirm action is the safe choice (RC-DIALOG-21.8).
        let without_cancel = self.cancel_label.is_none();
        let mut dialog = Dialog::new(self.id)
            .title(self.title)
            .tone(self.tone)
            .size(DialogSize::Sm)
            .alert(true)
            .outside_dismiss_disabled(!self.outside_dismiss)
            .primary_action(DialogAction::new(self.confirm_label).pending(self.pending))
            .cancel_action(self.cancel_label.map(DialogAction::new))
            .error(self.error)
            .initial_focus(if self.auto_focus_confirm || without_cancel {
                DialogFocus::Primary
            } else {
                DialogFocus::Cancel
            });
        if self.icon_set {
            dialog = dialog.icon(self.icon);
        }
        if let Some(label) = self.secondary_label {
            dialog =
                dialog.secondary_action(DialogAction::new(label).pending(self.secondary_pending));
        }
        let message = self.message;
        let extra = self.extra;
        let response = dialog.show(ctx, open, |ui, _| {
            if let Some(message) = &message {
                let theme = Theme::of(ui);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(message)
                            .font(theme.font(theme.tokens.font_size, Weight::Regular))
                            .color(theme.muted()),
                    )
                    .wrap(),
                );
            }
            if let Some(extra) = extra {
                extra(ui);
            }
        });
        match (response.action, response.closed) {
            (Some(DialogActionKind::Primary), _) => Some(ConfirmOutcome::Confirm),
            (Some(DialogActionKind::Secondary), _) => Some(ConfirmOutcome::Secondary),
            (_, Some(_)) => Some(ConfirmOutcome::Cancel),
            _ => None,
        }
    }
}
