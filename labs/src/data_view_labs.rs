//! The data view labs: timeline, calendar view, board, dashboard grid, relation matrix, table
//! and pivot table. The labs own their items and apply each change, as an owner does.

use std::collections::BTreeSet;

use egui::{Frame, Stroke, Ui};
use rusty_components::{
    Aggregate, Badge, BarChart, BarSeries, Board, BoardColumn, BoardLane, Button, CalendarDragMode,
    CalendarEvent, CalendarMenuEntry, CalendarTime, CalendarView, CalendarViewKind,
    CalendarViewState, Card, CellValue, CellWrap, Checkbox, ColumnAlign, ColumnFilter, ColumnGroup,
    ColumnLabels, ColumnPin, ColumnWidth, CsvOptions, DashboardGrid, DashboardItem, DashboardTile,
    DashboardTileAction, DashboardTileMenuEntry, Date, DonutChart, DonutSegment, DragTrigger,
    DropPosition, EditHistory, Glyph, GroupBy, MatrixItem, MatrixRelation, MenuEntry,
    PivotAggregate, PivotField, PivotKey, PivotLayout, PivotTable, PivotTableState, PivotValue,
    RelationAxis, RelationAxisGroup, RelationAxisOperation, RelationKind, RelationMatrix, RowMark,
    SegmentedChoice, SelectionMode, Size, SortDescriptor, Table, TableColumn, TableSlot,
    TableState, Theme, Timeline, TimelineDependency, TimelineItem, TimelineRow, TimelineScale,
    TimelineView, Tone, Variant, apply_board_move, apply_column_move, apply_table_move,
    format_table_csv, set_relation, toggle_relation,
};
use rusty_theme::Weight;

use crate::section::{Later, caption, cycled, log, section};

fn day(text: &str) -> Date {
    Date::parse(text).unwrap_or_else(|| Date::from_days(0))
}

/// The data view labs' state.
#[derive(Debug, Default)]
pub struct DataViewState {
    timeline: TimelineLab,
    calendar: CalendarLab,
    board: BoardLab,
    dashboard: DashboardLab,
    matrix: MatrixLab,
    table: TableLab,
    pivot: PivotLab,
}

/// The timeline lab's plan.
#[derive(Debug)]
struct TimelineLab {
    rows: Vec<TimelineRow>,
    items: Vec<TimelineItem>,
    dependencies: Vec<TimelineDependency>,
    scale: TimelineScale,
    selection: BTreeSet<String>,
    editable: bool,
}

impl Default for TimelineLab {
    fn default() -> Self {
        let rows = vec![
            TimelineRow::new("discovery", "Discovery").children(vec![
                TimelineRow::new("interviews", "Interviews"),
                TimelineRow::new("survey", "Survey"),
            ]),
            TimelineRow::new("design", "Design").children(vec![
                TimelineRow::new("flows", "Flows"),
                TimelineRow::new("visuals", "Visuals"),
            ]),
            TimelineRow::new("build", "Build"),
            TimelineRow::new("launch", "Launch"),
        ];
        let items = vec![
            TimelineItem::bar(
                "i1",
                "interviews",
                "User interviews",
                day("2026-03-02"),
                day("2026-03-10"),
            )
            .progress(1.0)
            .tone(Tone::Success),
            TimelineItem::bar(
                "s1",
                "survey",
                "Survey",
                day("2026-03-05"),
                day("2026-03-16"),
            )
            .progress(0.7)
            .tone(Tone::Info),
            TimelineItem::bar(
                "f1",
                "flows",
                "Key flows",
                day("2026-03-11"),
                day("2026-03-24"),
            )
            .progress(0.4)
            .tone(Tone::Info),
            TimelineItem::bar(
                "v1",
                "visuals",
                "Visual design",
                day("2026-03-20"),
                day("2026-04-07"),
            )
            .progress(0.1),
            TimelineItem::bar(
                "b1",
                "build",
                "First build",
                day("2026-03-30"),
                day("2026-04-24"),
            )
            .tone(Tone::Warning),
            TimelineItem::milestone("m1", "launch", "Review", day("2026-04-08")),
            TimelineItem::milestone("m2", "launch", "Release", day("2026-04-28"))
                .tone(Tone::Danger)
                .read_only(true),
        ];
        let dependencies = vec![
            TimelineDependency::new("i1", "f1"),
            TimelineDependency::new("f1", "v1"),
            TimelineDependency::new("v1", "m1"),
            TimelineDependency::new("f1", "b1"),
            TimelineDependency::new("b1", "m2"),
        ];
        Self {
            rows,
            items,
            dependencies,
            scale: TimelineScale::Week,
            selection: BTreeSet::from(["f1".to_owned()]),
            editable: true,
        }
    }
}

/// The timeline: zoom, groups, dependencies, today, moves, resizes and selection.
pub fn timeline(ui: &mut Ui, state: &mut DataViewState) {
    let state = &mut state.timeline;
    section(
        ui,
        "Plan",
        "Drag a bar to move it, drag its ends to resize it, or focus it and use the arrow keys (Shift changes its end). Collapse a group with its chevron. The release milestone is read-only; today is Mar 11.",
        |ui| {
            ui.horizontal(|ui| {
                ui.add(
                    SegmentedChoice::new(
                        &mut state.scale,
                        TimelineScale::ALL.map(|scale| (scale, scale.name())),
                    )
                    .size(Size::Sm),
                );
                ui.add_space(16.0);
                ui.add(Checkbox::new(&mut state.editable, "Editable"));
            });
            ui.add_space(12.0);
            let response = Timeline::new("Product plan", &state.rows, &state.items)
                .dependencies(&state.dependencies)
                .scale(state.scale)
                .today(day("2026-03-11"))
                .selection(SelectionMode::Multiple, &mut state.selection)
                .editable(state.editable)
                .show(ui);
            if let Some(change) = response.change {
                let (start, end) = change.next.days();
                log(
                    ui,
                    format!(
                        "{}: {} to {}",
                        change.next.label,
                        start.medium(),
                        end.medium()
                    ),
                );
                if let Some(item) = state
                    .items
                    .iter_mut()
                    .find(|item| item.id == change.next.id)
                {
                    *item = change.next;
                }
            }
            let selected: Vec<&str> = state
                .items
                .iter()
                .filter(|item| state.selection.contains(&item.id))
                .map(|item| item.label.as_str())
                .collect();
            caption(
                ui,
                &format!(
                    "Selected: {}.",
                    if selected.is_empty() {
                        "nothing".to_owned()
                    } else {
                        selected.join(", ")
                    }
                ),
            );
        },
    );
    section(
        ui,
        "Table view",
        "The same items as a table: Item, Row, Start, End and Progress, in row order and then by first day. Item, Row, Start and End sort; selecting rows here selects the items in the chart above.",
        |ui| {
            let _ = Timeline::new("Product plan items", &state.rows, &state.items)
                .selection(SelectionMode::Multiple, &mut state.selection)
                .view(TimelineView::Table)
                .show(ui);
        },
    );
    crate::option_labs::timeline(ui);
}

fn at(text: &str, hour: u32, minute: u32) -> CalendarTime {
    CalendarTime::new(day(text), hour, minute)
}

/// The calendar view lab's events and choices.
#[derive(Debug)]
struct CalendarLab {
    events: Vec<CalendarEvent>,
    state: CalendarViewState,
    week: CalendarViewState,
    agenda: CalendarViewState,
    drag_mode: CalendarDragMode,
    editable: bool,
    added: usize,
}

impl Default for CalendarLab {
    fn default() -> Self {
        let events = vec![
            CalendarEvent::all_day("trip", "Team offsite", day("2026-03-02"), day("2026-03-04"))
                .tone(Tone::Info),
            CalendarEvent::all_day("sprint", "Sprint 12", day("2026-03-09"), day("2026-03-20"))
                .tone(Tone::Success),
            CalendarEvent::all_day("holiday", "Holiday", day("2026-03-27"), day("2026-03-27"))
                .tone(Tone::Warning)
                .read_only(true),
            CalendarEvent::timed(
                "standup",
                "Standup",
                at("2026-03-11", 9, 0),
                at("2026-03-11", 9, 30),
            ),
            CalendarEvent::timed(
                "review",
                "Design review",
                at("2026-03-11", 10, 0),
                at("2026-03-11", 11, 30),
            )
            .tone(Tone::Info),
            CalendarEvent::timed(
                "lunch",
                "Lunch with Sam",
                at("2026-03-11", 12, 0),
                at("2026-03-11", 13, 0),
            ),
            CalendarEvent::timed(
                "planning",
                "Quarter planning",
                at("2026-03-11", 10, 30),
                at("2026-03-11", 12, 0),
            )
            .tone(Tone::Danger),
            CalendarEvent::timed(
                "retro",
                "Retrospective",
                at("2026-03-13", 15, 0),
                at("2026-03-13", 16, 0),
            ),
            CalendarEvent::timed(
                "launch",
                "Launch night",
                at("2026-03-18", 20, 0),
                at("2026-03-19", 21, 0),
            )
            .tone(Tone::Warning),
            CalendarEvent::at("dentist", "Dentist", at("2026-03-24", 8, 30)),
        ];
        Self {
            events,
            state: CalendarViewState::new(day("2026-03-11")),
            week: CalendarViewState {
                view: CalendarViewKind::Week,
                date: day("2026-03-11"),
            },
            agenda: CalendarViewState {
                view: CalendarViewKind::Agenda,
                date: day("2026-03-11"),
            },
            drag_mode: CalendarDragMode::Move,
            editable: true,
            added: 0,
        }
    }
}

