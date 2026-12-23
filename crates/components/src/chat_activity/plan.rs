//! Chat plan: an ordered list of steps that each say where they stand (RC-CHAT-ACTIVITY-3).

use egui::{
    Align, Frame, Layout, Margin, Rect, Response, Sense, Stroke, Ui, Vec2, accesskit::Role, vec2,
};
use rusty_theme::{Theme, Weight};

use super::{show_announcements, throttled_announce};
use crate::{Glyph, Spinner, strings};

/// Where a plan step stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub enum PlanStepStatus {
    /// Not started.
    #[default]
    Pending,
    /// Under way: the current step.
    InProgress,
    /// Done.
    Done,
    /// Failed.
    Failed,
    /// Skipped.
    Skipped,
}

impl PlanStepStatus {
    /// The status's name in the strings.
    fn key(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::InProgress => "in-progress",
            Self::Done => "done",
            Self::Failed => "failed",
            Self::Skipped => "skipped",
        }
    }
}

/// One step of a plan.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub struct ChatPlanStep {
    /// Identifies the step across updates.
    pub id: String,
    /// What the step does.
    pub label: String,
    /// Where it stands.
    pub status: PlanStepStatus,
}

impl ChatPlanStep {
    /// A step `id` reading `label`.
    pub fn new(id: impl Into<String>, label: impl Into<String>, status: PlanStepStatus) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            status,
        }
    }
}

/// An assistant's plan: a card with its title and progress over the steps in order
/// (RC-CHAT-ACTIVITY-3).
#[must_use = "show it with `.show(ui)`"]
pub struct ChatPlan<'a> {
    id_salt: egui::IdSalt,
    title: Option<&'a str>,
    steps: &'a [ChatPlanStep],
}

impl<'a> ChatPlan<'a> {
    /// A plan of `steps`; `id_salt` tells plans apart.
    pub fn new(id_salt: impl std::hash::Hash + std::fmt::Debug, steps: &'a [ChatPlanStep]) -> Self {
        Self {
            id_salt: egui::IdSalt::new(id_salt),
            title: None,
            steps,
        }
    }

    /// A title above the steps.
    pub fn title(mut self, title: Option<&'a str>) -> Self {
        self.title = title.filter(|title| !title.is_empty());
        self
    }

    /// Draws the plan and announces the steps whose status changed.
    pub fn show(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let id = ui.make_persistent_id(("chat-plan", &self.id_salt));
        let done = self
            .steps
            .iter()
            .filter(|step| step.status == PlanStepStatus::Done)
            .count();
        let progress = strings::chat_plan_progress(done, self.steps.len());
        let name = self.title.unwrap_or(strings::CHAT_PLAN).to_owned();
        // .ui-chat-plan { padding: 10px 12px; border; radius-lg; background: canvas; gap: 6px }
        let frame = Frame::new()
            .inner_margin(Margin::symmetric(12, 10))
            .stroke(Stroke::new(1.0, theme.border()))
            .corner_radius(rusty_theme::radius(tokens.radius_lg))
            .fill(theme.canvas());
        let shown = frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 6.0;
            header(ui, self.title, &progress);
            let list = ui
                .scope(|ui| {
                    // .ui-chat-plan__list { gap: 4px }
                    ui.spacing_mut().item_spacing.y = 4.0;
                    for step in self.steps {
                        plan_step(ui, step);
                    }
                })
                .response;
            let node = list.id;
            let described = progress.clone();
            ui.ctx().accesskit_node_builder(node, |node| {
                node.set_role(Role::List);
                node.set_label(name.as_str());
                node.set_description(described);
            });
            list
        });
        let current: Vec<(String, String, PlanStepStatus)> = self
            .steps
            .iter()
            .map(|step| (step.id.clone(), step.label.clone(), step.status))
            .collect();
        throttled_announce(ui, id.with("announce"), current, |announced, current| {
            let announced = announced?;
            let changes: Vec<String> = current
                .iter()
                .filter(|(id, _, status)| {
                    let before = announced
                        .iter()
                        .find(|(other, _, _)| other == id)
                        .map_or(PlanStepStatus::Pending, |(_, _, status)| *status);
                    before != *status
                })
                .map(|(_, label, status)| strings::chat_plan_change(label, status.key()))
                .collect();
            (!changes.is_empty()).then(|| strings::chat_plan_changed(&changes))
        });
        show_announcements(ui, id.with("announce"));
        shown.response
    }
}

