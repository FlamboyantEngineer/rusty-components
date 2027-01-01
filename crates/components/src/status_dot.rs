//! A dot that says something about the thing it stands on, such as unsaved changes
//! (`specs/TEXT.md`, RC-STATUS-DOT). [`crate::Tabs`], [`crate::SplitTabs`] and [`crate::Tree`]
//! draw one on a tab or a row.

use egui::{Painter, Pos2};
use rusty_theme::Theme;

use crate::common::Tone;

/// A small dot in a tone's fill, and what it says in words (RC-STATUS-DOT-1). The dot alone would
/// say nothing to who cannot see or tell its color, so it always comes with its description.
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use = "give it to the tab or the row it is about"]
pub struct StatusDot {
    /// The dot's color.
    pub tone: Tone,
    /// What it says: read with the tab or row, and shown while the pointer rests on the dot.
    pub description: String,
}

impl StatusDot {
    /// The dot's side: that of a tree's new mark.
    pub(crate) const SIDE: f32 = 6.0;

    /// A dot in `tone` that says `description`, such as "Unsaved changes".
    pub fn new(tone: Tone, description: impl Into<String>) -> Self {
        Self {
            tone,
            description: description.into(),
        }
    }

    /// Draws the dot around `center`.
    pub(crate) fn paint(&self, painter: &Painter, center: Pos2, theme: &Theme) {
        painter.circle_filled(center, Self::SIDE / 2.0, self.tone.fill(theme));
    }

    /// Draws the dot around `center`, with its description in a tooltip under `id`. The pointer
    /// still reaches what lies under the dot.
    pub(crate) fn show(&self, ui: &egui::Ui, painter: &Painter, center: Pos2, id: egui::Id) {
        self.paint(painter, center, &Theme::of(ui));
        // A little wider than the dot, which is hard to rest on.
        let area = egui::Rect::from_center_size(center, egui::Vec2::splat(Self::SIDE * 2.0));
        let area = area.intersect(painter.clip_rect());
        if area.is_positive() {
            let dot = ui.interact(area, id, egui::Sense::hover());
            let _ = crate::tooltip(dot, self.description.as_str());
        }
    }
}
