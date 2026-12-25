//! What the panels that choose a symbol share, the character grid and the emoji picker: their
//! box, the search focused on opening, the kept recent list, the keys within the grid, a cell's
//! ground and the message in place of the grid. Up and Down stay each widget's own: the character
//! grid's rows end with their section, the picker's are all as long.

use egui::{
    Align2, CornerRadius, Frame, Galley, Id, Key, Rect, Response, Sense, Stroke, Ui,
    accesskit::{self, Role},
    text::LayoutJob,
    vec2,
};
use rusty_theme::{Theme, Weight};

use crate::common::access::accesskit_node;
use crate::common::{memory, paint_focus_inset};
use crate::fit::one_line_job;
use crate::fit::{TYPEAHEAD_PAUSE, Typeahead, TypeaheadFold};
use crate::{SearchField, SearchFieldResponse};

/// The message's room around its text: `padding: 16px` in both reference partials.
const MESSAGE_PADDING: f32 = 16.0;

/// The panel's box: `border: 1px solid var(--ref-border); border-radius: var(--ref-radius);
/// background: var(--ref-raised)`, with `padding`; nothing for a panel inside another.
pub(crate) fn frame(theme: &Theme, framed: bool, padding: i8) -> Frame {
    if !framed {
        return Frame::new();
    }
    Frame::new()
        .inner_margin(padding)
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(theme.tokens.radius)
        .fill(theme.raised())
}

/// Draws the panel's search, as wide as the room, and focuses it the first time when `auto_focus`.
pub(crate) fn search(
    ui: &mut Ui,
    id: Id,
    field: SearchField<'_>,
    auto_focus: bool,
    focused_once: &mut bool,
) -> SearchFieldResponse {
    let search = field
        .id_salt(id.with("search"))
        .width(ui.available_width())
        .show(ui);
    if auto_focus && !*focused_once {
        search.response.request_focus();
    }
    *focused_once = true;
    search
}

/// Fills an empty `recent` list with the one kept for the panel `id`.
pub(crate) fn load_recent(ui: &Ui, id: Id, recent: &mut Vec<String>) {
    if recent.is_empty()
        && let Some(kept) = memory::load_kept(ui.ctx(), id.with("recent"))
    {
        *recent = kept;
    }
}

/// Keeps `recent` for [`load_recent`] when the panel asks to `persist` it.
pub(crate) fn store_recent(ui: &Ui, id: Id, recent: &[String], persist: bool) {
    if persist {
        memory::store_kept(ui.ctx(), id.with("recent"), recent.to_vec(), true);
    }
}

/// Puts the `next` recent list where it is held: with the owner, else with the panel.
pub(crate) fn set_recent(
    owner: Option<&mut Vec<String>>,
    own: &mut Vec<String>,
    next: Vec<String>,
) {
    *owner.unwrap_or(own) = next;
}

/// Up or down a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Vertical {
    Up,
    Down,
}

/// Where an arrow key, Home, End or typed letters move from cell `at` of `count`; `vertical` says
/// where Up and Down do, and `name` names a cell for the letters.
pub(crate) fn key_target(
    ui: &Ui,
    typeahead: &mut Typeahead,
    at: usize,
    count: usize,
    vertical: impl FnOnce(Vertical) -> Option<usize>,
    name: impl Fn(usize) -> Option<String>,
) -> Option<usize> {
    let bare = !ui.input(|input| input.modifiers.any());
    let pressed = |key| bare && ui.input(|input| input.key_pressed(key));
    if pressed(Key::ArrowLeft) {
        return at.checked_sub(1);
    }
    if pressed(Key::ArrowRight) {
        return (at + 1 < count).then_some(at + 1);
    }
    if pressed(Key::ArrowUp) {
        return vertical(Vertical::Up);
    }
    if pressed(Key::ArrowDown) {
        return vertical(Vertical::Down);
    }
    if pressed(Key::Home) {
        return Some(0);
    }
    if pressed(Key::End) {
        return count.checked_sub(1);
    }
    // Names are put together only on a pass with typed text.
    if !ui.input(|input| (input.events.iter()).any(|event| matches!(event, egui::Event::Text(_)))) {
        return None;
    }
    let names: Vec<Option<String>> = (0..count).map(name).collect();
    // From the current cell on, wrapping, so the same letter steps through the names.
    typeahead
        .step(
            ui,
            TYPEAHEAD_PAUSE,
            TypeaheadFold::Lowercase,
            at,
            count,
            |index| names.get(index)?.as_deref(),
        )
        .filter(|&index| index != at)
}

/// A cell's ground while it is pressed or hovered, and its focus ring.
pub(crate) fn paint_cell(ui: &Ui, theme: &Theme, response: &Response, ring: bool) {
    let corner = CornerRadius::from(theme.tokens.radius_sm);
    let painter = ui.painter();
    if response.is_pointer_button_down_on() {
        painter.rect_filled(response.rect, corner, theme.pressed());
    } else if response.hovered() {
        painter.rect_filled(response.rect, corner, theme.hover());
    }
    if ring {
        paint_focus_inset(painter, response.rect, corner, theme);
    }
}

/// A symbol's name in the preview, cut off at `width`.
pub(crate) fn preview_name(
    ui: &Ui,
    theme: &Theme,
    name: String,
    width: f32,
) -> std::sync::Arc<Galley> {
    let font = theme.font(theme.tokens.font_size_sm, Weight::Regular);
    one_line_job(
        ui,
        LayoutJob::simple_singleline(name, font, theme.text()),
        width,
    )
}

/// The message in place of the grid, a status in the middle of `room`, or of a line of its own.
pub(crate) fn message(ui: &mut Ui, id: Id, theme: &Theme, room: Option<Rect>, text: &str) {
    let font = theme.font(theme.tokens.font_size_md, Weight::Regular);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, theme.muted());
    let rect = if let Some(room) = room {
        ui.allocate_rect(room, Sense::hover());
        room
    } else {
        let height = galley.size().y + 2.0 * MESSAGE_PADDING;
        let size = vec2(ui.available_width(), height);
        ui.allocate_exact_size(size, Sense::hover()).0
    };
    let status = ui.interact(rect, id.with("message"), Sense::hover());
    crate::common::live_region(ui, status.id, Role::Status, accesskit::Live::Polite);
    accesskit_node(ui.ctx(), status.id, &mut |node| node.set_label(text));
    let at = Align2::CENTER_CENTER
        .anchor_size(rect.center(), galley.size())
        .min;
    ui.painter().galley(at, galley, theme.muted());
}
