//! Tour (`specs/TOUR.md`).

use crate::common::{access::info_labeled, memory};
use crate::strings;
use egui::{Color32, Context, CornerRadius, Id, Margin, Order, Rect, Stroke, Ui, accesskit::Role};
use rusty_theme::{Size, Theme, Weight};

use super::{
    Float, Focus, InitialFocus, Placement, blocking_layer, muted_text, panel_frame, stack_touch,
    take_escape,
};
use crate::{Button, Variant};

/// What a step points at.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum TourTarget {
    /// The widget with this id, looked up each pass, so it follows the widget as it moves.
    Widget(Id),
    /// A rectangle on the screen.
    Rect(Rect),
    /// Nothing: the step shows at the centre of the screen, without an arrow.
    #[default]
    None,
}

/// One step of a tour: a title, its content and what it points at (RC-TOUR-1.1).
#[derive(Clone, Debug, PartialEq)]
pub struct TourStep {
    /// The heading, which names the step's dialog.
    pub title: String,
    /// The text under it.
    pub content: String,
    /// What the step points at.
    pub target: TourTarget,
    /// The side and alignment against the target (`bottom` by default).
    pub placement: Placement,
}

impl TourStep {
    /// A step titled `title` saying `content`.
    pub fn new(title: impl Into<String>, content: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            content: content.into(),
            target: TourTarget::None,
            placement: Placement::BOTTOM,
        }
    }

    /// Points the step at `target`.
    #[must_use]
    pub fn target(mut self, target: TourTarget) -> Self {
        self.target = target;
        self
    }

    /// Places the step against its target.
    #[must_use]
    pub fn placement(mut self, placement: Placement) -> Self {
        self.placement = placement;
        self
    }
}

/// What a tour reports.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TourResponse {
    /// The step shown after a move this pass (`onStepChange`).
    pub step_changed: Option<usize>,
    /// The reader finished the tour this pass (`onFinish`).
    pub finished: bool,
    /// The reader skipped the tour at this step this pass (`onSkip`), by Skip or Escape.
    pub skipped: Option<usize>,
}

/// Walks the reader through steps, each a small dialog against an element with a spotlight over
/// it; Next, Back, Skip, and Finish on the last (RC-TOUR-1, RC-TOUR-2).
#[must_use = "show it with `.show(ctx, &mut open, &mut step)`"]
pub struct Tour<'a> {
    id: Id,
    steps: &'a [TourStep],
    non_modal: bool,
    persist_key: Option<String>,
}

impl<'a> Tour<'a> {
    /// A tour keyed by `id_salt` through `steps`.
    pub fn new(id_salt: impl std::hash::Hash + std::fmt::Debug, steps: &'a [TourStep]) -> Self {
        Self {
            id: Id::unique(id_salt),
            steps,
            non_modal: false,
            persist_key: None,
        }
    }

    /// Leaves the page usable while the tour runs, so the reader can try the target
    /// (RC-TOUR-3.2).
    pub fn non_modal(mut self, non_modal: bool) -> Self {
        self.non_modal = non_modal;
        self
    }

    /// Remembers in egui's memory that the tour was finished or skipped (persisted with the
    /// `persistence` feature), for [`Tour::completed`] (RC-TOUR-3.1).
    pub fn persist_key(mut self, key: impl Into<String>) -> Self {
        self.persist_key = Some(key.into());
        self
    }

    /// Whether the tour stored under `key` was finished or skipped.
    pub fn completed(ctx: &Context, key: &str) -> bool {
        memory::load_kept(ctx, completion_id(key)).unwrap_or(false)
    }

    /// Forgets that the tour stored under `key` was completed, so it can open again.
    pub fn reset_completed(ctx: &Context, key: &str) {
        ctx.data_mut(|data| data.remove::<bool>(completion_id(key)));
    }

