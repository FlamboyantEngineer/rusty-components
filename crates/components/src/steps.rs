//! Steps: the ordered steps of a task and where each one stands (`specs/STEPS.md`).

use egui::{
    Align, CursorIcon, Rect, Response, Role, Sense, Stroke, Ui, UiBuilder, Vec2, pos2, vec2,
};
use rusty_theme::{Theme, Weight};

use crate::{
    Glyph,
    common::{focus_visible, galley, memory, paint_focus_halo, setters},
};

/// Where a step stands (`data-status`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StepStatus {
    /// Done: a check on the accent.
    Complete,
    /// The step the task is at.
    Current,
    /// Not reached yet.
    Upcoming,
    /// Failed: an error glyph in danger.
    Error,
    /// Passed over: a dashed marker and a minus.
    Skipped,
}

impl StepStatus {
    /// The status in words, read after a settled step's label.
    fn words(self) -> Option<&'static str> {
        match self {
            Self::Complete => Some("Completed"),
            Self::Error => Some("Has errors"),
            Self::Skipped => Some("Skipped"),
            Self::Current | Self::Upcoming => None,
        }
    }

    fn settled(self) -> bool {
        matches!(self, Self::Complete | Self::Error | Self::Skipped)
    }
}

/// One step of a [`Steps`] list.
#[must_use]
#[derive(Clone, Debug)]
pub struct Step {
    id: String,
    label: String,
    description: String,
    status: Option<StepStatus>,
    optional: bool,
    glyph: Option<Glyph>,
    enabled: bool,
}

impl Step {
    /// A step reported as `id`, labelled `label`.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            description: String::new(),
            status: None,
            optional: false,
            glyph: None,
            enabled: true,
        }
    }

    /// A muted line after the label.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }

    /// Its own status, which wins on every step but the current one, where only `Error` does
    /// (`Current` is ignored: the list's current step is the only current one).
    pub fn status(mut self, status: StepStatus) -> Self {
        self.status = Some(status).filter(|status| *status != StepStatus::Current);
        self
    }

    setters! {
        /// Shows "Optional" after the label.
        optional(optional: bool) = optional;
        /// A glyph in place of the number while the step is upcoming or current.
        glyph(glyph: Glyph) = Some(glyph);
        /// Whether a step that could be returned to can be pressed.
        enabled(enabled: bool) = enabled;
    }
}

/// The ordered steps of a task, the current one marked, settled steps that can be returned to
/// pressable (RC-STEPS-1 to RC-STEPS-3).
#[must_use = "show it with `steps.show(ui)`"]
#[derive(Clone, Debug)]
pub struct Steps {
    items: Vec<Step>,
    current: Option<String>,
    complete: bool,
    vertical: bool,
    compact: bool,
    pressable: bool,
    enabled: bool,
    name: String,
}

/// What [`Steps::show`] reports.
#[derive(Clone, Debug)]
pub struct StepsResponse {
    /// The whole list.
    pub response: Response,
    /// The id of the step pressed to return to it.
    pub action: Option<String>,
}

impl Steps {
    /// A horizontal list of `items`.
    pub fn new(items: impl IntoIterator<Item = Step>) -> Self {
        Self {
            items: items.into_iter().collect(),
            current: None,
            complete: false,
            vertical: false,
            compact: false,
            pressable: false,
            enabled: true,
            name: "Steps".to_owned(),
        }
    }

    setters! {
        /// The current step, by id: steps before it are complete and steps after it upcoming unless
        /// they have a status of their own.
        current(id: impl Into<String>) = Some(id.into());
        /// Every step complete, none current (RC-STEPS-1.2).
        complete(complete: bool) = complete;
        /// Steps under one another instead of side by side.
        vertical(vertical: bool) = vertical;
        /// Markers and connectors only, with the current step's label (or "Completed") under them.
        compact(compact: bool) = compact;
        /// Makes settled steps other than the current one buttons that report their id
        /// (RC-STEPS-2.1).
        pressable(pressable: bool) = pressable;
        /// Whether any step can be pressed (RC-STEPS-2.1).
        enabled(enabled: bool) = enabled;
        /// The list's name; "Steps" by default.
        name(name: impl Into<String>) = name.into();
    }

    /// Where the current step is; none once the list is complete.
    fn current_index(&self) -> Option<usize> {
        let current = self.current.as_ref().filter(|_| !self.complete)?;
        self.items.iter().position(|step| step.id == *current)
    }

