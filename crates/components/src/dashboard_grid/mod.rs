//! Dashboard grid: tiles on a grid of whole columns and rows, placed by plain `{id, x, y, w, h}`
//! data; in edit mode each tile has a move and a resize handle that work by pointer drag and by
//! the arrow keys, and tiles moved onto others push them down (`specs/DASHBOARD-GRID.md`).

mod layout;

use egui::{
    Align, CursorIcon, Id, Key, Layout, Modifiers, Pos2, Rect, Response, Role, Sense, Stroke, Ui,
    Vec2, WidgetInfo, pos2, vec2,
};
use rusty_theme::Theme;

pub use layout::{
    DashboardItem, fit_columns, normalize_dashboard_layout, place_dashboard_item,
    place_dashboard_tiles, reflow_dashboard_layout,
};

use crate::common::access::Describe as _;
use crate::{
    Glyph, MenuEntry,
    common::{dashed_line, drag_dropped, focus_visible, paint_focus_halo, rect_outline, setters},
    fit::Seat,
    layout::size_or,
    overlay::announcer::{Announcer, Politeness},
    strings,
};

/// The height of one row by default.
const ROW_HEIGHT: f32 = 80.0;
/// `.ui-dashboard-grid { gap: 12px }`.
const GAP: f32 = 12.0;
/// `.ui-dashboard-grid__move { width: 32px; height: 20px }`.
const MOVE_SIZE: Vec2 = vec2(32.0, 20.0);
/// `.ui-dashboard-grid__resize { width: 24px; height: 24px }`.
const RESIZE_SIZE: f32 = 24.0;
/// `.ui-dashboard-grid__resize { inset-block-end: 4px; inset-inline-end: 4px }`.
const RESIZE_INSET: f32 = 4.0;
/// `.ui-dashboard-grid[data-editing] .ui-dashboard-grid__tile { outline-offset: 2px }`.
const OUTLINE_OFFSET: f32 = 2.0;
/// `.ui-dashboard-grid__tile:is([data-moving], [data-resizing]) { opacity: 0.92 }`.
const MOVING_OPACITY: f32 = 0.92;

/// What a tile's handle changes: its place or its span (`TileMoveKind`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DashboardTileAction {
    /// Moves the tile.
    Move,
    /// Resizes the tile.
    Resize,
    /// Takes the tile out of the layout (tile menu only).
    Remove,
}

impl DashboardTileAction {
    /// The id a built-in menu entry reports: `move`, `resize` or `remove`.
    pub fn id(self) -> &'static str {
        match self {
            Self::Move => "move",
            Self::Resize => "resize",
            Self::Remove => "remove",
        }
    }
}

/// An entry of a tile's context menu (`DashboardTileMenuEntry`).
#[derive(Clone, Debug, PartialEq)]
pub enum DashboardTileMenuEntry {
    /// A built-in action, offered while the grid is editable.
    Builtin(DashboardTileAction),
    /// An entry of the owner's, shown as given.
    Entry(MenuEntry),
}

/// How one tile reads and how small it may get (`DashboardTile`).
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use]
pub struct DashboardTile {
    label: String,
    min_columns: u32,
    min_rows: u32,
}

impl DashboardTile {
    /// A tile named `label`, which its group and handles read.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            min_columns: 1,
            min_rows: 1,
        }
    }

    /// The fewest columns a resize leaves it (`minColumnSpan`, 1 by default).
    pub fn min_columns(mut self, columns: u32) -> Self {
        self.min_columns = columns.max(1);
        self
    }

    /// The fewest rows a resize leaves it (`minRowSpan`, 1 by default).
    pub fn min_rows(mut self, rows: u32) -> Self {
        self.min_rows = rows.max(1);
        self
    }
}

/// A tile menu entry chosen this pass, with the tile's layout item (`onTileAction`).
#[derive(Clone, Debug, PartialEq)]
pub struct DashboardTileMenuAction {
    /// The entry's id: `move`, `resize`, `remove` or the owner's.
    pub action: String,
    /// The tile's layout item, as it was when chosen.
    pub item: DashboardItem,
}

