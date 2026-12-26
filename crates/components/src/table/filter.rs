//! Column filters: the filter a column offers, the values the reader sets, how a value matches a
//! cell, and the fields that edit one (RC-TABLE-2.7 to RC-TABLE-2.9).

use std::collections::{BTreeMap, HashSet};

use egui::Ui;
use rusty_theme::Size;

use super::rows::{CellValue, SortKey, compare_keys, sort_key};
use crate::common::sort::OrderOnce as _;
use crate::{
    Button, Date, DateRange, DateTimeField, FacetList, FacetOption, MatchOptions, NumberBounds,
    NumberField, TextField, Variant, normalize_match_text, strings,
};

/// The filter a column offers in its header (`filter` on a column, RC-TABLE-2.8).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ColumnFilter {
    /// Keeps cells whose text contains the typed text.
    Text,
    /// Keeps number cells within a range.
    Number,
    /// Keeps date cells within a range of days.
    Date,
    /// Keeps cells holding one of the ticked values: these options, or the column's distinct
    /// values when empty.
    Set(Vec<String>),
}

/// A column filter's value (`TableColumnFilterValue`).
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub enum ColumnFilterValue {
    /// The text a cell contains.
    Text(String),
    /// The bounds a number lies within; either may be open.
    Number(NumberBounds),
    /// The days a date lies on or between (`YYYY-MM-DD`).
    Date(DateRange),
    /// The values a cell may hold.
    Set(Vec<String>),
}

impl ColumnFilterValue {
    /// Whether it filters nothing: empty text, an empty set, a range with no bound.
    pub fn is_empty(&self) -> bool {
        match self {
            Self::Text(text) => text.trim().is_empty(),
            Self::Number(bounds) => bounds.min.is_none() && bounds.max.is_none(),
            Self::Date(range) => range.start.is_empty() && range.end.is_empty(),
            Self::Set(values) => values.is_empty(),
        }
    }
}

/// The text a `set` filter compares and lists for a cell: text, a number as the table shows it,
/// a date as its `YYYY-MM-DD` day, a boolean as `true` or `false`; nothing for an empty cell.
pub fn filter_set_text(value: &CellValue) -> Option<String> {
    (!value.is_empty()).then(|| value.plain())
}

/// The day of a date cell, or the `YYYY-MM-DD` day that text starts with, after any space, in years
/// 1 to 9999.
fn cell_day(value: &CellValue) -> Option<Date> {
    match value {
        CellValue::Date(date) => (1..=9999).contains(&date.ymd().0).then_some(*date),
        CellValue::Text(text) => Date::real(text.trim().get(..10)?),
        CellValue::Empty | CellValue::Number(_) | CellValue::Bool(_) => None,
    }
}

/// Whether `value` passes a column filter (RC-TABLE-2.9): text contains the filter's text
/// ignoring case and accents; a number lies within the bounds; a date lies on or between the
/// days; a value is one of the set's. An empty filter keeps every cell.
pub fn column_filter_matches(value: &CellValue, filter: &ColumnFilterValue) -> bool {
    if filter.is_empty() {
        return true;
    }
    match filter {
        ColumnFilterValue::Text(text) => {
            let options = MatchOptions {
                match_words: false,
                ignore_accents: true,
            };
            value.text().is_some_and(|cell| {
                normalize_match_text(&cell, options)
                    .contains(&normalize_match_text(text.trim(), options))
            })
        }
        ColumnFilterValue::Number(bounds) => {
            let CellValue::Number(number) = value else {
                return false;
            };
            number.is_finite()
                && bounds.min.is_none_or(|min| *number >= min.to_f64())
                && bounds.max.is_none_or(|max| *number <= max.to_f64())
        }
        ColumnFilterValue::Date(range) => cell_day(value).is_some_and(|day| {
            let from = |start: Date| day >= start;
            let to = |end: Date| day <= end;
            (range.start.is_empty() || Date::real(&range.start).is_some_and(from))
                && (range.end.is_empty() || Date::real(&range.end).is_some_and(to))
        }),
        ColumnFilterValue::Set(values) => {
            filter_set_text(value).is_some_and(|text| values.contains(&text))
        }
    }
}

/// Drops the filters that filter nothing, so the map holds only filtering values.
pub(super) fn prune(filters: &mut BTreeMap<String, ColumnFilterValue>) {
    filters.retain(|_, value| !value.is_empty());
}

/// A `set` filter's options: the given ones, else the distinct values of `values` in the
/// table's order (RC-TABLE-2.8).
pub(super) fn set_options(
    given: &[String],
    values: impl Iterator<Item = CellValue>,
) -> Vec<String> {
    if !given.is_empty() {
        return given.to_vec();
    }
    let mut options: Vec<(SortKey, String)> = values
        .filter_map(|value| Some((sort_key(&value), filter_set_text(&value)?)))
        .collect();
    options.order_by(|(left, _), (right, _)| compare_keys(left, right));
    let mut listed = HashSet::new();
    options
        .into_iter()
        .map(|(_, text)| text)
        .filter(|text| listed.insert(text.clone()))
        .collect()
}

/// The width of the filter dialog's fields: `.ui-table__column-filter-dialog { min-width: 240px }`
/// less the dialog's padding.
pub(super) const FIELD_WIDTH: f32 = 216.0;

/// How many values a `set` filter lists before "Show more"; above it the list has a search too.
const SET_LIMIT: usize = 10;

