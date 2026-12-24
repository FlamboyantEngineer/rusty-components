//! Relation matrix: how two sets of items relate, as a grid of rows against columns with a mark
//! in each related cell, coverage counts on the headers, keyboard movement, and cell and header
//! actions the owner applies (`specs/RELATION-MATRIX.md`).

mod model;

use std::f32::consts::FRAC_PI_2;

use egui::{
    Align2, Color32, CornerRadius, Frame, Id, Key, Modifiers, Pos2, Rect, Response, ScrollArea,
    Stroke, Ui, Vec2, WidgetInfo, accesskit, epaint::TextShape, pos2, vec2,
};
use rusty_theme::{Theme, Weight};

pub use model::{MatrixRelation, set_relation, toggle_relation};

use crate::common::access::Describe as _;
use crate::common::access::accesskit_node;
use crate::common::reveal::RevealingScroll as _;
use crate::{
    Glyph, MenuItem, Tone,
    common::{focus_visible, paint_focus_inset},
    fit::one_line,
    strings,
};
use model::RelationIndex;

/// `.ui-relation-matrix__corner, .ui-relation-matrix__row-header { width: 16rem }`.
const ROW_HEADER_WIDTH: f32 = 256.0;
/// `.ui-relation-matrix__header { height: 9rem }`.
const ROTATED_HEADER_HEIGHT: f32 = 144.0;
/// `[data-column-labels='truncated'] .ui-relation-matrix__header { height: 3.25rem }`.
const TRUNCATED_HEADER_HEIGHT: f32 = 52.0;
/// `[data-column-labels='rotated'] .ui-relation-matrix__column-label { max-height: 7rem }`.
const ROTATED_LABEL_MAX: f32 = 112.0;
/// `.ui-relation-matrix { max-height: 24rem }`.
const MAX_HEIGHT: f32 = 384.0;
/// `.ui-relation-matrix__mark { width: 20px; height: 20px }`.
const MARK_SIZE: f32 = 20.0;
/// `.ui-relation-matrix__column[data-uncovered] { box-shadow: inset 0 -3px 0 … }`.
const UNCOVERED_BAR: f32 = 3.0;
/// Rows and columns drawn past each side of the view.
const OVERSCAN: usize = 2;

/// An item on one axis of a [`RelationMatrix`] (`RelationMatrixItem`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MatrixItem {
    /// Identifies the item; relations name it.
    pub id: String,
    /// What its header reads.
    pub label: String,
}

impl MatrixItem {
    /// An item `id` reading `label`.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
        }
    }
}

/// A kind of relation, how its cells read and look (`RelationMatrixKind`).
#[derive(Clone, Debug, PartialEq)]
pub struct RelationKind {
    /// The id relations name in `kind`.
    pub id: String,
    /// What its cells read.
    pub label: String,
    /// The mark's tone, neutral by default.
    pub tone: Tone,
    /// The mark's glyph, a check by default.
    pub glyph: Option<Glyph>,
}

impl RelationKind {
    /// A kind `id` reading `label`.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            tone: Tone::Neutral,
            glyph: None,
        }
    }

    /// The mark's tone.
    #[must_use]
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// The mark's glyph.
    #[must_use]
    pub fn glyph(mut self, glyph: Glyph) -> Self {
        self.glyph = Some(glyph);
        self
    }
}

/// How a matrix fits long column labels (`columnLabels`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColumnLabels {
    /// Turned on their side, reading upwards: the default.
    #[default]
    Rotated,
    /// Cut to the column's width, whole in a tooltip.
    Truncated,
}

/// A body cell: its row and column ids and its relation (`RelationMatrixCell`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelationCell {
    /// The row item's id.
    pub row: String,
    /// The column item's id.
    pub column: String,
    /// The cell's relation: for a cell action the one it holds, for a relation change the one it
    /// should hold. `None` for none.
    pub relation: Option<MatrixRelation>,
}

/// An axis of the matrix.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RelationAxis {
    /// The row items, down the start.
    Row,
    /// The column items, across the top.
    Column,
}

/// A group of header menu actions (`axisActions`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RelationAxisGroup {
    /// Move before and after.
    Move,
    /// Insert before and after.
    Insert,
    /// Remove the item.
    Remove,
}

/// What a header menu asks of an item, relative to its axis order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RelationAxisOperation {
    /// Move it one place earlier.
    MoveBefore,
    /// Move it one place later.
    MoveAfter,
    /// Insert a new item before it.
    InsertBefore,
    /// Insert a new item after it.
    InsertAfter,
    /// Remove it.
    Remove,
}

/// A header menu action to apply (`RelationMatrixAxisAction`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelationAxisAction {
    /// The item's axis.
    pub axis: RelationAxis,
    /// The item's id.
    pub key: String,
    /// What to do.
    pub action: RelationAxisOperation,
}

