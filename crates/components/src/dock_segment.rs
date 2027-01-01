//! A titled band at the bottom of a dock panel, or of any column, resized from its top edge and
//! never collapsed (`specs/DOCK-PANEL.md`, RC-DOCK-PANEL-6).

use egui::{CursorIcon, Id, Rect, Sense, Stroke, Ui, UiBuilder, pos2, vec2};
use rusty_theme::{Theme, Weight};

use crate::common::access::Adjustable;
use crate::common::{focus_visible, memory, paint_focus_inset, setters};
use crate::layout::{finite_area, length_or};
use crate::split::{Moves, describe_separator, resize};

/// The sash straddling the top edge (`inset-block-start: -3px; height: 5px`).
const SASH: f32 = 5.0;
/// The header's height (`min-height: 26px`) and padding (`padding-inline: 8px 2px`).
const HEADER: f32 = 26.0;
const HEADER_START: f32 = 8.0;
const HEADER_END: f32 = 2.0;
/// Between the title and the actions.
const ACTIONS_GAP: f32 = 8.0;
/// The room the segment leaves above itself in its area.
const REST_MIN: f32 = 60.0;

/// The segment's parts while its content draws: an actions row in its header, beside the title,
/// and its content under the header.
pub struct DockSegmentUi<'u> {
    actions: &'u mut Ui,
    content: &'u mut Ui,
}

impl DockSegmentUi<'_> {
    /// Draws `actions` in the header after the title, a row that fills the rest of the header
    /// (`__actions`, the header slot a graph's toolbar draws in).
    pub fn actions<R>(&mut self, actions: impl FnOnce(&mut Ui) -> R) -> R {
        actions(self.actions)
    }

    /// Draws the segment's content under its header (`__content`).
    pub fn content<R>(self, content: impl FnOnce(&mut Ui) -> R) -> R {
        content(self.content)
    }
}

/// What a [`DockSegment`] did this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DockSegmentResponse {
    /// Its height after this frame.
    pub size: f32,
    /// A drag or key step changed the height this frame.
    pub size_changed: bool,
    /// A drag or key step ended: the moment to save the height.
    pub size_changed_end: bool,
    /// Its rect.
    pub rect: Rect,
    /// The rest of the area above it.
    pub rest: Rect,
}

/// A titled band at the bottom of a column, whose top edge is a sash that resizes it: dragging up
/// or pressing Up grows it. It has no collapse control (RC-DOCK-PANEL-6). In a [`DockPanel`]
/// (`DockPanel::segment`) it sits under the panes; elsewhere [`Self::show`] puts it at the bottom
/// of the space it is given.
///
/// [`DockPanel`]: crate::DockPanel
#[must_use = "show it with `.show(ui)` or give it to `DockPanel::segment`"]
pub struct DockSegment<'a> {
    id: Id,
    label: String,
    default_size: f32,
    min_size: f32,
    max_size: f32,
    persist: bool,
    content: Box<dyn FnMut(DockSegmentUi<'_>) + 'a>,
}

