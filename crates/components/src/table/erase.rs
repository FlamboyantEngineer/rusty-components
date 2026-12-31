//! A table over rows of any type as the same table over row numbers, so that the pipeline and the
//! drawing (`draw`, `order`, `group`, `tree`) are compiled once and not again for every row type.

use crate::common::part::slice_part;
use std::ops::Range;

use egui::Ui;

use super::{
    Aggregate, FooterOf, GroupBy, ParseText, Table, TableColumn, TableResponse, TableSlot,
    TableState, Validate, draw, menu::TableMenu, tree::ChildRows,
};

/// The rows and the rows nested under them, breadth first as [`super::tree::Forest::build`] reads
/// them: a row's number is its place here.
struct Rows<'a, T> {
    all: Vec<&'a T>,
    /// Each number at its own place, so a run of rows is a slice of numbers.
    numbers: Vec<usize>,
    /// The numbers of each row's nested rows; empty without nesting.
    nested: Vec<Range<usize>>,
}

impl<'a, T> Rows<'a, T> {
    fn of(rows: &'a [T], child_rows: Option<&ChildRows<'a, T>>) -> Self {
        let mut all: Vec<&'a T> = rows.iter().collect();
        let mut nested = Vec::new();
        if let Some(child_rows) = child_rows {
            while let Some(row) = all.get(nested.len()) {
                let start = all.len();
                all.extend(child_rows(row));
                nested.push(start..all.len());
            }
        }
        Self {
            numbers: (0..all.len()).collect(),
            all,
            nested,
        }
    }

    /// What `read` says of the row numbered `at`.
    fn read<R: Default>(&self, at: usize, read: impl FnOnce(&T) -> R) -> R {
        self.all.get(at).map(|row| read(row)).unwrap_or_default()
    }

    /// `read` of a row, asked by the row's number.
    fn numbered<'c, R: Default>(
        &'c self,
        read: &'c impl Fn(&T) -> R,
    ) -> Box<dyn Fn(&usize) -> R + 'c> {
        Box::new(move |at| self.read(*at, read))
    }

    fn many(&self, numbers: &[&usize]) -> Vec<&'a T> {
        numbers
            .iter()
            .filter_map(|at| self.all.get(**at).copied())
            .collect()
    }

    fn column<'c>(&'c self, column: &'c TableColumn<'_, T>) -> TableColumn<'c, usize> {
        TableColumn {
            id: column.id.clone(),
            header: column.header.clone(),
            value: self.numbered(&column.value),
            align: column.align,
            width: column.width,
            min_width: column.min_width,
            max_width: column.max_width,
            sortable: column.sortable,
            resizable: column.resizable,
            row_header: column.row_header,
            wrap: column.wrap,
            custom: column.custom,
            hideable: column.hideable,
            reorderable: column.reorderable,
            pin: column.pin,
            filter: column.filter.clone(),
            editable: column.editable,
            custom_editor: column.custom_editor,
            parse: column.parse.as_ref().map(|parse| -> ParseText<'c, usize> {
                Box::new(|text, at| self.read(*at, |row| parse(text, row)))
            }),
            validate: column
                .validate
                .as_ref()
                .map(|validate| -> Validate<'c, usize> {
                    Box::new(|value, at| self.read(*at, |row| validate(value, row)))
                }),
            footer: column
                .footer
                .as_ref()
                .map(|footer| -> FooterOf<'c, usize> { Box::new(|rows| footer(&self.many(rows))) }),
            aggregate: column.aggregate.as_ref().map(|aggregate| match aggregate {
                Aggregate::Count => Aggregate::Count,
                Aggregate::Sum => Aggregate::Sum,
                Aggregate::Min => Aggregate::Min,
                Aggregate::Max => Aggregate::Max,
                Aggregate::Custom(custom) => {
                    Aggregate::Custom(Box::new(|rows| custom(&self.many(rows))))
                }
            }),
            // Only `format_table_csv` reads it, from the owner's own columns.
            export_text: None,
            display: column
                .display
                .as_ref()
                .map(|display| self.numbered(display)),
            strong: column.strong.as_ref().map(|strong| self.numbered(strong)),
        }
    }

    fn grouping<'c>(&'c self, grouping: GroupBy<'c, T>) -> GroupBy<'c, usize> {
        match grouping {
            GroupBy::Column(id) => GroupBy::Column(id),
            GroupBy::Computed { id, label, value } => GroupBy::Computed {
                id,
                label,
                value: Box::new(move |at| self.read(*at, &value)),
            },
        }
    }
}

/// Shows `table` through its rows' numbers.
pub(super) fn show<T>(
    table: Table<'_, T>,
    ui: &mut Ui,
    state: &mut TableState,
    cell: &mut dyn FnMut(&mut Ui, &T, TableSlot<'_>),
) -> TableResponse {
    let rows = Rows::of(table.rows, table.child_rows.as_ref());
    let rows = &rows;
    let columns: Vec<_> = table
        .columns
        .iter()
        .map(|column| rows.column(column))
        .collect();
    let numbered = Table {
        label: table.label,
        rows: slice_part(&rows.numbers, ..table.rows.len()),
        columns: &columns,
        key: rows.numbered(&table.key),
        size: table.size,
        wrap: table.wrap,
        selection_mode: table.selection_mode,
        selection_behavior: table.selection_behavior,
        disabled: table.disabled,
        disallow_empty: table.disallow_empty,
        actions: table.actions,
        row_controls: table.row_controls,
        actions_width: table.actions_width,
        multiple_sort: table.multiple_sort,
        owner_sorts: table.owner_sorts,
        owner_filters: table.owner_filters,
        filterable: table.filterable,
        filter_label: table.filter_label,
        loading: table.loading,
        load_more: table.load_more,
        loading_more: table.loading_more,
        group_by: table
            .group_by
            .into_iter()
            .map(|grouping| rows.grouping(grouping))
            .collect(),
        history: table.history,
        pinned_top: table.pinned_top,
        pinned_bottom: table.pinned_bottom,
        reveal: table.reveal,
        loading_message: table.loading_message,
        empty_text: table.empty_text,
        error: table.error,
        retry: table.retry,
        sticky_header: table.sticky_header,
        fill_height: table.fill_height,
        frameless: table.frameless,
        page_scroll: table.page_scroll,
        stick_to_bottom: table.stick_to_bottom,
        max_height: table.max_height,
        page_size: table.page_size,
        row_count: table.row_count,
        trailing: table.trailing,
        row_mark: table.row_mark.as_ref().map(|read| rows.numbered(read)),
        groups: table.groups,
        child_rows: table.child_rows.is_some().then(|| -> ChildRows<'_, usize> {
            Box::new(|at| {
                let nested = rows.nested.get(*at).cloned().unwrap_or_default();
                slice_part(&rows.numbers, nested)
            })
        }),
        has_detail: table.has_detail.as_ref().map(|read| rows.numbered(read)),
        tree_column: table.tree_column,
        reorder: table.reorder,
        can_move: table.can_move.as_ref().map(|read| rows.numbered(read)),
        revision: table.revision,
        live_footers: table.live_footers,
        now: table.now,
        menu: table.menu.map(|mut menu| -> TableMenu<'_, usize> {
            Box::new(move |rows_of_menu, at| {
                menu(rows_of_menu, at.and_then(|at| rows.all.get(*at).copied()));
            })
        }),
    };
    let cell: &mut dyn FnMut(&mut Ui, &usize, TableSlot<'_>) = &mut |ui, at, slot| {
        if let Some(row) = rows.all.get(*at) {
            cell(ui, row, slot);
        }
    };
    draw::show(numbered, ui, state, cell)
}