/// What a relation matrix reports.
#[derive(Debug)]
pub struct RelationMatrixResponse {
    /// The matrix's response.
    pub response: Response,
    /// A body cell pressed this pass (`onCellAction`), with the relation it holds.
    pub cell_action: Option<RelationCell>,
    /// The relation a cell should hold, chosen from its menu (`onRelationChange`).
    pub relation_change: Option<RelationCell>,
    /// A header menu action (`onAxisAction`).
    pub axis_action: Option<RelationAxisAction>,
}

/// A place on the grid: row 0 is the header row, column 0 the row headers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Spot {
    row: usize,
    column: usize,
}

/// The focused cell, by its items so it follows them, and by place for when they go.
#[derive(Clone, Debug, Default)]
struct Current {
    row: Option<String>,
    column: Option<String>,
    at: Spot,
}

#[derive(Clone, Debug, Default)]
struct Memory {
    current: Option<Current>,
    /// Focus the current cell next pass, after a key move or a menu.
    refocus: bool,
    /// Rows a page shows, from the last pass.
    page: usize,
    /// The cell that stood in for the current one while an axis had no items.
    stand_in: Option<Id>,
}

/// A movement key pressed on the focused cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Move {
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    Home,
    End,
    First,
    Last,
}

/// Where `step` takes focus from `at` on a grid of `rows` body rows and `columns` body columns,
/// `page` rows to a page (RC-RELATION-MATRIX-2.1).
fn moved(at: Spot, step: Move, rows: usize, columns: usize, page: usize) -> Spot {
    let page = page.max(1);
    match step {
        Move::Up => Spot {
            row: at.row.saturating_sub(1),
            ..at
        },
        Move::Down => Spot {
            row: (at.row + 1).min(rows),
            ..at
        },
        Move::Left => Spot {
            column: at.column.saturating_sub(1),
            ..at
        },
        Move::Right => Spot {
            column: (at.column + 1).min(columns),
            ..at
        },
        Move::PageUp => Spot {
            row: at.row.saturating_sub(page),
            ..at
        },
        Move::PageDown => Spot {
            row: (at.row + page).min(rows),
            ..at
        },
        Move::Home => Spot { column: 0, ..at },
        Move::End => Spot {
            column: columns,
            ..at
        },
        Move::First => Spot::default(),
        Move::Last => Spot {
            row: rows,
            column: columns,
        },
    }
}

/// The id of the cell at `spot`, by its row and column items.
fn cell_id(id: Id, rows: &[MatrixItem], columns: &[MatrixItem], spot: Spot) -> Id {
    fn key(items: &[MatrixItem], at: usize) -> Option<&str> {
        at.checked_sub(1)
            .and_then(|at| items.get(at))
            .map(|item| item.id.as_str())
    }
    id.with(("cell", key(rows, spot.row), key(columns, spot.column)))
}

/// How two sets of items relate (`RelationMatrix`, RC-RELATION-MATRIX-1).
#[must_use = "show it with `.show(ui)`"]
pub struct RelationMatrix<'a> {
    label: String,
    rows: &'a [MatrixItem],
    columns: &'a [MatrixItem],
    relations: &'a [MatrixRelation],
    rows_label: String,
    kinds: &'a [RelationKind],
    column_labels: ColumnLabels,
    column_width: f32,
    row_height: f32,
    cell_actions: bool,
    relation_menu: bool,
    axis_groups: Vec<RelationAxisGroup>,
}

impl<'a> RelationMatrix<'a> {
    /// A matrix named `label` of `rows` against `columns`, marking `relations`.
    pub fn new(
        label: impl Into<String>,
        rows: &'a [MatrixItem],
        columns: &'a [MatrixItem],
        relations: &'a [MatrixRelation],
    ) -> Self {
        Self {
            label: label.into(),
            rows,
            columns,
            relations,
            rows_label: strings::RELATION_ITEMS.to_owned(),
            kinds: &[],
            column_labels: ColumnLabels::Rotated,
            column_width: 32.0,
            row_height: 32.0,
            cell_actions: false,
            relation_menu: false,
            axis_groups: Vec::new(),
        }
    }

    /// What the corner header reads, naming the rows (`Items` by default).
    pub fn rows_label(mut self, label: impl Into<String>) -> Self {
        self.rows_label = label.into();
        self
    }

    /// The kinds of relation, how their marks read and look.
    pub fn kinds(mut self, kinds: &'a [RelationKind]) -> Self {
        self.kinds = kinds;
        self
    }

    /// How long column labels fit (RC-RELATION-MATRIX-1.4).
    pub fn column_labels(mut self, labels: ColumnLabels) -> Self {
        self.column_labels = labels;
        self
    }