    /// Shows step `step` while `open`. Finishing or skipping sets `open` false; Next and Back
    /// move `step`. A closed tour's step returns to 0 (RC-TOUR-2.4).
    pub fn show(self, ctx: &Context, open: &mut bool, step: &mut usize) -> TourResponse {
        let mut response = TourResponse::default();
        let focus = Focus::new(self.id);
        if !*open || self.steps.is_empty() {
            focus.close(ctx);
            return response;
        }
        focus.open(ctx);
        stack_touch(ctx, self.id);
        let count = self.steps.len();
        *step = (*step).min(count - 1);
        let Some(current) = self.steps.get(*step) else {
            focus.close(ctx);
            return response;
        };
        let target = match current.target {
            TourTarget::Widget(id) => ctx
                .read_response(id)
                .filter(|response| response.interact_rect.is_positive())
                .map(|response| {
                    crate::common::layer::on_screen(ctx, response.layer_id, response.rect)
                }),
            TourTarget::Rect(rect) => Some(rect),
            TourTarget::None => None,
        }
        // A target out of sight, scrolled out of its area or beyond the window, points nowhere: the
        // step shows in the middle, where its buttons can be reached (RC-TOUR-1.5).
        .map(|target| target.intersect(ctx.content_rect()))
        .filter(|target| !target.is_negative());
        let theme = Theme::of_ctx(ctx);
        let float = Float {
            anchor: target,
            placement: current.placement,
            offset: super::popover::POPOVER_ARROW_OFFSET + 4.0,
            cross_offset: 0.0,
            flip: true,
            arrow: target.is_some(),
            // `.ui-tour`: min(300px, 100vw - 24px) wide; the dialog's padding 12px.
            max_width: 300.0_f32.min(ctx.content_rect().width() - 24.0),
            min_width: 300.0_f32.min(ctx.content_rect().width() - 24.0),
            frame: panel_frame(&theme, Margin::same(12)),
        };
        // `.ui-tour__spotlight { transition: top, left, width, height var(--ref-duration) ease }`:
        // the spotlight glides from one step's target to the next (RC-TOUR-1.4).
        let target = target.map(|target| {
            crate::motion::tween(
                ctx,
                self.id.with("spotlight-rect"),
                target,
                theme.tokens.duration,
                crate::motion::Ease::Smooth,
            )
        });
        let mut action = None;
        let step_index = *step;
        // Each step is a fresh dialog: focus moves to it.
        let step_focus = Focus::new(self.id.with(("step", step_index)));
        step_focus.open_part(ctx);
        let panel = |ui: &mut Ui, action: &mut Option<Action>| {
            focus.draws_in(ui);
            dialog(ui, &step_focus, current, step_index, count, &theme, action);
        };
        let float_id = self.id.with("panel");
        if self.non_modal {
            spotlight_layer(ctx, self.id, target, &theme);
            float.show_beside(ctx, float_id, Order::Foreground, |ui| {
                panel(ui, &mut action);
            });
        } else {
            let (rect, side, known) = float.place(ctx, float_id);
            blocking_layer(
                ctx,
                self.id.with("layer"),
                Order::Foreground,
                Color32::TRANSPARENT,
                true,
                |ui, _| {
                    paint_spotlight(ui, target, &theme);
                    float.draw(ui, float_id, rect, side, known, |ui| panel(ui, &mut action));
                },
            );
        }
        if action.is_none() && take_escape(ctx, self.id) {
            action = Some(Action::Skip);
        }
        match action {
            Some(Action::Next) if step_index + 1 < count => {
                *step += 1;
                response.step_changed = Some(*step);
                Focus::new(self.id.with(("step", step_index))).close(ctx);
            }
            Some(Action::Back) if step_index > 0 => {
                *step -= 1;
                response.step_changed = Some(*step);
                Focus::new(self.id.with(("step", step_index))).close(ctx);
            }
            Some(Action::Next) => {
                response.finished = true;
            }
            Some(Action::Skip) => {
                response.skipped = Some(step_index);
            }
            _ => {}
        }
        if response.finished || response.skipped.is_some() {
            *open = false;
            *step = 0;
            Focus::new(self.id.with(("step", step_index))).close(ctx);
            focus.close(ctx);
            if let Some(key) = &self.persist_key {
                memory::store_kept(ctx, completion_id(key), true, true);
            }
            ctx.request_repaint();
        }
        response
    }
}