/// An empty space menu entry chosen this pass, with the cell the menu opened on
/// (`onSpaceAction`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DashboardSpaceAction {
    /// The entry's id.
    pub action: String,
    /// The cell's column, from 0.
    pub x: u32,
    /// The cell's row, from 0.
    pub y: u32,
}

/// What a dashboard grid reports.
#[derive(Debug)]
pub struct DashboardGridResponse {
    /// The grid's response.
    pub response: Response,
    /// The layout changed this pass, by a move, a resize or a removal (`onLayoutChange`).
    pub changed: bool,
    /// The tile the tile menu's Remove took out of the layout; a grid with
    /// [`DashboardGrid::items`] also drops it from its items (`onItemsChange`).
    pub removed: Option<String>,
    /// A tile menu entry chosen this pass.
    pub tile_action: Option<DashboardTileMenuAction>,
    /// An empty space menu entry chosen this pass.
    pub space_action: Option<DashboardSpaceAction>,
    /// The grid shows fewer columns than its layout's, read only (`data-reflowed`).
    pub reflowed: bool,
}

type TileFn<'a> = Box<dyn Fn(&DashboardItem) -> DashboardTile + 'a>;

/// A pointer move or resize under way.
#[derive(Clone, Debug)]
struct Gesture {
    id: String,
    kind: DashboardTileAction,
    /// The tile as it was when the press started.
    origin: DashboardItem,
    /// Where the pointer pressed.
    start: Pos2,
    /// Where the gesture would put the tile.
    target: DashboardItem,
    /// The layout changed under it: the rest of this press changes nothing.
    cancelled: bool,
}

#[derive(Clone, Debug, Default)]
struct Memory {
    gesture: Option<Gesture>,
    /// The cell the empty space menu opened on.
    space_cell: Option<(u32, u32)>,
    /// The handle the tile menu's Move or Resize focuses once the menu has closed.
    refocus: Option<(String, DashboardTileAction)>,
    /// The tile whose handle has the focus, to hand it on (RC-FOCUS-1.5), and which handle.
    seat: Seat,
    seat_handle: Option<DashboardTileAction>,
}

/// Tiles on a grid of whole columns and rows (`DashboardGrid`, RC-DASHBOARD-GRID-1).
///
/// The owner keeps the layout and passes it by `&mut`: a move, resize or removal writes the whole
/// new layout back and reports [`DashboardGridResponse::changed`].
#[must_use = "show it with `.show(ui, |ui, item| …)`"]
pub struct DashboardGrid<'a> {
    label: String,
    layout: &'a mut Vec<DashboardItem>,
    items: Option<(&'a [String], &'a [DashboardItem])>,
    columns: u32,
    row_height: f32,
    min_column_width: Option<f32>,
    editing: bool,
    tile: Option<TileFn<'a>>,
    tile_menu: Vec<DashboardTileMenuEntry>,
    tile_menu_icons: Vec<(DashboardTileAction, Glyph)>,
    space_menu: Vec<MenuEntry>,
    announcer: Option<Announcer>,
}

impl<'a> DashboardGrid<'a> {
    /// A grid named `label` of the tiles `layout` places.
    pub fn new(label: impl Into<String>, layout: &'a mut Vec<DashboardItem>) -> Self {
        Self {
            label: label.into(),
            layout,
            items: None,
            columns: 12,
            row_height: ROW_HEIGHT,
            min_column_width: None,
            editing: false,
            tile: None,
            tile_menu: Vec::new(),
            tile_menu_icons: Vec::new(),
            space_menu: Vec::new(),
            announcer: None,
        }
    }

    /// The tiles that exist, by id; the layout only places them. A placed tile it does not name
    /// is left out, and a named tile without a place takes its `fallback` place (else the whole
    /// width, two rows high) below the others (RC-DASHBOARD-GRID-1.2).
    pub fn items(mut self, items: &'a [String], fallback: &'a [DashboardItem]) -> Self {
        self.items = Some((items, fallback));
        self
    }

