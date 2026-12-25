//! Relation columns: walks the relations of an item one step at a time, Miller-column style, as
//! ui-components' `RelationColumns` (RC-RELATION-COLUMNS).

use std::collections::BTreeSet;

use egui::{
    Align, Key, Layout, Rect, Response, Role, ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder,
    WidgetInfo, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::breadcrumb::{Breadcrumb, Crumb};
use crate::common::access::widget_info;
use crate::common::galley;
use crate::common::memory;
use crate::common::reveal::RevealingScroll as _;
use crate::common::sort::OrderOnce as _;
use crate::feedback::EmptyState;
use crate::fit::one_line_job;
use crate::list_view::{ListView, ListViewEntry, ListViewItem, SelectionBehavior, SelectionMode};

/// One item of a walk: its key and the text that titles it and that typeahead matches.
#[must_use]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelationItem {
    /// The item's key.
    pub id: String,
    /// The item's text (`getTextValue`).
    pub text: String,
}

impl RelationItem {
    /// An item `id` reading `text`.
    pub fn new(id: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
        }
    }
}

/// Which way a relation walk goes from an item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RelationDirection {
    /// Toward what the item comes from.
    Upstream,
    /// Toward what follows from the item.
    Downstream,
}

/// The items chosen on each side of the start item, nearest first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RelationPath {
    /// Chosen upstream keys, nearest first.
    pub upstream: Vec<String>,
    /// Chosen downstream keys, nearest first.
    pub downstream: Vec<String>,
}

impl RelationPath {
    fn side(&self, direction: RelationDirection) -> &Vec<String> {
        match direction {
            RelationDirection::Upstream => &self.upstream,
            RelationDirection::Downstream => &self.downstream,
        }
    }

    fn side_mut(&mut self, direction: RelationDirection) -> &mut Vec<String> {
        match direction {
            RelationDirection::Upstream => &mut self.upstream,
            RelationDirection::Downstream => &mut self.downstream,
        }
    }
}

/// One column of a walk: the items related to `source`, and the one chosen among them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelationColumn {
    /// The side it lists; `None` for the start item's column.
    pub direction: Option<RelationDirection>,
    /// Its distance from the start item's column.
    pub depth: usize,
    /// The item whose related items it lists (the start item in its own column).
    pub source: RelationItem,
    /// Its items.
    pub items: Vec<RelationItem>,
    /// The chosen item's key.
    pub selected: Option<String>,
}

/// The columns of one side, nearest first: one per chosen item, plus the one after the last.
fn resolve_side(
    item: &RelationItem,
    path: &RelationPath,
    direction: RelationDirection,
    related: &mut impl FnMut(&RelationItem, RelationDirection) -> Vec<RelationItem>,
) -> Vec<RelationColumn> {
    let keys = path.side(direction);
    let mut columns = Vec::new();
    let mut source = Some(item.clone());
    let mut depth = 1;
    while let Some(current) = source.take() {
        let items = related(&current, direction);
        let selected = keys
            .get(depth - 1)
            .and_then(|key| items.iter().find(|entry| entry.id == *key).cloned());
        columns.push(RelationColumn {
            direction: Some(direction),
            depth,
            source: current,
            items,
            selected: selected.as_ref().map(|entry| entry.id.clone()),
        });
        source = selected;
        depth += 1;
    }
    columns
}

/// The columns of a walk from `item`, in reading order: the upstream columns, furthest first,
/// the start item's column, then the downstream columns (RC-RELATION-COLUMNS-1.2).
pub fn resolve_relation_columns(
    item: &RelationItem,
    path: &RelationPath,
    mut related: impl FnMut(&RelationItem, RelationDirection) -> Vec<RelationItem>,
) -> Vec<RelationColumn> {
    let mut columns = resolve_side(item, path, RelationDirection::Upstream, &mut related);
    columns.reverse();
    columns.push(RelationColumn {
        direction: None,
        depth: 0,
        source: item.clone(),
        items: vec![item.clone()],
        selected: None,
    });
    columns.extend(resolve_side(
        item,
        path,
        RelationDirection::Downstream,
        &mut related,
    ));
    columns
}

