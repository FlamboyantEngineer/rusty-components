//! What several widgets share: tones, focus rings, overlay frames and text layout.

use std::sync::Arc;

use egui::{
    Color32, CornerRadius, FocusDirection, FontId, Frame, Galley, Margin, Painter, Rect, Response,
    Stroke, StrokeKind, Ui, WidgetText,
};
use rusty_theme::Theme;

/// The tone of a badge or menu item (`data-tone` in ui-components).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub enum Tone {
    /// Muted, the default.
    #[default]
    Neutral,
    /// `--ref-info`.
    Info,
    /// `--ref-success`.
    Success,
    /// `--ref-warning`, filled with the bright `--ref-warning-fill`.
    Warning,
    /// `--ref-danger`.
    Danger,
}

impl Tone {
    /// Every tone.
    pub const ALL: [Self; 5] = [
        Self::Neutral,
        Self::Info,
        Self::Success,
        Self::Warning,
        Self::Danger,
    ];

    /// The tone's color for text, borders and marks on the canvas (`--ref-tone`).
    pub fn color(self, theme: &Theme) -> Color32 {
        let tokens = theme.tokens;
        match self {
            Self::Neutral => theme.muted(),
            Self::Info => tokens.info.color(),
            Self::Success => tokens.success.color(),
            Self::Warning => tokens.warning.color(),
            Self::Danger => tokens.danger.color(),
        }
    }

    /// What the tone fills with (`--ref-tone-fill`): the tone, but warning's bright gold.
    pub fn fill(self, theme: &Theme) -> Color32 {
        match self {
            Self::Warning => theme.tokens.warning_fill.color(),
            _ => self.color(theme),
        }
    }

    /// Text on the tone's fill (`--ref-on-tone-fill`).
    pub fn on_fill(self, theme: &Theme) -> Color32 {
        match self {
            Self::Warning => theme.tokens.on_warning_fill.color(),
            _ => theme.canvas(),
        }
    }

    /// The tone's name, as labs print it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Neutral => "neutral",
            Self::Info => "info",
            Self::Success => "success",
            Self::Warning => "warning",
            Self::Danger => "danger",
        }
    }
}

/// Whether the widget has keyboard focus that the keyboard moved there, the egui reading of
/// CSS `:focus-visible`: a click focuses without a ring (RC-FOCUS-1.1).
pub fn focus_visible(response: &Response) -> bool {
    response
        .focused_via()
        .is_some_and(|direction| direction != FocusDirection::None)
}

/// `--ref-focus-halo`: a ring outside the widget, clear of it by a gap (RC-FOCUS-1.2).
pub fn paint_focus_halo(painter: &Painter, rect: Rect, corner: CornerRadius, theme: &Theme) {
    let grow = |amount: f32| {
        let add = amount.round() as u8;
        CornerRadius {
            nw: corner.nw.saturating_add(add),
            ne: corner.ne.saturating_add(add),
            sw: corner.sw.saturating_add(add),
            se: corner.se.saturating_add(add),
        }
    };
    match theme.flavor {
        rusty_theme::Flavor::Reference => {
            painter.rect_stroke(
                rect.expand(2.0),
                grow(2.0),
                Stroke::new(2.0, theme.focus()),
                StrokeKind::Inside,
            );
        }
        rusty_theme::Flavor::Shadcn => {
            painter.rect_stroke(
                rect.expand(3.0),
                grow(3.0),
                Stroke::new(2.0, theme.focus().gamma_multiply(0.45)),
                StrokeKind::Inside,
            );
            painter.rect_stroke(
                rect.expand(1.0),
                grow(1.0),
                Stroke::new(1.0, theme.focus()),
                StrokeKind::Inside,
            );
        }
    }
}

/// `--ref-focus-inset`: a ring inside the widget, for rows that fill their container.
pub fn paint_focus_inset(painter: &Painter, rect: Rect, corner: CornerRadius, theme: &Theme) {
    painter.rect_stroke(
        rect,
        corner,
        Stroke::new(2.0, theme.focus()),
        StrokeKind::Inside,
    );
}

/// The frame of a menu, list box or popover: raised, bordered, shadowed (RC-MENU-1.1).
pub fn overlay_frame(theme: &Theme) -> Frame {
    Frame::new()
        .fill(theme.raised())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(rusty_theme::radius(theme.tokens.radius))
        .shadow(rusty_theme::shadow(theme))
        .inner_margin(Margin::same(4))
}

/// Lays out one line of text without wrapping; paint it with the widget's text color as the
/// fallback, which a `RichText` color overrides.
pub fn galley(ui: &Ui, text: impl Into<WidgetText>, font: FontId) -> Arc<Galley> {
    text.into().into_galley(
        ui,
        Some(egui::TextWrapMode::Extend),
        f32::INFINITY,
        egui::FontSelection::FontId(font),
    )
}

/// Makes the node of `id` a live region: `role` (status or alert) read `live` and whole.
pub(crate) fn live_region(
    ui: &Ui,
    id: egui::Id,
    role: egui::accesskit::Role,
    live: egui::accesskit::Live,
) {
    ui.ctx().accesskit_node_builder(id, |node| {
        node.set_role(role);
        node.set_live(live);
        node.set_live_atomic();
    });
}

/// The heights and the trailing width `row_with_trail` measured last frame.
#[derive(Clone, Copy, Debug, Default)]
struct RowMemory {
    height: f32,
    main: f32,
    trail: f32,
}

