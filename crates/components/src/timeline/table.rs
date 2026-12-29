//! The timeline's table view: the same items as a [`Table`] (RC-TIMELINE-3).

use std::collections::{BTreeSet, HashMap};

use egui::{Id, Ui};
use rusty_theme::{Theme, Weight};

use super::{Timeline, TimelineItem, TimelineItemKind, TimelineResponse, TimelineRow};
use crate::common::memory;
use crate::common::sort::OrderOnce as _;
use crate::{
    CellValue, ColumnAlign, SelectionMode, Table, TableColumn, TableSlot, TableState, strings,
};

/// Every row with its place in reading order, groups and their rows alike, walked with a stack.
fn row_order(rows: &[TimelineRow]) -> HashMap<&str, (usize, &str)> {
    let mut order = HashMap::new();
    let mut stack: Vec<&TimelineRow> = rows.iter().rev().collect();
    while let Some(row) = stack.pop() {
        let at = order.len();
        order
            .entry(row.id.as_str())
            .or_insert((at, row.label.as_str()));
        stack.extend(row.children.iter().rev());
    }
    order
}

/// One item of the table, with its row's name.
struct Entry<'a> {
    item: &'a TimelineItem,
    row: &'a str,
}

/// The items the chart draws, in row order and then by first day (RC-TIMELINE-3.1).
fn entries<'a>(rows: &'a [TimelineRow], items: &'a [TimelineItem]) -> Vec<Entry<'a>> {
    let order = row_order(rows);
    let mut entries: Vec<(usize, Entry<'a>)> = items
        .iter()
        .filter_map(|item| {
            let (at, row) = order.get(item.row_id.as_str())?;
            Some((*at, Entry { item, row }))
        })
        .collect();
    entries.order_by_key(|(at, entry)| (*at, entry.item.start));
    entries.into_iter().map(|(_, entry)| entry).collect()
}

/// A bar's progress as a whole percentage, as the chart reads it (RC-TIMELINE-1.5).
pub(super) fn progress_text(item: &TimelineItem) -> Option<String> {
    item.shown_progress()
        .map(|share| format!("{:.0}%", share * 100.0))
}

/// The table view of `timeline`: Item, Row, Start, End and Progress, sharing its selection.
pub(super) fn show(timeline: Timeline<'_>, ui: &mut Ui, id: Id) -> TimelineResponse {
    let Timeline {
        label,
        rows,
        items,
        selection_mode,
        selection,
        ..
    } = timeline;
    let listed = entries(rows, items);
    let columns = vec![
        TableColumn::new(
            "item",
            strings::TIMELINE_ITEM_COLUMN,
            |entry: &Entry<'_>| entry.item.label.as_str().into(),
        )
        .row_header(true)
        .sortable(true),
        TableColumn::new("row", strings::TIMELINE_ROW_COLUMN, |entry: &Entry<'_>| {
            entry.row.into()
        })
        .sortable(true),
        TableColumn::new(
            "start",
            strings::TIMELINE_START_COLUMN,
            |entry: &Entry<'_>| CellValue::Date(entry.item.start),
        )
        .sortable(true)
        .custom(true),
        TableColumn::new(
            "end",
            strings::TIMELINE_END_COLUMN,
            |entry: &Entry<'_>| match entry.item.kind {
                TimelineItemKind::Bar => CellValue::Date(entry.item.days().1),
                TimelineItemKind::Milestone => CellValue::Empty,
            },
        )
        .sortable(true)
        .custom(true),
        TableColumn::new(
            "progress",
            strings::TIMELINE_PROGRESS_COLUMN,
            |entry: &Entry<'_>| progress_text(entry.item).map_or(CellValue::Empty, CellValue::Text),
        )
        .align(ColumnAlign::End),
    ];
    let state_id = id.with("table");
    let mut state: TableState = memory::load(ui.ctx(), state_id).unwrap_or_default();
    // The chart and the table share the selection, kept to current items (RC-TIMELINE-2.4).
    let known: BTreeSet<&str> = listed.iter().map(|entry| entry.item.id.as_str()).collect();
    if let Some(selection) = &selection {
        state.selected = selection
            .iter()
            .filter(|key| known.contains(key.as_str()))
            .cloned()
            .collect();
    }
    let mode = if selection.is_some() {
        selection_mode
    } else {
        SelectionMode::None
    };
    let theme = Theme::of(ui);
    let font = theme.font(theme.tokens.font_size_md, Weight::Regular);
    let shown = Table::new(label, &listed, &columns, |entry| entry.item.id.clone())
        .selection_mode(mode)
        .show_with(ui, &mut state, |ui, entry, slot| {
            let day = match slot {
                TableSlot::Cell("start") => Some(entry.item.start),
                TableSlot::Cell("end") if entry.item.kind == TimelineItemKind::Bar => {
                    Some(entry.item.days().1)
                }
                TableSlot::Cell(_)
                | TableSlot::Actions
                | TableSlot::Detail
                | TableSlot::Editor(_) => None,
            };
            if let Some(day) = day {
                ui.label(crate::common::rich(&theme, day.medium(), font.clone()));
            }
        });
    if let Some(selection) = selection
        && shown.selection_changed
    {
        selection.clone_from(&state.selected);
    }
    memory::store(ui.ctx(), state_id, state);
    TimelineResponse {
        response: shown.response,
        change: None,
        selection_changed: shown.selection_changed,
    }
}
