//! Grid size picker: a number of rows and columns chosen from a grid of cells
//! (`specs/GRID-SIZE-PICKER.md`, after ui-components' `GridSizePicker`).

use egui::{
    Align2, CornerRadius, Key, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo,
    accesskit, pos2, vec2,
};
use rusty_theme::{Theme, Weight};

use crate::common::access::Describe as _;
use crate::common::access::accesskit_node;
use crate::common::memory;
use crate::{
    common::{focus_visible, rove::focus_clicked, setters},
    strings,
};

/// A number of rows and columns, from 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GridSize {
    /// Rows, from 1.
    pub rows: usize,
    /// Columns, from 1.
    pub columns: usize,
}

impl GridSize {
    /// `rows` by `columns`.
    pub fn new(rows: usize, columns: usize) -> Self {
        Self { rows, columns }
    }

    fn clamp_to(self, max: Self) -> Self {
        Self::new(self.rows.min(max.rows), self.columns.min(max.columns))
    }
}

/// The most rows or columns the grid draws, so a huge bound cannot fill the screen with cells.
const MAX_GRID_SIDE: usize = 100;

/// The size a navigation key moves `size` to inside `max`: the arrows step, Home and End reach the
/// row's ends, and with Ctrl or Cmd the grid's corners (`moveGridSize`).
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "egui's keys: only the named ones act here, and egui adds more"
)]
pub fn move_grid_size(size: GridSize, key: Key, corner: bool, max: GridSize) -> Option<GridSize> {
    let limit = |value: usize, max: usize| value.clamp(1, max.max(1));
    let next = match key {
        Key::ArrowUp => GridSize::new(size.rows.saturating_sub(1), size.columns),
        Key::ArrowDown => GridSize::new(size.rows.saturating_add(1), size.columns),
        Key::ArrowLeft => GridSize::new(size.rows, size.columns.saturating_sub(1)),
        Key::ArrowRight => GridSize::new(size.rows, size.columns.saturating_add(1)),
        Key::Home => GridSize::new(if corner { 1 } else { size.rows }, 1),
        Key::End => GridSize::new(if corner { max.rows } else { size.rows }, max.columns),
        _ => return None,
    };
    Some(GridSize::new(
        limit(next.rows, max.rows),
        limit(next.columns, max.columns),
    ))
}

/// The rows and columns shown: one past `size` each way, at least `min` and at most `max`
/// (`getShownGridSize`).
pub fn shown_grid_size(size: GridSize, min: GridSize, max: GridSize) -> GridSize {
    GridSize::new(
        size.rows.saturating_add(1).max(min.rows).min(max.rows),
        size.columns
            .saturating_add(1)
            .max(min.columns)
            .min(max.columns),
    )
}

/// The previewed size and the cell that holds the tab stop.
#[derive(Clone, Copy)]
struct Memory {
    preview: GridSize,
    focused: GridSize,
    /// Focus is to go to the focused cell (`autoFocus`, or a key moved it).
    focus: bool,
    /// The cell under the pointer, previewed once as the pointer comes to it.
    hovered: Option<GridSize>,
    /// The pass it last drew in.
    pass: u64,
}

/// Chooses a number of rows and columns, as for a new table, as ui-components' `GridSizePicker`
/// (RC-GRID-SIZE-PICKER-1): hovering or focusing a cell previews its size in a readout such as
/// `3 × 4`, and the grid grows one row and column past the preview up to its maximum. The arrow
/// keys, Home and End move focus and the preview; a press chooses the pressed cell, Enter or Space
/// the focused one.
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// use rusty_components::GridSizePicker;
/// if let Some(size) = GridSizePicker::new().show(ui).selected {
///     // Insert a table of `size.rows` by `size.columns`.
/// }
/// # });
/// ```
#[must_use = "show it with `.show(ui)`"]
pub struct GridSizePicker {
    label: String,
    max: GridSize,
    min: GridSize,
    enabled: bool,
    auto_focus: bool,
    id_salt: Option<egui::IdSalt>,
}

impl Default for GridSizePicker {
    fn default() -> Self {
        Self::new()
    }
}

impl GridSizePicker {
    /// A picker of up to 10 by 10, showing 5 by 5 before it grows.
    pub fn new() -> Self {
        Self {
            label: strings::GRID_SIZE_PICKER.to_owned(),
            max: GridSize::new(10, 10),
            min: GridSize::new(5, 5),
            enabled: true,
            auto_focus: false,
            id_salt: None,
        }
    }

