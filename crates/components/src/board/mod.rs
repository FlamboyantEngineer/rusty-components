//! Board: cards in columns (and lanes), counted against limits, collapsed, added to, and moved
//! by pointer drag and drop and by keyboard, the owner applying each move (`specs/BOARD.md`).

mod moves;

use std::collections::{BTreeSet, HashMap};

use egui::{
    Align, CornerRadius, Id, Key, Layout, Modifiers, Pos2, Rect, Response, Role, ScrollArea, Sense,
    Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

pub use moves::{BoardColumnMove, BoardMove, BoardPosition, apply_board_move, apply_column_move};

use crate::common::flag;
use crate::common::reveal::RevealingScroll as _;
use crate::common::{access::Describe as _, setters};
use crate::{
    Button, DragHandle, EmptyState, ExpandToggle, Glyph, Variant,
    common::{
        auto_scroll::{auto_scroll, auto_scroll_around},
        galley, paint_focus_inset, touch,
    },
    focus_visible,
    layout::size_or,
    strings,
};

/// `.ui-board__column, .ui-board__cell { width: 264px }`.
const COLUMN_WIDTH: f32 = 264.0;
/// `[data-collapsed] { width: 44px }`.
const COLLAPSED_WIDTH: f32 = 44.0;
/// `.ui-board__columns, .ui-board__cells { gap: 8px }`.
const GAP: f32 = 8.0;
/// `.ui-board__column { min-height: 40px }`.
const HEADER_HEIGHT: f32 = 40.0;
/// `.ui-board__lane-header { padding: 4px 0 }` around a small control.
const LANE_HEADER_HEIGHT: f32 = 32.0;
/// `.ui-board__cell { min-height: 96px }`.
const CELL_MIN_HEIGHT: f32 = 96.0;
/// A card's height before it is measured.
const CARD_ESTIMATE: f32 = 40.0;
/// `.ui-board__card { border-bottom: 6px solid transparent }` and the cell's 4px gap.
const CARD_SPACING: f32 = 10.0;

/// One column of a [`Board`] (`BoardColumn`).
#[derive(Clone, Debug, PartialEq)]
pub struct BoardColumn {
    /// The column's key, which items name.
    pub id: String,
    /// Its title.
    pub title: String,
    /// The most cards it should hold.
    pub limit: Option<usize>,
    /// A decorative icon before the title.
    pub icon: Option<Glyph>,
}

impl BoardColumn {
    /// A column keyed by `id`, titled `title`.
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            limit: None,
            icon: None,
        }
    }

    setters! {
        /// The most cards it should hold.
        #[must_use]
        limit(limit: usize) = Some(limit);
        /// A decorative icon before the title.
        #[must_use]
        icon(icon: Glyph) = Some(icon);
    }
}

/// One lane of a [`Board`] (`BoardLane`).
#[derive(Clone, Debug, PartialEq)]
pub struct BoardLane {
    /// The lane's key, which items name.
    pub id: String,
    /// Its title.
    pub title: String,
    /// A decorative icon before the title.
    pub icon: Option<Glyph>,
}

impl BoardLane {
    /// A lane keyed by `id`, titled `title`.
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            icon: None,
        }
    }

    /// A decorative icon before the title.
    #[must_use]
    pub fn icon(mut self, icon: Glyph) -> Self {
        self.icon = Some(icon);
        self
    }
}

/// A cell of a board: its column and lane (`BoardCellAddress`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BoardCell {
    /// The column's key.
    pub column: String,
    /// The lane's key, `None` without lanes.
    pub lane: Option<String>,
}

/// What a board reports.
#[derive(Debug)]
pub struct BoardResponse {
    /// The board's response.
    pub response: Response,
    /// The key of the card pressed this pass (`onAction`).
    pub action: Option<String>,
    /// A card move to apply (`reorder.onMove`).
    pub moved: Option<BoardMove>,
    /// A column move to apply (`onColumnMove`).
    pub column_moved: Option<BoardColumnMove>,
    /// The cell whose add button was pressed (`onAddCard`).
    pub add_card: Option<BoardCell>,
    /// A column or lane collapsed or expanded this pass.
    pub collapsed_changed: bool,
}

type Accessor<'a, T> = Box<dyn Fn(&T) -> String + 'a>;
type ColumnActions<'a> = Box<dyn FnMut(&mut Ui, &BoardColumn) + 'a>;

/// Columns of cards, optionally split into lanes (`Board`, RC-BOARD-1).
#[must_use = "show it with `.show(ui, |ui, item, collapsed| …)`"]
pub struct Board<'a, T> {
    label: String,
    columns: &'a [BoardColumn],
    items: &'a [T],
    key: Accessor<'a, T>,
    column_of: Accessor<'a, T>,
    lanes: &'a [BoardLane],
    lane_of: Option<Accessor<'a, T>>,
    text: Option<Accessor<'a, T>>,
    reorder: bool,
    handle_drag: bool,
    column_moves: bool,
    add_card: bool,
    empty_text: Option<String>,
    collapsed_columns: Vec<String>,
    collapsed_lanes: Vec<String>,
    column_actions: Option<ColumnActions<'a>>,
    column_width: f32,
}

impl<'a, T> Board<'a, T> {
    /// A board named `label` of `items`, each keyed by `key` and placed in a column by
    /// `column_of` (items whose column is not on the board are left out).
    pub fn new(
        label: impl Into<String>,
        columns: &'a [BoardColumn],
        items: &'a [T],
        key: impl Fn(&T) -> String + 'a,
        column_of: impl Fn(&T) -> String + 'a,
    ) -> Self {
        Self {
            label: label.into(),
            columns,
            items,
            key: Box::new(key),
            column_of: Box::new(column_of),
            lanes: &[],
            lane_of: None,
            text: None,
            reorder: false,
            handle_drag: false,
            column_moves: false,
            add_card: false,
            empty_text: None,
            collapsed_columns: Vec::new(),
            collapsed_lanes: Vec::new(),
            column_actions: None,
            column_width: COLUMN_WIDTH,
        }
    }

    /// Splits the board into `lanes`, each card placed by `lane_of` (RC-BOARD-1.3).
    pub fn lanes(mut self, lanes: &'a [BoardLane], lane_of: impl Fn(&T) -> String + 'a) -> Self {
        self.lanes = lanes;
        self.lane_of = Some(Box::new(lane_of));
        self
    }