impl<'a> DockSegment<'a> {
    /// A segment titled `label`, keyed by `id_salt` in the whole application, whose `content`
    /// draws its header actions and its content.
    pub fn new(
        id_salt: impl std::hash::Hash + std::fmt::Debug,
        label: impl Into<String>,
        content: impl FnMut(DockSegmentUi<'_>) + 'a,
    ) -> Self {
        Self {
            id: Id::unique(("rusty-dock-segment", id_salt)),
            label: label.into(),
            default_size: 240.0,
            min_size: 120.0,
            max_size: 480.0,
            persist: false,
            content: Box::new(content),
        }
    }

    /// The smallest and largest height (120 and 480 by default).
    pub fn size_range(mut self, range: std::ops::RangeInclusive<f32>) -> Self {
        self.min_size = length_or(*range.start(), self.min_size);
        if range.end().is_finite() {
            self.max_size = *range.end();
        }
        self.max_size = self.max_size.max(self.min_size);
        self
    }

    setters! {
        /// The height at first (240 by default).
        default_size(size: f32) = if size.is_finite() { size } else { 240.0 };
        /// Keeps the height across runs in egui's persisted memory (needs the `persistence` feature).
        persist(persist: bool) = persist;
    }

    /// The height kept for the segment `id_salt`, if it has been shown.
    pub fn size_of(
        ctx: &egui::Context,
        id_salt: impl std::hash::Hash + std::fmt::Debug,
    ) -> Option<f32> {
        memory::load_kept(ctx, Id::unique(("rusty-dock-segment", id_salt)))
    }

    /// Puts the segment at the bottom of the space left in `ui`, which it takes whole; lay what
    /// goes above it out in the response's `rest`.
    pub fn show(self, ui: &mut Ui) -> DockSegmentResponse {
        let area = finite_area(ui);
        let response = self.show_at(ui, area);
        ui.allocate_rect(area, Sense::hover());
        response
    }

    /// Draws the segment at the bottom of `area`.
    pub(crate) fn show_at(mut self, ui: &mut Ui, area: Rect) -> DockSegmentResponse {
        let theme = Theme::of(ui);
        let loaded: Option<f32> = memory::load_kept(ui.ctx(), self.id);
        let preferred = length_or(loaded.unwrap_or(self.default_size), self.default_size)
            .clamp(self.min_size, self.max_size);
        let max = self
            .max_size
            .min(area.height() - REST_MIN)
            .max(self.min_size.min(area.height()));
        let min = self.min_size.min(max);
        let drawn = preferred.clamp(min, max);
        let sash = Rect::from_x_y_ranges(
            area.x_range(),
            area.max.y - drawn - SASH / 2.0..=area.max.y - drawn + SASH / 2.0,
        );
        let handle = ui.interact(sash, self.id.with("handle"), Sense::click_and_drag());
        let handle = crate::common::drag::primary(handle);
        let reach = Adjustable {
            min: f64::from(min),
            max: f64::from(max),
            step: 10.0,
        };
        let moves = Moves {
            sign: -1.0,
            units_per_pixel: 1.0,
            extent: 200.0,
        };
        let next = resize(ui, &handle, 1, drawn, reach, moves);
        let mut size = drawn;
        let mut size_changed = false;
        if let Some(next) = next
            && (next - drawn).abs() > f32::EPSILON
        {
            size = next;
            size_changed = true;
        }
        let size_changed_end = handle.drag_stopped() || (size_changed && !handle.dragged());
        // A short window limits what fits, without changing the reader's choice.
        let kept = if size_changed { size } else { preferred };
        if loaded != Some(kept) {
            memory::store_kept(ui.ctx(), self.id, kept, self.persist);
        }
        let rect = Rect::from_min_max(pos2(area.min.x, area.max.y - size), area.max);
        let above = Rect::from_min_max(area.min, pos2(area.max.x, rect.min.y));
        self.draw(ui, rect, &theme);
        describe_separator(
            &handle,
            &crate::strings::resize_segment(&self.label),
            f64::from(size),
            Some(reach),
        );
        // `.ui-dock-panel-segment` has a top border; its sash turns the accent color on hover,
        // focus and drag.
        ui.painter().hline(
            rect.x_range(),
            rect.min.y + 0.5,
            Stroke::new(1.0, theme.border()),
        );
        let sash = sash.translate(vec2(0.0, drawn - size));
        if handle.hovered() || handle.dragged() || handle.has_focus() {
            ui.painter().rect_filled(sash, 0.0, theme.accent());
        }
        if focus_visible(&handle) {
            paint_focus_inset(ui.painter(), sash, egui::CornerRadius::ZERO, &theme);
        }
        if handle.hovered() || handle.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeRow);
        }
        DockSegmentResponse {
            size,
            size_changed,
            size_changed_end,
            rect,
            rest: above,
        }
    }

    /// Draws the header (title and actions) and the content in `rect`.
    fn draw(&mut self, ui: &mut Ui, rect: Rect, theme: &Theme) {
        let builder = UiBuilder::new()
            .id_salt(self.id.with("segment"))
            .max_rect(rect)
            .accessibility_role(egui::accesskit::Role::Region)
            .accessibility_label(self.label.clone());
        let mut segment = ui.new_child(builder);
        segment.set_clip_rect(rect.intersect(ui.clip_rect()));
        crate::common::access::placed_at(ui.ctx(), segment.unique_id(), rect);
        let header = Rect::from_min_size(rect.min, vec2(rect.width(), HEADER));
        // The actions keep the width they took last pass; the title is cut to what they leave, so
        // a long title never pushes them out of the segment.
        let actions_key = self.id.with("actions-width");
        let actions_width: f32 = memory::recall_drawn(ui.ctx(), actions_key).unwrap_or(0.0);
        let title_room = header.width() - HEADER_START - HEADER_END - ACTIONS_GAP - actions_width;
        let (title, _) = crate::fit::one_line(
            &segment,
            &self.label.to_uppercase(),
            theme.font(theme.tokens.font_size_xs, Weight::Strong),
            theme.muted(),
            title_room,
        );
        let title_rect = Rect::from_min_size(
            pos2(
                header.min.x + HEADER_START,
                header.center().y - title.size().y / 2.0,
            ),
            title.size(),
        );
        let title_response = segment.interact(title_rect, self.id.with("title"), Sense::hover());
        crate::common::access::info_labeled(
            &title_response,
            egui::accesskit::Role::Label,
            true,
            &self.label,
        );
        segment
            .painter()
            .galley(title_rect.min, title, theme.muted());
        let end = header.max.x - HEADER_END;
        let actions_rect = Rect::from_min_max(
            pos2((title_rect.max.x + ACTIONS_GAP).min(end), header.min.y),
            pos2(end, header.max.y),
        );
        let mut actions = segment.new_child(
            UiBuilder::new()
                .id_salt("actions")
                .max_rect(actions_rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        let body = Rect::from_min_max(pos2(rect.min.x, header.max.y), rect.max);
        let mut content = segment.new_child(crate::common::column_in(body).id_salt("content"));
        content.set_clip_rect(body.intersect(ui.clip_rect()));
        (self.content)(DockSegmentUi {
            actions: &mut actions,
            content: &mut content,
        });
        let used = actions.min_rect().width().max(0.0);
        if (used - actions_width).abs() > 0.5 {
            ui.ctx().request_repaint();
        }
        memory::keep_drawn(ui.ctx(), actions_key, used);
    }
}
