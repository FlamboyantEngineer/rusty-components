//! Dialog, sheet and confirmation dialog (`specs/DIALOG.md`).

use crate::common::{
    access::{describe_node, info_labeled},
    setters,
};
use crate::common::{keep_size, live_region, muted_text};
use crate::common::{
    keys::{self, lines_focused},
    memory,
};
use crate::heading::{Heading, with_section_level};
use crate::strings;
use egui::{
    Area, Color32, Context, Id, Key, LayerId, Margin, Modifiers, Order, Rect, Response, ScrollArea,
    Sense, Stroke, Ui, accesskit::Live, accesskit::Role, pos2, vec2,
};
use rusty_theme::{Flavor, Size, Theme, Weight};

use super::{CloseReason, Edge, Focus, InitialFocus, blocking_layer, fade, settle, stack_touch};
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

    setters! {
        /// Overrides the default variant (primary, destructive for danger; secondary).
        #[must_use]
        variant(variant: Variant) = Some(variant);
        /// Disables the action: it never runs (`isDisabled`).
        #[must_use]
        enabled(enabled: bool) = enabled;
        /// Holds the action pending while its work runs: a spinner, presses refused, the other
        /// action disabled meanwhile (RC-DIALOG-5.2).
        #[must_use]
        pending(pending: bool) = pending;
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
    cancel_closes: bool,
    submit_on_enter: bool,
    draft: bool,
}

/// The Enter of a single-line field in a dialog that submits on it (RC-DIALOG-6.4), as the pass
/// began.
struct Entry {
    /// The text that has focus.
    text: Id,
    /// Enter went down, alone, and no input method was composing.
    pressed: bool,
}

impl Entry {
    /// Reads the keys before the content does. A list open over the dialog keeps its Enter, and
    /// so does a text of several lines.
    fn read(ctx: &Context, dialog: Id, on_top: bool) -> Option<Self> {
        let composing_id = dialog.with("composing");
        let mut composing: bool = memory::load(ctx, composing_id).unwrap_or(false);
        let text = ctx
            .memory(egui::Memory::focused)
            .filter(|text| egui::text_edit::TextEditState::load(ctx, *text).is_some());
        let rule = keys::CommitRule {
            plain_enter: true,
            first_enter: true,
            plain_escape: true,
            ..keys::CommitRule::default()
        };
        let enter = keys::commit_keys(ctx, text.is_some(), &mut composing, rule).enter;
        memory::store_if_changed(ctx, composing_id, composing);
        let pressed = on_top && enter && !egui::Popup::is_any_open(ctx) && !lines_focused(ctx);
        text.map(|text| Self { text, pressed })
    }