    setters! {
        /// Each card's text, which names it (`getTextValue`); its key by default.
        text(text: impl Fn(&T) -> String + 'a) = Some(Box::new(text));
        /// Lets the reader move cards (`reorder`, RC-BOARD-2.2).
        reorder(reorder: bool) = reorder;
        /// Starts a card's pointer drag only from its handle (`dragTrigger: 'handle'`).
        drag_from_handle(handle: bool) => handle_drag = handle;
        /// Lets the reader move columns (`onColumnMove`, RC-BOARD-3).
        column_moves(moves: bool) = moves;
        /// Ends every open cell with an add button (`onAddCard`, RC-BOARD-1.6).
        add_card(add: bool) = add;
        /// What an empty cell reads (`emptyState`); `No cards` by default.
        empty_text(text: impl Into<String>) = Some(text.into());
        /// The columns collapsed when the board first shows (`defaultCollapsedColumns`).
        default_collapsed_columns(columns: &[&str]) => collapsed_columns =
            columns.iter().map(|key| (*key).to_owned()).collect();
        /// The lanes collapsed when the board first shows (`defaultCollapsedLanes`).
        default_collapsed_lanes(lanes: &[&str]) => collapsed_lanes =
            lanes.iter().map(|key| (*key).to_owned()).collect();
        /// The width of each open column and its cells, 264 points by default (a host stylesheet's
        /// `.ui-board__column` width).
        column_width(width: f32) = size_or(width, COLUMN_WIDTH);
        /// Controls drawn at the end of each open column header (`renderColumnActions`).
        column_actions(actions: impl FnMut(&mut Ui, &BoardColumn) + 'a) = Some(Box::new(actions));
    }
}

/// What a board keeps between passes.
#[derive(Clone, Debug, Default)]
struct Memory {
    seeded: bool,
    collapsed_columns: BTreeSet<String>,
    collapsed_lanes: BTreeSet<String>,
    /// Each card's measured height.
    heights: HashMap<String, f32>,
    /// How much taller the cell's cards measured this pass than they were drawn.
    grown: f32,
    /// Each lane's measured cell height.
    rows: HashMap<usize, f32>,
    /// Each cell's tab stop: the card last focused there.
    current: HashMap<(usize, usize), String>,
    /// A card to focus this pass.
    focus: Option<String>,
    /// The focused card, with its lane, column and place in the cell.
    held: Option<(String, usize, usize, usize)>,
    /// A column handle to focus this pass.
    focus_column: Option<String>,
    /// The column whose toggle takes focus: it stands at another place, as another control, once
    /// the column collapsed or opened.
    focus_toggle: Option<String>,
    /// Where cells, cards (while a button is down) and headers were drawn last pass.
    cells: Vec<(Rect, usize, usize)>,
    cards: Vec<(Rect, String, usize, usize)>,
    headers: Vec<(Rect, usize)>,
    drag: Option<Drag>,
    column_drag: Option<Drag>,
}

impl Memory {
    /// Keeps a card's new height, `grown` from the one it was drawn at, and forgets the heights of
    /// cards the board no longer holds, so the map stays bounded.
    fn remember_height(&mut self, key: &str, grown: f32, height: f32, keys: &[String]) {
        self.heights.insert(key.to_owned(), height);
        self.grown += grown;
        if self.heights.len() > keys.len() {
            let kept: std::collections::HashSet<&str> = keys.iter().map(String::as_str).collect();
            self.heights.retain(|key, _| kept.contains(key.as_str()));
        }
    }

    /// Follows focus to and from the card `response` draws: a card that is not its cell's tab
    /// stop still takes focus asked for by assistive technology, becoming the tab stop.
    fn follow_focus(&mut self, ui: &Ui, response: &Response, place: &CardPlace<'_>) {
        let key = place.key;
        let cell = (place.lane, place.column);
        if !place.current
            && ui.input(|input| {
                input.has_accesskit_action_request(response.id, egui::accesskit::Action::Focus)
            })
        {
            self.focus = Some(key.to_owned());
            self.current.insert(cell, key.to_owned());
            ui.ctx().request_repaint();
        }
        let name = place.text.to_owned();
        response.describe(&|| WidgetInfo::labeled(Role::Row, true, &name));
        if self.focus.as_deref() == Some(key) {
            response.request_focus();
            self.focus = None;
        }
        if response.has_focus() {
            self.held = Some((key.to_owned(), place.lane, place.column, place.position));
        }
        if response.has_focus() || response.clicked() {
            self.current.insert(cell, key.to_owned());
        }
    }
}

/// A pointer drag of a card or a column.
#[derive(Clone, Debug)]
struct Drag {
    key: String,
    origin: Pos2,
    moved: bool,
    /// Points the host around the board has still to scroll.
    owed: f32,
}

/// Where a dragged card would land.
#[derive(Clone, Debug)]
struct Landing {
    lane: usize,
    column: usize,
    target: Option<String>,
    position: BoardPosition,
    /// The indicator's height, `NaN` for an empty cell.
    line: f32,
}

impl<T> Board<'_, T> {
    /// Shows the board, drawing each card's content with `card(ui, item, collapsed)`.
    pub fn show(self, ui: &mut Ui, mut card: impl FnMut(&mut Ui, &T, bool)) -> BoardResponse {
        let items = self.items;
        let numbers: Vec<usize> = (0..items.len()).collect();
        self.numbered(&numbers)
            .show_numbered(ui, &mut |ui, at, collapsed| {
                if let Some(item) = items.get(*at) {
                    card(ui, item, collapsed);
                }
            })
    }

    /// The same board over its items' places, so that the drawing below is compiled once and not
    /// again for every item type.
    fn numbered<'n>(self, numbers: &'n [usize]) -> Board<'n, usize>
    where
        Self: 'n,
        T: 'n,
    {
        let items = self.items;
        Board {
            label: self.label,
            columns: self.columns,
            items: numbers,
            key: numbered(items, self.key),
            column_of: numbered(items, self.column_of),
            lanes: self.lanes,
            lane_of: self.lane_of.map(|read| numbered(items, read)),
            text: self.text.map(|read| numbered(items, read)),
            reorder: self.reorder,
            handle_drag: self.handle_drag,
            column_moves: self.column_moves,
            add_card: self.add_card,
            empty_text: self.empty_text,
            collapsed_columns: self.collapsed_columns,
            collapsed_lanes: self.collapsed_lanes,
            column_actions: self.column_actions,
            column_width: self.column_width,
        }
    }
}