    /// The width of a column, 32 points by default.
    pub fn column_width(mut self, width: f32) -> Self {
        self.column_width = crate::layout::size_or(width, self.column_width);
        self
    }

    /// The height of a row, 32 points by default.
    pub fn row_height(mut self, height: f32) -> Self {
        self.row_height = crate::layout::size_or(height, self.row_height);
        self
    }

    /// Reports presses, Enter and Space on body cells in
    /// [`RelationMatrixResponse::cell_action`] (RC-RELATION-MATRIX-2.2).
    pub fn cell_actions(mut self, on: bool) -> Self {
        self.cell_actions = on;
        self
    }

    /// Gives each body cell a menu of kinds and Remove relation, reported in
    /// [`RelationMatrixResponse::relation_change`] (RC-RELATION-MATRIX-2.4).
    pub fn relation_menu(mut self, on: bool) -> Self {
        self.relation_menu = on;
        self
    }

    /// Gives the row and column headers a menu of these groups, reported in
    /// [`RelationMatrixResponse::axis_action`] (RC-RELATION-MATRIX-2.5).
    pub fn axis_menu(mut self, groups: &[RelationAxisGroup]) -> Self {
        self.axis_groups = groups.to_vec();
        self
    }

    /// Shows the matrix.
    pub fn show(self, ui: &mut Ui) -> RelationMatrixResponse {
        let id = ui.make_persistent_id(("relation-matrix", &self.label));
        let mut memory: Memory = crate::common::memory::take_state(ui.ctx(), id);
        let theme = Theme::of(ui);
        let row_keys: Vec<&str> = self.rows.iter().map(|row| row.id.as_str()).collect();
        let column_keys: Vec<&str> = self
            .columns
            .iter()
            .map(|column| column.id.as_str())
            .collect();
        let index = RelationIndex::new(self.relations, &row_keys, &column_keys);
        let header = match self.column_labels {
            ColumnLabels::Rotated => ROTATED_HEADER_HEIGHT,
            ColumnLabels::Truncated => TRUNCATED_HEADER_HEIGHT,
        };
        let content = vec2(
            ROW_HEADER_WIDTH + self.columns.len() as f32 * self.column_width,
            header + self.rows.len() as f32 * self.row_height,
        );

        // The focused cell follows its items; when one goes, the cell at its place takes over
        // (RC-RELATION-MATRIX-2.3).
        let rows = self.rows.len();
        let columns = self.columns.len();
        let place = |key: Option<&String>, items: &[MatrixItem], last: usize| match key {
            None => 0,
            Some(key) => items
                .iter()
                .position(|item| &item.id == key)
                .map_or_else(|| last.min(items.len()), |at| at + 1),
        };
        let key_of = |items: &[MatrixItem], at: usize| {
            at.checked_sub(1)
                .and_then(|at| items.get(at))
                .map(|item| item.id.clone())
        };
        let mut current = memory.current.clone().unwrap_or_else(|| {
            let at = Spot {
                row: rows.min(1),
                column: columns.min(1),
            };
            Current {
                row: key_of(self.rows, at.row),
                column: key_of(self.columns, at.column),
                at,
            }
        });
        let gone = |key: Option<&String>, items: &[MatrixItem]| {
            key.is_some_and(|key| !items.iter().any(|item| &item.id == key))
        };
        if gone(current.row.as_ref(), self.rows) || gone(current.column.as_ref(), self.columns) {
            // The cell that went held focus: the cell now at its place takes it.
            let old = id.with(("cell", current.row.as_deref(), current.column.as_deref()));
            if ui.memory(|memory| memory.has_focus(old)) {
                memory.refocus = true;
            }
        }
        current.at = Spot {
            row: place(current.row.as_ref(), self.rows, current.at.row),
            column: place(current.column.as_ref(), self.columns, current.at.column),
        };
        current.row = key_of(self.rows, current.at.row);
        current.column = key_of(self.columns, current.at.column);

        // While an axis is empty, as while its items load, the place waits for them and a cell
        // that is left stands in, handing its focus over.
        let waiting = rows == 0 || columns == 0;
        let shown = cell_id(id, self.rows, self.columns, current.at);
        if let Some(stand_in) = memory.stand_in.take()
            && stand_in != shown
            && ui.memory(|memory| memory.has_focus(stand_in))
        {
            memory.refocus = true;
        }

        let mut run = Run {
            matrix: &self,
            id,
            theme,
            index: &index,
            header,
            current: current.at,
            focused: false,
            next: None,
            page: memory.page,
            refocus: std::mem::take(&mut memory.refocus),
            out: Outcome::default(),
        };

        let frame = Frame::new()
            .fill(theme.canvas())
            .stroke(Stroke::new(1.0, theme.border()))
            .corner_radius(rusty_theme::radius(theme.tokens.radius));
        let inner = frame.show(ui, |ui| {
            ScrollArea::both()
                .id_salt(id.with("scroll"))
                .max_height(MAX_HEIGHT)
                .auto_shrink([true, true])
                .show_viewport_revealing(ui, |ui, viewport| {
                    let origin = ui.max_rect().min;
                    ui.set_min_size(content);
                    run.draw(ui, origin, viewport);
                });
        });
        let response = inner.response;
        accesskit_node(ui.ctx(), response.id, &mut |node| {
            node.set_role(accesskit::Role::Grid);
            node.set_label(self.label.clone());
            node.set_row_count(rows + 1);
            node.set_column_count(columns + 1);
        });

        let went = run.next.is_some();
        if let Some(next) = run.next {
            current.at = next;
            current.row = key_of(self.rows, next.row);
            current.column = key_of(self.columns, next.column);
            memory.refocus = true;
        }
        if run.out.menu_chosen {
            memory.refocus = true;
        }
        if memory.refocus {
            ui.ctx().request_repaint();
        }
        memory.page = run.page;
        if waiting && !went {
            memory.stand_in = Some(shown);
        } else {
            memory.current = Some(current);
        }
        let out = run.out;
        crate::common::memory::put_state(ui.ctx(), id, memory);
        RelationMatrixResponse {
            response,
            cell_action: out.cell_action,
            relation_change: out.relation_change,
            axis_action: out.axis_action,
        }
    }
}