    /// Whether the Enter was left for the dialog drawn in `layer`, once its content is drawn: a
    /// field took it to submit, or nothing took it from a text of one line. The text keeps focus.
    fn submits(self, ctx: &Context, layer: LayerId) -> bool {
        if !self.pressed {
            return false;
        }
        let inside = ctx
            .read_response(self.text)
            .is_some_and(|text| text.layer_id == layer);
        // egui's own single line gives focus away on Enter; its text of several lines keeps it.
        let left = ctx.memory(|memory| memory.focused().is_none());
        let line = left || keys::is_line(ctx, self.text);
        let asked = keys::entered(ctx, layer);
        let taken = !ctx.input(|input| input.key_pressed(Key::Enter));
        if !inside || !(asked || line && !taken) {
            return false;
        }
        ctx.input_mut(|input| keys::take_exact(input, Modifiers::NONE, Key::Enter));
        if left {
            ctx.memory_mut(|memory| memory.request_focus(self.text));
        }
        true
    }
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
            cancel_closes: true,
            submit_on_enter: false,
            draft: false,
        }
    }

    /// The dialog's place among the open overlays, for [`take_escape`](super::take_escape).
    pub(crate) fn id(&self) -> Id {
        self.id
    }

    /// Whether Cancel closes it (it does by default) or only reports its press, for a caller that
    /// asks first.
    pub(crate) fn cancel_closes(mut self, closes: bool) -> Self {
        self.cancel_closes = closes;
        self
    }

    /// Makes the panel `height` pixels tall (less where the viewport is shorter) and hands the
    /// body the height the header and footer leave, without padding or scrolling: for content
    /// that lays out and scrolls its own parts, as the settings dialog does.
    pub(crate) fn fill_body(mut self, height: f32) -> Self {
        self.fill = Some(height);
        self
    }

    setters! {
        /// The title: a heading that names the dialog (RC-DIALOG-4.1).
        title(title: impl Into<String>) = Some(title.into());
        /// Muted text under the title that describes the dialog.
        description(description: impl Into<String>) = Some(description.into());
        /// Names a dialog without a title (`aria-label`).
        label(label: impl Into<String>) = Some(label.into());
        /// The width (RC-DIALOG-1.4).
        size(size: DialogSize) = size;
        /// The tone: danger for a destructive decision, info, success or warning for news. Every
        /// tone but neutral tints the border; danger makes the primary action destructive.
        tone(tone: Tone) = tone;
        /// How the body lays out its content.
        body_layout(layout: BodyLayout) = layout;
        /// Adds a close button at the end of the header (RC-DIALOG-4.2).
        show_close_button(show: bool) => close_button = show;
        /// Controls at the end of the header row, after the title.
        header_actions(actions: impl FnOnce(&mut Ui) + 'a) = Some(Box::new(actions));
        /// Content at the start of the footer, before the actions.
        footer_content(content: impl FnOnce(&mut Ui) + 'a) = Some(Box::new(content));
        /// The primary action, rightmost in the footer (RC-DIALOG-5.1).
        primary_action(action: DialogAction) => primary = Some(action);
        /// The secondary action, between Cancel and the primary action.
        secondary_action(action: DialogAction) => secondary = Some(action);
        /// Cancel: `Some(action)` shows it (alone too), `None` hides it. By default it shows with a
        /// primary or secondary action, labelled "Cancel".
        cancel_action(action: Option<DialogAction>) => cancel =
            action.map_or(CancelSlot::Hidden, CancelSlot::Shown);
        /// A polite status in the footer (RC-DIALOG-5.5).
        status(status: impl Into<String>) = Some(status.into());
        /// An error in the footer, announced as an alert: an action that failed (RC-DIALOG-5.3).
        error(error: Option<impl Into<String>>) = error.map(Into::into);
        /// Refuses every way of dismissing it: Cancel and the close button are disabled, Escape and
        /// outside presses ignored; actions and the content can still close it (RC-DIALOG-2.3).
        dismiss_disabled(disabled: bool) => dismiss = !disabled;
        /// Ignores Escape (`isEscapeDismissDisabled`).
        escape_dismiss_disabled(disabled: bool) => escape_dismiss = !disabled;
        /// Ignores presses outside it (`isOutsideDismissDisabled`), for drafts and forms.
        outside_dismiss_disabled(disabled: bool) => outside_dismiss = !disabled;
        /// Floats at the end corner over a page it does not block (RC-DIALOG-8.1).
        non_modal(non_modal: bool) = non_modal;
        /// Places it flush against a viewport edge, as a sheet (RC-DIALOG-8.3).
        sheet(side: Edge) => side = Some(side);
        /// Enter in a single-line field runs the primary action when it can run, as a browser
        /// submits a form (RC-DIALOG-6.4). Off by default.
        submit_on_enter(submit: bool) = submit;
        /// Whether it holds what would be lost with it, such as typed text (RC-DIALOG-9): Escape,
        /// Cancel and the close button then ask "Discard what you typed?" first, and a press
        /// outside leaves it open. The primary action and the content close it as before.
        draft(draft: bool) = draft;
        /// Where focus starts (RC-DIALOG-3.1).
        initial_focus(focus: DialogFocus) => focus = focus;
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
            inner = content
                .take()
                .map(|content| with_section_level(ui, 2, |ui| content(ui, control)));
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
            memory::store(ctx, opened_id, (pass, initial));
        }
        let (opened, initial) =
            memory::load::<(u64, InitialFocus)>(ctx, opened_id).unwrap_or_default();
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
        // Enter, is left alone; a text box reads its keys first, and in a text of several lines
        // the chord is the text's own (RC-DIALOG-6.1).
        let in_text = || ctx.text_edit_focused() || lines_focused(ctx);
        if on_top && self.primary.is_some() && !in_text() {
            control.run_primary = take_submit();
        }
        let entry = (self.submit_on_enter && self.primary.is_some())
            .then(|| Entry::read(ctx, id, on_top))
            .flatten();
        let escape_dismiss = self.dismiss && self.escape_dismiss;
        let draft = self.draft;
        // Before a field reads the key, which would put its text back to what it was. egui has
        // dropped focus on it, and the question gives focus back to where it was.
        let mut asks = None;
        if draft {
            super::draft::hold(ctx, id);
            if escape_dismiss && on_top {
                focus.keep_through_escape(ctx);
                asks = super::take_escape(ctx, id).then_some(CloseReason::Escape);
            }
        }
        // A pending action holds it open against a press outside alone (RC-DIALOG-2.4).
        let outside_dismiss = self.dismiss && self.outside_dismiss && !self.pending() && !draft;
        let cancel_closes = self.cancel_closes;
        let size = self.size;
        let edge = self.side;
        let non_modal = self.non_modal;
        let layer_id = id.with("layer");
        let draw = |ui: &mut Ui, control: &mut DialogControl, parts: &mut Parts| {
            ui.set_opacity(opacity);
            let panel = panel_rect(ui.ctx(), id, screen, size, edge, non_modal);
            let filled = drawn_part(ui.ctx(), id, panel);
            ui.interact(filled, id.with("panel"), Sense::CLICK | Sense::DRAG);
            let mut child =
                ui.new_child(crate::common::column_in(panel).id_salt(id.with("panel-ui")));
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
                .constrain(false);
            area.show(ctx, |ui| {
                // The panel draws in a child that takes no room, so the area learns its size here
                // and the pointer finds its layer (RC-OVERLAY-1.4).
                let drawn = draw(ui, &mut control, &mut parts);
                ui.expand_to_include_rect(drawn);
            });
            false
        };
        let top = super::stack_touch(ctx, id);
        if top && primary_ready && !lines_focused(ctx) && take_submit() {
            control.run_primary = true;
        }
        let layer = LayerId::new(Order::Foreground, layer_id);
        if top && entry.is_some_and(|entry| entry.submits(ctx, layer)) {
            control.run_primary = true;
        }
        if control.run_primary && primary_ready && parts.action.is_none() {
            parts.action = Some(DialogActionKind::Primary);
        }
        let mut cancelled =
            parts.action == Some(DialogActionKind::Cancel) && cancel_closes || parts.close_clicked;
        if draft && cancelled {
            cancelled = false;
            parts.action = parts
                .action
                .filter(|action| *action != DialogActionKind::Cancel);
            asks = Some(CloseReason::CloseButton);
        }
        if let Some(reason) = asks {
            super::draft::ask(ctx, id, reason);
        }
        let discarded = draft.then(|| super::draft::answer(ctx, id)).flatten();
        let closed = settle(
            ctx,
            id,
            &focus,
            open,
            [control.close, cancelled],
            escape_dismiss && !draft,
            discarded.or((outside_dismiss && outside).then_some(CloseReason::Outside)),
        );
        if closed.is_some() {
            ctx.data_mut(|data| data.remove_temp::<(u64, InitialFocus)>(opened_id));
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
        let drawn = drawn_part(ui.ctx(), self.id, panel);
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
            describe_node(ui.ctx(), ui.layer_id().id, description);
        }
        let footer_id = self.id.with("footer-height");
        let footer_height = memory::load::<f32>(ui.ctx(), footer_id).unwrap_or(0.0);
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
        } else {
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
        }
        if self.has_footer() {
            let start = ui.cursor().min.y;
            ui.scope(|ui| {
                *ui.spacing_mut() = spacing.clone();
                self.footer(ui, &theme, focus_button, parts);
            });
            let height = ui.min_rect().bottom() - start;
            keep_size(ui, footer_id, footer_height, height, "a dialog's footer");
        }
    }

    fn header(&mut self, ui: &mut Ui, theme: &Theme, parts: &mut Parts) {
        let tokens = theme.tokens;
        let icon = if self.icon_set {
            self.icon
        } else {
            self.tone.glyph().filter(|_| self.tone != Tone::Danger)
        };
        let actions = self.header_actions.take();
        let this = &*self;
        // The header is as tall as what it holds, not egui's control height: the body starts
        // 8 + 4 px under the title (RC-DIALOG-1.2).
        let control = ui.spacing().interact_size.y;
        ui.spacing_mut().interact_size.y = 0.0;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            let reserve = if this.close_button { 36.0 } else { 0.0 }
                + if actions.is_some() { 120.0 } else { 0.0 };
            ui.allocate_ui_with_layout(
                vec2((ui.available_width() - reserve).max(80.0), 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    if let Some(title) = &this.title {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            if let Some(icon) = icon {
                                let size = tokens.icon_size_lg;
                                let (rect, _) =
                                    ui.allocate_exact_size(egui::Vec2::splat(size), Sense::hover());
                                let color = if this.tone == Tone::Neutral {
                                    theme.text()
                                } else {
                                    this.tone.color(theme)
                                };
                                icon.paint(ui.painter(), rect, color);
                            }
                            ui.add(Heading::new(title, 2));
                        });
                    }
                    if let Some(description) = &this.description {
                        ui.add_space(2.0);
                        muted_text(ui, description, tokens.font_size);
                    }
                },
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                // The caller's controls stand in rows of a control's height again.
                ui.spacing_mut().interact_size.y = control;
                if this.close_button {
                    parts.close_clicked = super::close_button(ui, this.dismiss);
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
        self.dismiss && self.shown_cancel().is_some_and(|cancel| cancel.enabled)
    }

    /// The Cancel button, when it shows.
    fn shown_cancel(&self) -> Option<DialogAction> {
        match &self.cancel {
            CancelSlot::Shown(cancel) => Some(cancel.clone()),
            CancelSlot::Default if self.primary.is_some() || self.secondary.is_some() => {
                Some(DialogAction::new(strings::CANCEL))
            }
            CancelSlot::Default | CancelSlot::Hidden => None,
        }
    }

    /// Whether one of its actions is running.
    fn pending(&self) -> bool {
        let pending = |action: &Option<DialogAction>| action.as_ref().is_some_and(|a| a.pending);
        pending(&self.primary) || pending(&self.secondary)
    }

    /// Whether the primary action shows and can run: neither action is running.
    fn primary_ready(&self) -> bool {
        !self.pending() && self.primary.as_ref().is_some_and(|action| action.enabled)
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
        let footer_content = self.footer_content.take();
        let this = &*self;
        let primary_pending = this.primary.as_ref().is_some_and(|action| action.pending);
        let secondary_pending = this.secondary.as_ref().is_some_and(|action| action.pending);
        let error = this.error.as_deref().map(|error| (error, true));
        let message = error.or(this.status.as_deref().map(|status| (status, false)));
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
                    if let Some((text, alert)) = message {
                        let color = if alert {
                            tokens.danger.color()
                        } else {
                            theme.muted()
                        };
                        let response = crate::common::text(
                            ui,
                            text,
                            theme.font(tokens.font_size_md, Weight::Regular),
                            color,
                        );
                        let (role, live) = if alert {
                            (Role::Alert, Live::Assertive)
                        } else {
                            (Role::Status, Live::Polite)
                        };
                        info_labeled(&response, role, true, text);
                        live_region(ui, response.id, role, live);
                    }
                    // The actions sit at the end but take focus in reading order (Cancel,
                    // secondary, primary), so they are laid out from the start after a space as
                    // wide as the room they left last pass.
                    let row = vec2(ui.available_width(), tokens.control_height_md);
                    let width_id = this.id.with("actions-width");
                    let last: f32 = memory::load(ui.ctx(), width_id).unwrap_or(0.0);
                    let actions = egui::Layout::left_to_right(egui::Align::Center);
                    ui.allocate_ui_with_layout(row, actions, |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        ui.add_space((ui.available_width() - last).max(0.0));
                        let start = ui.cursor().min.x;
                        if let Some(action) = this.shown_cancel() {
                            // `.ui-dialog__cancel[data-variant='secondary']` is the outline button in
                            // labs/shadcn/button.css.
                            let plain = match theme.flavor {
                                Flavor::Reference => Variant::Secondary,
                                Flavor::Shadcn => Variant::Outline,
                            };
                            let variant = action.variant.unwrap_or(plain);
                            let enabled = action.enabled && this.dismiss;
                            let action = action.enabled(enabled);
                            let response = action_button(ui, &action, variant, false);
                            if focus_button && this.focus == DialogFocus::Cancel {
                                response.request_focus();
                            }
                            if response.clicked() && action.enabled {
                                parts.action = Some(DialogActionKind::Cancel);
                            }
                        }
                        if let Some(action) = &this.secondary {
                            let variant = action.variant.unwrap_or(Variant::Secondary);
                            let response = action_button(ui, action, variant, primary_pending);
                            if response.clicked() && action.enabled && !action.pending {
                                parts.action = Some(DialogActionKind::Secondary);
                            }
                        }
                        if let Some(action) = &this.primary {
                            let variant = action.variant.unwrap_or(if this.tone == Tone::Danger {
                                Variant::Destructive
                            } else {
                                Variant::Primary
                            });
                            let response = action_button(ui, action, variant, secondary_pending);
                            if focus_button && this.focus == DialogFocus::Primary {
                                response.request_focus();
                            }
                            if response.clicked() && action.enabled && !action.pending {
                                parts.action = Some(DialogActionKind::Primary);
                            }
                        }
                        let width = ui.min_rect().right() - start;
                        keep_size(ui, width_id, last, width, "a dialog's actions");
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
/// flush against an edge as a sheet, or at the end corner when non-modal. Placed for the height it
/// drew at last pass, it reaches down as far as the content may grow, past the screen for a panel
/// that stands on its bottom ([`drawn_part`] is what it fills).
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
            Edge::Top => screen,
            Edge::Bottom => {
                let h = height.unwrap_or(screen.height() / 2.0).min(screen.height());
                Rect::from_min_size(pos2(screen.left(), screen.bottom() - h), screen.size())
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
        let max_height = 800.0_f32.min(room.height());
        let h = height.unwrap_or(200.0).min(max_height);
        return Rect::from_min_size(
            pos2(room.right() - width, room.bottom() - h),
            vec2(width, max_height),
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
    // The body has the panel's whole height limit wherever the panel stood last, also past the
    // screen: a tall one then takes its height at once, not half of the rest each frame.
    Rect::from_min_size(rect.min, vec2(width, max_height.max(h)))
}

/// The part of `panel` that the dialog `id` filled in the last pass.
fn drawn_part(ctx: &Context, id: Id, panel: Rect) -> Rect {
    let height = remembered_height(ctx, id).unwrap_or(panel.height());
    Rect::from_min_size(panel.min, vec2(panel.width(), height.min(panel.height())))
}

fn remembered_height(ctx: &Context, id: Id) -> Option<f32> {
    memory::load::<f32>(ctx, id.with("height"))
}

fn remember_height(ctx: &Context, id: Id, height: f32) {
    let old = remembered_height(ctx, id);
    if old.is_none_or(|old| (old - height).abs() > 0.5) {
        crate::common::lay_out_again(ctx, old.is_none(), "a dialog's height");
    }
    memory::store(ctx, id.with("height"), height);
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

    setters! {
        /// The message under the title, shown as text.
        message(message: impl Into<String>) = Some(message.into());
        /// `Danger` marks a destructive decision: the confirm action is destructive.
        tone(tone: Tone) = tone;
        /// The confirm action's label ("Confirm" by default).
        confirm_label(label: impl Into<String>) = label.into();
        /// Cancel's label; `None` leaves Cancel out, for a dialog that only needs acknowledging
        /// (RC-DIALOG-21.8).
        cancel_label(label: Option<impl Into<String>>) = label.map(Into::into);
        /// Adds a third action between Cancel and confirm (RC-DIALOG-21.6).
        secondary_action_label(label: impl Into<String>) => secondary_label = Some(label.into());
        /// Holds the confirm action pending while its work runs.
        pending(pending: bool) = pending;
        /// Holds the third action pending while its work runs.
        secondary_pending(pending: bool) = pending;
        /// The error of a confirm action that failed, in the footer.
        error(error: Option<impl Into<String>>) = error.map(Into::into);
        /// Focuses the confirm action on open instead of Cancel (RC-DIALOG-21.3).
        auto_focus_confirm(confirm: bool) = confirm;
        /// Refuses a press outside, which cancels otherwise (on by default, unlike
        /// [`Dialog::outside_dismiss_disabled`]).
        outside_dismiss_disabled(disabled: bool) => outside_dismiss = !disabled;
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
                muted_text(ui, message, theme.tokens.font_size);
                describe_node(ui.ctx(), ui.layer_id().id, message);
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