/// `read` of an item, asked by the item's place.
fn numbered<'n, T: 'n>(items: &'n [T], read: Accessor<'n, T>) -> Accessor<'n, usize> {
    Box::new(move |at| items.get(*at).map(&read).unwrap_or_default())
}

/// Draws one card: its item's place, and whether its column is collapsed.
type DrawCard<'c> = dyn FnMut(&mut Ui, &usize, bool) + 'c;

impl Board<'_, usize> {
    fn show_numbered(self, ui: &mut Ui, card: &mut DrawCard<'_>) -> BoardResponse {
        crate::common::upright(ui, |ui| self.show_upright(ui, card))
    }

    /// [`Self::show`] in a layout that runs down from the top left.
    fn show_upright(mut self, ui: &mut Ui, card: &mut DrawCard<'_>) -> BoardResponse {
        let id = crate::common::memory::own_id(ui, ("board", &self.label));
        let mut memory: Memory = crate::common::memory::take_state(ui.ctx(), id);
        if !memory.seeded {
            memory.seeded = true;
            memory.collapsed_columns = self.collapsed_columns.iter().cloned().collect();
            memory.collapsed_lanes = self.collapsed_lanes.iter().cloned().collect();
        }
        let held = memory.held.take();
        let theme = Theme::of(ui);
        let keys: Vec<String> = self.items.iter().map(|item| (self.key)(item)).collect();
        let named: Vec<String>;
        let texts: &[String] = match &self.text {
            Some(text) => {
                named = self.items.iter().map(text).collect();
                &named
            }
            None => &keys,
        };
        // Cells from data, keeping the items' order (RC-BOARD-2.1).
        let lane_count = self.lanes.len().max(1);
        let mut cells: Vec<Vec<Vec<usize>>> =
            vec![vec![Vec::new(); self.columns.len()]; lane_count];
        for (index, item) in self.items.iter().enumerate() {
            let column_key = (self.column_of)(item);
            let Some(column) = self
                .columns
                .iter()
                .position(|column| column.id == column_key)
            else {
                continue;
            };
            let lane = match &self.lane_of {
                Some(lane_of) if !self.lanes.is_empty() => {
                    let lane_key = lane_of(item);
                    let Some(lane) = self.lanes.iter().position(|lane| lane.id == lane_key) else {
                        continue;
                    };
                    lane
                }
                _ => 0,
            };
            if let Some(cell) = cells.get_mut(lane).and_then(|lane| lane.get_mut(column)) {
                cell.push(index);
            }
        }
        let counts: Vec<usize> = (0..self.columns.len())
            .map(|column| {
                cells
                    .iter()
                    .filter_map(|lane| lane.get(column))
                    .map(Vec::len)
                    .sum()
            })
            .collect();
        let collapsed: Vec<bool> = self
            .columns
            .iter()
            .map(|column| memory.collapsed_columns.contains(&column.id))
            .collect();
        let widths: Vec<f32> = collapsed
            .iter()
            .map(|collapsed| {
                if *collapsed {
                    COLLAPSED_WIDTH
                } else {
                    self.column_width
                }
            })
            .collect();
        let mut lefts = Vec::with_capacity(widths.len());
        let mut x = 0.0;
        for width in &widths {
            lefts.push(x);
            x += width + GAP;
        }
        let total_width = (x - GAP).max(0.0);

        // Escape abandons a drag; a release ends it, also one while the board was not drawn
        // (RC-FOCUS-3.3).
        if ui.input(|input| input.key_pressed(Key::Escape)) || crate::common::drag::over(ui) {
            memory.drag = None;
            memory.column_drag = None;
        }
        // So is the drag of a card or column that left, or that nothing moves any more
        // (RC-FOCUS-3.4).
        let has_card = |key: &str| self.items.iter().any(|item| (self.key)(item) == key);
        let has_column = |key: &str| self.columns.iter().any(|column| column.id == key);
        (memory.drag).take_if(|drag| !self.reorder || !has_card(&drag.key));
        (memory.column_drag).take_if(|drag| !self.column_moves || !has_column(&drag.key));
        let pointer = crate::common::layer::interact_pos(ui);
        let released = ui.input(|input| input.pointer.primary_released());
        for drag in [&mut memory.drag, &mut memory.column_drag]
            .into_iter()
            .flatten()
        {
            if let Some(now) = pointer
                && (now - drag.origin).length() >= 4.0
            {
                drag.moved = true;
            }
        }
        let landing = Self::landing(&memory, pointer);
        let column_landing = self.column_landing(&memory, pointer);

        let out = BoardResponse {
            response: ui.interact(Rect::NOTHING, id, Sense::hover()),
            action: None,
            moved: None,
            column_moved: None,
            add_card: None,
            collapsed_changed: false,
        };
        let mut run = Run {
            id,
            theme,
            memory,
            out,
        };
        let mut next_cells = Vec::new();
        // Only a drag asks where the cards are.
        let tracked = run.memory.drag.is_some() || ui.input(|input| input.pointer.any_down());
        let mut next_cards = Vec::new();
        let mut held_drawn = false;
        let mut next_headers = Vec::new();
        let members = crate::common::access::Members::of(ui);
        let start = ui.cursor().min;
        ScrollArea::horizontal()
            .id_salt(id.with("viewport"))
            .auto_shrink([false, true])
            .show_revealing(ui, |ui| {
                ui.set_min_width(total_width);
                ui.spacing_mut().item_spacing.y = GAP;
                let (header_row, _) =
                    ui.allocate_exact_size(vec2(total_width, HEADER_HEIGHT), Sense::hover());
                let origin = header_row.min;
                // Column headers (RC-BOARD-1.1, 1.2, 1.4, 1.9, 1.10, 3).
                for index in 0..self.columns.len() {
                    let (Some(&left), Some(&width), Some(&count)) =
                        (lefts.get(index), widths.get(index), counts.get(index))
                    else {
                        continue;
                    };
                    let rect = Rect::from_min_size(
                        pos2(origin.x + left, origin.y),
                        vec2(width, HEADER_HEIGHT),
                    );
                    next_headers.push((rect, index));
                    self.header(ui, &mut run, rect, index, count, column_landing.as_ref());
                }
                for (lane_index, lane_cells) in cells.iter().enumerate() {
                    let lane = self.lanes.get(lane_index);
                    let lane_members = crate::common::access::Members::of(ui);
                    let lane_top = ui.cursor().min.y;
                    let lane_collapsed =
                        lane.is_some_and(|lane| run.memory.collapsed_lanes.contains(&lane.id));
                    if let Some(lane) = lane {
                        let count: usize = lane_cells.iter().map(Vec::len).sum();
                        Self::lane_header(ui, &mut run, lane, count, total_width);
                    }
                    if lane_collapsed {
                        continue;
                    }
                    let height = run
                        .memory
                        .rows
                        .get(&lane_index)
                        .copied()
                        .unwrap_or(CELL_MIN_HEIGHT);
                    let (row, _) =
                        ui.allocate_exact_size(vec2(total_width, height), Sense::hover());
                    let mut tallest: f32 = CELL_MIN_HEIGHT;
                    for (column_index, column) in self.columns.iter().enumerate() {
                        let (Some(&left), Some(&width), Some(cell)) = (
                            lefts.get(column_index),
                            widths.get(column_index),
                            lane_cells.get(column_index),
                        ) else {
                            continue;
                        };
                        let is_collapsed = flag(&collapsed, column_index);
                        let rect = Rect::from_min_size(
                            pos2(row.min.x + left, row.min.y),
                            vec2(width, height),
                        );
                        next_cells.push((rect, lane_index, column_index));
                        let mut name = column.title.clone();
                        if let Some(lane) = lane {
                            name = format!("{name}, {}", lane.title);
                        }
                        let cell_response = ui.interact(
                            rect,
                            id.with(("cell", lane_index, column_index)),
                            Sense::hover(),
                        );
                        cell_response.describe(&|| WidgetInfo::labeled(Role::Grid, true, &name));
                        let members = crate::common::access::Members::of(ui);
                        ui.painter().rect_filled(
                            rect,
                            rusty_theme::radius(run.theme.tokens.radius),
                            run.theme.canvas(),
                        );
                        let mut cell_ui = ui.new_child(
                            crate::common::keyed(
                                ui,
                                id.with(("cell", lane.map(|lane| &lane.id), &column.id)),
                            )
                            .max_rect(Rect::from_min_size(
                                rect.min,
                                vec2(rect.width(), f32::INFINITY),
                            ))
                            .layout(Layout::top_down(Align::Min)),
                        );
                        cell_ui.spacing_mut().item_spacing.y = 0.0;
                        cell_ui.add_space(4.0);
                        let current = run
                            .memory
                            .current
                            .get(&(lane_index, column_index))
                            .filter(|key| cell.iter().any(|index| keys.get(*index) == Some(*key)))
                            .cloned()
                            .or_else(|| cell.first().and_then(|index| keys.get(*index)).cloned());
                        run.memory.grown = 0.0;
                        for (position, item_index) in cell.iter().enumerate() {
                            let (Some(key), Some(item), Some(text)) = (
                                keys.get(*item_index),
                                self.items.get(*item_index),
                                texts.get(*item_index),
                            ) else {
                                continue;
                            };
                            let members = crate::common::access::Members::of(&cell_ui);
                            let rect = self.card(
                                &mut cell_ui,
                                &mut run,
                                card,
                                &CardPlace {
                                    item,
                                    key,
                                    text,
                                    lane: lane_index,
                                    column: column_index,
                                    position,
                                    current: current.as_deref() == Some(key.as_str()),
                                    collapsed: is_collapsed,
                                    keys: &keys,
                                    cell,
                                    neighbours: (
                                        column_index
                                            .checked_sub(1)
                                            .and_then(|left| lane_cells.get(left))
                                            .map(Vec::as_slice),
                                        lane_cells.get(column_index + 1).map(Vec::as_slice),
                                    ),
                                },
                            );
                            members.join_id(cell_ui.ctx(), id.with(("card", key.as_str())));
                            if tracked {
                                next_cards.push((rect, key.clone(), lane_index, column_index));
                            }
                            held_drawn |= held.as_ref().is_some_and(|(held, ..)| held == key);
                            cell_ui.add_space(CARD_SPACING);
                        }
                        let open = !is_collapsed;
                        if open && cell.is_empty() {
                            let text = self.empty_text.as_deref().unwrap_or(strings::NO_CARDS);
                            cell_ui.vertical_centered(|ui| {
                                EmptyState::new("")
                                    .description(text)
                                    .size(Size::Sm)
                                    .show(ui, |_| {});
                            });
                        }
                        if open && self.add_card {
                            cell_ui.add_space(4.0);
                            let added = cell_ui.add(
                                Button::new(strings::ADD_CARD)
                                    .start_glyph(Glyph::Plus)
                                    .variant(Variant::Ghost)
                                    .size(Size::Sm)
                                    .full_width(true),
                            );
                            if added.clicked() {
                                run.out.add_card = Some(BoardCell {
                                    column: column.id.clone(),
                                    lane: lane.map(|lane| lane.id.clone()),
                                });
                            }
                        }
                        cell_ui.add_space(4.0);
                        members.join(&cell_response);
                        // By the heights the cards measured this pass, not the ones drawn.
                        tallest = tallest.max(cell_ui.min_rect().height() + run.memory.grown);
                        // Where a dragged card would land (RC-BOARD-2.2).
                        if let Some(landing) = &landing
                            && landing.lane == lane_index
                            && landing.column == column_index
                        {
                            let accent = run.theme.accent();
                            if landing.line.is_nan() {
                                ui.painter().rect_stroke(
                                    rect,
                                    rusty_theme::radius(run.theme.tokens.radius),
                                    Stroke::new(2.0, accent),
                                    StrokeKind::Inside,
                                );
                            } else {
                                let y = match landing.position {
                                    BoardPosition::Before => landing.line - 3.0,
                                    BoardPosition::After => landing.line + 3.0,
                                };
                                ui.painter().line_segment(
                                    [pos2(rect.min.x + 4.0, y), pos2(rect.max.x - 4.0, y)],
                                    Stroke::new(2.0, accent),
                                );
                            }
                        }
                    }
                    if (tallest - height).abs() > 0.5 {
                        let first = run.memory.rows.insert(lane_index, tallest).is_none();
                        crate::common::lay_out_again(ui.ctx(), first, "a board lane's height");
                    }
                    if let Some(lane) = lane {
                        let rect = Rect::from_min_max(
                            pos2(origin.x, lane_top),
                            pos2(origin.x + total_width, ui.cursor().min.y),
                        );
                        let lane_response =
                            ui.interact(rect, id.with(("lane", lane_index)), Sense::hover());
                        let title = lane.title.clone();
                        lane_response.describe(&|| WidgetInfo::labeled(Role::Group, true, &title));
                        lane_members.join(&lane_response);
                    }
                }
                let drags = [&run.memory.drag, &run.memory.column_drag];
                if drags.into_iter().flatten().any(|drag| drag.moved) {
                    let across = egui::Vec2b::new(true, false);
                    auto_scroll(ui, ui.clip_rect(), ui.min_rect(), across);
                }
            });
        let drags = [&mut run.memory.drag, &mut run.memory.column_drag];
        if let Some(drag) = drags.into_iter().flatten().find(|drag| drag.moved) {
            let drawn = Rect::from_min_max(start, ui.min_rect().max);
            auto_scroll_around(ui, drawn, &mut drag.owed);
        }

        // Drops (RC-BOARD-2.2, 3.1).
        if released {
            if let Some(drag) = run.memory.drag.take()
                && drag.moved
                && let Some(landing) = landing
                && let Some(moved) = self.move_to(
                    &drag.key,
                    (landing.lane, landing.column),
                    landing.target,
                    landing.position,
                )
            {
                run.out.moved = Some(moved);
                run.memory
                    .current
                    .insert((landing.lane, landing.column), drag.key.clone());
                run.memory.focus = Some(drag.key);
                ui.ctx().request_repaint();
            }
            if let Some(drag) = run.memory.column_drag.take()
                && drag.moved
                && let Some((target, position)) = column_landing
                && let Some(target) = self.columns.get(target)
            {
                run.out.column_moved = Some(BoardColumnMove {
                    key: drag.key,
                    target: target.id.clone(),
                    position,
                });
            }
        }
        // The focused card went away: its nearest neighbour in the cell takes focus (RC-BOARD-4.1).
        if run.memory.held.is_none()
            && let Some((key, lane, column, position)) = held
            && !held_drawn
            && crate::common::focus_is_free(ui, id.with(("card", key.as_str())))
            && let Some(cell) = cells.get(lane).and_then(|lane| lane.get(column))
            && let Some(next) = cell.get(position).or(cell.last())
            && let Some(next) = keys.get(*next)
        {
            run.memory.current.insert((lane, column), next.clone());
            run.memory.focus = Some(next.clone());
            ui.ctx().request_repaint();
        }
        run.memory.cells = next_cells;
        run.memory.cards = next_cards;
        run.memory.headers = next_headers;
        let rect = Rect::from_min_max(start, ui.min_rect().max);
        let response = ui.interact(rect, id, Sense::hover());
        let label = self.label.clone();
        response.describe(&|| WidgetInfo::labeled(Role::Group, true, &label));
        members.join(&response);
        run.out.response = response;
        crate::common::memory::put_state(ui.ctx(), id, run.memory);
        run.out
    }

    /// The move of the card `key` to a column of a lane, before or after `target`.
    fn move_to(
        &self,
        key: &str,
        (lane, column): (usize, usize),
        target: Option<String>,
        position: BoardPosition,
    ) -> Option<BoardMove> {
        Some(BoardMove {
            key: key.to_owned(),
            column: self.columns.get(column)?.id.clone(),
            lane: self.lanes.get(lane).map(|lane| lane.id.clone()),
            target,
            position,
        })
    }

    /// Where the dragged card would land under the pointer, from last pass's layout.
    fn landing(memory: &Memory, pointer: Option<Pos2>) -> Option<Landing> {
        let drag = memory.drag.as_ref().filter(|drag| drag.moved)?;
        let pointer = pointer?;
        let &(_, lane, column) = memory.cells.iter().find(|(rect, _, _)| {
            rect.x_range().contains(pointer.x)
                && rect.min.y <= pointer.y
                && pointer.y <= rect.max.y + GAP
        })?;
        let cards: Vec<(String, f32, f32)> = memory
            .cards
            .iter()
            .filter(|(_, _, card_lane, card_column)| *card_lane == lane && *card_column == column)
            .map(|(rect, key, _, _)| (key.clone(), rect.min.y, rect.max.y))
            .collect();
        let (target, position, indicator) = moves::drop_spot(&cards, &drag.key, pointer.y)?;
        Some(Landing {
            lane,
            column,
            target,
            position,
            line: indicator,
        })
    }

    /// The column header the dragged column would take the slot of.
    fn column_landing(
        &self,
        memory: &Memory,
        pointer: Option<Pos2>,
    ) -> Option<(usize, BoardPosition)> {
        let drag = memory.column_drag.as_ref().filter(|drag| drag.moved)?;
        let pointer = pointer?;
        let from = self
            .columns
            .iter()
            .position(|column| column.id == drag.key)?;
        let &(_, target) = memory
            .headers
            .iter()
            .find(|(rect, _)| rect.x_range().contains(pointer.x))?;
        if target == from {
            return None;
        }
        // From the start side it lands after the target, else before.
        let position = if from < target {
            BoardPosition::After
        } else {
            BoardPosition::Before
        };
        Some((target, position))
    }

    /// One column header.
    fn header(
        &mut self,
        ui: &mut Ui,
        run: &mut Run,
        rect: Rect,
        index: usize,
        count: usize,
        landing: Option<&(usize, BoardPosition)>,
    ) {
        let Run {
            theme, memory, out, ..
        } = run;
        let tokens = theme.tokens;
        let Some(column) = self.columns.get(index) else {
            return;
        };
        let over = column.limit.is_some_and(|limit| count > limit);
        let collapsed = memory.collapsed_columns.contains(&column.id);
        let radius = rusty_theme::radius(tokens.radius);
        let warning = tokens.warning_fill.color();
        let (fill, border) = if over {
            (Theme::mix(theme.canvas(), warning, tokens.tint), warning)
        } else {
            (theme.surface(), theme.border())
        };
        let dragging = memory
            .column_drag
            .as_ref()
            .is_some_and(|drag| drag.moved && drag.key == column.id);
        let mut painter = ui.painter().clone();
        if dragging {
            painter.set_opacity(tokens.dragging_opacity);
        }
        painter.rect_filled(rect, radius, fill);
        painter.rect_stroke(rect, radius, Stroke::new(1.0, border), StrokeKind::Inside);
        let count_text = match column.limit {
            Some(limit) => strings::card_count_of_limit(count, limit),
            None => strings::grouped(count),
        };
        let count_name = strings::card_count(count, column.limit);
        let inner = if collapsed {
            rect.shrink2(vec2(2.0, 4.0))
        } else {
            rect.shrink2(vec2(8.0, 4.0))
        };
        let layout = if collapsed {
            Layout::centered_and_justified(egui::Direction::LeftToRight)
        } else {
            Layout::left_to_right(Align::Center)
        };
        let mut child = ui.new_child(
            crate::common::keyed(ui, run.id.with(("column", &column.id)))
                .max_rect(inner)
                .layout(layout),
        );
        child.spacing_mut().item_spacing.x = 4.0;
        if dragging {
            child.multiply_opacity(tokens.dragging_opacity);
        }
        let mut expanded = !collapsed;
        let toggle_label = if collapsed {
            strings::expand_panel(&column.title)
        } else {
            strings::collapse_panel(&column.title)
        };
        if collapsed {
            let mut toggle = ExpandToggle::new(&mut expanded).label(toggle_label);
            if let Some(icon) = column.icon {
                toggle = toggle.glyph(icon);
            }
            let response = child
                .scope(|ui| {
                    ui.with_layout(Layout::top_down(Align::Center), |ui| {
                        ui.add_space((inner.height() - 24.0).max(0.0) / 2.0);
                        ui.add(toggle)
                    })
                    .inner
                })
                .inner;
            let described = format!("{}, {count_name}", column.title);
            crate::common::access::accesskit_node(ui.ctx(), response.id, &mut |node| {
                node.set_description(described.as_str());
            });
            let response = crate::tooltip(response, described);
            let wants = Some(column.id.as_str());
            if memory.focus_column.as_deref() == wants || memory.focus_toggle.as_deref() == wants {
                response.request_focus();
                memory.focus_column = None;
                memory.focus_toggle = None;
            }
            if response.clicked() || response.changed() {
                memory.collapsed_columns.remove(&column.id);
                memory.focus_toggle = response.has_focus().then(|| column.id.clone());
                out.collapsed_changed = true;
            }
            column_keys(
                ui,
                &response,
                self.columns,
                index,
                self.column_moves,
                out,
                memory,
            );
            let response = crate::common::drag::primary(response);
            if self.column_moves && response.drag_started() {
                memory.column_drag = Some(Drag {
                    key: column.id.clone(),
                    origin: response.rect.center(),
                    moved: false,
                    owed: 0.0,
                });
            }
        } else {
            if self.column_moves {
                let handle =
                    child.add(DragHandle::new(strings::move_column(&column.title)).tab_stop(true));
                if memory.focus_column.as_deref() == Some(column.id.as_str()) {
                    handle.request_focus();
                    memory.focus_column = None;
                }
                if handle.drag_started() {
                    let origin =
                        crate::common::drag::origin(&handle).unwrap_or(handle.rect.center());
                    memory.column_drag = Some(Drag {
                        key: column.id.clone(),
                        origin,
                        moved: false,
                        owed: 0.0,
                    });
                }
                column_keys(ui, &handle, self.columns, index, true, out, memory);
            }
            let toggle = child.add(ExpandToggle::new(&mut expanded).label(toggle_label));
            if memory.focus_toggle.as_deref() == Some(column.id.as_str()) {
                toggle.request_focus();
                memory.focus_toggle = None;
            }
            if toggle.clicked() || toggle.changed() {
                memory.collapsed_columns.insert(column.id.clone());
                memory.focus_toggle = toggle.has_focus().then(|| column.id.clone());
                out.collapsed_changed = true;
            }
            if let Some(icon) = column.icon {
                let (icon_rect, _) = child.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                icon.paint(child.painter(), icon_rect, theme.muted());
            }
            // The title takes the room the count and the actions leave.
            child.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if let Some(actions) = self.column_actions.as_mut() {
                    actions(ui, column);
                }
                count_pill(ui, theme, &count_text, &count_name, over);
                let title = egui::Label::new(
                    crate::common::rich(
                        theme,
                        &column.title,
                        theme.font(tokens.font_size, Weight::Strong),
                    )
                    .color(theme.text()),
                )
                .truncate();
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(title));
            });
        }
        if let Some(&(target, position)) = landing
            && target == index
        {
            let accent = theme.accent();
            let bar = match position {
                BoardPosition::Before => Rect::from_min_size(rect.min, vec2(3.0, rect.height())),
                BoardPosition::After => {
                    Rect::from_min_max(pos2(rect.max.x - 3.0, rect.min.y), rect.max)
                }
            };
            ui.painter().rect_filled(bar, CornerRadius::ZERO, accent);
        }
    }

    /// A lane's header: its toggle, icon, title and count (RC-BOARD-1.3).
    fn lane_header(ui: &mut Ui, run: &mut Run, lane: &BoardLane, count: usize, width: f32) {
        let Run {
            id,
            theme,
            memory,
            out,
        } = run;
        let tokens = theme.tokens;
        let (rect, _) =
            ui.allocate_exact_size(vec2(width.min(400.0), LANE_HEADER_HEIGHT), Sense::hover());
        let collapsed = memory.collapsed_lanes.contains(&lane.id);
        let mut child = ui.new_child(
            crate::common::keyed(ui, id.with(("lane", &lane.id)))
                .max_rect(rect.shrink2(vec2(0.0, 4.0)))
                .layout(Layout::left_to_right(Align::Center)),
        );
        child.spacing_mut().item_spacing.x = 4.0;
        let mut expanded = !collapsed;
        let label = if collapsed {
            strings::expand_panel(&lane.title)
        } else {
            strings::collapse_panel(&lane.title)
        };
        let toggle = child.add(ExpandToggle::new(&mut expanded).label(label));
        if toggle.clicked() || toggle.changed() {
            if collapsed {
                memory.collapsed_lanes.remove(&lane.id);
            } else {
                memory.collapsed_lanes.insert(lane.id.clone());
            }
            out.collapsed_changed = true;
        }
        if let Some(icon) = lane.icon {
            let (icon_rect, _) = child.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
            icon.paint(child.painter(), icon_rect, theme.muted());
        }
        // `.ui-board__lane-title { flex: 1 }`: the count stands at the end of the line.
        child.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let name = strings::card_count(count, None);
            count_pill(ui, theme, &strings::grouped(count), &name, false);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                crate::common::text_cut(
                    ui,
                    &lane.title,
                    theme.font(tokens.font_size, Weight::Strong),
                    theme.text(),
                )
            });
        });
        ui.painter().hline(
            rect.x_range(),
            rect.max.y - 0.5,
            Stroke::new(1.0, theme.border()),
        );
    }

    /// One card: its row, handle and content, its press, keys and drag.
    fn card(
        &self,
        ui: &mut Ui,
        run: &mut Run,
        content: &mut DrawCard<'_>,
        place: &CardPlace<'_>,
    ) -> Rect {
        let Run {
            id,
            theme,
            memory,
            out,
        } = run;
        let tokens = theme.tokens;
        let key = place.key;
        let width = ui.available_width();
        let known = memory.heights.get(key).copied();
        let height = known.unwrap_or(CARD_ESTIMATE);
        let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        let card_id = id.with(("card", key));
        let mut sense = crate::common::stop_sense(place.current);
        if self.reorder && !self.handle_drag {
            sense |= touch::drag_sense(ui);
        }
        let response = crate::common::drag::primary(crate::common::press::once(
            ui.interact(rect, card_id, sense),
        ));
        memory.follow_focus(ui, &response, place);
        let dragging = memory
            .drag
            .as_ref()
            .is_some_and(|drag| drag.moved && drag.key == key);
        let radius = rusty_theme::radius(tokens.radius);
        // A card scrolled away draws no frame.
        if ui.is_rect_visible(rect) {
            let mut painter = ui.painter().clone();
            if dragging {
                painter.set_opacity(tokens.dragging_opacity);
            }
            painter.rect_filled(rect, radius, theme.raised());
            let edge = if response.hovered() {
                theme.border_strong()
            } else {
                theme.border()
            };
            painter.rect_stroke(rect, radius, Stroke::new(1.0, edge), StrokeKind::Inside);
        }
        // `.ui-board__card { padding: 8px; gap: 4px }`; collapsed: `padding: 4px`, the handle above.
        let pad = if place.collapsed { 4.0 } else { 8.0 };
        let mut inner = rect.shrink(pad);
        let mut handle_height: f32 = 0.0;
        let mut handle_response = None;
        if self.reorder {
            let handle_rect = Rect::from_min_size(inner.min, vec2(16.0, 20.0));
            // A child, so the cell's cursor stays below the card.
            let mut handle_ui = ui.new_child(
                crate::common::keyed(ui, ("card-handle", key))
                    .max_rect(handle_rect)
                    .layout(Layout::left_to_right(Align::Min)),
            );
            let handle = handle_ui.add(DragHandle::new(format!("Drag {}", place.text)));
            handle_height = 20.0;
            if place.collapsed {
                inner.min.y += 24.0;
            } else {
                inner.min.x += 20.0;
            }
            handle_response = Some(handle);
        }
        let mut content_ui = ui.new_child(
            crate::common::keyed(ui, ("card-content", key))
                .max_rect(Rect::from_min_size(
                    inner.min,
                    vec2(inner.width(), f32::INFINITY),
                ))
                .layout(Layout::top_down(Align::Min)),
        );
        // Text in a card selects nothing, so a press anywhere on it presses or drags the card.
        content_ui.style_mut().interaction.selectable_labels = false;
        if dragging {
            content_ui.multiply_opacity(tokens.dragging_opacity);
        }
        if place.collapsed {
            content_ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
        }
        content(&mut content_ui, place.item, place.collapsed);
        let used = content_ui.min_rect().height();
        let measured = card_height(used, handle_height, pad, place.collapsed);
        if (measured - height).abs() > 0.5 {
            memory.remember_height(key, measured - height, measured, place.keys);
            crate::common::lay_out_again(ui.ctx(), known.is_none(), "a board card's height");
        }
        if focus_visible(&response) {
            paint_focus_inset(ui.painter(), rect, radius, theme);
        }

        // Drags from the card or its handle (RC-BOARD-2.2).
        let sources = [Some(&response), handle_response.as_ref()];
        for source in sources.into_iter().flatten() {
            let from_card = source.id == response.id;
            let started = if from_card {
                !self.handle_drag && touch::drag_started(ui, source)
            } else {
                source.drag_started()
            };
            if self.reorder && started {
                let origin = crate::common::drag::origin(source).unwrap_or(rect.center());
                memory.drag = Some(Drag {
                    key: key.to_owned(),
                    origin,
                    moved: false,
                    owed: 0.0,
                });
            }
        }
        if self.reorder && response.hovered() {
            ui.ctx().set_cursor_icon(grab_cursor(dragging));
        }

        // Keys: the arrows move between the cell's cards; Alt moves the card (RC-BOARD-2.3, 4.1).
        if response.has_focus() {
            let position = place.position;
            let cell_key = |at: usize| place.cell.get(at).and_then(|index| place.keys.get(*index));
            let pressed = ui.input_mut(|input| {
                // Alt first: a plain pattern also matches a chord with Alt held.
                let moved = [
                    (Key::ArrowUp, Step::Previous),
                    (Key::ArrowDown, Step::Next),
                    (Key::ArrowLeft, Step::Left),
                    (Key::ArrowRight, Step::Right),
                ]
                .into_iter()
                .find(|(key, _)| input.consume_key(Modifiers::ALT, *key))
                .map(|(_, step)| step);
                let plain = if moved.is_none() && input.modifiers.is_none() {
                    [
                        (Key::ArrowUp, Step::Previous),
                        (Key::ArrowDown, Step::Next),
                        (Key::Home, Step::First),
                        (Key::End, Step::Last),
                    ]
                    .into_iter()
                    .find(|(key, _)| input.consume_key(Modifiers::NONE, *key))
                    .map(|(_, step)| step)
                } else {
                    None
                };
                (plain, moved)
            });
            match pressed {
                (Some(step), _) => {
                    let next = match step {
                        Step::Previous => position.checked_sub(1),
                        Step::Next => Some(position + 1),
                        Step::First => Some(0),
                        Step::Last | Step::Left | Step::Right => place.cell.len().checked_sub(1),
                    };
                    if let Some(next) = next.and_then(cell_key) {
                        memory.focus = Some(next.clone());
                        memory
                            .current
                            .insert((place.lane, place.column), next.clone());
                    }
                    ui.memory_mut(|memory| memory.move_focus(egui::FocusDirection::None));
                }
                (None, Some(step)) if self.reorder => {
                    let within = |target: Option<&String>, position| {
                        let cell = (place.lane, place.column);
                        self.move_to(key, cell, Some(target?.clone()), position)
                    };
                    let across = |column: usize, cards: &[usize]| {
                        let (target, position) =
                            moves::same_place(&keys_of(cards, place.keys), position);
                        self.move_to(key, (place.lane, column), target, position)
                    };
                    let chosen = match step {
                        Step::Previous => within(
                            position.checked_sub(1).and_then(cell_key),
                            BoardPosition::Before,
                        ),
                        Step::Next => within(cell_key(position + 1), BoardPosition::After),
                        Step::Left => place
                            .neighbours
                            .0
                            .and_then(|cards| across(place.column - 1, cards)),
                        Step::First | Step::Last | Step::Right => place
                            .neighbours
                            .1
                            .and_then(|cards| across(place.column + 1, cards)),
                    };
                    if let Some(chosen) = chosen {
                        let column = self
                            .columns
                            .iter()
                            .position(|column| column.id == chosen.column)
                            .unwrap_or(place.column);
                        memory.current.insert((place.lane, column), key.to_owned());
                        memory.focus = Some(key.to_owned());
                        out.moved = Some(chosen);
                    }
                    ui.memory_mut(|memory| memory.move_focus(egui::FocusDirection::None));
                }
                _ => {}
            }
        }
        // A press, Enter or Space (RC-BOARD-1.1); the release of a drag is no press.
        let was_dragged = memory
            .drag
            .as_ref()
            .is_some_and(|drag| drag.key == key && drag.moved);
        if response.clicked() && !was_dragged {
            response.request_focus();
            out.action = Some(key.to_owned());
        }
        rect
    }
}