/// The field of the filter's type, then the Clear filter button; edits land in `value` at once.
/// `opened` while the dialog opens. Says whether the value changed.
pub(super) fn filter_fields(
    ui: &mut Ui,
    header: &str,
    filter: &ColumnFilter,
    options: &[FacetOption],
    (now, opened): (Option<f64>, bool),
    value: &mut Option<ColumnFilterValue>,
) -> bool {
    let before = value.clone();
    match filter {
        ColumnFilter::Text => {
            let mut text = match value {
                Some(ColumnFilterValue::Text(text)) => text.clone(),
                _ => String::new(),
            };
            let shown = text.clone();
            let _ = TextField::new(strings::CONTAINS, &mut text)
                .width(FIELD_WIDTH)
                .id_salt("text")
                .show(ui);
            if text != shown {
                *value = Some(ColumnFilterValue::Text(text));
            }
        }
        ColumnFilter::Number => {
            let mut bounds = match value {
                Some(ColumnFilterValue::Number(bounds)) => *bounds,
                _ => NumberBounds::default(),
            };
            let shown = bounds;
            let _ = NumberField::new(strings::RANGE_FROM, &mut bounds.min)
                .id_salt("min")
                .width(FIELD_WIDTH)
                .show(ui);
            let _ = NumberField::new(strings::RANGE_TO, &mut bounds.max)
                .id_salt("max")
                .width(FIELD_WIDTH)
                .show(ui);
            if bounds != shown {
                *value = Some(ColumnFilterValue::Number(bounds));
            }
        }
        ColumnFilter::Date => {
            let mut range = match value {
                Some(ColumnFilterValue::Date(range)) => Some(range.clone()),
                _ => None,
            };
            let shown = range.clone();
            let mut days = DateTimeField::date_range(header, &mut range)
                .id_salt("days")
                .width(FIELD_WIDTH);
            if let Some(now) = now {
                days = days.now(now);
            }
            let _ = days.show(ui);
            if range != shown {
                *value = range.map(ColumnFilterValue::Date);
            }
        }
        ColumnFilter::Set(_) => {
            let mut ticked = match value {
                Some(ColumnFilterValue::Set(values)) => values.clone(),
                _ => Vec::new(),
            };
            let shown = ticked.clone();
            ui.scope(|ui| {
                ui.set_max_width(FIELD_WIDTH);
                let _ = FacetList::new("values", header, options)
                    .limit(SET_LIMIT)
                    .selected_first(options.len() > SET_LIMIT)
                    .starts_over(opened)
                    .show(ui, &mut ticked);
            });
            if ticked != shown {
                *value = Some(ColumnFilterValue::Set(ticked));
            }
        }
    }
    // `actions`: a ghost Clear filter button.
    if ui
        .add(
            Button::new(strings::CLEAR_FILTER)
                .variant(Variant::Ghost)
                .size(Size::Sm),
        )
        .clicked()
    {
        *value = None;
    }
    if value.as_ref().is_some_and(ColumnFilterValue::is_empty) {
        *value = None;
    }
    *value != before
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Decimal;

    #[test]
    fn values_match_by_type() {
        let text = ColumnFilterValue::Text("cafe".into());
        assert!(column_filter_matches(
            &CellValue::Text("Grand Café".into()),
            &text
        ));
        assert!(!column_filter_matches(
            &CellValue::Text("Tea".into()),
            &text
        ));

        let bounds = ColumnFilterValue::Number(NumberBounds {
            min: Some(Decimal::from(10)),
            max: None,
        });
        assert!(column_filter_matches(&CellValue::Number(10.0), &bounds));
        assert!(!column_filter_matches(&CellValue::Number(9.5), &bounds));
        assert!(!column_filter_matches(
            &CellValue::Text("12".into()),
            &bounds
        ));

        let days = ColumnFilterValue::Date(DateRange::new("2024-03-01", "2024-03-31"));
        let day = |y, m, d| CellValue::Date(Date::new(y, m, d).unwrap());
        assert!(column_filter_matches(&day(2024, 3, 31), &days));
        assert!(!column_filter_matches(&day(2024, 4, 1), &days));
        // Text starts with its day after any space, as in the filter bar.
        for text in [
            "2024-03-05",
            " 2024-03-05",
            "2024-03-05 ",
            " 2024-03-05T10:00",
        ] {
            let cell = CellValue::Text(text.into());
            assert!(column_filter_matches(&cell, &days), "{text:?}");
        }
        assert!(!column_filter_matches(
            &CellValue::Text(" 2024-02-31".into()),
            &days
        ));
        assert!(column_filter_matches(
            &CellValue::Text("2024-03-05T10:00".into()),
            &days
        ));

        let set = ColumnFilterValue::Set(vec!["Red".into(), "true".into()]);
        assert!(column_filter_matches(&CellValue::Text("Red".into()), &set));
        assert!(column_filter_matches(&CellValue::Bool(true), &set));
        assert!(!column_filter_matches(&CellValue::Empty, &set));
    }

    #[test]
    fn empty_filters_keep_everything_and_are_pruned() {
        let mut filters = BTreeMap::new();
        filters.insert("a".to_owned(), ColumnFilterValue::Text("  ".into()));
        filters.insert("b".to_owned(), ColumnFilterValue::Set(Vec::new()));
        filters.insert("c".to_owned(), ColumnFilterValue::Text("x".into()));
        assert!(column_filter_matches(
            &CellValue::Empty,
            &ColumnFilterValue::Number(NumberBounds::default())
        ));
        prune(&mut filters);
        assert_eq!(filters.keys().collect::<Vec<_>>(), vec!["c"]);
    }

    #[test]
    fn set_options_list_distinct_values_in_order() {
        let values = ["b", "a", "b", "C"]
            .into_iter()
            .map(|text| CellValue::Text(text.into()))
            .chain([CellValue::Empty]);
        assert_eq!(set_options(&[], values), vec!["a", "b", "C"]);
        assert_eq!(
            set_options(&["x".to_owned()], std::iter::empty()),
            vec!["x"]
        );
    }
}