    /// Each step's status, as RC-STEPS-1.2 resolves it.
    pub fn statuses(&self) -> Vec<StepStatus> {
        let current = self.current_index();
        self.items
            .iter()
            .enumerate()
            .map(|(index, step)| {
                if self.complete {
                    return step.status.unwrap_or(StepStatus::Complete);
                }
                match current {
                    Some(at) if at == index => {
                        if step.status == Some(StepStatus::Error) {
                            StepStatus::Error
                        } else {
                            StepStatus::Current
                        }
                    }
                    Some(at) => step.status.unwrap_or(if index < at {
                        StepStatus::Complete
                    } else {
                        StepStatus::Upcoming
                    }),
                    None => step.status.unwrap_or(StepStatus::Upcoming),
                }
            })
            .collect()
    }

    /// Shows the list.
    pub fn show(self, ui: &mut Ui) -> StepsResponse {
        crate::common::upright(ui, |ui| self.show_upright(ui))
    }

    /// [`Self::show`] in a layout that runs down from the top left.
    fn show_upright(self, ui: &mut Ui) -> StepsResponse {
        let statuses = self.statuses();
        let current = self.current_index();
        // Two lists in one place are two lists: the steps' ids go by the list's own place.
        let builder = UiBuilder::new()
            .id_salt(("steps", ui.next_auto_id()))
            .accessibility_role(Role::List)
            .accessibility_label(self.name.clone());
        let mut action = None;
        let response = ui
            .scope_builder(builder, |ui| {
                if self.vertical {
                    self.vertical_list(ui, &statuses, current, &mut action);
                } else {
                    self.horizontal_list(ui, &statuses, current, &mut action);
                }
                self.hand_focus_on(ui, &statuses, current);
            })
            .response;
        crate::common::access::placed(&response);
        StepsResponse { response, action }
    }

    /// Gives the focus of a step that was pressed, and as the current one is no button, to the
    /// nearest step that is, one before it first (RC-FOCUS-1.5).
    fn hand_focus_on(&self, ui: &Ui, statuses: &[StepStatus], current: Option<usize>) {
        let key = ui.scope_id().with("focused-step");
        let id_of = |index: usize| ui.scope_id().with(("step", index));
        let focused = ui.memory(egui::Memory::focused);
        let held = (0..self.items.len()).find(|&index| focused == Some(id_of(index)));
        let left = memory::load::<usize>(ui.ctx(), key);
        // egui takes the focus of the step as it draws it without a press.
        if let (None, Some(left)) = (focused, left)
            && current == Some(left)
        {
            let takes = |&index: &usize| {
                let settled = statuses.get(index).is_some_and(|status| status.settled());
                let enabled = self.items.get(index).is_some_and(|step| step.enabled);
                index != left && settled && enabled
            };
            let mut nearest = (0..left).rev().chain(left..self.items.len());
            if let Some(next) = nearest.find(takes)
                && self.pressable
                && self.enabled
            {
                ui.memory_mut(|memory| memory.request_focus(id_of(next)));
            }
        }
        match held {
            Some(index) => {
                memory::store_if_changed(ui.ctx(), key, index);
            }
            None if left.is_some() => ui.data_mut(|data| data.remove::<usize>(key)),
            None => {}
        }
    }

    fn horizontal_list(
        &self,
        ui: &mut Ui,
        statuses: &[StepStatus],
        current: Option<usize>,
        action: &mut Option<String>,
    ) {
        let theme = Theme::of(ui);
        let count = self.items.len().max(1);
        let width = ui.available_width();
        let column = width / count as f32;
        let top = ui.cursor().min;
        let mut bottom = top.y;
        for (index, (step, &status)) in self.items.iter().zip(statuses).enumerate() {
            let left = top.x + column * index as f32;
            let center = left + column / 2.0;
            // The marker, 20 px, with 2 px of padding above it.
            let marker = Rect::from_center_size(pos2(center, top.y + 12.0), Vec2::splat(20.0));
            if index + 1 < self.items.len() {
                // top: 12px; inset-inline-start: 50% + 13px; width: 100% - 26px.
                let color = if status == StepStatus::Complete {
                    theme.accent()
                } else {
                    theme.border_strong()
                };
                ui.painter().hline(
                    center + 13.0..=center + column - 13.0,
                    top.y + 12.0,
                    Stroke::new(1.0, color),
                );
            }
            let text_rect = Rect::from_min_max(
                pos2(left + 2.0, marker.max.y + 6.0),
                pos2(left + column - 2.0, f32::INFINITY),
            );
            let show_text = !self.compact;
            let (step_rect, pressed) = self.step(
                ui,
                index,
                step,
                status,
                current,
                marker,
                text_rect,
                show_text,
                Align::Center,
            );
            if pressed {
                *action = Some(step.id.clone());
            }
            bottom = bottom.max(step_rect.max.y);
        }
        if self.compact {
            let text = match current {
                Some(at) => self
                    .items
                    .get(at)
                    .map(|step| step.label.clone())
                    .unwrap_or_default(),
                None if self.complete => "Completed".to_owned(),
                None => String::new(),
            };
            let label = galley(
                ui,
                text,
                theme.font(theme.tokens.font_size_md, Weight::Regular),
            );
            let at = pos2(top.x, bottom + 6.0);
            ui.painter().galley(at, label.clone(), theme.text());
            bottom = at.y + label.size().y;
        }
        ui.allocate_rect(
            Rect::from_min_max(top, pos2(top.x + width, bottom + 2.0)),
            Sense::hover(),
        );
    }

