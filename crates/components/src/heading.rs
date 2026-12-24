//! Headings with automatic levels: a section publishes its level to its content, and a heading
//! without a level takes one below it (RC-SECTION-HEADER-2.1).

use crate::common::access::{accesskit_node, info_labeled};
use egui::{Color32, FontId, Response, Role, Sense, Ui, Widget};

fn level_id() -> egui::Id {
    egui::Id::unique("rusty-components-heading-level")
}

/// The level of the nearest enclosing section, if any.
pub fn section_level(ui: &Ui) -> Option<u8> {
    ui.ctx().data(|data| data.get_temp(level_id()))
}

/// One level below the enclosing section's heading, down to 6; 3 outside any section.
pub fn next_level(ui: &Ui) -> u8 {
    section_level(ui).map_or(3, |level| (level + 1).min(6))
}

/// Runs `content` inside a section whose heading has `level`, so headings in it take the next
/// level; the outer level comes back afterwards.
pub fn with_section_level<R>(ui: &mut Ui, level: u8, content: impl FnOnce(&mut Ui) -> R) -> R {
    let outer = enter_section(ui, level);
    let result = content(ui);
    leave_section(ui, outer);
    result
}

/// Publishes `level` to the content; returns the outer level to restore.
fn enter_section(ui: &Ui, level: u8) -> Option<u8> {
    let outer = section_level(ui);
    ui.ctx()
        .data_mut(|data| data.insert_temp(level_id(), level.clamp(1, 6)));
    outer
}

/// Restores the outer level after a section's content.
fn leave_section(ui: &Ui, outer: Option<u8>) {
    ui.ctx().data_mut(|data| match outer {
        Some(level) => {
            data.insert_temp(level_id(), level);
        }
        None => data.remove::<u8>(level_id()),
    });
}

/// A line of text that is a heading of `level` to assistive technology; it wraps to the width.
#[must_use = "add it with `ui.add(heading)`"]
pub struct Heading {
    text: String,
    level: u8,
    font: Option<FontId>,
    color: Option<Color32>,
    italics: bool,
    line_height: Option<f32>,
    keeps_focus: bool,
}

impl Heading {
    /// A heading reading `text` at `level` (1 to 6).
    pub fn new(text: impl Into<String>, level: u8) -> Self {
        Self {
            text: text.into(),
            level: level.clamp(1, 6),
            font: None,
            color: None,
            italics: false,
            line_height: None,
            keeps_focus: false,
        }
    }

    /// Its font.
    pub fn font(mut self, font: FontId) -> Self {
        self.font = Some(font);
        self
    }

    /// Its color.
    pub fn color(mut self, color: Color32) -> Self {
        self.color = Some(color);
        self
    }

    /// Makes its lines this tall, as a container's `line-height` does; the font's own height
    /// otherwise.
    pub fn line_height(mut self, line_height: f32) -> Self {
        self.line_height = Some(line_height);
        self
    }

    /// Slants it, as a heading inside italic text (an empty state's title) is.
    pub fn italics(mut self, italics: bool) -> Self {
        self.italics = italics;
        self
    }

    /// Keeps the keyboard focus it was given, though it is no Tab stop without it, as
    /// `tabindex={-1}` does.
    pub(crate) fn keeps_focus(mut self) -> Self {
        self.keeps_focus = true;
        self
    }
}

impl Widget for Heading {
    fn ui(self, ui: &mut Ui) -> Response {
        let theme = rusty_theme::Theme::of(ui);
        let font = self
            .font
            .unwrap_or_else(|| theme.font(theme.tokens.font_size_lg, rusty_theme::Weight::Strong));
        let color = self.color.unwrap_or_else(|| theme.text());
        let mut job = egui::text::LayoutJob::single_section(
            self.text.clone(),
            egui::TextFormat {
                font_id: font,
                color,
                italics: self.italics,
                line_height: self.line_height,
                ..Default::default()
            },
        );
        job.wrap.max_width = ui.available_width();
        job.halign = ui.layout().horizontal_placement();
        let text = ui.fonts_mut(|fonts| fonts.layout_job(job));
        let focused = self.keeps_focus && ui.memory(|m| m.has_focus(ui.next_auto_id()));
        let sense = if focused {
            Sense::FOCUSABLE
        } else {
            Sense::hover()
        };
        let (rect, response) = ui.allocate_exact_size(text.size(), sense);
        info_labeled(&response, Role::Heading, true, &self.text);
        let level = usize::from(self.level);
        accesskit_node(ui.ctx(), response.id, &mut |node| node.set_level(level));
        if ui.is_rect_visible(rect) {
            let anchor = match ui.layout().horizontal_placement() {
                egui::Align::Min => rect.min,
                egui::Align::Center => egui::pos2(rect.center().x, rect.min.y),
                egui::Align::Max => egui::pos2(rect.max.x, rect.min.y),
            };
            ui.painter().galley(anchor, text, color);
        }
        response
    }
}