/// `path` with `key` chosen in the column at `depth` of `direction`, dropping the choices past
/// it; `None` keeps only the choices before it (RC-RELATION-COLUMNS-1.3).
pub fn choose_relation(
    path: &RelationPath,
    direction: RelationDirection,
    depth: usize,
    key: Option<String>,
) -> RelationPath {
    let mut next = path.clone();
    let side = next.side_mut(direction);
    side.truncate(depth.saturating_sub(1));
    side.extend(key);
    next
}

/// `relatedCount`: how an item's count of further items is read.
pub fn related_count_text(count: usize, direction: RelationDirection) -> String {
    let count = crate::strings::grouped(count);
    match direction {
        RelationDirection::Upstream => format!("{count} upstream"),
        RelationDirection::Downstream => format!("{count} downstream"),
    }
}

/// A column's title: what it lists, by the item it lists them for.
pub fn relation_column_title(column: &RelationColumn) -> String {
    match column.direction {
        // `relationItem`
        None => "Item".to_owned(),
        Some(RelationDirection::Upstream) => format!("Upstream of {}", column.source.text),
        Some(RelationDirection::Downstream) => format!("Downstream of {}", column.source.text),
    }
}

/// What [`RelationColumns::show`] reports.
#[derive(Debug)]
pub struct RelationColumnsResponse {
    /// The whole walk.
    pub response: Response,
    /// The path changed this frame (`onPathChange`).
    pub path_changed: bool,
    /// Enter or a double press on an item of a side column (`onAction`): start the walk from it.
    pub action: Option<String>,
}

/// Where focus sat last frame: a column, by side and depth.
type ColumnPlace = (Option<RelationDirection>, usize);

#[derive(Clone, Debug, Default)]
struct WalkMemory {
    focused: Option<ColumnPlace>,
    /// The tallest column last frame: the columns stretch to it (`align-items: stretch`).
    height: f32,
}

/// `.ui-relation-columns__column { width: 17rem }`.
const COLUMN_WIDTH: f32 = 272.0;
/// `.ui-relation-columns { gap: 8px }` and `.ui-relation-columns__columns { gap: 8px }`.
const GAP: f32 = 8.0;
/// `.ui-relation-columns__column-header { padding: 6px 10px }`.
const HEADER_PADDING: egui::Vec2 = egui::vec2(10.0, 6.0);
/// `.ui-relation-columns__list { max-height: 16rem }`.
const LIST_MAX_HEIGHT: f32 = 256.0;
/// `.ui-relation-columns__empty { padding: 12px }`.
const EMPTY_PADDING: f32 = 12.0;

/// The relations of `item` in side-by-side columns: upstream before it, downstream after it, a
/// column further along a side for each chosen item, and a trail of the chosen chain
/// (RC-RELATION-COLUMNS-1 to RC-RELATION-COLUMNS-3). The owner keeps the [`RelationPath`] and
/// clears it when it passes another `item`.
#[must_use = "show it with `walk.show(ui, &mut path, related)`"]
pub struct RelationColumns<'a> {
    id_salt: egui::IdSalt,
    label: String,
    item: &'a RelationItem,
}

impl<'a> RelationColumns<'a> {
    /// A walk named `label` from `item`, its state kept under `id_salt`.
    pub fn new(
        id_salt: impl std::hash::Hash + std::fmt::Debug,
        label: impl Into<String>,
        item: &'a RelationItem,
    ) -> Self {
        Self {
            id_salt: egui::IdSalt::new(id_salt),
            label: label.into(),
            item,
        }
    }