    fn vertical_list(
        &self,
        ui: &mut Ui,
        statuses: &[StepStatus],
        current: Option<usize>,
        action: &mut Option<String>,
    ) {
        let theme = Theme::of(ui);
        let width = ui.available_width();
        let left = ui.cursor().min.x;
        let mut y = ui.cursor().min.y;
        for (index, (step, &status)) in self.items.iter().zip(statuses).enumerate() {
            let marker = Rect::from_min_size(pos2(left + 2.0, y + 2.0), Vec2::splat(20.0));
            let text_rect = Rect::from_min_max(
                pos2(marker.max.x + 8.0, marker.min.y),
                pos2(left + width, f32::INFINITY),
            );
            let show_text = !self.compact || current == Some(index);
            let (step_rect, pressed) = self.step(
                ui,
                index,
                step,
                status,
                current,
                marker,
                text_rect,
                show_text,
                Align::Min,
            );
            if pressed {
                *action = Some(step.id.clone());
            }
            y = step_rect.max.y.max(marker.max.y + 2.0) + 4.0;
            if index + 1 < self.items.len() {
                // A 16 px connector under the marker's centre (margin-inline-start: 12px).
                let color = if status == StepStatus::Complete {
                    theme.accent()
                } else {
                    theme.border_strong()
                };
                ui.painter()
                    .vline(left + 12.0, y..=y + 16.0, Stroke::new(1.0, color));
                y += 20.0;
            }
        }
        ui.allocate_rect(
            Rect::from_min_max(pos2(left, ui.cursor().min.y), pos2(left + width, y)),
            Sense::hover(),
        );
    }