#[derive(Default)]
struct Outcome {
    cell_action: Option<RelationCell>,
    relation_change: Option<RelationCell>,
    axis_action: Option<RelationAxisAction>,
    menu_chosen: bool,
}

/// One pass over the visible cells.
struct Run<'r, 'a> {
    matrix: &'r RelationMatrix<'a>,
    id: Id,
    theme: Theme,
    index: &'r RelationIndex<'a>,
    header: f32,
    current: Spot,
    /// Focus is in the grid: the crosshair shows.
    focused: bool,
    /// Where a key or a press moves focus.
    next: Option<Spot>,
    page: usize,
    refocus: bool,
    out: Outcome,
}

/// What a cell of the grid is.
#[derive(Clone, Copy)]
enum Part {
    Corner,
    Column(usize),
    Row(usize),
    Body(usize, usize),
}

impl Run<'_, '_> {
    /// A cell's id, by its items so focus follows them when they reorder.
    fn cell_id(&self, spot: Spot) -> Id {
        let m = self.matrix;
        cell_id(self.id, m.rows, m.columns, spot)
    }

    /// The visible range of `count` items of `size` along an axis whose view starts at `start`
    /// and ends at `end` past the pinned header, widened by the overscan.
    fn window(start: f32, end: f32, size: f32, count: usize) -> std::ops::Range<usize> {
        // Whole items, bounded by the item count.
        let first = (start / size).floor().max(0.0) as usize;
        let last = (end / size).ceil().max(0.0) as usize;
        first.saturating_sub(OVERSCAN)..last.saturating_add(OVERSCAN).min(count)
    }

    fn draw(&mut self, ui: &Ui, origin: Pos2, viewport: Rect) {
        let m = self.matrix;
        let (cw, rh, header) = (m.column_width, m.row_height, self.header);
        let rows = Self::window(viewport.min.y, viewport.max.y - header, rh, m.rows.len());
        let columns = Self::window(
            viewport.min.x,
            viewport.max.x - ROW_HEADER_WIDTH,
            cw,
            m.columns.len(),
        );
        // A page is the rows the view shows below the header.
        let page = ((viewport.height() - header) / rh).floor().max(1.0) as usize;
        self.page = page;
        let focused_id = ui.memory(egui::Memory::focused);
        self.focused = focused_id == Some(self.cell_id(self.current));
        // The focused cell's row and column always draw, so focus never leaves the tree.
        let with_current = |range: std::ops::Range<usize>, at: usize| {
            let mut list: Vec<usize> = range.collect();
            if let Some(at) = at.checked_sub(1)
                && !list.contains(&at)
            {
                list.push(at);
            }
            list
        };
        let row_list = with_current(rows, self.current.row);
        let column_list = with_current(columns, self.current.column);

        let body_x = |column: usize| origin.x + ROW_HEADER_WIDTH + column as f32 * cw;
        let body_y = |row: usize| origin.y + header + row as f32 * rh;
        let pinned_x = origin.x + viewport.min.x;
        let pinned_y = origin.y + viewport.min.y;

        for &row in &row_list {
            for &column in &column_list {
                let rect = Rect::from_min_size(pos2(body_x(column), body_y(row)), vec2(cw, rh));
                self.cell(ui, Part::Body(row, column), rect);
            }
        }
        // The headers come after the body, so they draw and hit over the cells scrolled under
        // them (RC-RELATION-MATRIX-1.1).
        for &column in &column_list {
            let rect = Rect::from_min_size(pos2(body_x(column), pinned_y), vec2(cw, header));
            self.cell(ui, Part::Column(column), rect);
        }
        for &row in &row_list {
            let rect = Rect::from_min_size(pos2(pinned_x, body_y(row)), vec2(ROW_HEADER_WIDTH, rh));
            self.cell(ui, Part::Row(row), rect);
        }
        let corner = Rect::from_min_size(pos2(pinned_x, pinned_y), vec2(ROW_HEADER_WIDTH, header));
        self.cell(ui, Part::Corner, corner);
    }