/// The calendar view: every view, crowded days, drags, key steps and event menus.
pub fn calendar_view(ui: &mut Ui, state: &mut DataViewState) {
    let lab = &mut state.calendar;
    section(
        ui,
        "Calendar",
        "Move between views and periods from the toolbar, or focus a day and use the arrow keys, Home, End and Page Up or Down. Drag an event to move it, drag its end to change it, or focus it and use the arrow keys. Right-click an event (or press Shift+F10) for its menu. The holiday is read-only; today is Mar 11.",
        |ui| {
            ui.horizontal(|ui| {
                ui.add(
                    SegmentedChoice::new(
                        &mut lab.drag_mode,
                        [
                            (CalendarDragMode::Move, "Drag moves"),
                            (CalendarDragMode::Resize, "Drag resizes"),
                        ],
                    )
                    .size(Size::Sm),
                );
                ui.add_space(16.0);
                ui.add(Checkbox::new(&mut lab.editable, "Editable"));
            });
            ui.add_space(12.0);
            let response = calendar(ui, lab, Which::Main);
            apply(ui, lab, response);
            let view = match lab.state.view {
                CalendarViewKind::Month => "month",
                CalendarViewKind::Week => "week",
                CalendarViewKind::Day => "day",
                CalendarViewKind::Agenda => "agenda",
            };
            caption(
                ui,
                &format!("View: {view}. Focused day: {}.", lab.state.date.medium()),
            );
        },
    );
    section(
        ui,
        "Agenda",
        "The same events listed by day for the week on show: every event is in the Tab sequence.",
        |ui| {
            let response = calendar(ui, lab, Which::Agenda);
            apply(ui, lab, response);
        },
    );
    section(
        ui,
        "Week",
        "All-day bars above a time grid of 40 pixel hours; overlapping events share the width. Drag a timed event up or down to move it by 15 minutes, or its bottom edge to change its end.",
        |ui| {
            let response = calendar(ui, lab, Which::Week);
            apply(ui, lab, response);
        },
    );
    crate::option_labs::calendar_view(ui);
}

/// Which of the lab's calendars to draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Which {
    Main,
    Week,
    Agenda,
}

/// One of the lab's calendars over the shared events.
fn calendar(
    ui: &mut Ui,
    lab: &mut CalendarLab,
    which: Which,
) -> rusty_components::CalendarViewResponse {
    let menu = vec![
        CalendarMenuEntry::Edit,
        CalendarMenuEntry::Entry(MenuEntry::Item(MenuEntry::item("duplicate", "Duplicate"))),
        CalendarMenuEntry::Entry(MenuEntry::Separator),
        CalendarMenuEntry::Entry(MenuEntry::Item(
            MenuEntry::item("delete", "Delete").tone(Tone::Danger),
        )),
    ];
    let (label, state) = match which {
        Which::Main => ("Team calendar", &mut lab.state),
        Which::Week => ("Team week", &mut lab.week),
        Which::Agenda => ("Team agenda", &mut lab.agenda),
    };
    let mut view = CalendarView::new(label, &lab.events, state)
        .today(day("2026-03-11"))
        .editable(lab.editable)
        .drag_mode(lab.drag_mode)
        .menu(menu);
    match which {
        Which::Main => {
            view = view.day_note(|day| {
                (day.date.weekday() == 1 && !day.is_outside_month).then(|| "Week starts".to_owned())
            });
        }
        Which::Week => {
            view = view.views(&[CalendarViewKind::Week, CalendarViewKind::Day]);
        }
        Which::Agenda => {
            view = view.views(&[CalendarViewKind::Agenda]);
        }
    }
    view.show(ui)
}

/// Applies what a calendar reported to the lab's events, as an owner does.
fn apply(ui: &Ui, lab: &mut CalendarLab, response: rusty_components::CalendarViewResponse) {
    let title = |lab: &CalendarLab, id: &str| {
        lab.events
            .iter()
            .find(|event| event.id == id)
            .map_or_else(String::new, |event| event.title.clone())
    };
    if let Some(id) = response.action {
        let pressed = title(lab, &id);
        log(ui, format!("pressed {pressed}"));
    }
    if let Some(change) = response.change {
        log(ui, format!("changed {}", change.next.title));
        if let Some(event) = lab
            .events
            .iter_mut()
            .find(|event| event.id == change.next.id)
        {
            *event = change.next;
        }
    }
    if let Some(chosen) = response.menu_action {
        let name = title(lab, &chosen.event);
        match chosen.action.as_str() {
            "duplicate" => {
                if let Some(event) = lab
                    .events
                    .iter()
                    .find(|event| event.id == chosen.event)
                    .cloned()
                {
                    lab.added += 1;
                    lab.events.push(CalendarEvent {
                        id: format!("copy-{}", lab.added),
                        title: format!("{} (copy)", event.title),
                        ..event
                    });
                }
            }
            "delete" => lab.events.retain(|event| event.id != chosen.event),
            _ => {}
        }
        log(ui, format!("{} {name}", chosen.action));
    }
}