    /// Shows the walk along `path`; `related` lists an item's related items in a direction.
    pub fn show(
        self,
        ui: &mut Ui,
        path: &mut RelationPath,
        mut related: impl FnMut(&RelationItem, RelationDirection) -> Vec<RelationItem>,
    ) -> RelationColumnsResponse {
        let id = ui.make_persistent_id(self.id_salt);
        let mut memory: WalkMemory = memory::load(ui.ctx(), id).unwrap_or_default();
        let columns = resolve_relation_columns(self.item, path, &mut related);
        let mut next_path: Option<RelationPath> = None;
        let mut action = None;
        // Focus asked for by last frame's arrow key, or recovered from a column that closed.
        let pending: Option<ColumnPlace> = ui
            .data_mut(|data| data.remove_temp(id.with("focus-to")))
            .or_else(|| recovered_focus(&memory, &columns));
        let mut focused_now = None;
        let mut tallest: f32 = 0.0;
        let mut arrow: Option<(usize, bool)> = None;
        let inner = ui.scope_builder(
            UiBuilder::new().layout(Layout::top_down(Align::Min)),
            |ui| {
                ui.spacing_mut().item_spacing.y = GAP;
                if let Some(path) = self.trail(ui, id, &columns) {
                    next_path = Some(path);
                }
                ScrollArea::horizontal()
                    .id_salt(id.with("columns"))
                    .auto_shrink([false, true])
                    .show_revealing(ui, |ui| {
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = GAP;
                            for (index, column) in columns.iter().enumerate() {
                                let place = (column.direction, column.depth);
                                let focus_key = if pending == Some(place) {
                                    column.selected.clone().or_else(|| {
                                        column.items.first().map(|item| item.id.clone())
                                    })
                                } else {
                                    None
                                };
                                let out = draw_column(
                                    ui,
                                    id,
                                    column,
                                    &mut related,
                                    (focus_key, memory.height),
                                );
                                tallest = tallest.max(out.height);
                                if out.focused {
                                    focused_now = Some(place);
                                    let (left, right) = ui.input(|input| {
                                        let bare = input.modifiers.is_none();
                                        (
                                            bare && input.key_pressed(Key::ArrowLeft),
                                            bare && input.key_pressed(Key::ArrowRight),
                                        )
                                    });
                                    if left != right {
                                        arrow = Some((index, right));
                                    }
                                }
                                if let Some(key) = out.chosen
                                    && let Some(direction) = column.direction
                                {
                                    next_path = Some(choose_relation(
                                        path,
                                        direction,
                                        column.depth,
                                        Some(key),
                                    ));
                                }
                                if out.action.is_some() {
                                    action = out.action;
                                }
                            }
                        });
                    });
            },
        );
        // Arrow Left and Right move to the column before or after; at the ends focus stays
        // (RC-RELATION-COLUMNS-2.1).
        if let Some((index, forward)) = arrow {
            let target = if forward {
                index.checked_add(1)
            } else {
                index.checked_sub(1)
            };
            if let Some(column) = target.and_then(|target| columns.get(target)) {
                let place = (column.direction, column.depth);
                memory::store(ui.ctx(), id.with("focus-to"), place);
                ui.ctx().request_repaint();
            }
        }
        memory.focused = focused_now.or(pending);
        if (tallest - memory.height).abs() > 0.5 {
            memory.height = tallest;
            ui.ctx().request_repaint();
        }
        let label = self.label.clone();
        widget_info(&inner.response, &|| {
            WidgetInfo::labeled(Role::Group, true, &label)
        });
        memory::store(ui.ctx(), id, memory);
        let path_changed = match next_path {
            Some(next) if next != *path => {
                *path = next;
                true
            }
            _ => false,
        };
        RelationColumnsResponse {
            response: inner.response,
            path_changed,
            action,
        }
    }

    /// The trail of the chosen chain; activating a crumb keeps the choices up to it
    /// (RC-RELATION-COLUMNS-1.4).
    fn trail(&self, ui: &mut Ui, id: egui::Id, columns: &[RelationColumn]) -> Option<RelationPath> {
        let steps: Vec<(&RelationColumn, &RelationItem)> = columns
            .iter()
            .filter_map(|column| {
                let key = match column.direction {
                    None => Some(&column.source.id),
                    Some(_) => column.selected.as_ref(),
                }?;
                column
                    .items
                    .iter()
                    .find(|item| item.id == *key)
                    .map(|item| (column, item))
            })
            .collect();
        let crumbs = steps
            .iter()
            .enumerate()
            .map(|(index, (_, item))| Crumb::new(item.text.clone()).id(index.to_string()))
            .collect();
        let trail = Breadcrumb::new(crumbs)
            .label(format!("Relation path {}", self.label))
            .show(ui);
        let index: usize = trail.action?.parse().ok()?;
        if crate::focus::inside(ui, Some(trail.response.rect)) {
            // The crumb pressed is the last one now, which is no link: its focus goes to the start
            // item's column (RC-FOCUS-1.5).
            let start: ColumnPlace = (None, 0);
            memory::store(ui.ctx(), id.with("focus-to"), start);
        }
        let (column, _) = steps.get(index)?;
        let mut path = RelationPath::default();
        if let Some(direction) = column.direction {
            // Keep the choices on that side up to this crumb, and the other side's.
            let current = columns_path(columns);
            path = choose_relation(&current, direction, column.depth + 1, None);
        }
        Some(path)
    }
}