    fn spot(part: Part) -> Spot {
        match part {
            Part::Corner => Spot::default(),
            Part::Column(column) => Spot {
                row: 0,
                column: column + 1,
            },
            Part::Row(row) => Spot {
                row: row + 1,
                column: 0,
            },
            Part::Body(row, column) => Spot {
                row: row + 1,
                column: column + 1,
            },
        }
    }

    /// The text a cell is read by: a body cell names its row and column, a header its item.
    fn cell_text(&self, part: Part) -> (String, Option<String>) {
        let m = self.matrix;
        let unknown = || (String::new(), None);
        match part {
            Part::Corner => (m.rows_label.clone(), None),
            Part::Column(column) => {
                let Some(item) = m.columns.get(column) else {
                    return unknown();
                };
                let count = self.index.count_column(&item.id);
                (item.label.clone(), Some(strings::relation_count(count)))
            }
            Part::Row(row) => {
                let Some(item) = m.rows.get(row) else {
                    return unknown();
                };
                let count = self.index.count_row(&item.id);
                (item.label.clone(), Some(strings::relation_count(count)))
            }
            Part::Body(row, column) => {
                let (Some(row), Some(column)) = (m.rows.get(row), m.columns.get(column)) else {
                    return unknown();
                };
                let mark = self
                    .index
                    .get(&row.id, &column.id)
                    .map(|relation| self.mark(relation).0);
                (format!("{}, {}", row.label, column.label), mark)
            }
        }
    }

    /// A relation's mark: its label, tone and glyph (RC-RELATION-MATRIX-1.3).
    fn mark(&self, relation: &MatrixRelation) -> (String, Tone, Glyph) {
        let kind = relation
            .kind
            .as_ref()
            .and_then(|kind| self.matrix.kinds.iter().find(|known| &known.id == kind));
        match kind {
            Some(kind) => (
                kind.label.clone(),
                kind.tone,
                kind.glyph.unwrap_or(Glyph::Check),
            ),
            None => (strings::RELATED.to_owned(), Tone::Neutral, Glyph::Check),
        }
    }

    fn cell(&mut self, ui: &Ui, part: Part, rect: Rect) {
        let spot = Self::spot(part);
        let id = self.cell_id(spot);
        let is_current = spot == self.current;
        // One tab stop: only the focused cell takes focus (RC-RELATION-MATRIX-2.1).
        let sense = crate::common::stop_sense(is_current);
        let response = crate::common::press::once(ui.interact(rect, id, sense));
        let role = match part {
            Part::Corner | Part::Column(_) => accesskit::Role::ColumnHeader,
            Part::Row(_) => accesskit::Role::RowHeader,
            Part::Body(..) => accesskit::Role::Cell,
        };
        // The name and value are built only when egui asks for them (a screen reader or an event).
        response.describe(&|| WidgetInfo::labeled(role, true, self.cell_text(part).0));
        accesskit_node(ui.ctx(), id, &mut |node| {
            node.set_row_index(spot.row);
            node.set_column_index(spot.column);
            if let Some(value) = self.cell_text(part).1 {
                node.set_value(value);
            }
        });
        if is_current && self.refocus {
            response.request_focus();
            ui.scroll_to_rect(self.reveal(part, rect), None);
        }
        if is_current {
            crate::fit::hold_arrows(ui, &response);
        }

        self.paint(ui, part, rect, &response);

        if response.clicked() || response.secondary_clicked() {
            // A press focuses the cell, also the one that is the tab stop already.
            if !is_current || !response.has_focus() {
                self.next = Some(spot);
            }
            if response.clicked()
                && let Part::Body(row, column) = part
                && self.matrix.cell_actions
            {
                self.out.cell_action = self.body_cell(row, column);
            }
        }
        if is_current && response.has_focus() {
            self.keys(ui, spot);
        }
        self.menu(part, &response, is_current);
    }

    /// The area a moved-to cell scrolls into view, clear of the pinned headers.
    fn reveal(&self, part: Part, rect: Rect) -> Rect {
        match part {
            Part::Body(..) => {
                Rect::from_min_max(rect.min - vec2(ROW_HEADER_WIDTH, self.header), rect.max)
            }
            Part::Row(_) => Rect::from_min_max(rect.min - vec2(0.0, self.header), rect.max),
            Part::Column(_) => Rect::from_min_max(rect.min - vec2(ROW_HEADER_WIDTH, 0.0), rect.max),
            Part::Corner => rect,
        }
    }

