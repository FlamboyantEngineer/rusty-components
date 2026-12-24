//! Drag handle: the drag button of a row that reorders by drag and drop
//! (`specs/DRAG-HANDLE.md`).

use egui::{CursorIcon, Response, Role, Sense, Ui, Vec2, Widget, WidgetInfo};
use rusty_theme::Theme;

use crate::{
    Glyph,
    common::{focus_visible, paint_focus_halo},
};

/// The drag button of a row in a collection that reorders by drag and drop (RC-DRAG-HANDLE-1).
///
/// The collection names it after its row (`Drag <row>`) and starts the row's drag from it: a
/// pointer drag that starts on the handle (`response.drag_started()`), or Enter on the focused
/// handle for a keyboard drag ([`DragHandle::keyboard_drag_requested`]).
#[must_use = "add it with `ui.add(handle)`"]
pub struct DragHandle {
    label: String,
    enabled: bool,
    tab_stop: bool,
}

impl DragHandle {
    /// A handle named `label`, such as `Drag Apples`.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            enabled: true,
            tab_stop: false,
        }
    }

    /// Disables the handle, for a row that cannot move (RC-DRAG-HANDLE-1.3).
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Puts the handle in the tab sequence. It stays out by default, since a collection reaches
    /// it with the arrow keys from its row (RC-DRAG-HANDLE-1.2).
    pub fn tab_stop(mut self, tab_stop: bool) -> Self {
        self.tab_stop = tab_stop;
        self
    }

    /// Whether Enter on the focused handle asked to start the row's keyboard drag
    /// (RC-DRAG-HANDLE-1.1).
    pub fn keyboard_drag_requested(response: &Response) -> bool {
        response.has_focus()
            && response
                .ctx
                .input(|input| crate::common::press::down(input, egui::Key::Enter))
    }
}

impl Widget for DragHandle {
    fn ui(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let enabled = self.enabled && ui.is_enabled();
        // .ui-drag-handle { width: 20px; height: 20px }
        let sense = match (enabled, self.tab_stop) {
            (false, _) => Sense::hover(),
            (true, true) => Sense::click_and_drag(),
            (true, false) => Sense::CLICK | Sense::DRAG,
        };
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(20.0), sense);
        let response = crate::common::drag::primary(response);
        crate::common::access::widget_info(&response, &|| {
            WidgetInfo::labeled(Role::Button, enabled, &self.label)
        });
        if ui.is_rect_visible(rect) {
            let painter = ui.painter();
            let corner = rusty_theme::radius(tokens.radius_sm);
            if enabled && (response.hovered() || response.dragged()) {
                painter.rect_filled(rect, corner, theme.hover());
            }
            let color = if enabled {
                theme.muted()
            } else {
                theme.disabled(theme.muted())
            };
            let icon = Vec2::splat(tokens.icon_size_md);
            Glyph::GripVertical.paint(
                painter,
                egui::Rect::from_center_size(rect.center(), icon),
                color,
            );
            if focus_visible(&response) {
                paint_focus_halo(painter, rect, corner, &theme);
            }
        }
        if !enabled {
            return response;
        }
        let cursor = if response.dragged() {
            CursorIcon::Grabbing
        } else {
            CursorIcon::Grab
        };
        response.on_hover_cursor(cursor)
    }
}