/// The path the columns show.
fn columns_path(columns: &[RelationColumn]) -> RelationPath {
    let mut path = RelationPath::default();
    for direction in [RelationDirection::Upstream, RelationDirection::Downstream] {
        let mut side: Vec<&RelationColumn> = columns
            .iter()
            .filter(|column| column.direction == Some(direction))
            .collect();
        side.order_by_key(|column| column.depth);
        *path.side_mut(direction) = side
            .iter()
            .filter_map(|column| column.selected.clone())
            .collect();
    }
    path
}

/// Where focus goes when the column holding it closed or has no items left: the deepest column with
/// items on its side, else the start item's (RC-RELATION-COLUMNS-2.1).
fn recovered_focus(memory: &WalkMemory, columns: &[RelationColumn]) -> Option<ColumnPlace> {
    let (direction, depth) = memory.focused?;
    let filled = || columns.iter().filter(|column| !column.items.is_empty());
    if filled().any(|column| column.direction == direction && column.depth == depth) {
        return None;
    }
    filled()
        .filter(|column| column.direction == direction)
        .max_by_key(|column| column.depth)
        .or_else(|| columns.iter().find(|column| column.direction.is_none()))
        .map(|column| (column.direction, column.depth))
}

/// What one column did this frame.
struct ColumnOutcome {
    focused: bool,
    /// The column's natural height.
    height: f32,
    chosen: Option<String>,
    action: Option<String>,
}