    fn body_cell(&self, row: usize, column: usize) -> Option<RelationCell> {
        let row = self.matrix.rows.get(row)?;
        let column = self.matrix.columns.get(column)?;
        Some(RelationCell {
            row: row.id.clone(),
            column: column.id.clone(),
            relation: self.index.get(&row.id, &column.id).cloned(),
        })
    }

    /// Movement keys on the focused cell (RC-RELATION-MATRIX-2.1).
    fn keys(&mut self, ui: &Ui, at: Spot) {
        let step = ui.input_mut(|input| {
            let command = input.modifiers.command_only();
            if !(input.modifiers.is_none() || command) {
                return None;
            }
            let mut take = |modifiers, key| input.consume_key(modifiers, key);
            if command {
                return if take(Modifiers::COMMAND, Key::Home) {
                    Some(Move::First)
                } else if take(Modifiers::COMMAND, Key::End) {
                    Some(Move::Last)
                } else {
                    None
                };
            }
            [
                (Key::ArrowUp, Move::Up),
                (Key::ArrowDown, Move::Down),
                (Key::ArrowLeft, Move::Left),
                (Key::ArrowRight, Move::Right),
                (Key::PageUp, Move::PageUp),
                (Key::PageDown, Move::PageDown),
                (Key::Home, Move::Home),
                (Key::End, Move::End),
            ]
            .into_iter()
            .find(|(key, _)| take(Modifiers::NONE, *key))
            .map(|(_, step)| step)
        });
        if let Some(step) = step {
            let next = moved(
                at,
                step,
                self.matrix.rows.len(),
                self.matrix.columns.len(),
                self.page,
            );
            if next != at {
                self.next = Some(next);
            }
        }
    }

