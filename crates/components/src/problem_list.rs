//! Problem list: a summary of validation problems at the top of a form or document
//! (`specs/PROBLEM-LIST.md`, after ui-components' `ProblemList`).

use std::fmt;

use egui::{
    Frame, Id, IdSalt, Margin, Rect, Response, RichText, Sense, Stroke, Ui, Vec2, WidgetInfo,
    accesskit, pos2, vec2,
};
use rusty_theme::{Theme, Weight};

use crate::common::access::{accesskit_node, widget_info};
use crate::{
    Glyph, Heading, Problem, Severity,
    common::{
        focus_visible, galley, live_region,
        memory::{keep_drawn, recall_drawn},
        near_view, paint_focus_halo,
    },
    heading::next_level,
    list_view::AUTO_VIRTUALIZE_ROWS,
    strings,
};

/// A summary of problems, as ui-components' `ProblemList` (RC-PROBLEM-LIST-1): a heading, the
/// count of errors and warnings, and each problem with its severity, field label and message.
/// Choosing a problem moves focus to its field. Inside a [`crate::Form`] it lists the problems
/// the form's fields show, unless given its own.
#[must_use = "show it with `.show(ui)`"]
pub struct ProblemList<'a> {
    title: Option<String>,
    problems: Option<&'a [Problem]>,
    actions: bool,
    id_salt: Option<IdSalt>,
}

/// What [`ProblemList::show`] reports.
pub struct ProblemListResponse {
    /// The whole list.
    pub response: Response,
    /// The problem chosen this frame, by id (`onAction`).
    pub action: Option<String>,
}

impl fmt::Debug for ProblemListResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProblemListResponse")
            .field("action", &self.action)
            .finish_non_exhaustive()
    }
}

impl Default for ProblemList<'_> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a> ProblemList<'a> {
    /// A list of the problems of the form around it.
    pub fn new() -> Self {
        Self {
            title: None,
            problems: None,
            actions: false,
            id_salt: None,
        }
    }

    /// The heading; "Problems" by default.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Lists these problems instead of the form's, such as a document's checks.
    pub fn problems(mut self, problems: &'a [Problem]) -> Self {
        self.problems = Some(problems);
        self
    }

    /// Makes every problem a button that reports its id, also one without a target
    /// (`onAction`).
    pub fn actions(mut self, actions: bool) -> Self {
        self.actions = actions;
        self
    }

    /// Names the list's kept state.
    pub fn id_salt(mut self, id_salt: impl std::hash::Hash + fmt::Debug) -> Self {
        self.id_salt = Some(IdSalt::new(id_salt));
        self
    }