/// One pass of a board: what its parts draw with and report to.
struct Run {
    id: Id,
    theme: Theme,
    memory: Memory,
    out: BoardResponse,
}

/// The keys of the items at `indices`.
fn keys_of(indices: &[usize], keys: &[String]) -> Vec<String> {
    indices
        .iter()
        .filter_map(|index| keys.get(*index))
        .cloned()
        .collect()
}

/// Where a card is drawn and what is around it.
struct CardPlace<'p> {
    item: &'p usize,
    key: &'p str,
    text: &'p str,
    lane: usize,
    column: usize,
    position: usize,
    current: bool,
    collapsed: bool,
    /// Every item's key, by item index.
    keys: &'p [String],
    /// The item indices of the card's cell, in order.
    cell: &'p [usize],
    /// The item indices of the cells to the start and end in the same lane.
    neighbours: (Option<&'p [usize]>, Option<&'p [usize]>),
}

/// A key's step among cards or cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Previous,
    Next,
    First,
    Last,
    Left,
    Right,
}

/// Alt+Left and Alt+Right on a column's handle move the column one place (RC-BOARD-3.2).
fn column_keys(
    ui: &Ui,
    handle: &Response,
    columns: &[BoardColumn],
    index: usize,
    moves: bool,
    out: &mut BoardResponse,
    memory: &mut Memory,
) {
    if !moves || !handle.has_focus() {
        return;
    }
    let step = ui.input_mut(|input| {
        if input.consume_key(Modifiers::ALT, Key::ArrowLeft) {
            Some(-1)
        } else if input.consume_key(Modifiers::ALT, Key::ArrowRight) {
            Some(1)
        } else {
            None
        }
    });
    let Some(step) = step else { return };
    ui.memory_mut(|memory| memory.move_focus(egui::FocusDirection::None));
    let target = if step < 0 {
        index.checked_sub(1)
    } else {
        Some(index + 1).filter(|next| *next < columns.len())
    };
    if let Some(target) = target.and_then(|target| columns.get(target))
        && let Some(column) = columns.get(index)
    {
        out.column_moved = Some(BoardColumnMove {
            key: column.id.clone(),
            target: target.id.clone(),
            position: if step < 0 {
                BoardPosition::Before
            } else {
                BoardPosition::After
            },
        });
        memory.focus_column = Some(column.id.clone());
    }
}