    fn paint(&self, ui: &Ui, part: Part, rect: Rect, response: &Response) {
        let theme = &self.theme;
        let tokens = theme.tokens;
        let painter = ui.painter();
        let line = Stroke::new(1.0, theme.border());
        let crosshair = |spot: Spot| {
            self.focused
                && match part {
                    Part::Row(_) => spot.row == self.current.row,
                    Part::Column(_) => spot.column == self.current.column,
                    Part::Corner | Part::Body(..) => false,
                }
        };
        let spot = Self::spot(part);
        match part {
            Part::Body(row, column) => {
                let m = self.matrix;
                if m.cell_actions && response.hovered() {
                    painter.rect_filled(rect, CornerRadius::ZERO, theme.hover());
                }
                painter.vline(rect.left() + 0.5, rect.y_range(), line);
                painter.hline(rect.x_range(), rect.bottom() - 0.5, line);
                if let (Some(row), Some(column)) = (m.rows.get(row), m.columns.get(column))
                    && let Some(relation) = self.index.get(&row.id, &column.id)
                {
                    let (_, tone, glyph) = self.mark(relation);
                    painter.circle_filled(rect.center(), MARK_SIZE / 2.0, tone.fill(theme));
                    let icon =
                        Rect::from_center_size(rect.center(), Vec2::splat(tokens.icon_size_md));
                    glyph.paint(painter, icon, tone.on_fill(theme));
                }
            }
            Part::Column(column) => {
                let Some(item) = self.matrix.columns.get(column) else {
                    return;
                };
                let count = self.index.count_column(&item.id);
                painter.rect_filled(rect, CornerRadius::ZERO, theme.surface());
                if crosshair(spot) {
                    painter.rect_filled(rect, CornerRadius::ZERO, theme.selected());
                }
                painter.vline(rect.left() + 0.5, rect.y_range(), line);
                painter.hline(rect.x_range(), rect.bottom() - 0.5, line);
                let (color, weight) = Self::coverage(theme, count);
                if count == 0 {
                    let bar = Rect::from_min_max(
                        pos2(rect.left(), rect.bottom() - 1.0 - UNCOVERED_BAR),
                        pos2(rect.right(), rect.bottom() - 1.0),
                    );
                    painter.rect_filled(bar, CornerRadius::ZERO, tokens.danger.color());
                }
                // `.ui-relation-matrix__column { padding: 6px 2px; gap: 4px }`.
                let count_galley = painter.layout_no_wrap(
                    count.to_string(),
                    theme.font(tokens.font_size_xs, Weight::Regular),
                    if count == 0 { color } else { theme.muted() },
                );
                let count_pos = pos2(
                    rect.center().x - count_galley.size().x / 2.0,
                    rect.bottom() - 6.0 - UNCOVERED_BAR - count_galley.size().y,
                );
                let label_bottom = count_pos.y - 4.0;
                painter.galley(count_pos, count_galley, color);
                let font = theme.font(tokens.font_size_md, weight);
                let full = match self.matrix.column_labels {
                    ColumnLabels::Rotated => {
                        let (galley, cut) =
                            one_line(ui, &item.label, font, color, ROTATED_LABEL_MAX);
                        let size = galley.size();
                        // Turned a quarter counter-clockwise about its top-left corner, the
                        // text's top-left lands at the bottom-left of its turned area.
                        let left = rect.center().x - size.y / 2.0;
                        painter.add(
                            TextShape::new(pos2(left, label_bottom), galley, color)
                                .with_angle(-FRAC_PI_2),
                        );
                        cut
                    }
                    ColumnLabels::Truncated => {
                        let (galley, cut) =
                            one_line(ui, &item.label, font, color, rect.width() - 4.0);
                        let size = galley.size();
                        let at = pos2(rect.center().x - size.x / 2.0, label_bottom - size.y);
                        painter.galley(at, galley, color);
                        cut
                    }
                };
                // A cut label shows whole in a tooltip (RC-RELATION-MATRIX-1.4).
                if full && (response.hovered() || response.has_focus()) {
                    response.clone().on_hover_text(&item.label);
                }
            }
            Part::Row(row) => {
                let Some(item) = self.matrix.rows.get(row) else {
                    return;
                };
                let count = self.index.count_row(&item.id);
                painter.rect_filled(rect, CornerRadius::ZERO, theme.surface());
                if crosshair(spot) {
                    painter.rect_filled(rect, CornerRadius::ZERO, theme.selected());
                }
                painter.vline(rect.right() - 0.5, rect.y_range(), line);
                painter.hline(rect.x_range(), rect.bottom() - 0.5, line);
                let (color, weight) = Self::coverage(theme, count);
                // `.ui-relation-matrix__row-header { padding: 0 8px; gap: 8px }`.
                let count_galley = painter.layout_no_wrap(
                    count.to_string(),
                    theme.font(tokens.font_size_xs, Weight::Regular),
                    if count == 0 { color } else { theme.muted() },
                );
                let count_width = count_galley.size().x;
                painter.galley(
                    Align2::RIGHT_CENTER
                        .anchor_size(
                            pos2(rect.right() - 8.0, rect.center().y),
                            count_galley.size(),
                        )
                        .min,
                    count_galley,
                    color,
                );
                let (galley, _) = one_line(
                    ui,
                    &item.label,
                    theme.font(tokens.font_size_md, weight),
                    color,
                    rect.width() - 24.0 - count_width,
                );
                painter.galley(
                    Align2::LEFT_CENTER
                        .anchor_size(pos2(rect.left() + 8.0, rect.center().y), galley.size())
                        .min,
                    galley,
                    color,
                );
            }
            Part::Corner => {
                painter.rect_filled(rect, CornerRadius::ZERO, theme.surface());
                painter.vline(rect.right() - 0.5, rect.y_range(), line);
                painter.hline(rect.x_range(), rect.bottom() - 0.5, line);
                // `.ui-relation-matrix__corner { align-items: flex-end; padding: 6px 8px }`.
                let galley = painter.layout_no_wrap(
                    self.matrix.rows_label.clone(),
                    theme.font(tokens.font_size_md, Weight::Strong),
                    theme.text(),
                );
                let at = pos2(rect.left() + 8.0, rect.bottom() - 6.0 - galley.size().y);
                painter.galley(at, galley, theme.text());
            }
        }
        if focus_visible(response) {
            paint_focus_inset(painter, rect, CornerRadius::ZERO, theme);
        }
    }

    /// A header's color and weight: danger and strong when it holds no relation.
    fn coverage(theme: &Theme, count: usize) -> (Color32, Weight) {
        if count == 0 {
            (theme.tokens.danger.color(), Weight::Strong)
        } else {
            (theme.text(), Weight::Regular)
        }
    }

    /// The cell and header menus (RC-RELATION-MATRIX-2.4, RC-RELATION-MATRIX-2.5).
    fn menu(&mut self, part: Part, response: &Response, is_current: bool) {
        let m = self.matrix;
        let has_menu = match part {
            Part::Body(..) => m.relation_menu,
            Part::Row(_) | Part::Column(_) => !m.axis_groups.is_empty(),
            Part::Corner => false,
        };
        if !has_menu {
            return;
        }
        let focused = is_current && response.has_focus();
        let chosen = crate::menu::context_menu_keyed(response, focused, |menu| match part {
            Part::Body(row, column) => self.cell_menu(menu, row, column),
            Part::Row(at) => self.axis_menu(menu, RelationAxis::Row, at),
            Part::Column(at) => self.axis_menu(menu, RelationAxis::Column, at),
            Part::Corner => None,
        })
        .flatten();
        match chosen {
            Some(Choice::MatrixRelation(cell)) => {
                self.out.relation_change = Some(cell);
                self.out.menu_chosen = true;
            }
            Some(Choice::Axis(action)) => {
                self.out.axis_action = Some(action);
                self.out.menu_chosen = true;
            }
            None => {}
        }
    }