    /// Draws the list.
    pub fn show(self, ui: &mut Ui) -> ProblemListResponse {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let form_problems;
        let problems: &[Problem] = if let Some(problems) = self.problems {
            problems
        } else {
            form_problems = crate::form::problems(ui).unwrap_or_default();
            &form_problems
        };
        let id = ui.make_persistent_id(self.id_salt.unwrap_or_else(|| IdSalt::new("problem-list")));
        let pending: Option<Id> = ui.data_mut(|data| {
            let target = data.get_temp(id.with("focus"));
            data.remove::<Id>(id.with("focus"));
            target
        });
        if let Some(target) = pending {
            crate::form::focus_field(ui.ctx(), target);
        }
        let errors = problems
            .iter()
            .filter(|problem| problem.severity_of() == Severity::Error)
            .count();
        let warnings = problems.len() - errors;
        // `.ui-problem-list[data-severity]`: the worst severity's tone, success while empty.
        let tone = if errors > 0 {
            tokens.danger.color()
        } else if warnings > 0 {
            tokens.warning.color()
        } else if problems.is_empty() {
            tokens.success.color()
        } else {
            theme.border_strong()
        };
        let title = self
            .title
            .clone()
            .unwrap_or_else(|| strings::PROBLEMS.to_owned());
        let level = next_level(ui);
        let mut action = None;
        // `.ui-problem-list { padding: 10px 12px; border; radius; margin-bottom: 12px }`.
        let frame = Frame::new()
            .fill(Theme::mix(theme.surface(), tone, tokens.tint_subtle))
            .stroke(Stroke::new(
                1.0,
                Theme::mix(theme.border(), tone, tokens.tint_border),
            ))
            .corner_radius(rusty_theme::radius(tokens.radius))
            .inner_margin(Margin::symmetric(12, 10));
        let response = frame
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                ui.add(
                    Heading::new(&title, level).font(theme.font(tokens.font_size, Weight::Strong)),
                );
                // `.ui-problem-list__summary { margin-top: 2px; color: muted }`, a status that
                // stays in the document.
                ui.add_space(2.0);
                let summary = strings::problem_count(errors, warnings);
                let text = galley(
                    ui,
                    RichText::new(&summary).color(theme.muted()),
                    theme.font(tokens.font_size_md, Weight::Regular),
                );
                let (rect, status) = ui.allocate_exact_size(text.size(), Sense::hover());
                ui.painter().galley(rect.min, text, theme.muted());
                widget_info(&status, &|| {
                    WidgetInfo::labeled(egui::Role::Label, true, &summary)
                });
                live_region(
                    ui,
                    status.id,
                    accesskit::Role::Status,
                    accesskit::Live::Polite,
                );
                accesskit_node(ui.ctx(), status.id, &mut |node| {
                    node.set_label(summary.as_str());
                });
                if problems.is_empty() {
                    return;
                }
                // `.ui-problem-list__items { margin-top: 8px; gap: 2px }`.
                ui.add_space(8.0);
                let windowed = problems.len() > AUTO_VIRTUALIZE_ROWS;
                for problem in problems {
                    if let Some(chosen) = self.item(ui, &theme, id, problem, windowed) {
                        action = Some(chosen);
                    }
                    ui.add_space(2.0);
                }
            })
            .response;
        // `.ui-problem-list { margin-bottom: 12px }`.
        ui.add_space(12.0);
        ProblemListResponse { response, action }
    }

    /// One problem: its glyph, its label and message, a button when it leads somewhere. In a
    /// `windowed` list one far from the view, without focus, only takes its room.
    fn item(
        &self,
        ui: &mut Ui,
        theme: &Theme,
        id: Id,
        problem: &Problem,
        windowed: bool,
    ) -> Option<String> {
        let tokens = theme.tokens;
        let font = theme.font(tokens.font_size_md, Weight::Regular);
        let strong = theme.font(tokens.font_size_md, Weight::Strong);
        let (glyph, tone, lead) = match problem.severity_of() {
            Severity::Error => (
                Glyph::ExclamationCircle,
                tokens.danger.color(),
                strings::ERROR_LEAD,
            ),
            Severity::Warning => (
                Glyph::WarningTriangle,
                tokens.warning.color(),
                strings::WARNING_LEAD,
            ),
        };
        let width = ui.available_width();
        // `.ui-icon`: 16 pixels.
        let icon = 16.0;
        // `.ui-problem-list__jump { padding: 2px 4px; gap: 6px }`.
        let text_width = (width - 8.0 - icon - 6.0).max(0.0);
        let item_id = id.with(("problem", problem.id()));
        // A row out of view takes the room its text took last, without laying it out again.
        let text = Id::unique((
            problem.label_of(),
            problem.message(),
            &font,
            width.to_bits(),
            ui.ctx().pixels_per_point().to_bits(),
        ));
        let place = ui.cursor().min;
        let kept = recall_drawn::<(Id, Vec2)>(ui.ctx(), item_id)
            .filter(|(of, _)| *of == text)
            .map(|(_, size)| size);
        if windowed
            && let Some(size) = kept
            && !near_view(ui, size)
            && !ui.memory(|memory| memory.has_focus(item_id))
        {
            ui.allocate_space(vec2(width, size.y));
            return None;
        }
        let hidden = kept
            .filter(|size| !ui.is_rect_visible(Rect::from_min_size(place, vec2(width, size.y))));
        let (size, texts) = if let Some(size) = hidden {
            (size, None)
        } else {
            let label = problem
                .label_of()
                .map(|label| galley(ui, format!("{label}:"), strong.clone()));
            let label_width = label.as_ref().map_or(0.0, |label| label.size().x + 6.0);
            let message = ui.fonts_mut(|fonts| {
                let mut job = egui::text::LayoutJob::default();
                job.wrap.max_width = text_width;
                if label_width > 0.0 {
                    job.append(
                        "",
                        label_width,
                        egui::TextFormat::simple(font.clone(), theme.text()),
                    );
                }
                job.append(
                    problem.message(),
                    0.0,
                    egui::TextFormat::simple(font.clone(), theme.text()),
                );
                fonts.layout_job(job)
            });
            let content_width = 8.0 + icon + 6.0 + label_width + message.size().x;
            let size = vec2(content_width.min(width), message.size().y.max(icon) + 4.0);
            if kept != Some(size) {
                keep_drawn(ui.ctx(), item_id, (text, size));
            }
            (size, Some((label, label_width, message)))
        };
        let (rect, _) = ui.allocate_exact_size(vec2(width, size.y), Sense::hover());
        let target = problem.target_of();
        let pressable = target.is_some() || self.actions;
        let hit = Rect::from_min_size(rect.min, size);
        let response = crate::common::press::once(ui.interact(
            hit,
            item_id,
            if pressable {
                Sense::click()
            } else {
                Sense::hover()
            },
        ));
        let role = if pressable {
            egui::Role::Button
        } else {
            egui::Role::ListItem
        };
        widget_info(&response, &|| {
            let name = [Some(lead), problem.label_of(), Some(problem.message())];
            let name: Vec<&str> = name.into_iter().flatten().collect();
            WidgetInfo::labeled(role, true, name.join(" "))
        });
        let mut chosen = None;
        if pressable && response.clicked() {
            if let Some(target) = target {
                // Focus moves next frame: a text box that has focus drops it on any press in the
                // frame of the press, which would undo a request made now.
                ui.data_mut(|data| data.insert_temp(id.with("focus"), target));
                ui.ctx().request_repaint();
            }
            chosen = Some(problem.id().to_owned());
        }
        let Some((label, label_width, message)) = texts else {
            return chosen;
        };
        let painter = ui.painter();
        let top = rect.min.y + 2.0;
        Glyph::paint(
            glyph,
            painter,
            Rect::from_min_size(
                pos2(
                    rect.min.x + 4.0,
                    top + (message.rows.first().map_or(icon, |row| row.height()) - icon) / 2.0,
                ),
                vec2(icon, icon),
            ),
            tone,
        );
        let text_left = rect.min.x + 4.0 + icon + 6.0;
        if let Some(label) = label {
            painter.galley(pos2(text_left, top), label, theme.text());
        }
        let underline = pressable && response.hovered();
        let message_pos = pos2(text_left, top);
        if underline {
            for row in &message.rows {
                let y = message_pos.y + row.max_y() - 1.0;
                let left = message_pos.x + label_width;
                painter.hline(
                    left..=message_pos.x + row.rect().max.x,
                    y,
                    Stroke::new(1.0, theme.text()),
                );
            }
        }
        painter.galley(message_pos, message, theme.text());
        if response.has_focus() && focus_visible(&response) {
            paint_focus_halo(painter, hit, rusty_theme::radius(tokens.radius), theme);
        }
        chosen
    }
}