    /// The columns the layout is laid out on, 12 by default.
    pub fn columns(mut self, columns: u32) -> Self {
        self.columns = columns.max(1);
        self
    }

    /// The height of one row, in points, 80 by default.
    pub fn row_height(mut self, height: f32) -> Self {
        self.row_height = size_or(height, ROW_HEIGHT).max(1.0);
        self
    }

    /// Below this width per column the grid shows fewer columns, read only
    /// (RC-DASHBOARD-GRID-3.1).
    pub fn min_column_width(mut self, width: f32) -> Self {
        self.min_column_width = Some(width.max(1.0));
        self
    }

    setters! {
        /// Shows each tile's move and resize handles (RC-DASHBOARD-GRID-2.1).
        editing(editing: bool) = editing;
        /// How each tile reads and how small it may get; unset, a tile is named by its id.
        tile(tile: impl Fn(&DashboardItem) -> DashboardTile + 'a) = Some(Box::new(tile));
        /// Each tile's context menu: built-in actions (offered while editable) and the owner's
        /// entries, in this order (RC-DASHBOARD-GRID-5.1). Empty by default.
        tile_menu(entries: Vec<DashboardTileMenuEntry>) = entries;
    }

    /// Icons for the tile menu's built-in actions, which have none by default.
    pub fn tile_menu_icons(mut self, icons: &[(DashboardTileAction, Glyph)]) -> Self {
        self.tile_menu_icons = icons.to_vec();
        self
    }

    setters! {
        /// The context menu of the grid's empty space (RC-DASHBOARD-GRID-5.2).
        space_menu(entries: Vec<MenuEntry>) = entries;
        /// The announcer that reads moves, resizes and removals; unset, the grid keeps one of its own.
        announcer(announcer: Announcer) = Some(announcer);
    }

    /// Shows the grid, drawing each tile's content with `content`.
    pub fn show(
        self,
        ui: &mut Ui,
        mut content: impl FnMut(&mut Ui, &DashboardItem),
    ) -> DashboardGridResponse {
        let id = crate::common::memory::own_id(ui, ("dashboard-grid", &self.label));
        let mut memory: Memory = crate::common::memory::take_state(ui.ctx(), id);
        let theme = Theme::of(ui);
        let announcer = self
            .announcer
            .unwrap_or_else(|| Announcer::new(id.with("status")));
        let columns = self.columns;
        let width = ui.available_width().max(1.0);
        let shown_columns = self
            .min_column_width
            .map_or(columns, |min| fit_columns(width, min, GAP).min(columns));
        let reflowed = shown_columns < columns;
        let editable = self.editing && !reflowed;
        let base = match self.items {
            Some((items, fallback)) => place_dashboard_tiles(self.layout, items, columns, fallback),
            None => normalize_dashboard_layout(self.layout, columns),
        };

        // Leaving edit mode or reflowing drops the gesture; a layout change under it cancels it
        // when its own tile went or changed (RC-DASHBOARD-GRID-2.1, RC-DASHBOARD-GRID-2.7).
        if !editable {
            memory.gesture = None;
        }
        // A tile removed under its drag never reports that the drag stopped.
        if crate::common::drag::over(ui) {
            memory.gesture = None;
        }
        if let Some(gesture) = memory.gesture.as_mut() {
            let current = base.iter().find(|item| item.id == gesture.id);
            if current.is_none_or(|item| !item.same_cells(&gesture.origin)) {
                gesture.cancelled = true;
            }
        }
        let live = memory.gesture.as_ref().filter(|gesture| !gesture.cancelled);
        let preview = live.map(|gesture| place_dashboard_item(&base, &gesture.target, columns));
        let shown = if reflowed {
            reflow_dashboard_layout(&base, columns, shown_columns)
        } else {
            preview.unwrap_or_else(|| base.clone())
        };
        // A pointer preview never reorders the tiles: they go in the reading order of the layout
        // shown without it, the gesture's tile last so it draws over the others.
        let mut order = layout::reading_order(if reflowed { &shown } else { &base });
        if let Some(gesture) = live
            && let Some(index) = order.iter().position(|item| item.id == gesture.id)
        {
            let item = order.remove(index);
            order.push(item);
        }

        if let Some(heir) = memory.seat.heir(ui, &order, |item| &item.id, |_| editable)
            && let Some(item) = order.get(heir)
            && let Some(kind) = memory.seat_handle
        {
            memory.refocus = Some((item.id.clone(), kind));
        }

        let mut rows = shown.iter().map(DashboardItem::bottom).max().unwrap_or(0);
        if rows == 0 && self.editing && !self.space_menu.is_empty() {
            // Room for the menu that fills an empty grid: as tall as a tile without a place.
            rows = 2;
        }
        let step = vec2((width + GAP) / shown_columns as f32, self.row_height + GAP);
        let height = if rows == 0 {
            0.0
        } else {
            rows as f32 * step.y - GAP
        };
        let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::CLICK);
        response.describe(&|| WidgetInfo::labeled(Role::Group, true, &self.label));

        let members = crate::common::access::Members::of(ui);
        let mut out = Outcome::default();
        let mut run = Run {
            id,
            theme,
            grid: rect,
            step,
            columns,
            editable,
            base: &base,
            tile: self.tile.as_deref(),
            menu: &self.tile_menu,
            icons: &self.tile_menu_icons,
            announcer,
            memory: &mut memory,
            out: &mut out,
        };
        for item in &order {
            let Some(placed) = shown.iter().find(|shown| shown.id == item.id) else {
                continue;
            };
            let committed = base
                .iter()
                .find(|base| base.id == item.id)
                .unwrap_or(placed);
            run.tile(ui, placed, committed, &mut content);
        }

        members.join(&response);

        let held = out.held.take();
        memory.seat_handle = held.as_ref().map(|(_, kind, _)| *kind);
        let held = held.as_ref().map(|(tile, _, id)| (tile.as_str(), *id));
        memory.seat.note(&order, |item| &item.id, held);

        // The empty space menu (RC-DASHBOARD-GRID-5.2).
        let mut space_action = None;
        if !self.space_menu.is_empty() {
            if response.secondary_clicked()
                && let Some(pointer) = response.interact_pointer_pos()
            {
                let cell = |offset: f32, step: f32, count: u32| {
                    // Whole cells inside the grid.
                    let whole = (offset / step).floor().max(0.0) as u32;
                    whole.min(count.saturating_sub(1))
                };
                memory.space_cell = Some((
                    cell(pointer.x - rect.left(), step.x, shown_columns),
                    cell(pointer.y - rect.top(), step.y, u32::MAX),
                ));
            }
            let chosen = crate::context_menu(&response, |menu| {
                crate::menu::name_menu(menu, strings::GRID_SPACE_ACTIONS);
                crate::menu_entries::show_entries(menu, &self.space_menu)
            })
            .flatten();
            if let Some(action) = chosen {
                let (x, y) = memory.space_cell.unwrap_or_default();
                space_action = Some(DashboardSpaceAction { action, x, y });
            }
        }

        if let Some(next) = out.layout.take() {
            *self.layout = next;
        }
        if self.announcer.is_none() {
            announcer.show(ui);
        }
        if out.repaint {
            ui.ctx().request_repaint();
        }
        crate::common::memory::put_state(ui.ctx(), id, memory);
        DashboardGridResponse {
            response,
            changed: out.changed,
            removed: out.removed,
            tile_action: out.tile_action,
            space_action,
            reflowed,
        }
    }
}