    fn cell_menu(&self, menu: &mut crate::Menu<'_>, row: usize, column: usize) -> Option<Choice> {
        let cell = self.body_cell(row, column)?;
        let held = cell.relation.as_ref();
        let relation = |kind: Option<&str>| {
            let mut relation = MatrixRelation::new(cell.row.clone(), cell.column.clone());
            relation.kind = kind.map(str::to_owned);
            relation
        };
        let mut chosen = None;
        if self.matrix.kinds.is_empty() {
            if menu
                .add(MenuItem::new(strings::RELATED).checked(held.is_some()))
                .clicked()
            {
                chosen = Some(held.is_none().then(|| relation(None)));
            }
        } else {
            for kind in self.matrix.kinds {
                let checked = held.and_then(|held| held.kind.as_deref()) == Some(kind.id.as_str());
                // The check shows the cell's kind; a kind glyph beside it would read as a second
                // check, so the menu leaves glyphs out.
                let item = MenuItem::new(kind.label.as_str()).checked(checked);
                if menu.add(item).clicked() {
                    chosen = Some((!checked).then(|| relation(Some(&kind.id))));
                }
            }
        }
        menu.separator();
        if menu
            .add(MenuItem::new(strings::REMOVE_RELATION).enabled(held.is_some()))
            .clicked()
        {
            chosen = Some(None);
        }
        chosen.map(|relation| {
            Choice::MatrixRelation(RelationCell {
                relation,
                ..cell.clone()
            })
        })
    }

    fn axis_menu(
        &self,
        menu: &mut crate::Menu<'_>,
        axis: RelationAxis,
        at: usize,
    ) -> Option<Choice> {
        let items = match axis {
            RelationAxis::Row => self.matrix.rows,
            RelationAxis::Column => self.matrix.columns,
        };
        let item = items.get(at)?;
        let (before, after, above, below) = match axis {
            RelationAxis::Row => ("up", "down", "above", "below"),
            RelationAxis::Column => ("left", "right", "left", "right"),
        };
        let mut chosen = None;
        let mut first = true;
        for group in &self.matrix.axis_groups {
            if !first {
                menu.separator();
            }
            first = false;
            let entries: Vec<(String, RelationAxisOperation, bool)> = match group {
                RelationAxisGroup::Move => vec![
                    (
                        strings::move_item(before),
                        RelationAxisOperation::MoveBefore,
                        at > 0,
                    ),
                    (
                        strings::move_item(after),
                        RelationAxisOperation::MoveAfter,
                        at + 1 < items.len(),
                    ),
                ],
                RelationAxisGroup::Insert => vec![
                    (
                        strings::insert_relation_item(above),
                        RelationAxisOperation::InsertBefore,
                        true,
                    ),
                    (
                        strings::insert_relation_item(below),
                        RelationAxisOperation::InsertAfter,
                        true,
                    ),
                ],
                RelationAxisGroup::Remove => vec![(
                    strings::remove_item(&item.label),
                    RelationAxisOperation::Remove,
                    true,
                )],
            };
            for (label, action, enabled) in entries {
                if menu.add(MenuItem::new(label).enabled(enabled)).clicked() {
                    chosen = Some(Choice::Axis(RelationAxisAction {
                        axis,
                        key: item.id.clone(),
                        action,
                    }));
                }
            }
        }
        chosen
    }
}

/// A menu choice.
enum Choice {
    MatrixRelation(RelationCell),
    Axis(RelationAxisAction),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_move_through_body_and_headers_within_the_grid() {
        let at = Spot { row: 2, column: 3 };
        assert_eq!(moved(at, Move::Up, 5, 4, 3), Spot { row: 1, column: 3 });
        assert_eq!(moved(at, Move::Right, 5, 3, 3), at);
        assert_eq!(
            moved(at, Move::PageDown, 5, 4, 3),
            Spot { row: 5, column: 3 }
        );
        assert_eq!(moved(at, Move::PageUp, 5, 4, 3), Spot { row: 0, column: 3 });
        assert_eq!(moved(at, Move::Home, 5, 4, 3), Spot { row: 2, column: 0 });
        assert_eq!(moved(at, Move::End, 5, 4, 3), Spot { row: 2, column: 4 });
        assert_eq!(moved(at, Move::First, 5, 4, 3), Spot::default());
        assert_eq!(moved(at, Move::Last, 5, 4, 3), Spot { row: 5, column: 4 });
    }
}