/// The title and the progress, spread apart and wrapping (`.ui-chat-plan__header`).
fn header(ui: &mut Ui, title: Option<&str>, progress: &str) {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    ui.horizontal_wrapped(|ui| {
        if let Some(title) = title {
            let font = theme.font(tokens.font_size_md, Weight::Strong);
            ui.add(
                egui::Label::new(egui::RichText::new(title).font(font).color(theme.text())).wrap(),
            );
        }
        let font = theme.font(tokens.font_size_sm, Weight::Regular);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                egui::RichText::new(progress)
                    .font(font)
                    .color(theme.muted()),
            );
        });
    });
}

/// One step: its status glyph or a spinner, then its label (`.ui-chat-plan__step`).
fn plan_step(ui: &mut Ui, step: &ChatPlanStep) {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let (glyph_color, label_color) = match step.status {
        PlanStepStatus::Done => (tokens.success.color(), theme.text()),
        PlanStepStatus::Failed => (tokens.danger.color(), theme.text()),
        PlanStepStatus::InProgress => (tokens.accent.color(), theme.text()),
        PlanStepStatus::Pending | PlanStepStatus::Skipped => (theme.muted(), theme.muted()),
    };
    let weight = if step.status == PlanStepStatus::InProgress {
        Weight::Medium
    } else {
        Weight::Regular
    };
    let font = theme.font(tokens.font_size_md, weight);
    let mut text = egui::RichText::new(&step.label)
        .font(font)
        .color(label_color);
    if step.status == PlanStepStatus::Skipped {
        text = text.strikethrough();
    }
    // .ui-chat-plan__step { gap: 8px }; .ui-chat-plan__glyph { 16px }
    let icon = 16.0;
    let gap = 8.0;
    let width = ui.available_width();
    let galley = egui::WidgetText::from(text).into_galley(
        ui,
        Some(egui::TextWrapMode::Wrap),
        (width - icon - gap).max(0.0),
        egui::TextStyle::Body,
    );
    let height = galley.size().y.max(icon);
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let icon_rect = Rect::from_min_size(
        rect.min + vec2(0.0, (height - icon) / 2.0),
        Vec2::splat(icon),
    );
    match step.status {
        PlanStepStatus::InProgress => {
            // .ui-chat-plan__spinner { margin: 1px }
            Spinner::new()
                .size(icon - 2.0)
                .color(glyph_color)
                .paint(ui, icon_rect.shrink(1.0));
        }
        status @ (PlanStepStatus::Pending
        | PlanStepStatus::Done
        | PlanStepStatus::Failed
        | PlanStepStatus::Skipped) => {
            let glyph = match status {
                PlanStepStatus::Done => Glyph::CheckCircle,
                PlanStepStatus::Failed => Glyph::ExclamationCircle,
                PlanStepStatus::Skipped => Glyph::MinusCircle,
                PlanStepStatus::Pending | PlanStepStatus::InProgress => {
                    Glyph::EllipsisHorizontalCircle
                }
            };
            glyph.paint(ui.painter(), icon_rect, glyph_color);
        }
    }
    ui.painter().galley(
        egui::pos2(
            rect.min.x + icon + gap,
            rect.min.y + (height - galley.size().y) / 2.0,
        ),
        galley,
        label_color,
    );
    let name = format!(
        "{}, {}",
        step.label,
        strings::chat_plan_step_status(step.status.key())
    );
    let current = step.status == PlanStepStatus::InProgress;
    crate::common::access::info_labeled(&response, Role::ListItem, true, &name);
    if current {
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_aria_current(egui::accesskit::AriaCurrent::Step);
        });
    }
}
