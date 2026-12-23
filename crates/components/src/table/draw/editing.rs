//! Editing a cell in place (RC-TABLE-11): opening, the default text editor, custom editors and
//! revoking an edit whose row or column went.

use std::cell::RefCell;

use egui::{Align, Key, Layout, Rect, Ui, UiBuilder, vec2};
use rusty_theme::Size;

use super::{Lane, Part, Run, Spot};
use crate::{
    Input,
    table::{
        CellValue, TableSlot,
        edit::{CellChange, CellEditor, EditEnd, editor_text, read_cell_text},
        tree::NodeKind,
    },
};

/// `.ui-table__cell[data-editing] { padding: 0 4px }`.
const EDITING_PADDING: f32 = 4.0;
/// `.ui-table__editor-message { padding: 2px 6px }`.
const MESSAGE_PADDING: egui::Vec2 = vec2(6.0, 2.0);

/// The cell being edited, kept between passes.
#[derive(Clone, Debug)]
pub(super) struct Editing {
    pub(super) row: String,
    pub(super) column: String,
    /// The default editor's text.
    text: String,
    /// Whether the reader changed the text: until then it follows the cell's latest value.
    edited: bool,
    /// The column's refusal of the last commit.
    message: Option<String>,
    /// Focus goes to the editor on its next pass.
    focus: bool,
    /// Whether the editor held focus at the end of its last pass.
    had_focus: bool,
}

impl<T> Run<'_, '_, T> {
    /// Whether the cell of `key` in `lane` opens an editor: an editable column in an enabled row
    /// (RC-TABLE-11.1, RC-TABLE-11.4).
    pub(super) fn can_edit(&self, key: &str, lane: Option<usize>) -> bool {
        matches!(
            lane.and_then(|lane| self.lanes.get(lane)),
            Some(Lane::Data(at)) if self.column(*at).is_some_and(|column| column.editable)
        ) && !self.is_disabled(key)
    }

    /// Opens the editor of the cell of `key` in `lane`; one cell is edited at a time.
    pub(super) fn open_editor(&mut self, key: &str, lane: usize) {
        let Some(column) = self.lane(lane).and_then(|lane| match lane {
            Lane::Data(at) => self.column(at),
            Lane::Select | Lane::Actions => None,
        }) else {
            return;
        };
        self.memory.editing = Some(Editing {
            row: key.to_owned(),
            column: column.id.clone(),
            text: String::new(),
            edited: false,
            message: None,
            focus: true,
            had_focus: false,
        });
    }

    /// Whether the cell of `key` in `lane` is being edited.
    pub(super) fn edits(&self, key: &str, lane: usize) -> bool {
        let Some(editing) = &self.memory.editing else {
            return false;
        };
        editing.row == key
            && matches!(
                self.lane(lane),
                Some(Lane::Data(at)) if self.column(at).is_some_and(|column| column.id == editing.column)
            )
    }

    /// Closes an editor whose row left the page, became disabled, or whose column hid or stopped
    /// allowing edits, discarding its draft; focus it held goes back to the grid (RC-TABLE-11.4,
    /// RC-TABLE-11.5).
    pub(super) fn revoke_edit(&mut self) {
        let Some(editing) = &self.memory.editing else {
            return;
        };
        let row_drawn = self
            .page
            .iter()
            .any(|node| node.kind == NodeKind::Data && node.key == editing.row);
        let column_editable = self.lanes.iter().any(|lane| {
            matches!(lane, Lane::Data(at)
                if self.column(*at).is_some_and(|column| column.id == editing.column && column.editable))
        });
        if row_drawn && column_editable && !self.is_disabled(&editing.row) {
            return;
        }
        if editing.had_focus {
            self.refocus = true;
        }
        self.memory.editing = None;
    }

    /// Ends the edit; focus returns to the cell when `restore`.
    fn close_editor(&mut self, spot: Spot, restore: bool) {
        self.memory.editing = None;
        if restore {
            self.next = Some(spot);
        }
    }