/// A card of the board lab.
#[derive(Clone, Debug)]
struct Task {
    id: String,
    title: String,
    column: String,
    lane: String,
    tag: (&'static str, Tone),
}

fn task(id: &str, title: &str, column: &str, lane: &str, tag: (&'static str, Tone)) -> Task {
    Task {
        id: id.to_owned(),
        title: title.to_owned(),
        column: column.to_owned(),
        lane: lane.to_owned(),
        tag,
    }
}

/// The board lab's cards and choices.
#[derive(Debug)]
struct BoardLab {
    columns: Vec<BoardColumn>,
    tasks: Vec<Task>,
    lanes: bool,
    handle_only: bool,
    added: usize,
}

impl Default for BoardLab {
    fn default() -> Self {
        const BUG: (&str, Tone) = ("Bug", Tone::Danger);
        const FEATURE: (&str, Tone) = ("Feature", Tone::Info);
        const CHORE: (&str, Tone) = ("Chore", Tone::Neutral);
        Self {
            columns: vec![
                BoardColumn::new("backlog", "Backlog").icon(Glyph::ListBullet),
                BoardColumn::new("doing", "In progress").limit(2),
                BoardColumn::new("review", "Review"),
                BoardColumn::new("done", "Done").icon(Glyph::CheckCircle),
            ],
            tasks: vec![
                task("t1", "Sign-in page copy", "backlog", "web", FEATURE),
                task("t2", "Broken link in footer", "backlog", "web", BUG),
                task("t3", "Upgrade build tools", "backlog", "tools", CHORE),
                task("t4", "Search suggestions", "doing", "web", FEATURE),
                task("t5", "Crash on empty list", "doing", "tools", BUG),
                task("t6", "Export to file", "doing", "web", FEATURE),
                task("t7", "Dark theme pass", "review", "web", FEATURE),
                task("t8", "Release notes", "done", "tools", CHORE),
            ],
            lanes: true,
            handle_only: false,
            added: 0,
        }
    }
}

/// The board: limits, collapsing, lanes, adding, and card and column moves.
pub fn board(ui: &mut Ui, state: &mut DataViewState) {
    let lab = &mut state.board;
    section(
        ui,
        "Board",
        "Drag a card to another place or column, or focus it and use Alt with the arrow keys; the arrow keys move between a cell's cards. Drag a column's handle, or focus it and press Alt with Left or Right. In progress has a limit of 2. Collapse a column or lane with its chevron.",
        |ui| {
            ui.horizontal(|ui| {
                ui.add(Checkbox::new(&mut lab.lanes, "Lanes"));
                ui.add_space(16.0);
                ui.add(Checkbox::new(&mut lab.handle_only, "Drag from handle only"));
            });
            ui.add_space(12.0);
            let lanes = [
                BoardLane::new("web", "Web app"),
                BoardLane::new("tools", "Tools"),
            ];
            let mut board = Board::new(
                "Sprint board",
                &lab.columns,
                &lab.tasks,
                |task: &Task| task.id.clone(),
                |task: &Task| task.column.clone(),
            )
            .text(|task: &Task| task.title.clone())
            .reorder(true)
            .drag_from_handle(lab.handle_only)
            .column_moves(true)
            .add_card(true)
            .default_collapsed_columns(&["done"]);
            if lab.lanes {
                board = board.lanes(&lanes, |task: &Task| task.lane.clone());
            }
            let response = board.show(ui, |ui, task, collapsed| {
                if collapsed {
                    ui.label(egui::RichText::new(&task.title).small());
                    return;
                }
                ui.label(&task.title);
                ui.add_space(4.0);
                ui.add(Badge::new(task.tag.0).tone(task.tag.1).size(Size::Sm));
            });
            if let Some(id) = response.action {
                log(ui, format!("opened {id}"));
            }
            if let Some(moved) = response.moved {
                log(ui, format!("moved {} to {}", moved.key, moved.column));
                lab.tasks = apply_board_move(
                    &lab.tasks,
                    &moved,
                    |task| task.id.clone(),
                    |task, column, lane| {
                        column.clone_into(&mut task.column);
                        if let Some(lane) = lane {
                            lane.clone_into(&mut task.lane);
                        }
                    },
                );
            }
            if let Some(moved) = response.column_moved {
                log(ui, format!("moved column {}", moved.key));
                lab.columns = apply_column_move(&lab.columns, &moved);
            }
            if let Some(cell) = response.add_card {
                lab.added += 1;
                lab.tasks.push(task(
                    &format!("new-{}", lab.added),
                    &format!("New card {}", lab.added),
                    &cell.column,
                    cell.lane.as_deref().unwrap_or("web"),
                    ("Feature", Tone::Info),
                ));
                log(ui, format!("added a card to {}", cell.column));
            }
        },
    );
    crate::option_labs::board(ui);
}

/// The dashboard grid lab's layouts.
#[derive(Debug)]
struct DashboardLab {
    layout: Vec<DashboardItem>,
    editing: bool,
    notes: usize,
    states: Vec<Vec<DashboardItem>>,
}

fn small_layout() -> Vec<DashboardItem> {
    vec![
        DashboardItem::new("a", 0, 0, 2, 1),
        DashboardItem::new("b", 2, 0, 1, 1),
        DashboardItem::new("c", 0, 1, 3, 1),
    ]
}

impl Default for DashboardLab {
    fn default() -> Self {
        Self {
            layout: vec![
                DashboardItem::new("visitors", 0, 0, 3, 1),
                DashboardItem::new("orders", 3, 0, 3, 1),
                DashboardItem::new("results", 6, 0, 6, 3),
                DashboardItem::new("crates", 0, 1, 6, 3),
                DashboardItem::new("notes", 6, 3, 4, 1),
            ],
            editing: true,
            notes: 0,
            states: vec![small_layout(); 6],
        }
    }
}

/// A tile's title in the overview.
fn tile_title(id: &str) -> String {
    match id {
        "visitors" => "Visitors".to_owned(),
        "orders" => "Orders".to_owned(),
        "results" => "Run results".to_owned(),
        "crates" => "Crates by quarter".to_owned(),
        "notes" => "Notes".to_owned(),
        other => format!("Note {}", other.trim_start_matches("note-")),
    }
}

/// The content of an overview tile.
fn tile_content(ui: &mut Ui, item: &DashboardItem) {
    let title = tile_title(&item.id);
    match item.id.as_str() {
        "visitors" | "orders" => {
            let value = if item.id == "visitors" { "1284" } else { "312" };
            let _ = Card::new(("tile", &item.id)).title(title).show(ui, |ui| {
                ui.label(egui::RichText::new(value).strong().size(20.0));
            });
        }
        "results" => {
            egui::Frame::new().inner_margin(12).show(ui, |ui| {
                let _ = DonutChart::new("tile-results", title)
                    .diameter(120.0)
                    .segment(DonutSegment::new("passed", "Passed", 214.0).tone(Tone::Success))
                    .segment(DonutSegment::new("failed", "Failed", 6.0).tone(Tone::Danger))
                    .segment(DonutSegment::new("skipped", "Skipped", 2.0).tone(Tone::Neutral))
                    .show(ui);
            });
        }
        "crates" => {
            egui::Frame::new().inner_margin(12).show(ui, |ui| {
                let _ = BarChart::new("tile-crates", title)
                    .categories(["Q1", "Q2", "Q3", "Q4"])
                    .series(BarSeries::new("apples", "Apples", [42.0, 55.0, 61.0, 48.0]))
                    .series(BarSeries::new("pears", "Pears", [24.0, 31.0, 28.0, 35.0]))
                    .height(200.0)
                    .show(ui);
            });
        }
        "notes" => {
            let _ = Card::new(("tile", &item.id)).title(title).show(ui, |ui| {
                ui.label("Release review on Thursday.");
            });
        }
        _ => {
            let _ = Card::new(("tile", &item.id)).title(title).show(ui, |ui| {
                ui.label("Draft");
            });
        }
    }
}

/// The layout as text: each tile's column, row, width and height.
fn layout_text(layout: &[DashboardItem]) -> String {
    layout
        .iter()
        .map(|item| format!("{} {},{} {}x{}", item.id, item.x, item.y, item.w, item.h))
        .collect::<Vec<_>>()
        .join("; ")
}

/// The dashboard grid: edit mode, menus, minimum spans and reflow.
pub fn dashboard_grid(ui: &mut Ui, state: &mut DataViewState) {
    let lab = &mut state.dashboard;
    section(
        ui,
        "Edit mode",
        "Each tile shows a move grip at the middle of its top edge and a diagonal resize arrow at its end corner, laid over the tile. Drag them, or focus one and press the arrow keys; tiles in the way move down, and a resize stops at the last column. Crates by quarter and Run results keep at least 3 columns and the others 2; Crates by quarter keeps at least 2 rows. Right-click a tile, or press Shift+F10 in it, for Move, Resize, Remove and Full width; right-click the empty space to add a note there.",
        |ui| {
            let label = if lab.editing {
                "Done editing"
            } else {
                "Edit layout"
            };
            if ui
                .add(Button::new(label).variant(Variant::Outline))
                .clicked()
            {
                lab.editing = !lab.editing;
            }
            ui.add_space(12.0);
            let response = DashboardGrid::new("Overview", &mut lab.layout)
                .editing(lab.editing)
                .row_height(112.0)
                .tile(|item| {
                    let wide = item.id == "crates" || item.id == "results";
                    DashboardTile::new(tile_title(&item.id))
                        .min_columns(if wide { 3 } else { 2 })
                        .min_rows(if item.id == "crates" { 2 } else { 1 })
                })
                .tile_menu(vec![
                    DashboardTileMenuEntry::Builtin(DashboardTileAction::Move),
                    DashboardTileMenuEntry::Builtin(DashboardTileAction::Resize),
                    DashboardTileMenuEntry::Builtin(DashboardTileAction::Remove),
                    DashboardTileMenuEntry::Entry(MenuEntry::Separator),
                    DashboardTileMenuEntry::Entry(MenuEntry::Item(MenuEntry::item(
                        "full-width",
                        "Full width",
                    ))),
                ])
                .tile_menu_icons(&[
                    (DashboardTileAction::Move, Glyph::ArrowsPointingOut),
                    (DashboardTileAction::Remove, Glyph::Trash),
                ])
                .space_menu(vec![MenuEntry::Item(MenuEntry::item(
                    "add-note",
                    "Add a note here",
                ))])
                .show(ui, tile_content);
            if let Some(action) = response.tile_action {
                log(ui, format!("{} {}", action.action, action.item.id));
                if action.action == "full-width"
                    && let Some(item) = lab.layout.iter_mut().find(|item| item.id == action.item.id)
                {
                    item.x = 0;
                    item.w = 12;
                }
            }
            if let Some(space) = response.space_action {
                lab.notes += 1;
                lab.layout.push(DashboardItem::new(
                    format!("note-{}", lab.notes),
                    space.x.min(10),
                    space.y,
                    2,
                    1,
                ));
                log(ui, format!("added a note at {},{}", space.x, space.y));
            }
            ui.add_space(8.0);
            caption(ui, &layout_text(&lab.layout));
        },
    );
    section(
        ui,
        "States",
        "Reading and editing a small grid on three columns. At 320 points three 100 point columns and their two gaps no longer fit, so it reflows onto two columns, and narrower onto one, read only.",
        |ui| {
            let widths = [("wide", 360.0), ("tight", 320.0), ("narrow", 140.0)];
            let mut layouts = lab.states.iter_mut();
            for mode in ["reading", "editing"] {
                ui.horizontal_top(|ui| {
                    for (name, width) in widths {
                        let Some(layout) = layouts.next() else {
                            return;
                        };
                        ui.allocate_ui_with_layout(
                            egui::vec2(width, 220.0),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.set_width(width);
                                caption(ui, &format!("{mode}, {name}"));
                                let _ = DashboardGrid::new(format!("{mode} {name} grid"), layout)
                                    .columns(3)
                                    .min_column_width(100.0)
                                    .row_height(48.0)
                                    .editing(mode == "editing")
                                    .tile(|item| {
                                        DashboardTile::new(format!(
                                            "Tile {}",
                                            item.id.to_uppercase()
                                        ))
                                    })
                                    .show(ui, |ui, item| {
                                        egui::Frame::new().inner_margin(8).show(ui, |ui| {
                                            ui.label(format!("Tile {}", item.id.to_uppercase()));
                                        });
                                    });
                            },
                        );
                        ui.add_space(24.0);
                    }
                });
                ui.add_space(16.0);
            }
        },
    );
}

/// The relation matrix lab's items and relations.
#[derive(Debug)]
struct MatrixLab {
    rows: Vec<MatrixItem>,
    columns: Vec<MatrixItem>,
    relations: Vec<MatrixRelation>,
    added: usize,
    large_rows: Vec<MatrixItem>,
    large_columns: Vec<MatrixItem>,
    large_relations: Vec<MatrixRelation>,
}

impl Default for MatrixLab {
    fn default() -> Self {
        let item = |id: &str, label: &str| MatrixItem::new(id, label);
        let large_rows: Vec<MatrixItem> = (1..=150)
            .map(|n| MatrixItem::new(format!("r{n}"), format!("Feature {n}")))
            .collect();
        let large_columns: Vec<MatrixItem> = (1..=120)
            .map(|n| MatrixItem::new(format!("c{n}"), format!("Check {n}")))
            .collect();
        let large_relations = (1..=150_usize)
            .filter(|n| n % 7 != 0)
            .map(|n| MatrixRelation::new(format!("r{n}"), format!("c{}", (n * 13) % 120 + 1)))
            .collect();
        Self {
            rows: vec![
                item("f1", "Feature 1: Sign in with a passkey"),
                item("f2", "Feature 2: Reset a forgotten password"),
                item("f3", "Feature 3: Lock after five failures"),
                item("f4", "Feature 4: Show the last sign-in time"),
                item("f5", "Feature 5: Export the activity log"),
            ],
            columns: vec![
                item("c1", "Check 1: Passkey happy path"),
                item("c2", "Check 2: Expired reset link"),
                item("c3", "Check 3: Five wrong passwords"),
                item("c4", "Check 4: Sign-in banner"),
                item("c5", "Check 5: Load test of the sign-in page"),
            ],
            relations: vec![
                MatrixRelation::new("f1", "c1").kind("covers"),
                MatrixRelation::new("f1", "c5").kind("partial"),
                MatrixRelation::new("f2", "c2").kind("covers"),
                MatrixRelation::new("f3", "c3").kind("blocked"),
                MatrixRelation::new("f4", "c4").kind("covers"),
            ],
            added: 0,
            large_rows,
            large_columns,
            large_relations,
        }
    }
}

/// Applies a header menu action to one axis's items, as an owner does.
fn apply_axis(lab: &mut MatrixLab, axis: RelationAxis, key: &str, action: RelationAxisOperation) {
    lab.added += 1;
    let added = lab.added;
    let (items, name) = match axis {
        RelationAxis::Row => (&mut lab.rows, "Feature"),
        RelationAxis::Column => (&mut lab.columns, "Check"),
    };
    let Some(at) = items.iter().position(|item| item.id == key) else {
        return;
    };
    let new = || MatrixItem::new(format!("new-{added}"), format!("New {name} {added}"));
    match action {
        RelationAxisOperation::MoveBefore if at > 0 => items.swap(at, at - 1),
        RelationAxisOperation::MoveAfter if at + 1 < items.len() => items.swap(at, at + 1),
        RelationAxisOperation::InsertBefore => items.insert(at, new()),
        RelationAxisOperation::InsertAfter => items.insert(at + 1, new()),
        RelationAxisOperation::Remove => {
            items.remove(at);
            // Its relations go too, so they cannot come back with an item of the same id.
            lab.relations.retain(|relation| match axis {
                RelationAxis::Row => relation.row != key,
                RelationAxis::Column => relation.column != key,
            });
        }
        RelationAxisOperation::MoveBefore | RelationAxisOperation::MoveAfter => {}
    }
}

/// The relation matrix: marks, counts, keyboard, actions and menus, and a large windowed matrix.
pub fn relation_matrix(ui: &mut Ui, state: &mut DataViewState) {
    let lab = &mut state.matrix;
    let kinds = [
        RelationKind::new("covers", "Covers").tone(Tone::Success),
        RelationKind::new("partial", "Partly covers").tone(Tone::Warning),
        RelationKind::new("blocked", "Blocked")
            .tone(Tone::Danger)
            .glyph(Glyph::XMark),
    ];
    section(
        ui,
        "Coverage",
        "Rows and columns without relations stand out in red. Tab into the grid and move with the arrows, Page Up and Down, Home and End (with Control to the corners). Press a cell or Enter to toggle a relation; right-click a cell, or press Shift+F10, to pick its kind or remove it; right-click a header to move, insert or remove its item.",
        |ui| {
            let response = RelationMatrix::new("Coverage", &lab.rows, &lab.columns, &lab.relations)
                .rows_label("Features")
                .kinds(&kinds)
                .cell_actions(true)
                .relation_menu(true)
                .axis_menu(&[
                    RelationAxisGroup::Move,
                    RelationAxisGroup::Insert,
                    RelationAxisGroup::Remove,
                ])
                .show(ui);
            if let Some(cell) = response.cell_action {
                log(ui, format!("toggled {} and {}", cell.row, cell.column));
                lab.relations =
                    toggle_relation(&lab.relations, &cell.row, &cell.column, Some("covers"));
            }
            if let Some(cell) = response.relation_change {
                log(ui, format!("set {} and {}", cell.row, cell.column));
                lab.relations =
                    set_relation(&lab.relations, &cell.row, &cell.column, cell.relation);
            }
            if let Some(action) = response.axis_action {
                log(ui, format!("{:?} {}", action.action, action.key));
                apply_axis(lab, action.axis, &action.key, action.action);
            }
            ui.add_space(8.0);
        },
    );
    section(
        ui,
        "Truncated labels",
        "Column labels cut to the column's width; hover or focus a header for the whole label.",
        |ui| {
            let _ = RelationMatrix::new(
                "Truncated coverage",
                lab.rows.get(..lab.rows.len().min(3)).unwrap_or_default(),
                lab.columns
                    .get(..lab.columns.len().min(4))
                    .unwrap_or_default(),
                &lab.relations,
            )
            .kinds(&kinds)
            .column_labels(ColumnLabels::Truncated)
            .column_width(72.0)
            .show(ui);
        },
    );
    section(
        ui,
        "Large matrix",
        "150 rows by 120 columns: only the cells in view draw, and the headers stay pinned while it scrolls.",
        |ui| {
            let _ = RelationMatrix::new(
                "Large coverage",
                &lab.large_rows,
                &lab.large_columns,
                &lab.large_relations,
            )
            .show(ui);
        },
    );
}

/// A row of the table lab.
#[derive(Clone, Debug)]
struct Fruit {
    id: String,
    name: String,
    color: &'static str,
    origin: &'static str,
    weight: u32,
    note: &'static str,
}

/// A row of the nested table: a part and the parts it is made of.
#[derive(Debug)]
struct Assembly {
    id: &'static str,
    name: &'static str,
    count: u32,
    note: &'static str,
    parts: Vec<Assembly>,
}

fn assemblies() -> Vec<Assembly> {
    let part = |id, name, count, note, parts| Assembly {
        id,
        name,
        count,
        note,
        parts,
    };
    vec![
        part(
            "frame",
            "Frame",
            1,
            "Welded steel, powder coated.",
            vec![
                part("tube", "Tube set", 1, "", vec![]),
                part(
                    "fork",
                    "Fork",
                    1,
                    "",
                    vec![
                        part("crown", "Crown", 1, "", vec![]),
                        part("blade", "Blade", 2, "", vec![]),
                    ],
                ),
            ],
        ),
        part(
            "wheel",
            "Wheel",
            2,
            "Laced by hand and trued twice.",
            vec![
                part("rim", "Rim", 1, "", vec![]),
                part("spoke", "Spoke", 32, "", vec![]),
            ],
        ),
        part("saddle", "Saddle", 1, "", vec![]),
    ]
}

/// A row of the paged and windowed tables.
#[derive(Clone, Debug)]
struct Stock {
    id: String,
    name: String,
    city: &'static str,
    amount: u32,
}

/// The table lab's rows and each table's state.
#[derive(Debug)]
struct TableLab {
    fruit: Vec<Fruit>,
    sorted: TableState,
    multiple: TableState,
    selection: TableState,
    notices: [TableState; 3],
    widths: TableState,
    marks: TableState,
    layout: TableState,
    filters: TableState,
    edited: Vec<Fruit>,
    editing: TableState,
    last_edit: Option<String>,
    history: EditHistory,
    csv: Option<String>,
    nested: TableState,
    ordered: Vec<Fruit>,
    ordering: TableState,
    last_move: Option<String>,
    assemblies: Vec<Assembly>,
    pages: TableState,
    pane: TableState,
    large: TableState,
    on_page: TableState,
    more: TableState,
    grouped: TableState,
    pinned: TableState,
    reveal: Option<(&'static str, Option<&'static str>, bool)>,
    revealed: Option<String>,
    more_rows: Vec<Stock>,
    more_due: Later<()>,
    paged_rows: Vec<Stock>,
    large_rows: Vec<Stock>,
    added: usize,
}

const CITIES: [&str; 8] = [
    "Lisbon", "Oslo", "Quito", "Cairo", "Porto", "Seville", "Napier", "Izmir",
];

fn stock(count: u32) -> Vec<Stock> {
    (1..=count)
        .map(|n| Stock {
            id: format!("row-{n}"),
            name: format!("Item {n}"),
            city: cycled::<&str, _>(&CITIES, n as usize),
            amount: (n * 37) % 1000,
        })
        .collect()
}

impl Default for TableLab {
    fn default() -> Self {
        let fruit = |id: &str, color, origin, weight, note| Fruit {
            id: id.to_owned(),
            name: {
                let mut name = id.to_owned();
                if let Some(first) = name.get_mut(..1) {
                    first.make_ascii_uppercase();
                }
                name
            },
            color,
            origin,
            weight,
            note,
        };
        let multiple = TableState {
            sort: vec![
                SortDescriptor::ascending("color"),
                SortDescriptor::descending("weight"),
            ],
            ..TableState::default()
        };
        let selection = TableState {
            selected: std::iter::once("banana".to_owned()).collect(),
            ..TableState::default()
        };
        let mut lab = Self {
            fruit: vec![
                fruit(
                    "apple",
                    "Red",
                    "Lisbon",
                    180,
                    "Crisp and sweet, keeps for weeks in a cool place.",
                ),
                fruit(
                    "banana",
                    "Yellow",
                    "Quito",
                    120,
                    "Ripens fast beside other fruit.",
                ),
                fruit(
                    "cherry",
                    "Red",
                    "Oslo",
                    8,
                    "Short season; pick-your-own orchards open in June.",
                ),
                fruit("date", "Brown", "Cairo", 24, "Dried or fresh."),
                fruit("fig", "Purple", "Izmir", 50, "Soft skin, eaten whole."),
                fruit(
                    "grape",
                    "Green",
                    "Porto",
                    5,
                    "Seedless-varieties-dominate-the-supermarket-shelves.",
                ),
                fruit("kiwi", "Brown", "Napier", 75, "High in vitamin C."),
                fruit("lemon", "Yellow", "Seville", 100, "Zest before juicing."),
            ],
            sorted: TableState::default(),
            multiple,
            selection,
            notices: Default::default(),
            widths: TableState::default(),
            marks: TableState::default(),
            layout: TableState::default(),
            filters: TableState::default(),
            edited: Vec::new(),
            editing: TableState::default(),
            last_edit: None,
            history: EditHistory::new(),
            csv: None,
            nested: TableState {
                expanded: ["frame".to_owned()].into(),
                ..TableState::default()
            },
            assemblies: assemblies(),
            pages: TableState::default(),
            pane: TableState::default(),
            large: TableState::default(),
            on_page: TableState::default(),
            more: TableState::default(),
            grouped: TableState::default(),
            pinned: TableState::default(),
            reveal: None,
            revealed: None,
            more_rows: stock(20),
            more_due: Later::default(),
            paged_rows: stock(240),
            large_rows: stock(10_000),
            added: 0,
            ordered: Vec::new(),
            ordering: TableState::default(),
            last_move: None,
        };
        lab.ordered = lab.fruit.iter().take(6).cloned().collect();
        lab.edited = lab.fruit.iter().take(5).cloned().collect();
        lab
    }
}

fn fruit_columns<'a>() -> Vec<TableColumn<'a, Fruit>> {
    vec![
        TableColumn::new("name", "Name", |row: &Fruit| row.name.as_str().into()).sortable(true),
        TableColumn::new("color", "Color", |row: &Fruit| row.color.into()).sortable(true),
        TableColumn::new("origin", "Origin", |row: &Fruit| row.origin.into()),
        TableColumn::new("weight", "Weight (g)", |row: &Fruit| row.weight.into())
            .align(ColumnAlign::End)
            .sortable(true),
    ]
}

/// The loading more section: rows arrive 20 at a time, three seconds after the end comes into
/// view.
fn loading_more(ui: &mut Ui, lab: &mut TableLab, columns: &[TableColumn<'_, Stock>]) {
    section(
        ui,
        "Loading more",
        "Scroll to the end: the table asks for more rows, shows a loader while they arrive, and asks again once they did, up to 100 rows.",
        |ui| {
            if lab.more_due.take(ui).is_some() {
                let start = lab.more_rows.len();
                lab.more_rows
                    .extend(stock(100).into_iter().skip(start).take(20));
            }
            let response = Table::new("Arriving stock", &lab.more_rows, columns, |row| {
                row.id.clone()
            })
            .max_height(300.0)
            .sticky_header(true)
            .load_more(lab.more_rows.len() < 100)
            .loading_more(lab.more_due.is_waiting())
            .loading_message("Loading more stock")
            .size(Size::Sm)
            .show(ui, &mut lab.more);
            if response.load_more && !lab.more_due.is_waiting() {
                lab.more_due = Later::due_in(ui, 3.0, ());
            }
            caption(ui, &format!("{} rows loaded.", lab.more_rows.len()));
        },
    );
}

fn stock_columns<'a>() -> Vec<TableColumn<'a, Stock>> {
    vec![
        TableColumn::new("name", "Name", |row: &Stock| row.name.as_str().into()).sortable(true),
        TableColumn::new("city", "City", |row: &Stock| row.city.into()).sortable(true),
        TableColumn::new("amount", "Amount", |row: &Stock| row.amount.into())
            .align(ColumnAlign::End)
            .sortable(true),
    ]
}

fn sort_text(state: &TableState) -> String {
    if state.sort.is_empty() {
        return "nothing".to_owned();
    }
    state
        .sort
        .iter()
        .map(|sorted| format!("{} {:?}", sorted.column, sorted.direction).to_lowercase())
        .collect::<Vec<_>>()
        .join(", then ")
}

/// The table: sorting, searching, selection, row actions, notices, widths, wrapping, marks,
/// trailing actions, pages and windowed rows.
pub fn table(ui: &mut Ui, state: &mut DataViewState) {
    let lab = &mut state.table;
    let fruit = &lab.fruit;
    let columns = fruit_columns();
    section(
        ui,
        "Sort and search",
        "Press a sortable header, or focus it and press Enter, to sort ascending, descending and back; empty values come first. This borderless grid keeps its height as you filter. Clear the search to restore the rows.",
        |ui| {
            let _ = Table::new("Fruit", fruit, &columns, |row| row.id.clone())
                .filterable(true)
                .filter_label("Filter fruit")
                .frameless(true)
                .fill_height(true)
                .max_height(360.0)
                .empty_text("")
                .show(ui, &mut lab.sorted);
            caption(ui, &format!("Sorted by {}.", sort_text(&lab.sorted)));
        },
    );
    section(
        ui,
        "Sorting by several columns",
        "This table opens at the last row. Shift+press or Shift+Enter adds a column to the sort.",
        |ui| {
            let _ = Table::new("Fruit by color", fruit, &columns, |row| row.id.clone())
                .multiple_sort(true)
                .size(Size::Sm)
                .sticky_header(true)
                .max_height(160.0)
                .stick_to_bottom(true)
                .show(ui, &mut lab.multiple);
            caption(ui, &format!("Sorted by {}.", sort_text(&lab.multiple)));
        },
    );
    section(
        ui,
        "Selection and row actions",
        "Tick rows, or press Space on a focused row; the header box ticks every enabled row. Enter or a press on a row opens it; Date cannot be selected. The trailing cell holds the row's own buttons.",
        |ui| {
            let response = Table::new("Fruit to pick", fruit, &columns, |row| row.id.clone())
                .selection_mode(SelectionMode::Multiple)
                .disabled_keys(&["date"])
                .row_actions(true)
                .row_controls(80.0)
                .show_with(ui, &mut lab.selection, |ui, row, slot| {
                    if slot == TableSlot::Actions {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        for (glyph, verb) in
                            [(Glyph::PencilSquare, "Edit"), (Glyph::Trash, "Delete")]
                        {
                            let label = format!("{verb} {}", row.name);
                            if ui
                                .add(
                                    Button::icon(glyph, label)
                                        .variant(Variant::Tertiary)
                                        .size(Size::Sm),
                                )
                                .clicked()
                            {
                                log(ui, format!("{verb} {}", row.name).to_lowercase());
                            }
                        }
                    }
                });
            if let Some(key) = response.row_action {
                log(ui, format!("opened {key}"));
            }
            let selected: Vec<&str> = lab.selection.selected.iter().map(String::as_str).collect();
            caption(
                ui,
                &format!(
                    "Selected: {}.",
                    if selected.is_empty() {
                        "none".to_owned()
                    } else {
                        selected.join(", ")
                    }
                ),
            );
        },
    );
    section(
        ui,
        "Notices",
        "Loading, empty and failed tables replace their rows with one notice; the headers stay.",
        |ui| {
            let none: &[Fruit] = &[];
            let [loading, empty, error] = &mut lab.notices;
            let _ = Table::new("Loading fruit", fruit, &columns, |row| row.id.clone())
                .loading(true)
                .show(ui, loading);
            let _ = Table::new("No fruit", none, &columns, |row| row.id.clone())
                .empty_text("No fruit yet")
                .show(ui, empty);
            let response = Table::new("Failed fruit", fruit, &columns, |row| row.id.clone())
                .error("The fruit could not be loaded.", true)
                .show(ui, error);
            if response.retry {
                log(ui, "retried".to_owned());
            }
        },
    );
    section(
        ui,
        "Widths and wrapping",
        "Name is 160 points (100 to 240), Color takes the rest, Origin fits its widest cell and Weight is 120. Drag a header's edge, or focus a header, press Right to reach its resizer, Enter, then the arrows; Escape cancels. Notes wrap between words; identifiers also break inside.",
        |ui| {
            let sized = vec![
                TableColumn::new("name", "Name", |row: &Fruit| row.name.as_str().into())
                    .width(ColumnWidth::Points(160.0))
                    .min_width(100.0)
                    .max_width(240.0)
                    .resizable(true),
                TableColumn::new("color", "Color", |row: &Fruit| row.color.into())
                    .min_width(90.0)
                    .resizable(true),
                TableColumn::new("origin", "Origin", |row: &Fruit| row.origin.into())
                    .width(ColumnWidth::Content),
                TableColumn::new("note", "Note", |row: &Fruit| row.note.into())
                    .max_width(240.0)
                    .wrap(CellWrap::Anywhere),
                TableColumn::new("weight", "Weight (g)", |row: &Fruit| row.weight.into())
                    .width(ColumnWidth::Points(120.0))
                    .align(ColumnAlign::End),
            ];
            let response = Table::new("Sized fruit", fruit, &sized, |row| row.id.clone())
                .show(ui, &mut lab.widths);
            if response.widths_changed {
                log(ui, "resized".to_owned());
            }
            let kept: Vec<String> = lab
                .widths
                .widths
                .iter()
                .map(|(column, width)| format!("{column} {width}"))
                .collect();
            caption(
                ui,
                &format!(
                    "Kept widths: {}.",
                    if kept.is_empty() {
                        "none".to_owned()
                    } else {
                        kept.join(", ")
                    }
                ),
            );
        },
    );
    section(
        ui,
        "Marks and trailing actions",
        "Rows stand out by their state: an added row is tinted, an empty one struck through, a low one flags its weight. The last row holds ordinary controls.",
        |ui| {
            let added = &mut lab.added;
            let response = Table::new("Marked fruit", fruit, &columns, |row| row.id.clone())
                .row_mark(|row| match row.id.as_str() {
                    "kiwi" => RowMark {
                        tint: Some(Tone::Success),
                        ..RowMark::default()
                    },
                    "date" => RowMark {
                        muted: true,
                        struck: true,
                        ..RowMark::default()
                    },
                    "grape" | "cherry" => RowMark {
                        last_cell: Some(Tone::Warning),
                        ..RowMark::default()
                    },
                    _ => RowMark::default(),
                })
                .trailing(|ui| {
                    if ui.add(Button::new("Add item").size(Size::Sm)).clicked() {
                        *added += 1;
                    }
                })
                .show(ui, &mut lab.marks);
            let _ = response;
            caption(ui, &format!("Added items: {}.", lab.added));
        },
    );
    column_layout(ui, lab);
    reordering(ui, lab);
    nested_rows(ui, lab);
    column_filters(ui, lab);
    cell_editing(ui, lab);
    let mut summed = stock_columns();
    let stock_columns = stock_columns();
    if let Some(name) = summed.first_mut() {
        *name = TableColumn::new("name", "Name", |row: &Stock| row.name.as_str().into())
            .sortable(true)
            .footer(|rows| format!("{} items", rows.len()));
    }
    if let Some(amount) = summed.get_mut(2) {
        *amount = TableColumn::new("amount", "Amount", |row: &Stock| row.amount.into())
            .align(ColumnAlign::End)
            .sortable(true)
            .footer(|rows| rows.iter().map(|row| row.amount).sum::<u32>().to_string());
    }
    section(
        ui,
        "Pages",
        "240 rows, 10 at a time; sorting or searching returns to the first page. The summary row counts and totals every row the search keeps, on every page.",
        |ui| {
            // The rows never change, so one revision keeps their order between frames.
            let _ = Table::new("Stock", &lab.paged_rows, &summed, |row| row.id.clone())
                .revision(0)
                .filterable(true)
                .page_size(10)
                .size(Size::Sm)
                .show(ui, &mut lab.pages);
        },
    );
    section(
        ui,
        "Pages in a pane",
        "The table fills a pane 260 points tall: the rows scroll and the pages stay at its foot.",
        |ui| {
            Frame::new()
                .stroke(Stroke::new(1.0, Theme::of(ui).border()))
                .inner_margin(8.0)
                .show(ui, |ui| {
                    ui.set_height(260.0);
                    let _ = Table::new("Stock pane", &lab.paged_rows, &stock_columns, |row| {
                        row.id.clone()
                    })
                    .revision(0)
                    .fill_height(true)
                    .page_size(20)
                    .size(Size::Sm)
                    .show(ui, &mut lab.pane);
                });
        },
    );
    loading_more(ui, lab, &stock_columns);
    section(
        ui,
        "Many rows",
        "10,000 rows in a bounded scroll area: only the rows in view draw, and the header stays in view.",
        |ui| {
            let _ = Table::new("Large stock", &lab.large_rows, &stock_columns, |row| {
                row.id.clone()
            })
            .revision(0)
            .sticky_header(true)
            .max_height(360.0)
            .selection_mode(SelectionMode::Multiple)
            .show(ui, &mut lab.large);
        },
    );
    section(
        ui,
        "Scrolling with the page",
        "60 rows without a scroll bar of their own: the wheel moves the page, and the header stays at its top until the last row is past.",
        |ui| {
            let rows = lab.large_rows.get(..60).unwrap_or(&lab.large_rows);
            let _ = Table::new("Stock on the page", rows, &stock_columns, |row| {
                row.id.clone()
            })
            .revision(0)
            .sticky_header(true)
            .page_scroll(true)
            .size(Size::Sm)
            .selection_mode(SelectionMode::Single)
            .show(ui, &mut lab.on_page);
        },
    );
    crate::option_labs::table(ui);
}

/// The table's rows lab: row groups, pinned rows and reveal (RC-TABLE-13, 18, 19).
pub fn table_rows(ui: &mut Ui, state: &mut DataViewState) {
    let lab = &mut state.table;
    row_groups(ui, lab);
    pinned_rows(ui, lab);
}

fn pinned_rows(ui: &mut Ui, lab: &mut TableLab) {
    section(
        ui,
        "Pinned rows and reveal",
        "Item 1 is pinned to the top and Item 10000 to the bottom of 10,000 rows: they stay in view while the rest scroll, and the search and sort never move them. The buttons reveal a row by its key: scrolled into view, or focused on its Amount cell; a row the search hides answers why.",
        |ui| {
            let columns = stock_columns();
            ui.horizontal(|ui| {
                let asks = [
                    ("Reveal Item 7500", ("row-7500", None, false)),
                    ("Focus Item 42's amount", ("row-42", Some("amount"), true)),
                    ("Reveal a missing row", ("row-0", None, false)),
                ];
                for (label, ask) in asks {
                    let button = Button::new(label).size(Size::Sm).variant(Variant::Outline);
                    if ui.add(button).clicked() {
                        lab.reveal = Some(ask);
                    }
                }
            });
            let mut table = Table::new("Pinned stock", &lab.large_rows, &columns, |row| {
                row.id.clone()
            })
            .revision(0)
            .filterable(true)
            .sticky_header(true)
            .max_height(360.0)
            .pinned_rows(&["row-1"], &["row-10000"]);
            if let Some((key, column, focus)) = lab.reveal.take() {
                table = table.reveal(key, column, focus);
            }
            let response = table.show(ui, &mut lab.pinned);
            if let Some(answer) = response.reveal {
                lab.revealed = Some(match answer {
                    Ok(()) => "shown".to_owned(),
                    Err(miss) => format!("{miss:?}").to_lowercase(),
                });
            }
            caption(
                ui,
                &format!(
                    "Last reveal: {}.",
                    lab.revealed.as_deref().unwrap_or("none")
                ),
            );
        },
    );
}

fn row_groups(ui: &mut Ui, lab: &mut TableLab) {
    section(
        ui,
        "Row groups",
        "Rows group by Color, then by weight class. Each heading counts its rows; Origin counts the origins and Weight sums the group. Collapse a group with its chevron, or focus its row and press Left; sort Color to reverse the groups.",
        |ui| {
            let columns = vec![
                TableColumn::new("name", "Name", |row: &Fruit| row.name.as_str().into()),
                TableColumn::new("color", "Color", |row: &Fruit| row.color.into()).sortable(true),
                TableColumn::new("origin", "Origin", |row: &Fruit| row.origin.into())
                    .aggregate(Aggregate::Count),
                TableColumn::new("weight", "Weight (g)", |row: &Fruit| row.weight.into())
                    .align(ColumnAlign::End)
                    .sortable(true)
                    .aggregate(Aggregate::Sum),
            ];
            let response = Table::new("Grouped fruit", &lab.fruit, &columns, |row| row.id.clone())
                .group_by(vec![
                    GroupBy::column("color"),
                    GroupBy::computed("class", "Class", |row: &Fruit| {
                        if row.weight >= 60 { "Heavy" } else { "Light" }.into()
                    }),
                ])
                .selection_mode(SelectionMode::Multiple)
                .show(ui, &mut lab.grouped);
            if response.groups_changed {
                log(ui, "groups changed".to_owned());
            }
            caption(
                ui,
                &format!("Collapsed groups: {}.", lab.grouped.collapsed_groups.len()),
            );
        },
    );
}

/// The table's column layout section: pins, groups, the columns menu and moves.
fn reordering(ui: &mut Ui, lab: &mut TableLab) {
    section(
        ui,
        "Reordering",
        "Drag a row, or focus one and press Alt with Up or Down, to move it; with Right from a row, the handle takes Enter, the arrows and Enter for a keyboard drag. Cherry is fixed. Moving a selected row moves the whole selection. A sort by a header suspends reordering.",
        |ui| {
            let columns = fruit_columns();
            let response = Table::new("Ordered fruit", &lab.ordered, &columns, |row| {
                row.id.clone()
            })
            .reorder(Some(DragTrigger::Row))
            .can_move(|row| row.id != "cherry")
            .selection_mode(SelectionMode::Multiple)
            .show(ui, &mut lab.ordering);
            if let Some(moved) = response.row_move {
                lab.ordered = apply_table_move(&lab.ordered, |row| row.id.clone(), &moved);
                lab.last_move = Some(format!(
                    "{} {} {}",
                    moved.keys.join(", "),
                    match moved.position {
                        DropPosition::Before => "before",
                        DropPosition::After => "after",
                    },
                    moved.target
                ));
            }
            caption(
                ui,
                &format!("Last move: {}.", lab.last_move.as_deref().unwrap_or("none")),
            );
        },
    );
}

fn nested_rows(ui: &mut Ui, lab: &mut TableLab) {
    section(
        ui,
        "Nested and detail rows",
        "Parts nest under the part they make up: the chevron, or Right and Left on a focused row, expands and collapses them, and Left on a nested row returns to its part. Frame and Wheel also carry a detail row, drawn under them while expanded. Sorting orders each level among its siblings.",
        |ui| {
            let columns = vec![
                TableColumn::new("name", "Part", |row: &Assembly| row.name.into()).sortable(true),
                TableColumn::new("count", "Count", |row: &Assembly| row.count.into())
                    .align(ColumnAlign::End)
                    .sortable(true),
            ];
            let response = Table::new("Parts", &lab.assemblies, &columns, |row| row.id.to_owned())
                .child_rows(|row| row.parts.as_slice())
                .row_details(|row| !row.note.is_empty())
                .selection_mode(SelectionMode::Multiple)
                .show_with(ui, &mut lab.nested, |ui, row, slot| {
                    if slot == TableSlot::Detail {
                        let theme = Theme::of(ui);
                        let font = theme.font(theme.tokens.font_size_md, Weight::Regular);
                        ui.label(egui::RichText::new(row.note).font(font));
                    }
                });
            if response.expanded_changed {
                log(ui, "expanded changed".to_owned());
            }
            let expanded: Vec<&str> = lab.nested.expanded.iter().map(String::as_str).collect();
            caption(ui, &format!("Expanded: {}.", expanded.join(", ")));
        },
    );
}

fn column_filters(ui: &mut Ui, lab: &mut TableLab) {
    section(
        ui,
        "Column filters",
        "Each header's funnel opens its filter: text that a name contains, the colors to keep, a weight range and a range of picking days. The funnel turns accent while it filters; Clear filter empties it. Focus a header and press Right to reach its funnel.",
        |ui| {
            let columns = vec![
                TableColumn::new("name", "Name", |row: &Fruit| row.name.as_str().into())
                    .sortable(true)
                    .filter(ColumnFilter::Text),
                TableColumn::new("color", "Color", |row: &Fruit| row.color.into())
                    .filter(ColumnFilter::Set(Vec::new())),
                TableColumn::new("weight", "Weight (g)", |row: &Fruit| row.weight.into())
                    .align(ColumnAlign::End)
                    .sortable(true)
                    .filter(ColumnFilter::Number),
                // Dates show through a custom cell, as `renderCell` shows them.
                TableColumn::new("picked", "Picked", |row: &Fruit| picked(row).into())
                    .sortable(true)
                    .custom(true)
                    .filter(ColumnFilter::Date),
            ];
            let response = Table::new("Filtered fruit", &lab.fruit, &columns, |row| row.id.clone())
                .now(crate::picker_labs::lab_now())
                .show_with(ui, &mut lab.filters, |ui, row, slot| {
                    if slot == TableSlot::Cell("picked") {
                        let theme = Theme::of(ui);
                        let font = theme.font(theme.tokens.font_size_md, Weight::Regular);
                        ui.label(egui::RichText::new(picked(row).medium()).font(font));
                    }
                });
            if response.filter_changed {
                log(ui, "filter changed".to_owned());
            }
            let filtered: Vec<&str> = lab.filters.filters.keys().map(String::as_str).collect();
            caption(
                ui,
                &format!(
                    "Filtered columns: {}.",
                    if filtered.is_empty() {
                        "none".to_owned()
                    } else {
                        filtered.join(", ")
                    }
                ),
            );
        },
    );
}

/// The colors the color editor offers.
const COLORS: [&str; 5] = ["Red", "Yellow", "Green", "Brown", "Purple"];

fn cell_editing(ui: &mut Ui, lab: &mut TableLab) {
    section(
        ui,
        "Editing",
        "Name, Color and Weight edit in place: focus a cell and press F2 or Enter, or double click it. Enter commits and Escape cancels; leaving the field commits. Color opens its own editor of buttons, and Weight refuses anything but a whole number from 1 to 999, keeping the editor open with the message. Date's row is disabled and never edits. Undo and Redo, or Control+Z and Control+Shift+Z on a focused cell, step through the edits; Export CSV writes the rows as comma-separated values.",
        |ui| {
            let columns = vec![
                TableColumn::new("name", "Name", |row: &Fruit| row.name.as_str().into())
                    .editable(true)
                    .validate(|value, _| {
                        value
                            .text()
                            .is_none_or(|text| text.trim().is_empty())
                            .then(|| "Enter a name.".to_owned())
                    }),
                TableColumn::new("color", "Color", |row: &Fruit| row.color.into())
                    .editable(true)
                    .custom_editor(true),
                TableColumn::new("origin", "Origin", |row: &Fruit| row.origin.into()),
                TableColumn::new("weight", "Weight (g)", |row: &Fruit| row.weight.into())
                    .align(ColumnAlign::End)
                    .editable(true)
                    .validate(|value, _| match value {
                        CellValue::Number(number)
                            if number.fract() == 0.0 && (1.0..=999.0).contains(number) =>
                        {
                            None
                        }
                        CellValue::Empty
                        | CellValue::Text(_)
                        | CellValue::Number(_)
                        | CellValue::Bool(_)
                        | CellValue::Date(_) => {
                            Some("Enter a whole number from 1 to 999.".to_owned())
                        }
                    }),
            ];
            ui.horizontal(|ui| {
                let undo = Button::new("Undo").size(Size::Sm).variant(Variant::Outline);
                if ui.add_enabled(lab.history.can_undo(), undo).clicked() {
                    lab.history.undo();
                }
                let redo = Button::new("Redo").size(Size::Sm).variant(Variant::Outline);
                if ui.add_enabled(lab.history.can_redo(), redo).clicked() {
                    lab.history.redo();
                }
                let export = Button::new("Export CSV")
                    .size(Size::Sm)
                    .variant(Variant::Outline);
                if ui.add(export).clicked() {
                    lab.csv = format_table_csv(&lab.edited, &columns, CsvOptions::default()).ok();
                }
            });
            let response = Table::new("Editable fruit", &lab.edited, &columns, |row| {
                row.id.clone()
            })
            .disabled_keys(&["date"])
            .edit_history(&mut lab.history)
            .show_with(ui, &mut lab.editing, |ui, _, slot| {
                if let TableSlot::Editor(editor) = slot {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for color in COLORS {
                        let current = editor.value().text().as_deref() == Some(color);
                        let variant = if current {
                            Variant::Primary
                        } else {
                            Variant::Ghost
                        };
                        let button = ui.add(Button::new(color).size(Size::Sm).variant(variant));
                        if editor.opening() && current {
                            button.request_focus();
                        }
                        if button.clicked() {
                            let _ = editor.commit(color.into());
                        }
                    }
                }
            });
            for change in response.cells_changed {
                let Some(row) = lab.edited.iter_mut().find(|row| row.id == change.row) else {
                    continue;
                };
                match (change.column.as_str(), &change.value) {
                    ("name", CellValue::Text(text)) => row.name.clone_from(text),
                    ("color", CellValue::Text(text)) => {
                        if let Some(color) = COLORS.iter().find(|color| **color == text.as_str()) {
                            row.color = color;
                        }
                    }
                    ("weight", CellValue::Number(number)) => {
                        // Validated as a whole number from 1 to 999.
                        let weight = *number as u32;
                        row.weight = weight;
                    }
                    _ => {}
                }
                lab.last_edit = Some(format!(
                    "{} of {} to {}",
                    change.column,
                    change.row,
                    change.value.text().unwrap_or_default()
                ));
            }
            caption(
                ui,
                &format!("Last edit: {}.", lab.last_edit.as_deref().unwrap_or("none")),
            );
            if let Some(csv) = &lab.csv {
                ui.label(egui::RichText::new(csv.replace("\r\n", "\n")).monospace());
            }
        },
    );
}

/// A sample picking day, spread over September 2024 by weight.
fn picked(row: &Fruit) -> Date {
    day("2024-09-01").add_days(i64::from(row.weight % 28))
}

fn column_layout(ui: &mut Ui, lab: &mut TableLab) {
    section(
        ui,
        "Column layout",
        "Name is pinned to the start and Weight to the end: scroll sideways and they stay. Hide columns from the Columns menu; drag a header, or focus it and press Alt with Left or Right, to move it among its neighbours. Look and Place head their columns.",
        |ui| {
            let wide = vec![
                TableColumn::new("name", "Name", |row: &Fruit| row.name.as_str().into())
                    .width(ColumnWidth::Points(120.0))
                    .pin(ColumnPin::Start)
                    .sortable(true),
                TableColumn::new("color", "Color", |row: &Fruit| row.color.into())
                    .width(ColumnWidth::Points(180.0))
                    .hideable(true)
                    .reorderable(true),
                TableColumn::new("shade", "Shade", |row: &Fruit| {
                    let depth = if row.weight > 60 { "Deep" } else { "Light" };
                    format!("{depth} {}", row.color.to_lowercase()).into()
                })
                .width(ColumnWidth::Points(180.0))
                .hideable(true)
                .reorderable(true),
                TableColumn::new("origin", "Origin", |row: &Fruit| row.origin.into())
                    .width(ColumnWidth::Points(180.0))
                    .hideable(true)
                    .reorderable(true),
                TableColumn::new("note", "Note", |row: &Fruit| row.note.into())
                    .width(ColumnWidth::Points(320.0))
                    .hideable(true)
                    .reorderable(true),
                TableColumn::new("weight", "Weight (g)", |row: &Fruit| row.weight.into())
                    .width(ColumnWidth::Points(110.0))
                    .align(ColumnAlign::End)
                    .pin(ColumnPin::End),
            ];
            let groups = [
                ColumnGroup::new("look", "Look", &["color", "shade"]),
                ColumnGroup::new("place", "Place", &["origin"]),
            ];
            let response = Table::new("Wide fruit", &lab.fruit, &wide, |row| row.id.clone())
                .column_groups(&groups)
                .selection_mode(SelectionMode::Multiple)
                .show(ui, &mut lab.layout);
            if response.layout_changed {
                log(ui, "layout changed".to_owned());
            }
            let order = lab.layout.layout.order.join(", ");
            let hidden: Vec<&str> = lab
                .layout
                .layout
                .hidden
                .iter()
                .map(String::as_str)
                .collect();
            caption(
                ui,
                &format!(
                    "Order: {}. Hidden: {}.",
                    if order.is_empty() {
                        "as declared"
                    } else {
                        order.as_str()
                    },
                    if hidden.is_empty() {
                        "none".to_owned()
                    } else {
                        hidden.join(", ")
                    }
                ),
            );
        },
    );
}

/// A sale of the pivot table lab.
#[derive(Debug)]
struct Sale {
    region: &'static str,
    fruit: &'static str,
    year: u32,
    quarter: u32,
    boxes: u32,
    price: f64,
    store: &'static str,
}

/// Deterministic sample sales: every region, fruit and quarter of two years, a few left out.
fn sales() -> Vec<Sale> {
    let regions = ["North", "South", "East"];
    let fruits = ["Apple", "Pear", "Plum", "Cherry"];
    let mut sales = Vec::new();
    for (region_at, region) in regions.into_iter().enumerate() {
        for (fruit_at, fruit) in fruits.into_iter().enumerate() {
            for year in [2025, 2026] {
                for quarter in 1..=4 {
                    if (region_at as u32 + fruit_at as u32 + quarter + year).is_multiple_of(5) {
                        continue;
                    }
                    sales.push(Sale {
                        region,
                        fruit,
                        year,
                        quarter,
                        boxes: 20
                            + (region_at as u32 * 7 + fruit_at as u32 * 11 + quarter * 5 + year)
                                % 37,
                        price: 1.5 + f64::from((fruit_at as u32 + quarter) % 4) * 0.25,
                        store: match (region_at, fruit_at % 2) {
                            (2, _) if fruit_at == 3 => "",
                            (_, 0) => "Store 1",
                            _ => "Store 2",
                        },
                    });
                }
            }
        }
    }
    sales
}

fn read_sale(sale: &Sale, field: &str) -> CellValue {
    match field {
        "region" => sale.region.into(),
        "fruit" => sale.fruit.into(),
        "store" => sale.store.into(),
        "year" => CellValue::Number(f64::from(sale.year)),
        "quarter" => CellValue::Number(f64::from(sale.quarter)),
        "boxes" => CellValue::Number(f64::from(sale.boxes)),
        "price" => CellValue::Number(sale.price),
        _ => CellValue::Empty,
    }
}

fn sale_fields() -> Vec<PivotField<'static>> {
    vec![
        PivotField::new("region", "Region"),
        PivotField::new("fruit", "Fruit"),
        PivotField::new("store", "Store"),
        PivotField::new("year", "Year"),
        PivotField::new("quarter", "Quarter").format_key(|key| match key {
            PivotKey::Number(quarter) => format!("Q{quarter}"),
            PivotKey::Text(_) | PivotKey::Bool(_) | PivotKey::Empty => String::new(),
        }),
        PivotField::new("boxes", "Boxes").aggregate(PivotAggregate::Sum),
        PivotField::new("price", "Price")
            .aggregate(PivotAggregate::Average)
            .format(|price| format!("€{price:.2}")),
    ]
}

/// The pivot table lab's sales and pivots.
#[derive(Debug)]
struct PivotLab {
    sales: Vec<Sale>,
    explorer: PivotTableState,
    values: PivotTableState,
    nested: PivotTableState,
    no_rows: PivotTableState,
    empty: PivotTableState,
}

impl Default for PivotLab {
    fn default() -> Self {
        let layout = |rows: &[&str], columns: &[&str], values: Vec<PivotValue>| PivotLayout {
            rows: rows.iter().map(|&field| field.to_owned()).collect(),
            columns: columns.iter().map(|&field| field.to_owned()).collect(),
            values,
        };
        let distinct_stores = PivotAggregate::Custom(std::rc::Rc::new(|values: &[CellValue]| {
            let stores: BTreeSet<String> = values
                .iter()
                .filter_map(CellValue::text)
                .filter(|store| !store.is_empty())
                .collect();
            Some(stores.len() as f64)
        }));
        let mut explorer = PivotTableState::new(layout(
            &["region", "fruit"],
            &["year"],
            vec![PivotValue::new("boxes", PivotAggregate::Sum)],
        ));
        explorer.expanded.insert("[\"North\"]".to_owned());
        Self {
            sales: sales(),
            explorer,
            values: PivotTableState::new(layout(
                &["fruit"],
                &["year"],
                vec![
                    PivotValue::new("boxes", PivotAggregate::Sum),
                    PivotValue::new("price", PivotAggregate::Average),
                ],
            )),
            nested: PivotTableState::new(layout(
                &["region", "fruit"],
                &[],
                vec![
                    PivotValue::new("boxes", PivotAggregate::Max),
                    PivotValue::new("store", distinct_stores).label("Stores"),
                ],
            )),
            no_rows: PivotTableState::new(layout(
                &[],
                &["quarter"],
                vec![PivotValue::new("boxes", PivotAggregate::Min)],
            )),
            empty: PivotTableState::new(layout(
                &["region"],
                &["year"],
                vec![PivotValue::new("boxes", PivotAggregate::Sum)],
            )),
        }
    }
}

/// The pivot table lab (RC-PIVOT-TABLE).
pub fn pivot_table(ui: &mut Ui, state: &mut DataViewState) {
    let lab = &mut state.pivot;
    let fields = sale_fields();
    section(
        ui,
        "Sales explorer",
        "Boxes sold by region and fruit, against the year. Drag a field card, or press Alt with an arrow on it, to move it between the zones; a value's card picks its aggregation. Regions expand into their fruit, the row totals close each row and the summary row totals each column. Every header sorts, at every level of the groups.",
        |ui| {
            // The sales never change, so one revision keeps the pivot between frames.
            let shown = PivotTable::new("Fruit sales", &lab.sales, &fields, read_sale)
                .revision(0)
                .field_chooser(true)
                .show(ui, &mut lab.explorer);
            let layout = &lab.explorer.layout;
            let values: Vec<String> = layout
                .values
                .iter()
                .map(|value| format!("{:?} {}", value.aggregate, value.field))
                .collect();
            caption(
                ui,
                &format!(
                    "Rows {}; columns {}; values {}",
                    or_dash(&layout.rows.join(", ")),
                    or_dash(&layout.columns.join(", ")),
                    or_dash(&values.join(", ")),
                ),
            );
            let sort = lab.explorer.sort.as_ref().map_or_else(
                || "none".to_owned(),
                |sort| format!("{:?} {:?}", sort.target, sort.direction),
            );
            caption(
                ui,
                &format!(
                    "Sort: {sort}{}",
                    if shown.sort_changed { " (changed)" } else { "" }
                ),
            );
        },
    );
    section(
        ui,
        "Several values",
        "Two values per year: the sum of boxes and the average price, written as euros. Each year's values sit under its header, the totals under Total.",
        |ui| {
            PivotTable::new("Boxes and prices", &lab.sales, &fields, read_sale)
                .show(ui, &mut lab.values);
        },
    );
    section(
        ui,
        "Nested rows",
        "Regions and fruit without column fields: the largest sale and a caller's aggregation counting distinct stores. An empty store reads as (empty) when it groups.",
        |ui| {
            PivotTable::new("Largest sales", &lab.sales, &fields, read_sale)
                .show(ui, &mut lab.nested);
        },
    );
    section(
        ui,
        "No row fields",
        "Without row fields, one Total row holds the smallest sale per quarter, written by the field's key format.",
        |ui| {
            PivotTable::new("Smallest sales", &lab.sales, &fields, read_sale)
                .show(ui, &mut lab.no_rows);
        },
    );
    section(ui, "Empty", "No records: the table says so.", |ui| {
        PivotTable::new("No sales", &[], &fields, read_sale)
            .empty_text("No sales yet")
            .show(ui, &mut lab.empty);
    });
}

fn or_dash(text: &str) -> &str {
    if text.is_empty() { "-" } else { text }
}