    /// Names the grid; `Table size` by default.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// The most rows and columns the grid grows to, each from 1 to 100; 10 by default.
    pub fn max(mut self, rows: usize, columns: usize) -> Self {
        self.max = GridSize::new(
            rows.clamp(1, MAX_GRID_SIDE),
            columns.clamp(1, MAX_GRID_SIDE),
        );
        self
    }

    /// The rows and columns shown before the grid grows past the preview, each from 1 to 100; 5
    /// by default.
    pub fn min(mut self, rows: usize, columns: usize) -> Self {
        self.min = GridSize::new(
            rows.clamp(1, MAX_GRID_SIDE),
            columns.clamp(1, MAX_GRID_SIDE),
        );
        self
    }

    setters! {
        /// Leaves the grid out of the tab order and ignores presses and keys.
        enabled(enabled: bool) = enabled;
        /// Focuses the first cell each time the picker comes to show.
        auto_focus(auto_focus: bool) = auto_focus;
    }

    /// Names the picker's kept state; its label by default.
    pub fn id_salt(mut self, id_salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        self.id_salt = Some(egui::IdSalt::new(id_salt));
        self
    }

    /// Draws the picker.
    pub fn show(self, ui: &mut Ui) -> GridSizeResponse {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let enabled = self.enabled && ui.is_enabled() && !crate::form::read_only(ui);
        let id = ui.make_persistent_id(
            self.id_salt
                .unwrap_or_else(|| crate::common::memory::own_salt(ui, &self.label)),
        );
        let cell_id = |size: GridSize| id.with(("cell", size.rows, size.columns));
        let first = GridSize::new(1, 1);
        // One that was away starts afresh (RC-GRID-SIZE-PICKER-1.3).
        let pass = ui.ctx().cumulative_pass_nr();
        let mut memory = memory::load::<Memory>(ui.ctx(), id)
            .filter(|memory| memory.pass + 1 >= pass)
            .unwrap_or(Memory {
                preview: first,
                focused: first,
                focus: self.auto_focus,
                hovered: None,
                pass,
            });
        memory.pass = pass;
        // Bounds that shrink clamp the preview and the focused cell for good, with its focus.
        let had_focus = ui.memory(|m| m.has_focus(cell_id(memory.focused)));
        let focused = memory.focused.clamp_to(self.max);
        memory.focus |= had_focus && focused != memory.focused;
        memory.preview = memory.preview.clamp_to(self.max);
        memory.focused = focused;

        // The keys move the focused cell and the preview from the focused cell.
        if had_focus && enabled {
            let moved = ui.input(|input| {
                let corner = input.modifiers.command;
                if input.modifiers.alt || input.modifiers.shift {
                    return None;
                }
                [
                    Key::ArrowUp,
                    Key::ArrowDown,
                    Key::ArrowLeft,
                    Key::ArrowRight,
                    Key::Home,
                    Key::End,
                ]
                .into_iter()
                .filter(|key| input.key_pressed(*key))
                .filter(|key| !corner || matches!(key, Key::Home | Key::End))
                .find_map(|key| move_grid_size(memory.focused, key, corner, self.max))
            });
            if let Some(next) = moved {
                memory.focused = next;
                memory.preview = next;
                memory.focus = true;
            }
        }

        // The grid grows past the preview and keeps the focused cell.
        let reach = GridSize::new(
            memory.preview.rows.max(memory.focused.rows),
            memory.preview.columns.max(memory.focused.columns),
        );
        let shown = shown_grid_size(reach, self.min, self.max);
        // `.ui-grid-size-picker { gap: 6px; padding: 4px }`, 18 pixel cells 3 apart.
        let (cell, gap, pad) = (18.0, 3.0, 4.0);
        let font = theme.font(tokens.font_size_sm, Weight::Regular);
        let readout_height = ui.fonts_mut(|fonts| fonts.row_height(&font));
        let grid_size = vec2(
            shown.columns as f32 * (cell + gap) - gap,
            shown.rows as f32 * (cell + gap) - gap,
        );
        let total = grid_size + vec2(2.0 * pad, 2.0 * pad + 6.0 + readout_height);
        let (rect, _) = ui.allocate_exact_size(total, Sense::hover());
        let grid_rect = Rect::from_min_size(rect.min + vec2(pad, pad), grid_size);
        let response = ui.interact(grid_rect, id, Sense::hover());
        let label = self.label;
        accesskit_node(ui.ctx(), id, &mut |node| {
            node.set_role(accesskit::Role::Grid);
            node.set_label(label.as_str());
            node.set_row_count(shown.rows);
            node.set_column_count(shown.columns);
            if !enabled {
                node.set_disabled();
            }
        });

        let members = crate::common::access::Members::of(ui);
        let mut selected = None;
        let mut hovered = None;
        let mut painter = ui.painter().clone();
        if !enabled {
            painter.multiply_opacity(theme.disabled_opacity());
        }
        let corner = CornerRadius::same(tokens.radius_xs.round() as u8);
        for row in 1..=shown.rows {
            for column in 1..=shown.columns {
                let size = GridSize::new(row, column);
                let min = grid_rect.min
                    + vec2(
                        (column - 1) as f32 * (cell + gap),
                        (row - 1) as f32 * (cell + gap),
                    );
                let cell_rect = Rect::from_min_size(min, vec2(cell, cell));
                let is_focused = size == memory.focused;
                let sense = if !enabled {
                    Sense::hover()
                } else if is_focused {
                    Sense::click()
                } else {
                    // Pressable, but not a Tab stop of its own.
                    Sense::CLICK
                };
                let cell_response = ui.interact(cell_rect, cell_id(size), sense);
                let name = strings::grid_size_cell(row, column);
                cell_response.describe(&|| WidgetInfo::labeled(Role::Cell, enabled, &name));
                if enabled {
                    if cell_response.hovered() {
                        // One that merely rests here leaves the preview to the keys.
                        if memory.hovered != Some(size) {
                            memory.preview = size;
                        }
                        hovered = Some(size);
                    }
                    focus_clicked(&cell_response);
                    if cell_response.has_focus() && !is_focused {
                        // Focus moved here (a press): the keys go on from this cell.
                        memory.focused = size;
                        memory.preview = size;
                    }
                    if cell_response.clicked() {
                        selected = Some(size);
                    }
                    if ui.input(|input| {
                        input.has_accesskit_action_request(cell_id(size), accesskit::Action::Focus)
                    }) {
                        memory.focused = size;
                        memory.preview = size;
                        memory.focus = true;
                    }
                }
                if cell_response.has_focus() {
                    crate::fit::hold_arrows_of(ui, cell_id(size));
                }
                paint_cell(
                    &painter,
                    cell_rect,
                    corner,
                    row <= memory.preview.rows && column <= memory.preview.columns,
                    &theme,
                );
                if focus_visible(&cell_response) {
                    // `outline: var(--ref-focus-ring); outline-offset: 1px`.
                    painter.rect_stroke(
                        cell_rect.expand(1.0),
                        CornerRadius::same(corner.nw.saturating_add(1)),
                        Stroke::new(2.0, theme.focus()),
                        StrokeKind::Outside,
                    );
                }
            }
        }
        members.join(&response);
        if memory.focus && enabled {
            ui.memory_mut(|m| m.request_focus(cell_id(memory.focused)));
        }
        memory.focus = false;
        memory.hovered = hovered;

        // The readout, hidden from assistive technology: the cells name the size.
        painter.text(
            pos2(grid_rect.center().x, grid_rect.max.y + 6.0),
            Align2::CENTER_TOP,
            strings::grid_size(memory.preview.rows, memory.preview.columns),
            font,
            theme.muted(),
        );
        let preview = memory.preview;
        memory::store(ui.ctx(), id, memory);
        GridSizeResponse {
            response,
            selected,
            preview,
        }
    }
}

/// A cell: the strong border over the canvas, or within the preview the accent border over the
/// accent tint (`[data-in-range]`).
fn paint_cell(
    painter: &egui::Painter,
    rect: Rect,
    corner: CornerRadius,
    in_range: bool,
    theme: &Theme,
) {
    let (fill, border) = if in_range {
        (
            theme.tint(theme.accent(), theme.tokens.tint),
            theme.accent(),
        )
    } else {
        (theme.canvas(), theme.border_strong())
    };
    painter.rect(
        rect,
        corner,
        fill,
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
}

/// What [`GridSizePicker::show`] reports.
#[derive(Debug)]
pub struct GridSizeResponse {
    /// The grid's response.
    pub response: Response,
    /// The size a press, or Enter or Space on the focused cell, chose this frame (`onSelect`).
    pub selected: Option<GridSize>,
    /// The size previewed now.
    pub preview: GridSize,
}