/// What the tiles report back to the grid.
#[derive(Default)]
struct Outcome {
    layout: Option<Vec<DashboardItem>>,
    changed: bool,
    removed: Option<String>,
    tile_action: Option<DashboardTileMenuAction>,
    repaint: bool,
    /// The tile whose handle has the focus, which handle, and its widget.
    held: Option<(String, DashboardTileAction, Id)>,
}

/// One pass over the tiles.
struct Run<'r> {
    id: Id,
    theme: Theme,
    grid: Rect,
    step: Vec2,
    columns: u32,
    editable: bool,
    base: &'r [DashboardItem],
    tile: Option<&'r (dyn Fn(&DashboardItem) -> DashboardTile + 'r)>,
    menu: &'r [DashboardTileMenuEntry],
    icons: &'r [(DashboardTileAction, Glyph)],
    announcer: Announcer,
    memory: &'r mut Memory,
    out: &'r mut Outcome,
}

impl Run<'_> {
    fn handle_id(&self, tile: &str, kind: DashboardTileAction) -> Id {
        self.id.with((kind.id(), tile))
    }

    /// The cells of `item` on the grid.
    fn cell_rect(&self, item: &DashboardItem) -> Rect {
        let min = self.grid.min + vec2(item.x as f32 * self.step.x, item.y as f32 * self.step.y);
        Rect::from_min_size(
            min,
            vec2(
                item.w as f32 * self.step.x - GAP,
                item.h as f32 * self.step.y - GAP,
            ),
        )
    }

    /// Draws one tile at `placed` (its preview or reflowed place), `committed` being its place in
    /// the layout.
    fn tile(
        &mut self,
        ui: &mut Ui,
        placed: &DashboardItem,
        committed: &DashboardItem,
        content: &mut impl FnMut(&mut Ui, &DashboardItem),
    ) {
        let tile = self.tile.map_or_else(
            || DashboardTile::new(placed.id.clone()),
            |tile| tile(committed),
        );
        let rect = self.cell_rect(placed);
        let moving = self
            .memory
            .gesture
            .as_ref()
            .filter(|gesture| !gesture.cancelled && gesture.id == placed.id)
            .map(|gesture| gesture.kind);
        let tokens = self.theme.tokens;
        let corner = rusty_theme::radius(tokens.radius);

        // Outside the tile: its shadow while it moves and its dashed outline in edit mode.
        // `.ui-dashboard-grid__tile { transition: box-shadow, opacity var(--ref-duration) }`: the
        // tile lifts as a move or resize starts and settles as it ends (RC-DASHBOARD-GRID-2.8).
        let lift = crate::motion::toggle(
            ui.ctx(),
            self.id.with(("tile-lift", &placed.id)),
            moving.is_some(),
            tokens.duration,
            crate::motion::Ease::Smooth,
        );
        let painter = ui.painter();
        if lift > 0.0 {
            let mut shadow = rusty_theme::shadow(&self.theme);
            shadow.color = shadow.color.gamma_multiply(lift);
            painter.add(shadow.as_shape(rect, corner));
        }
        if self.editable {
            // `outline: 1px dashed var(--ref-border-strong); outline-offset: 2px`.
            let outside = rusty_theme::radius(tokens.radius + OUTLINE_OFFSET);
            let corners = rect_outline(rect.expand(OUTLINE_OFFSET + 0.5), outside);
            let stroke = Stroke::new(1.0, self.theme.border_strong());
            painter.extend(dashed_line(ui.clip_rect(), &corners, stroke, 3.0, 3.0));
        }

        // The tile's own Ui is its group and a context menu target, under its handles and content
        // (RC-DASHBOARD-GRID-1.1, RC-DASHBOARD-GRID-5.1).
        let mut child = ui.new_child(
            crate::common::keyed(ui, self.id.with(("tile", &placed.id)))
                .max_rect(rect)
                .layout(Layout::top_down(Align::Min))
                .sense(Sense::CLICK),
        );
        child.set_clip_rect(rect.intersect(ui.clip_rect()));
        let group = child.response();
        group.describe(&|| WidgetInfo::labeled(Role::Group, true, &tile.label));
        // `opacity` dims the whole tile, its ground included.
        if lift > 0.0 {
            child.multiply_opacity(1.0 - (1.0 - MOVING_OPACITY) * lift);
        }
        child
            .painter()
            .rect_filled(rect, corner, self.theme.surface());

        // The move handle comes before the content in focus order, the resize handle after; both
        // are painted over it (RC-DASHBOARD-GRID-2.1).
        let move_rect = Rect::from_min_size(
            pos2(rect.center().x - MOVE_SIZE.x / 2.0, rect.top()),
            MOVE_SIZE,
        );
        let resize_rect = Rect::from_min_size(
            rect.right_bottom() - Vec2::splat(RESIZE_SIZE + RESIZE_INSET),
            Vec2::splat(RESIZE_SIZE),
        );
        let move_handle = self
            .editable
            .then(|| self.handle(&child, &tile, placed, DashboardTileAction::Move, move_rect));
        content(&mut child, committed);
        // The group covers the whole tile, whatever its content takes.
        child.expand_to_include_rect(rect);
        let resize_handle = self.editable.then(|| {
            self.handle(
                &child,
                &tile,
                placed,
                DashboardTileAction::Resize,
                resize_rect,
            )
        });
        for (handle, kind) in [
            (move_handle, DashboardTileAction::Move),
            (resize_handle, DashboardTileAction::Resize),
        ] {
            if let Some(handle) = handle {
                self.paint_handle(ui, &handle, kind);
                self.gesture(ui, &tile, committed, &handle, kind);
                self.keys(ui, &tile, committed, &handle, kind);
            }
        }
        self.tile_menu(ui, &tile, committed, &group, rect);
    }

    fn handle(
        &mut self,
        ui: &Ui,
        tile: &DashboardTile,
        item: &DashboardItem,
        kind: DashboardTileAction,
        rect: Rect,
    ) -> Response {
        let response = ui.interact(
            rect,
            self.handle_id(&item.id, kind),
            Sense::click_and_drag(),
        );
        let response = crate::common::drag::primary(response);
        let label = if kind == DashboardTileAction::Move {
            strings::move_tile(&tile.label)
        } else {
            strings::resize_tile(&tile.label)
        };
        response.describe(&|| WidgetInfo::labeled(Role::Button, true, &label));
        if self
            .memory
            .refocus
            .take_if(|(id, wanted)| *id == item.id && *wanted == kind)
            .is_some()
        {
            response.request_focus();
            self.out.repaint = true;
        }
        if response.has_focus() {
            self.out.held = Some((item.id.clone(), kind, response.id));
        }
        response
    }

    fn paint_handle(&self, ui: &Ui, handle: &Response, kind: DashboardTileAction) {
        let tokens = self.theme.tokens;
        let color = if handle.hovered() || handle.dragged() {
            self.theme.text()
        } else {
            self.theme.muted()
        };
        let icon = Rect::from_center_size(handle.rect.center(), Vec2::splat(tokens.icon_size_lg));
        let glyph = if kind == DashboardTileAction::Move {
            Glyph::GripVertical
        } else {
            Glyph::ArrowsDiagonal
        };
        glyph.paint(ui.painter(), icon, color);
        if focus_visible(handle) {
            let corner = rusty_theme::radius(tokens.radius_sm);
            paint_focus_halo(ui.painter(), handle.rect, corner, &self.theme);
        }
        let cursor = match kind {
            DashboardTileAction::Move if handle.dragged() => CursorIcon::Grabbing,
            DashboardTileAction::Move => CursorIcon::Grab,
            DashboardTileAction::Resize | DashboardTileAction::Remove => CursorIcon::ResizeNwSe,
        };
        if handle.hovered() || handle.dragged() {
            ui.ctx().set_cursor_icon(cursor);
        }
    }

    /// Where a handle of `kind` moved `cells` from `origin` puts the tile, kept to its minimum
    /// span and inside the columns (RC-DASHBOARD-GRID-2.2, RC-DASHBOARD-GRID-2.3).
    fn stepped(
        &self,
        tile: &DashboardTile,
        origin: &DashboardItem,
        kind: DashboardTileAction,
        (dx, dy): (i64, i64),
    ) -> DashboardItem {
        let add = |value: u32, delta: i64, min: u32, max: u32| {
            let next = (i64::from(value) + delta).clamp(i64::from(min), i64::from(max.max(min)));
            u32::try_from(next).unwrap_or(min)
        };
        let mut next = origin.clone();
        if kind == DashboardTileAction::Move {
            next.x = add(origin.x, dx, 0, self.columns.saturating_sub(origin.w));
            next.y = add(origin.y, dy, 0, layout::MAX_ROWS);
        } else {
            let widest = self.columns.saturating_sub(origin.x).max(1);
            // A side the step leaves alone keeps its span, and a tile stored below its minimum
            // never grows from a step that shrinks it.
            let least = |minimum: u32, span: u32, delta: i64| match delta.signum() {
                1 => minimum,
                _ => minimum.min(span),
            };
            let columns = least(tile.min_columns.min(widest), origin.w, dx);
            next.w = add(origin.w, dx, columns, widest);
            let rows = least(tile.min_rows, origin.h, dy);
            next.h = add(origin.h, dy, rows, layout::MAX_ROWS);
        }
        next
    }

    /// Commits `next` for the tile, if it changes the layout, and announces it
    /// (RC-DASHBOARD-GRID-2.5).
    fn commit(
        &mut self,
        ui: &Ui,
        tile: &DashboardTile,
        next: &DashboardItem,
        kind: DashboardTileAction,
    ) {
        let layout = place_dashboard_item(self.base, next, self.columns);
        if layout.as_slice() == self.base {
            return;
        }
        let Some(placed) = layout.iter().find(|item| item.id == next.id) else {
            return;
        };
        let message = if kind == DashboardTileAction::Move {
            strings::tile_moved(&tile.label, placed.x + 1, placed.y + 1)
        } else {
            strings::tile_resized(&tile.label, placed.w, placed.h)
        };
        self.announcer
            .announce(ui.ctx(), message, Politeness::Polite);
        self.out.layout = Some(layout);
        self.out.changed = true;
    }

    /// A pointer drag on a handle (RC-DASHBOARD-GRID-2.2, RC-DASHBOARD-GRID-2.3).
    fn gesture(
        &mut self,
        ui: &Ui,
        tile: &DashboardTile,
        item: &DashboardItem,
        handle: &Response,
        kind: DashboardTileAction,
    ) {
        let pointer = crate::common::layer::interact_pos(ui);
        if handle.drag_started()
            && let Some(start) = pointer
        {
            self.memory.gesture = Some(Gesture {
                id: item.id.clone(),
                kind,
                origin: item.clone(),
                start,
                target: item.clone(),
                cancelled: false,
            });
        }
        let ours = |gesture: &Gesture| gesture.id == item.id && gesture.kind == kind;
        if handle.dragged()
            && let Some(pointer) = pointer
            && let Some(gesture) = self.memory.gesture.clone().filter(ours)
            && !gesture.cancelled
        {
            let travel = pointer - gesture.start;
            // Whole cells nearest the pointer's travel.
            let cells = (
                (travel.x / self.step.x).round() as i64,
                (travel.y / self.step.y).round() as i64,
            );
            let target = self.stepped(tile, &gesture.origin, kind, cells);
            if target != gesture.target
                && let Some(gesture) = self.memory.gesture.as_mut()
            {
                gesture.target = target;
                self.out.repaint = true;
            }
        }
        if handle.drag_stopped()
            && let Some(gesture) = self.memory.gesture.take_if(|gesture| ours(gesture))
            && !gesture.cancelled
            && drag_dropped(handle)
        {
            self.commit(ui, tile, &gesture.target, kind);
        }
    }

    /// Plain arrow keys on a focused handle move or resize the tile one cell
    /// (RC-DASHBOARD-GRID-2.2, RC-DASHBOARD-GRID-2.3, RC-DASHBOARD-GRID-2.6).
    fn keys(
        &mut self,
        ui: &Ui,
        tile: &DashboardTile,
        item: &DashboardItem,
        handle: &Response,
        kind: DashboardTileAction,
    ) {
        if !handle.has_focus() || self.memory.gesture.is_some() {
            return;
        }
        let step = ui.input_mut(|input| {
            if !input.modifiers.is_none() {
                return None;
            }
            let mut take = |key| input.consume_key(Modifiers::NONE, key);
            [
                (Key::ArrowRight, (1, 0)),
                (Key::ArrowLeft, (-1, 0)),
                (Key::ArrowDown, (0, 1)),
                (Key::ArrowUp, (0, -1)),
            ]
            .into_iter()
            .find(|(key, _)| take(*key))
            .map(|(_, step)| step)
        });
        let Some(step) = step else {
            return;
        };
        // The arrows move this tile, not focus.
        ui.memory_mut(|memory| memory.move_focus(egui::FocusDirection::None));
        let next = self.stepped(tile, item, kind, step);
        self.commit(ui, tile, &next, kind);
    }

    /// The entries of `tile`'s menu: the built-in actions while editable, then the owner's.
    fn tile_entries(&self, tile: &DashboardTile) -> Vec<MenuEntry> {
        self.menu
            .iter()
            .filter_map(|entry| match entry {
                DashboardTileMenuEntry::Builtin(action) if self.editable => {
                    let label = match action {
                        DashboardTileAction::Move => strings::move_tile(&tile.label),
                        DashboardTileAction::Resize => strings::resize_tile(&tile.label),
                        DashboardTileAction::Remove => strings::remove_tile(&tile.label),
                    };
                    let mut row = MenuEntry::item(action.id(), label);
                    if let Some((_, glyph)) = self.icons.iter().find(|(kind, _)| kind == action) {
                        row = row.glyph(*glyph);
                    }
                    Some(MenuEntry::Item(row))
                }
                DashboardTileMenuEntry::Builtin(_) => None,
                DashboardTileMenuEntry::Entry(entry) => Some(entry.clone()),
            })
            .collect()
    }

    /// The tile's context menu (RC-DASHBOARD-GRID-5.1).
    fn tile_menu(
        &mut self,
        ui: &Ui,
        tile: &DashboardTile,
        item: &DashboardItem,
        group: &Response,
        rect: Rect,
    ) {
        let has_entries = self.menu.iter().any(|entry| {
            matches!(entry, DashboardTileMenuEntry::Entry(_))
                || (self.editable && matches!(entry, DashboardTileMenuEntry::Builtin(_)))
        });
        if !has_entries {
            return;
        }

        // Shift+F10 or the Context Menu key with focus inside the tile. The entries are built
        // only while the menu shows.
        let focus_inside = ui.memory(egui::Memory::focused).is_some_and(|focused| {
            ui.ctx()
                .read_response(focused)
                .is_some_and(|response| rect.contains(response.rect.center()))
        });
        let chosen = crate::menu::context_menu_keyed(group, focus_inside, |menu| {
            crate::menu::name_menu(menu, &strings::tile_actions(&tile.label));
            let entries = self.tile_entries(tile);
            crate::menu_entries::show_entries(menu, &entries)
        })
        .flatten();
        let Some(action) = chosen else {
            return;
        };
        if action == DashboardTileAction::Move.id() || action == DashboardTileAction::Resize.id() {
            let kind = if action == DashboardTileAction::Move.id() {
                DashboardTileAction::Move
            } else {
                DashboardTileAction::Resize
            };
            self.memory.refocus = Some((item.id.clone(), kind));
            self.out.repaint = true;
        } else if action == DashboardTileAction::Remove.id() && self.editable {
            let layout: Vec<DashboardItem> = self
                .base
                .iter()
                .filter(|other| other.id != item.id)
                .cloned()
                .collect();
            self.announcer.announce(
                ui.ctx(),
                strings::tile_removed(&tile.label),
                Politeness::Polite,
            );
            self.out.layout = Some(layout);
            self.out.changed = true;
            self.out.removed = Some(item.id.clone());
        }
        self.out.tile_action = Some(DashboardTileMenuAction {
            action,
            item: item.clone(),
        });
    }
}