    /// Draws one step: its marker, and its text in `text_rect` when `show_text`; returns the
    /// step's rect and whether it was pressed.
    #[expect(clippy::too_many_arguments, reason = "the two layouts place the parts")]
    fn step(
        &self,
        ui: &Ui,
        index: usize,
        step: &Step,
        status: StepStatus,
        current: Option<usize>,
        marker: Rect,
        text_rect: Rect,
        show_text: bool,
        align: Align,
    ) -> (Rect, bool) {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let font = theme.font(tokens.font_size_md, Weight::Regular);
        let small = theme.font(tokens.font_size_sm, Weight::Regular);
        let wrap = text_rect.width().max(1.0);
        let label_color = match status {
            StepStatus::Upcoming | StepStatus::Skipped => theme.muted(),
            StepStatus::Error => tokens.danger.color(),
            StepStatus::Complete | StepStatus::Current => theme.text(),
        };
        let layout = |text: &str, font: egui::FontId, color| {
            let mut job = egui::text::LayoutJob::simple(text.to_owned(), font, color, wrap);
            job.halign = align;
            ui.fonts_mut(|fonts| fonts.layout_job(job))
        };
        let mut lines = Vec::new();
        if show_text {
            lines.push(layout(&step.label, font, label_color));
            if step.optional {
                lines.push(layout("Optional", small.clone(), theme.muted()));
            }
            if !step.description.is_empty() {
                lines.push(layout(&step.description, small, theme.muted()));
            }
        }
        let text_height: f32 = lines.iter().map(|line| line.size().y).sum();
        let text_width = lines.iter().map(|line| line.size().x).fold(0.0, f32::max);
        let text_box = match align {
            Align::Center => Rect::from_center_size(
                pos2(text_rect.center().x, text_rect.min.y + text_height / 2.0),
                vec2(text_width, text_height),
            ),
            Align::Min | Align::Max => {
                Rect::from_min_size(text_rect.min, vec2(text_width, text_height))
            }
        };
        let step_rect = marker.union(text_box).expand(2.0);
        let can_press = self.pressable && status.settled() && current != Some(index);
        let enabled = self.enabled && step.enabled;
        let id = ui.scope_id().with(("step", index));
        let sense = crate::common::click_sense(can_press && enabled);
        let response = crate::common::press::once(ui.interact(step_rect, id, sense));
        let mut name = step.label.clone();
        if let Some(words) = status.words() {
            name = format!("{name} {words}");
        }
        if step.optional {
            name.push_str(" Optional");
        }
        if !step.description.is_empty() {
            name = format!("{name} {}", step.description);
        }
        let role = if can_press {
            Role::Button
        } else {
            Role::ListItem
        };
        // Only a button can be unavailable: a step to come is no control (RC-STEPS-3.3).
        crate::common::access::info_labeled(&response, role, !can_press || enabled, &name);
        let current_step = current == Some(index);
        if current_step {
            crate::common::access::accesskit_node(ui.ctx(), response.id, &mut |node| {
                node.set_aria_current(egui::accesskit::AriaCurrent::Step);
            });
        }
        let painter = ui.painter();
        if can_press && focus_visible(&response) {
            paint_focus_halo(
                painter,
                step_rect,
                rusty_theme::radius(tokens.radius_sm),
                &theme,
            );
        }
        // The marker: 20 px, a 1 px strong border, the number or a status glyph.
        let center = marker.center();
        let (fill, border, ink, width) = match status {
            StepStatus::Complete => (theme.accent(), theme.accent(), theme.on_fill(), 1.0),
            StepStatus::Current => (
                egui::Color32::TRANSPARENT,
                theme.accent_ink(),
                theme.accent_ink(),
                2.0,
            ),
            StepStatus::Error => (
                egui::Color32::TRANSPARENT,
                tokens.danger.color(),
                tokens.danger.color(),
                1.0,
            ),
            StepStatus::Upcoming | StepStatus::Skipped => (
                egui::Color32::TRANSPARENT,
                theme.border_strong(),
                theme.muted(),
                1.0,
            ),
        };
        painter.circle_filled(center, 10.0, fill);
        if status == StepStatus::Skipped {
            let points: Vec<egui::Pos2> = (0..=48)
                .map(|step| {
                    let angle = step as f32 / 48.0 * std::f32::consts::TAU;
                    center + vec2(angle.cos(), angle.sin()) * 9.5
                })
                .collect();
            painter.extend(egui::Shape::dashed_line(
                &points,
                Stroke::new(1.0, border),
                3.0,
                2.0,
            ));
        } else {
            crate::common::paint_ring(
                painter,
                center,
                10.0,
                egui::Color32::TRANSPARENT,
                Stroke::new(width, border),
            );
        }
        let glyph = match status {
            StepStatus::Complete => Some(Glyph::Check),
            StepStatus::Error => Some(Glyph::ExclamationCircle),
            StepStatus::Skipped => Some(Glyph::Minus),
            StepStatus::Current | StepStatus::Upcoming => step.glyph,
        };
        if let Some(glyph) = glyph {
            glyph.paint(
                painter,
                Rect::from_center_size(center, Vec2::splat(14.0)),
                ink,
            );
        } else {
            let weight = if status == StepStatus::Current {
                Weight::Strong
            } else {
                Weight::Regular
            };
            let number = galley(
                ui,
                (index + 1).to_string(),
                theme.font(tokens.font_size_xs, weight),
            );
            painter.galley(center - number.size() / 2.0, number, ink);
        }
        let mut y = text_box.min.y;
        let hovered = can_press && enabled && response.hovered();
        for (line, galley) in lines.into_iter().enumerate() {
            let x = match align {
                Align::Center => text_rect.center().x,
                Align::Min | Align::Max => text_rect.min.x,
            };
            let size = galley.size();
            if line == 0 && hovered {
                let start = if align == Align::Center {
                    x - size.x / 2.0
                } else {
                    x
                };
                painter.hline(
                    start..=start + size.x,
                    y + size.y - 2.0,
                    Stroke::new(1.0, label_color),
                );
            }
            painter.galley(pos2(x, y), galley, label_color);
            y += size.y;
        }
        if can_press && enabled {
            response.clone().on_hover_cursor(CursorIcon::PointingHand);
        }
        (step_rect, response.clicked())
    }
}
