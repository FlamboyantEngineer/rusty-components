//! Load more: the one control that asks for a collection's next page, on press or as it scrolls
//! into reach (RC-LOAD-MORE-1).

use egui::{Rect, Response, Ui};
use rusty_theme::Size;

use crate::button::{Button, Variant};

/// What [`LoadMore::show`] reports.
#[derive(Debug)]
pub struct LoadMoreResponse {
    /// The button.
    pub response: Response,
    /// Whether to request the next page now: the button was pressed, or, with
    /// [`LoadMore::auto_load`], it came into reach.
    pub load: bool,
}

/// The visible text: `label`, then the remaining count when given (RC-LOAD-MORE-1.2).
pub fn load_more_text(label: &str, remaining: Option<u64>) -> String {
    match remaining {
        Some(count) => format!("{label} ({count} remaining)"),
        None => label.to_owned(),
    }
}

/// A button that requests the next page. The host owns cursors and requests: it reads
/// [`LoadMoreResponse::load`], fetches, and sets [`pending`](Self::pending) while the request
/// runs.
#[must_use = "show it with `load_more.show(ui)`"]
pub struct LoadMore {
    id_salt: egui::IdSalt,
    label: String,
    remaining: Option<u64>,
    item_label: Option<String>,
    pending: bool,
    enabled: bool,
    variant: Variant,
    size: Size,
    auto_load: bool,
    scroll_offset: f32,
}

#[derive(Clone, Copy, Default)]
struct AutoState {
    /// Whether the control was within reach on the last frame.
    in_reach: bool,
    /// The control's offset in its parent when an automatic request was made, until it settles.
    requested_at: Option<f32>,
    /// Whether a run stopped (no progress), until the control leaves reach or is pressed.
    stopped: bool,
}

impl LoadMore {
    /// A "Load more" button, its state kept under `id_salt`.
    pub fn new(id_salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        Self {
            id_salt: egui::IdSalt::new(id_salt),
            label: "Load more".to_owned(),
            remaining: None,
            item_label: None,
            pending: false,
            enabled: true,
            variant: Variant::Secondary,
            size: Size::Sm,
            auto_load: false,
            scroll_offset: 0.0,
        }
    }

    /// The visible text in place of "Load more".
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// How many items remain, shown after the label, zero included (RC-LOAD-MORE-1.2).
    pub fn remaining(mut self, count: u64) -> Self {
        self.remaining = Some(count);
        self
    }

    /// The collection's name, added to the accessible name: "Load more (12 remaining) messages"
    /// (RC-LOAD-MORE-1.3).
    pub fn item_label(mut self, items: impl Into<String>) -> Self {
        let items = items.into();
        self.item_label = Some(items.trim().to_owned()).filter(|items| !items.is_empty());
        self
    }

    /// Pending while the request runs: keeps focus and text, refuses presses, shows the spinner
    /// (RC-LOAD-MORE-1.4).
    pub fn pending(mut self, pending: bool) -> Self {
        self.pending = pending;
        self
    }

    /// Disables the control, independently of pending (RC-LOAD-MORE-1.5).
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// The button variant; secondary by default.
    pub fn variant(mut self, variant: Variant) -> Self {
        self.variant = variant;
        self
    }

    /// The button size; small by default.
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// Also requests a page each time the control comes into reach, and again after a page
    /// that moved it while it stays in reach (RC-LOAD-MORE-1.7).
    pub fn auto_load(mut self, auto_load: bool) -> Self {
        self.auto_load = auto_load;
        self
    }

    /// Counts the control as in reach while it is within this many heights of the visible area
    /// below it, so pages load ahead of the reader (RC-LOAD-MORE-1.8).
    pub fn scroll_offset(mut self, heights: f32) -> Self {
        self.scroll_offset = heights.max(0.0);
        self
    }

    /// Draws the control.
    pub fn show(self, ui: &mut Ui) -> LoadMoreResponse {
        let text = load_more_text(&self.label, self.remaining);
        let name = match &self.item_label {
            Some(items) => format!("{text} {items}"),
            None => text.clone(),
        };
        let enabled = self.enabled && ui.is_enabled();
        let response = ui.add(
            Button::new(text)
                .variant(self.variant)
                .size(self.size)
                .pending(self.pending)
                .enabled(enabled)
                // A host may disable it while the page it asked for loads.
                .focusable_when_disabled(self.pending)
                .name(name),
        );
        let mut load = response.clicked();
        let id = ui.make_persistent_id(self.id_salt);
        let mut state: AutoState = ui.ctx().data(|data| data.get_temp(id)).unwrap_or_default();
        if load {
            state.stopped = false;
        }
        if self.auto_load {
            let clip = ui.clip_rect();
            let reach = Rect::from_min_max(
                clip.min,
                egui::pos2(clip.max.x, clip.max.y + clip.height() * self.scroll_offset),
            );
            let in_reach = ui.is_visible() && reach.intersects(response.rect);
            // Where the control sits in its parent: rows added above it move it down.
            let offset = response.rect.top() - ui.min_rect().top();
            let idle = enabled && !self.pending;
            if !in_reach {
                state.stopped = false;
                state.requested_at = None;
            } else if idle && !load && !state.stopped {
                if !state.in_reach {
                    load = true;
                } else if let Some(at) = state.requested_at {
                    // The request settled: load again only after progress.
                    if (offset - at).abs() > 0.5 {
                        load = true;
                    } else {
                        state.stopped = true;
                        state.requested_at = None;
                    }
                }
            }
            if load {
                state.requested_at = Some(offset);
                // Check for progress on a later frame, once the host added the page.
                ui.ctx().request_repaint();
            }
            state.in_reach = in_reach;
        }
        ui.ctx().data_mut(|data| data.insert_temp(id, state));
        LoadMoreResponse { response, load }
    }
}