/// A row like CSS `display: flex`: `lead` pixels left free at the start (for a glyph the caller
/// paints), then `main` in a column taking the width the trailing part leaves, then `trail` left
/// to right, `gap` apart, all aligned on the row by `cross` (`align-items`). The trailing width
/// and the heights come from last frame, so widgets keep their reading and tab order.
pub(crate) fn row_with_trail(
    ui: &mut Ui,
    id: egui::Id,
    cross: egui::Align,
    lead: f32,
    gap: f32,
    main: impl FnOnce(&mut Ui),
    trail: impl FnOnce(&mut Ui),
) -> Rect {
    let memory: RowMemory = ui.data(|data| data.get_temp(id)).unwrap_or_default();
    let width = ui.available_width();
    let lead_room = if lead > 0.0 { lead + gap } else { 0.0 };
    let trail_room = if memory.trail > 0.0 {
        memory.trail + gap
    } else {
        0.0
    };
    let main_width = (width - lead_room - trail_room).max(0.0);
    let layout = egui::Layout::left_to_right(cross);
    let row = ui.allocate_ui_with_layout(egui::vec2(width, memory.height), layout, |ui| {
        ui.spacing_mut().item_spacing.x = gap;
        let origin = ui.cursor().min;
        let free = (memory.height - memory.main).max(0.0);
        let top = origin.y
            + match cross {
                egui::Align::Min => 0.0,
                egui::Align::Center => free / 2.0,
                egui::Align::Max => free,
            };
        let main_rect = Rect::from_min_size(
            egui::pos2(origin.x + lead_room, top),
            egui::vec2(main_width, f32::INFINITY),
        );
        let column = ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(main_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
            |ui| {
                ui.set_width(main_width);
                main(ui);
            },
        );
        let main_height = column.response.rect.height();
        let start = ui.cursor().min.x;
        let before = ui.min_rect().max.x;
        trail(ui);
        let end = ui.min_rect().max.x;
        let trail_width = if end > before + 0.5 { end - start } else { 0.0 };
        (main_height, trail_width)
    });
    let (main_height, trail_width) = row.inner;
    let rect = row.response.rect;
    let next = RowMemory {
        height: rect.height().max(main_height),
        main: main_height,
        trail: trail_width,
    };
    let changed = (next.height - memory.height).abs() > 0.5
        || (next.main - memory.main).abs() > 0.5
        || (next.trail - memory.trail).abs() > 0.5;
    if changed {
        ui.data_mut(|data| data.insert_temp(id, next));
        ui.ctx().request_repaint();
    }
    rect
}

/// The trailing width a [`row_with_trail`] of `id` measured last frame.
pub(crate) fn remembered_trail(ui: &Ui, id: egui::Id) -> f32 {
    ui.data(|data| data.get_temp::<RowMemory>(id))
        .map_or(0.0, |memory| memory.trail)
}

/// A left-to-right row as `ui.horizontal` lays it out (as tall as a control, growing with its
/// content), but built from `builder`, so the row can carry a role, a name or a live region.
pub(crate) fn row_scope<R>(
    ui: &mut Ui,
    builder: egui::UiBuilder,
    align: egui::Align,
    content: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    let rect = Rect::from_min_size(
        ui.cursor().min,
        egui::vec2(ui.available_width(), ui.spacing().interact_size.y),
    );
    ui.scope_builder(
        builder
            .max_rect(rect)
            .layout(egui::Layout::left_to_right(align)),
        content,
    )
}

#[cfg(feature = "conversation")]
/// Takes out the typing (text, keys, pastes) that came after the event at `index` this pass, so a
/// completion list's choice lands first and what was typed after it lands next pass, as a
/// browser handles the keys in order: Enter on a suggestion, then "and" typed before the next
/// frame, inserts the pill and then "and".
pub(crate) fn defer_typing_after(ui: &Ui, index: usize) -> Vec<egui::Event> {
    ui.input_mut(|input| {
        let rest = input.events.split_off((index + 1).min(input.events.len()));
        let mut deferred = Vec::new();
        for event in rest {
            if matches!(
                event,
                egui::Event::Text(_) | egui::Event::Key { .. } | egui::Event::Paste(_)
            ) {
                deferred.push(event);
            } else {
                input.events.push(event);
            }
        }
        deferred
    })
}

#[cfg(feature = "conversation")]
/// Puts typing [`defer_typing_after`] took out back before this pass's events.
pub(crate) fn replay_typing(ui: &Ui, deferred: &mut Vec<egui::Event>) {
    if deferred.is_empty() {
        return;
    }
    let events = std::mem::take(deferred);
    ui.input_mut(|input| {
        input.events.splice(0..0, events);
    });
}

/// Keeps the wheel from the views around a scrolling strip while the pointer is over it and its
/// content overflows along `axis` (0 across, 1 down), so reaching an end never scrolls the page
/// from under the pointer, as ui-components' scroll strip holds the wheel at both ends. Control
/// or Command with the wheel still reaches the page (zooming).
pub(crate) fn hold_strip_wheel<R>(
    ui: &Ui,
    strip: &egui::scroll_area::ScrollAreaOutput<R>,
    axis: usize,
) {
    let overflows = strip.content_size[axis] > strip.inner_rect.size()[axis] + 0.5;
    if overflows && ui.rect_contains_pointer(strip.inner_rect) {
        ui.input_mut(|input| {
            if !(input.modifiers.ctrl || input.modifiers.command) {
                input.smooth_scroll_delta = egui::Vec2::ZERO;
            }
        });
    }
}