/// One column: a header with its title and count over a list of its items, each side item with
/// its count of further items (RC-RELATION-COLUMNS-1.1, RC-RELATION-COLUMNS-3.1).
fn draw_column(
    ui: &mut Ui,
    id: egui::Id,
    column: &RelationColumn,
    related: &mut impl FnMut(&RelationItem, RelationDirection) -> Vec<RelationItem>,
    (focus_key, stretch): (Option<String>, f32),
) -> ColumnOutcome {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let title = relation_column_title(column);
    let border = if column.direction.is_none() {
        theme.accent()
    } else {
        theme.border()
    };
    let corner = rusty_theme::radius(tokens.radius);
    let mut out = ColumnOutcome {
        focused: false,
        height: 0.0,
        chosen: None,
        action: None,
    };
    let frame = egui::Frame::new()
        .fill(theme.canvas())
        .corner_radius(corner);
    let members = crate::common::access::Members::of(ui);
    let shown = frame.show(ui, |ui| {
        // Each column stacks its parts, whatever the row it stands in.
        ui.with_layout(Layout::top_down(Align::Min), |ui| {
            ui.set_width(COLUMN_WIDTH - 2.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            // Header: the title (truncated) and the count, on the surface fill.
            let font = theme.font(tokens.font_size_sm, Weight::Strong);
            let count = column.items.len();
            let count_galley = galley(
                ui,
                crate::strings::grouped(count),
                theme.font(tokens.font_size_sm, Weight::Regular),
            );
            let job = egui::text::LayoutJob::simple_singleline(title.clone(), font, theme.text());
            let room = COLUMN_WIDTH - 2.0 * HEADER_PADDING.x - count_galley.size().x - GAP;
            let title_galley = one_line_job(ui, job, room);
            let height = title_galley.size().y.max(count_galley.size().y) + 2.0 * HEADER_PADDING.y;
            let (header, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
            let top = egui::CornerRadius {
                sw: 0,
                se: 0,
                ..corner
            };
            ui.painter().rect_filled(header, top, theme.surface());
            ui.painter().hline(
                header.x_range(),
                header.max.y - 0.5,
                Stroke::new(1.0, theme.border()),
            );
            let inner = header.shrink2(HEADER_PADDING);
            let title_at = egui::Align2::LEFT_CENTER
                .anchor_size(inner.left_center(), title_galley.size())
                .min;
            ui.painter().galley(title_at, title_galley, theme.text());
            let count_at = egui::Align2::RIGHT_CENTER
                .anchor_size(inner.right_center(), count_galley.size())
                .min;
            let count_rect = Rect::from_min_size(count_at, count_galley.size());
            ui.painter().galley(count_at, count_galley, theme.muted());
            let count_response = ui.interact(
                count_rect,
                id.with(("count", column.direction, column.depth)),
                Sense::hover(),
            );
            let count_text = if count == 1 {
                "1 item".to_owned()
            } else {
                format!("{count} items")
            };
            widget_info(&count_response, &|| {
                WidgetInfo::labeled(Role::Label, true, &count_text)
            });
            if column.items.is_empty() {
                let text = match column.direction {
                    Some(RelationDirection::Upstream) => "No upstream items",
                    _ => "No downstream items",
                };
                egui::Frame::new()
                    .inner_margin(EMPTY_PADDING)
                    .show(ui, |ui| {
                        let _ = EmptyState::new("")
                            .description(text)
                            .size(Size::Sm)
                            .show(ui, |_| {});
                    });
                return;
            }
            let entries: Vec<ListViewEntry> = column
                .items
                .iter()
                .map(|item| ListViewItem::new(item.id.as_str(), item.text.as_str()).into())
                .collect();
            let side = column.direction.is_some();
            let mut selection: BTreeSet<String> = column.selected.iter().cloned().collect();
            let mut view = ListView::new(id.with(("list", column.direction, column.depth)))
                .label(title.as_str())
                .selection_mode(if side {
                    SelectionMode::Single
                } else {
                    SelectionMode::None
                })
                .selection_behavior(SelectionBehavior::Replace)
                .disallow_empty_selection(true)
                .actions(side)
                .max_height(LIST_MAX_HEIGHT);
            if let Some(key) = focus_key {
                view = view.focus_row(key);
            }
            let list = if let Some(direction) = column.direction {
                // The count beside a row is asked for while the row is drawn, and only the rows
                // near the view are (RC-RELATION-COLUMNS-3.1).
                let view = view.windowed_two_lines(ui);
                view.show_with_meta(ui, &entries, &mut selection, &mut |row| {
                    let item = column.items.iter().find(|item| item.id == row.key());
                    let further = item.map_or(0, |item| related(item, direction).len());
                    (further.to_string(), related_count_text(further, direction))
                })
            } else {
                view.show(ui, &entries, &mut selection, |_, _| ())
            };
            out.focused = list.focused.is_some();
            if list.selection_changed {
                out.chosen = selection.into_iter().next();
            }
            out.action = list.action;
        });
    });
    out.height = shown.response.rect.height();
    let rect = shown
        .response
        .rect
        .with_max_y(shown.response.rect.min.y + out.height.max(stretch));
    ui.painter()
        .rect_stroke(rect, corner, Stroke::new(1.0, border), StrokeKind::Inside);
    let group = ui.interact(
        rect,
        id.with(("column", column.direction, column.depth)),
        Sense::hover(),
    );
    widget_info(&group, &|| WidgetInfo::labeled(Role::Group, true, &title));
    members.join(&group);
    out
}
