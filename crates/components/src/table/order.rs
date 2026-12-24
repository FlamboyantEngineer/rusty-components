//! The order a table presents its rows in: pinned rows set apart, the rest searched, kept by
//! the column filters and sorted (RC-TABLE-2.2, 2.5, 2.8, 9.3, 18.2). With an owner revision
//! ([`Table::revision`]) the order is kept between passes and worked out again only when the
//! revision, the rows' count or what orders them changes.

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use super::{
    ColumnFilterValue, SortDescriptor, Table, TableColumn, TableState,
    filter::column_filter_matches, rows::sort_order, tree::Forest,
};
use crate::{MatchOptions, TextMatchQuery};

/// Everything the order depends on besides the rows themselves.
#[derive(Clone, Debug, PartialEq)]
struct OrderKey {
    revision: u64,
    rows: usize,
    columns: Vec<String>,
    query: Option<String>,
    filters: Option<BTreeMap<String, ColumnFilterValue>>,
    sort: Option<Vec<SortDescriptor>>,
    pinned: (Vec<String>, Vec<String>),
}

/// A kept order: the forest's sibling lists and the pinned rows, by row index.
#[derive(Debug)]
pub(super) struct OrderCache {
    key: OrderKey,
    roots: Vec<usize>,
    children: Vec<Vec<usize>>,
    pinned: (Vec<usize>, Vec<usize>),
}

fn order_key<T>(table: &Table<'_, T>, state: &TableState, revision: u64) -> OrderKey {
    OrderKey {
        revision,
        rows: table.rows.len(),
        columns: table
            .columns
            .iter()
            .map(|column| column.id.clone())
            .collect(),
        query: (table.filterable && !table.owner_filters).then(|| state.query.clone()),
        filters: (!table.owner_filters).then(|| state.filters.clone()),
        sort: (!table.owner_sorts).then(|| state.sort.clone()),
        pinned: (table.pinned_top.clone(), table.pinned_bottom.clone()),
    }
}

/// Orders `forest` as the table presents it and returns the pinned top-level rows at each
/// edge, reusing the order `cache` keeps while the owner's revision says nothing changed.
pub(super) fn order_rows<'a, T>(
    table: &Table<'a, T>,
    state: &TableState,
    forest: &mut Forest<'a, T>,
    cache: &mut Option<Arc<OrderCache>>,
) -> (Vec<usize>, Vec<usize>) {
    let key = table
        .revision
        .map(|revision| order_key(table, state, revision));
    if let (Some(key), Some(kept)) = (&key, cache.as_deref())
        && kept.key == *key
        && kept.children.len() == forest.children.len()
    {
        forest.roots.clone_from(&kept.roots);
        forest.children.clone_from(&kept.children);
        return kept.pinned.clone();
    }
    let pinned = order_afresh(table, state, forest);
    *cache = key.map(|key| {
        Arc::new(OrderCache {
            key,
            roots: forest.roots.clone(),
            children: forest.children.clone(),
            pinned: pinned.clone(),
        })
    });
    pinned
}

fn order_afresh<'a, T>(
    table: &Table<'a, T>,
    state: &TableState,
    forest: &mut Forest<'a, T>,
) -> (Vec<usize>, Vec<usize>) {
    // Pinned rows stand outside filtering, sorting, paging and grouping (RC-TABLE-18.2).
    let (pinned_top, pinned_bottom) = pinned_roots(table, forest);
    forest
        .roots
        .retain(|at| !pinned_top.contains(at) && !pinned_bottom.contains(at));
    if table.filterable && !table.owner_filters {
        let query = TextMatchQuery::with_options(
            &state.query,
            MatchOptions {
                match_words: false,
                ignore_accents: true,
            },
        );
        if !query.terms().is_empty() {
            forest.retain(|row| {
                let parts: Vec<String> = table
                    .columns
                    .iter()
                    .filter_map(|column| column.text_of(row))
                    .collect();
                let text = if parts.is_empty() {
                    (table.key)(row)
                } else {
                    parts.join(" ")
                };
                query.matches(&text)
            });
        }
    }
    if !table.owner_filters && !state.filters.is_empty() {
        // Column filters apply while their column is in the table (RC-TABLE-2.8).
        let filters: Vec<(&TableColumn<'_, T>, &_)> = state
            .filters
            .iter()
            .filter_map(|(id, value)| {
                let column = table.columns.iter().find(|column| &column.id == id)?;
                column.filter.is_some().then_some((column, value))
            })
            .collect();
        forest.retain(|row| {
            filters
                .iter()
                .all(|(column, value)| column_filter_matches(&(column.value)(row), value))
        });
    }
    if !table.owner_sorts && !state.sort.is_empty() {
        forest.sort(|siblings| {
            sort_order(siblings.len(), &state.sort, |at, column| {
                let column = table.columns.iter().find(|known| known.id == column)?;
                Some((column.value)(siblings.get(at)?))
            })
        });
    }
    (pinned_top, pinned_bottom)
}

/// The top-level rows `pinned_rows` names at each edge, in each list's order, once each: a row
/// named at both edges stays at the top, and an id naming no top-level row is skipped
/// (RC-TABLE-18.1).
fn pinned_roots<T>(table: &Table<'_, T>, forest: &Forest<'_, T>) -> (Vec<usize>, Vec<usize>) {
    if table.pinned_top.is_empty() && table.pinned_bottom.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let mut by_key: BTreeMap<String, usize> = BTreeMap::new();
    for &at in forest.roots.iter().rev() {
        if let Some(row) = forest.row(at) {
            by_key.insert((table.key)(row), at);
        }
    }
    let mut taken = BTreeSet::new();
    let mut pick = |keys: &[String]| -> Vec<usize> {
        keys.iter()
            .filter_map(|key| by_key.get(key).copied())
            .filter(|at| taken.insert(*at))
            .collect()
    };
    let top = pick(&table.pinned_top);
    let bottom = pick(&table.pinned_bottom);
    (top, bottom)
}