    /// Draws the editor of the cell at `at` in `lane` over `rect`, the column's own or a text
    /// input (RC-TABLE-11.2, RC-TABLE-11.3).
    pub(super) fn cell_editor(
        &mut self,
        ui: &mut Ui,
        at: usize,
        lane: usize,
        rect: Rect,
        cell: &mut impl FnMut(&mut Ui, &T, TableSlot<'_>),
    ) {
        let Some(Lane::Data(column_at)) = self.lane(lane) else {
            return;
        };
        let spot = Spot {
            row: at + 1,
            lane: Some(lane),
            part: Part::Cell,
        };
        if self
            .column(column_at)
            .is_some_and(|column| column.custom_editor)
        {
            self.custom_editor(ui, at, column_at, spot, rect, cell);
        } else {
            self.default_editor(ui, at, column_at, spot, rect);
        }
    }

    fn custom_editor(
        &mut self,
        ui: &mut Ui,
        at: usize,
        column_at: usize,
        spot: Spot,
        rect: Rect,
        cell: &mut impl FnMut(&mut Ui, &T, TableSlot<'_>),
    ) {
        let Some(mut editing) = self.memory.editing.clone() else {
            return;
        };
        let (Some(node), Some(column)) = (self.node(at), self.column(column_at)) else {
            return;
        };
        let row = node.row;
        let check = |value: &CellValue| {
            column
                .validate
                .as_ref()
                .and_then(|validate| validate(value, row))
        };
        let held = (column.value)(row);
        let editor = CellEditor {
            row: editing.row.clone(),
            column: editing.column.clone(),
            value: held.clone(),
            label: column.header.clone(),
            opening: editing.focus,
            check: &check,
            end: RefCell::new(None),
        };
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(rect.shrink2(vec2(EDITING_PADDING, 0.0)))
                .layout(Layout::left_to_right(Align::Center)),
        );
        cell(&mut child, row, TableSlot::Editor(&editor));
        let drawn = child.min_rect().union(rect);
        let focused = ui.memory(egui::Memory::focused);
        let focus_inside = focused.is_some_and(|id| {
            ui.ctx()
                .read_response(id)
                .is_some_and(|response| drawn.contains(response.rect.center()))
        });
        let mut end = editor.end.into_inner();
        // An Escape the editor's own control took (consumed) is the control's (RC-TABLE-11.3).
        if end.is_none() && editing.had_focus && ui.input(|input| input.key_pressed(Key::Escape)) {
            end = Some(EditEnd::Cancel);
        }
        let restore = focused.is_none() || focus_inside || editing.had_focus;
        match end {
            Some(EditEnd::Commit(value)) => {
                self.report(&editing, &held, value);
                self.close_editor(spot, restore);
            }
            Some(EditEnd::Cancel) => self.close_editor(spot, restore),
            None => {
                editing.focus = false;
                editing.had_focus = focus_inside;
                self.memory.editing = Some(editing);
            }
        }
    }

    fn default_editor(&mut self, ui: &mut Ui, at: usize, column_at: usize, spot: Spot, rect: Rect) {
        let Some(mut editing) = self.memory.editing.clone() else {
            return;
        };
        // egui drops focus on Escape before the pass: the editor that held it cancels.
        if editing.had_focus && ui.input(|input| input.key_pressed(Key::Escape)) {
            self.close_editor(spot, true);
            return;
        }
        let (Some(node), Some(column)) = (self.node(at), self.column(column_at)) else {
            return;
        };
        let row = node.row;
        let held = (column.value)(row);
        let start = editor_text(&held);
        if !editing.edited {
            editing.text.clone_from(&start);
        }
        let size = if self.table.size == Size::Sm {
            Size::Sm
        } else {
            Size::Md
        };
        let inner = rect.shrink2(vec2(EDITING_PADDING, 0.0));
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(inner)
                .layout(Layout::left_to_right(Align::Center)),
        );
        let response = child.add(
            Input::new(&mut editing.text)
                .label(column.header.clone())
                .size(size)
                .width(inner.width())
                .invalid(editing.message.is_some())
                .id_salt(self.id.with(("editor", &editing.row, &editing.column))),
        );
        if editing.focus {
            response.request_focus();
            editing.focus = false;
        }
        if response.changed() {
            editing.edited = true;
            editing.message = None;
        }
        let enter = (response.has_focus() || response.lost_focus())
            && ui.input(|input| input.key_pressed(Key::Enter));
        let submit = if enter {
            Some(true)
        } else if response.lost_focus() {
            Some(false)
        } else {
            None
        };
        editing.had_focus = response.has_focus();
        if let Some(restore) = submit {
            let text = editing.text.clone();
            if text == start {
                self.close_editor(spot, restore);
                return;
            }
            let value = match &column.parse {
                Some(parse) => parse(&text, row),
                None => read_cell_text(&held, &text),
            };
            let message = column
                .validate
                .as_ref()
                .and_then(|validate| validate(&value, row));
            match message {
                // Enter keeps a refused value open with its message; leaving drops it.
                Some(message) if restore => {
                    editing.message = Some(message);
                    editing.focus = true;
                }
                Some(_) => {
                    self.close_editor(spot, false);
                    return;
                }
                None => {
                    self.report(&editing, &held, value);
                    self.close_editor(spot, restore);
                    return;
                }
            }
        }
        if let Some(message) = &editing.message {
            self.editor_message(ui, inner, message);
        }
        self.memory.editing = Some(editing);
    }

    /// Reports a committed value, unless it is the one the cell already holds.
    fn report(&mut self, editing: &Editing, held: &CellValue, value: CellValue) {
        if *held != value {
            self.out.cells_changed.push(CellChange {
                row: editing.row.clone(),
                column: editing.column.clone(),
                before: held.clone(),
                value,
            });
        }
    }

    /// The refusal under the editor: `.ui-table__editor-message`, over the rows below.
    fn editor_message(&self, ui: &Ui, editor: Rect, message: &str) {
        let theme = self.theme;
        let tokens = theme.tokens;
        let galley = ui.painter().layout_no_wrap(
            message.to_owned(),
            theme.font(tokens.font_size_sm, rusty_theme::Weight::Regular),
            theme.on_fill(),
        );
        // `inset-block-start: calc(100% - 2px); inset-inline-start: 4px`.
        let min = editor.left_bottom() + vec2(EDITING_PADDING, -2.0);
        let bubble = Rect::from_min_size(min, galley.size() + 2.0 * MESSAGE_PADDING);
        let painter = ui
            .ctx()
            .layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                self.id.with("editor-message"),
            ))
            .with_clip_rect(ui.clip_rect());
        painter.rect_filled(
            bubble,
            rusty_theme::radius(tokens.radius_sm),
            tokens.danger_fill.color(),
        );
        painter.galley(bubble.min + MESSAGE_PADDING, galley, theme.on_fill());
    }
}
