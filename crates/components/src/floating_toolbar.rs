//! Floating toolbar: a row of controls floating over a box, such as selected text, that never
//! takes focus as it opens or moves (`specs/FLOATING-TOOLBAR.md`, after ui-components'
//! `FloatingToolbar`).

use egui::{
    Context, Frame, Id, Key, LayerId, Margin, Modifiers, Order, Rect, Response, Sense, Ui,
    WidgetInfo, accesskit::Role,
};
use rusty_theme::Theme;

use crate::common::{raised_frame, rove};
use crate::overlay::{Float, Placement, PlacementAlign};

/// What the toolbar remembers between frames.
#[derive(Clone, Copy, Debug, Default)]
struct ToolbarMemory {
    /// Focus was on one of its controls at the end of the last frame.
    focus_inside: bool,
    /// The last answer to "is the target in view", kept while the caller gives no target.
    in_view: bool,
    /// The last target, kept while the caller gives none.
    target: Option<Rect>,
}

/// What [`FloatingToolbar::show`] reports.
#[derive(Debug)]
pub struct FloatingToolbarResponse<R> {
    /// What the content returned, when the toolbar drew.
    pub inner: Option<R>,
    /// The toolbar row, when it drew.
    pub response: Option<Response>,
    /// An Escape pressed inside the toolbar that no control took (`onClose`): hide the toolbar
    /// and return focus.
    pub close: bool,
    /// Focus is on one of the toolbar's controls.
    pub has_focus: bool,
    /// Focus entered the toolbar this frame (`onFocus`).
    pub focus_entered: bool,
    /// Focus left the toolbar this frame (`onBlur`).
    pub focus_left: bool,
}

/// A toolbar row in a non-modal floating panel over a box (RC-FLOATING-TOOLBAR-1).
#[must_use = "show it with `.show(ui, …)`"]
#[derive(Clone, Debug)]
pub struct FloatingToolbar {
    id: Id,
    label: String,
    open: bool,
    target: Option<Rect>,
    clip: Option<Rect>,
    placement: Placement,
}

impl FloatingToolbar {
    /// An open toolbar named `label` (`aria-label`), placed `top start` against its target.
    /// `id_salt` is unique in the whole
    /// application: two at once that share a salt share one state, and `push_id` does not separate
    /// them.
    pub fn new(id_salt: impl std::hash::Hash + std::fmt::Debug, label: impl Into<String>) -> Self {
        Self {
            id: Id::unique(("rusty-floating-toolbar", id_salt)),
            label: label.into(),
            open: true,
            target: None,
            clip: None,
            placement: Placement::TOP.align(PlacementAlign::Start),
        }
    }

    /// Shows the toolbar (`isOpen`).
    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    /// The box the toolbar floats over, in the coordinates of the `ui` it is shown from, such as a
    /// selected text range (`getTargetRect`). `None` keeps the last box.
    pub fn target(mut self, target: Option<Rect>) -> Self {
        self.target = target;
        self
    }

    /// Where the target is visible, such as the scroller holding it; by default the clip of the
    /// `ui` the toolbar is shown from.
    pub fn clip(mut self, clip: Rect) -> Self {
        self.clip = Some(clip);
        self
    }

    /// The side and alignment against the target (`top start` by default).
    pub fn placement(mut self, placement: Placement) -> Self {
        self.placement = placement;
        self
    }

    /// Draws the toolbar over its target on a layer of its own, which blocks nothing and takes
    /// no focus; `content` adds the controls in a row. Shown from the `ui` the target is drawn
    /// in, so the toolbar hides while the target is scrolled out of view (RC-FLOATING-TOOLBAR-1.1).
    pub fn show<R>(
        self,
        ui: &Ui,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> FloatingToolbarResponse<R> {
        let ctx = ui.ctx().clone();
        let memory_id = self.id.with("memory");
        let mut memory: ToolbarMemory = ctx
            .data(|data| data.get_temp(memory_id))
            .unwrap_or_default();
        let layer = LayerId::new(Order::Foreground, self.id);
        let has_focus_now = focus_in_layer(&ctx, layer);
        // RC-FLOATING-TOOLBAR-1.2: egui drops focus on Escape before the pass runs, so an Escape
        // is read against last frame's focus; a menu open inside keeps its own Escape.
        let close = self.open
            && memory.focus_inside
            && !egui::Popup::is_any_open(&ctx)
            && !ctx.input(|input| {
                input
                    .events
                    .iter()
                    .any(|event| matches!(event, egui::Event::Ime(_)))
            })
            && ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));
        if let Some(target) = self.target {
            let on_screen = |rect| crate::common::layer::on_screen(&ctx, ui.layer_id(), rect);
            let target = on_screen(target);
            memory.target = Some(target);
            let clip = on_screen(self.clip.unwrap_or_else(|| ui.clip_rect()));
            let visible = clip.intersect(ctx.content_rect());
            memory.in_view =
                visible.intersects(target) || target.area() == 0.0 && visible.contains(target.min);
        }
        let shown = self.open
            && !close
            && memory.target.is_some()
            && (memory.in_view || memory.focus_inside);
        let mut result = FloatingToolbarResponse {
            inner: None,
            response: None,
            close,
            has_focus: false,
            focus_entered: false,
            focus_left: false,
        };
        if shown {
            let theme = Theme::of(ui);
            let float = Float {
                anchor: memory.target,
                placement: self.placement,
                // `DEFAULT_OVERLAY_GAP`.
                offset: 6.0,
                cross_offset: 0.0,
                flip: true,
                arrow: false,
                max_width: ctx.content_rect().width(),
                min_width: 0.0,
                frame: toolbar_frame(&theme),
            };
            let label = self.label.clone();
            let under = ui.layer_id();
            let (inner, _, _, _) = float.show_beside(&ctx, self.id, Order::Foreground, |ui| {
                ui.horizontal(|ui| {
                    // `.ui-floating-toolbar__row { gap: 2px }`.
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let roves = rove::begin(ui, self.id, rove::Rove::default()).leaving_to(under);
                    let inner = content(ui);
                    roves.end(ui);
                    inner
                })
            });
            let row = inner.response.interact(Sense::hover());
            crate::common::access::widget_info(&row, &|| {
                WidgetInfo::labeled(Role::Toolbar, true, &label)
            });
            result.inner = Some(inner.inner);
            result.response = Some(row);
            result.has_focus = shown && (has_focus_now || focus_in_layer(&ctx, layer));
        }
        result.focus_entered = result.has_focus && !memory.focus_inside;
        result.focus_left = !result.has_focus && memory.focus_inside;
        // A toolbar closed with focus inside forgets it, so it follows its target again.
        memory.focus_inside = result.has_focus;
        ctx.data_mut(|data| data.insert_temp(memory_id, memory));
        result
    }
}

/// `.ui-floating-toolbar`: raised, bordered, `--ref-radius`, the shadow, `padding: 2px 4px`.
fn toolbar_frame(theme: &Theme) -> Frame {
    raised_frame(
        theme,
        rusty_theme::radius(theme.tokens.radius),
        Margin::symmetric(4, 2),
    )
}

/// Whether the focused widget was drawn on `layer`.
fn focus_in_layer(ctx: &Context, layer: LayerId) -> bool {
    ctx.memory(egui::Memory::focused)
        .and_then(|id| ctx.read_response(id))
        .is_some_and(|response| response.layer_id == layer)
}