fn completion_id(key: &str) -> Id {
    Id::unique(("rusty-components/tour", key))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Next,
    Back,
    Skip,
}

/// The step's dialog: title and position, content, then Skip, Back and Next or Finish.
fn dialog(
    ui: &mut Ui,
    focus: &Focus,
    step: &TourStep,
    index: usize,
    count: usize,
    theme: &Theme,
    action: &mut Option<Action>,
) {
    let tokens = theme.tokens;
    let progress = format!("{} of {count}", index + 1);
    focus.anchor(ui, Role::Dialog, &step.title, InitialFocus::Dialog);
    // `.ui-tour__dialog`: 8 px gaps.
    ui.spacing_mut().item_spacing.y = 8.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let title = ui.add(
            egui::Label::new(
                egui::RichText::new(&step.title)
                    .font(theme.font(tokens.font_size, Weight::Strong))
                    .color(theme.text()),
            )
            .wrap(),
        );
        info_labeled(&title, Role::Heading, true, &step.title);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            muted_text(ui, &progress, tokens.font_size_sm);
        });
    });
    if !step.content.is_empty() {
        ui.add(
            egui::Label::new(
                egui::RichText::new(&step.content)
                    .font(theme.font(tokens.font_size, Weight::Regular))
                    .color(theme.text()),
            )
            .wrap(),
        );
    }
    let last = index + 1 == count;
    // `.ui-tour__footer`: Skip at the start, Back and Next at the end, 8 px apart.
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        if !last
            && ui
                .add(
                    Button::new(strings::SKIP)
                        .variant(Variant::Ghost)
                        .size(Size::Sm),
                )
                .clicked()
        {
            *action = Some(Action::Skip);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let next = if last { strings::FINISH } else { strings::NEXT };
            if ui
                .add(Button::new(next).variant(Variant::Primary).size(Size::Sm))
                .clicked()
            {
                *action = Some(Action::Next);
            }
            if index > 0
                && ui
                    .add(
                        Button::new(strings::BACK)
                            .variant(Variant::Secondary)
                            .size(Size::Sm),
                    )
                    .clicked()
            {
                *action = Some(Action::Back);
            }
        });
    });
}

/// The spotlight on a layer of its own that takes no presses, for a non-modal tour.
fn spotlight_layer(ctx: &Context, id: Id, target: Option<Rect>, theme: &Theme) {
    let screen = ctx.content_rect();
    egui::Area::new(id.with("spotlight"))
        .order(Order::Middle)
        .fixed_pos(screen.min)
        .constrain(false)
        .interactable(false)
        .show(ctx, |ui| paint_spotlight(ui, target, theme));
}

/// Dims the screen but the target, ringed in `--ref-accent-ink` 4 px wide (`.ui-tour__spotlight`);
/// without a target the whole screen dims (RC-TOUR-1.3).
fn paint_spotlight(ui: &Ui, target: Option<Rect>, theme: &Theme) {
    let screen = ui.ctx().content_rect();
    let scrim = theme.tokens.scrim.color();
    let painter = ui.painter();
    let Some(target) = target else {
        painter.rect_filled(screen, 0.0, scrim);
        return;
    };
    let hole = target;
    for rect in [
        Rect::from_min_max(screen.min, egui::pos2(screen.right(), hole.top())),
        Rect::from_min_max(egui::pos2(screen.left(), hole.bottom()), screen.max),
        Rect::from_min_max(
            egui::pos2(screen.left(), hole.top()),
            egui::pos2(hole.left(), hole.bottom()),
        ),
        Rect::from_min_max(
            egui::pos2(hole.right(), hole.top()),
            egui::pos2(screen.right(), hole.bottom()),
        ),
    ] {
        if rect.is_positive() {
            painter.rect_filled(rect, 0.0, scrim);
        }
    }
    let corner: CornerRadius = rusty_theme::radius(theme.tokens.radius);
    painter.rect_stroke(
        hole.expand(2.0),
        corner,
        Stroke::new(4.0, theme.accent_ink()),
        egui::StrokeKind::Middle,
    );
}