/// A count in a pill, read as `count_name` (`.ui-board__column-count`).
fn count_pill(ui: &mut Ui, theme: &Theme, text: &str, name: &str, over: bool) {
    let tokens = theme.tokens;
    let (fill, color) = if over {
        (tokens.warning_fill.color(), tokens.on_warning_fill.color())
    } else {
        (theme.hover(), theme.muted())
    };
    let text = galley(ui, text, theme.font(tokens.font_size_sm, Weight::Regular));
    let size = vec2(text.size().x + 12.0, text.size().y);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(u8::MAX), fill);
    ui.painter()
        .galley(rect.center() - text.size() / 2.0, text, color);
    let name = name.to_owned();
    response.describe(&|| WidgetInfo::labeled(Role::Label, true, &name));
}

/// The pointer over a card that moves: grabbing while dragged.
const fn grab_cursor(dragging: bool) -> egui::CursorIcon {
    if dragging {
        egui::CursorIcon::Grabbing
    } else {
        egui::CursorIcon::Grab
    }
}

/// A card's height from its content's, `pad` around: collapsed, the handle is above the content,
/// 4 px from it; else beside it.
fn card_height(content: f32, handle: f32, pad: f32, collapsed: bool) -> f32 {
    if collapsed {
        content + handle + 4.0 + pad * 2.0
    } else {
        content.max(handle) + pad * 2.0
    }
}
