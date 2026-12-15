//! The text a condition reads as, in its chip and its remove button's name (`filter-format`).

use super::{FilterCondition, FilterField, FilterOperator, FilterValue, ValueKind, value_kind};
use crate::{Date, Decimal, strings};

/// A condition's field, operator and value, each as it reads (RC-FILTER-BAR-2.1).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FilterConditionText {
    /// The field's label.
    pub field: String,
    /// The operator's words.
    pub operator: String,
    /// The value, empty while the condition is incomplete.
    pub value: String,
}

impl FilterConditionText {
    /// The three parts joined by spaces, leaving out an empty one.
    #[must_use]
    pub fn joined(&self) -> String {
        [&self.field, &self.operator, &self.value]
            .into_iter()
            .filter(|part| !part.is_empty())
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// How `condition` on `field` reads: a one-sided range reads as its comparison, and an incomplete
/// condition reads only its field and operator.
#[must_use]
pub fn filter_condition_text(
    condition: &FilterCondition,
    field: &FilterField,
) -> FilterConditionText {
    let complete = condition.is_complete(field);
    let operator = if complete {
        shown_operator(condition)
    } else {
        condition.operator
    };
    FilterConditionText {
        field: field.label.clone(),
        operator: operator.words().to_owned(),
        value: if complete {
            value_text(condition, field)
        } else {
            String::new()
        },
    }
}

/// `between` with one end reads as at least or at most.
fn shown_operator(condition: &FilterCondition) -> FilterOperator {
    match (&condition.value, condition.operator) {
        (FilterValue::NumberRange(bounds), FilterOperator::Between) => {
            match (bounds.min, bounds.max) {
                (Some(_), None) => FilterOperator::AtLeast,
                (None, Some(_)) => FilterOperator::AtMost,
                _ => FilterOperator::Between,
            }
        }
        (_, operator) => operator,
    }
}

fn number(value: Decimal) -> String {
    value.to_string()
}

fn day(text: &str) -> String {
    Date::parse(text).map_or_else(|| text.to_owned(), Date::medium)
}

fn value_text(condition: &FilterCondition, field: &FilterField) -> String {
    match (value_kind(field.kind, condition.operator), &condition.value) {
        (ValueKind::Number, FilterValue::Number(value)) => number(*value),
        (ValueKind::NumberRange, FilterValue::NumberRange(bounds)) => {
            match (bounds.min, bounds.max) {
                (Some(min), Some(max)) => strings::filter_range(&number(min), &number(max)),
                (Some(bound), None) | (None, Some(bound)) => number(bound),
                (None, None) => String::new(),
            }
        }
        (ValueKind::Date, FilterValue::Date(text)) => day(text),
        (ValueKind::DateRange, FilterValue::DateRange(range)) => {
            strings::value_range(&day(&range.start), &day(&range.end))
        }
        (ValueKind::List, FilterValue::List(values)) => {
            let labels: Vec<&str> = values
                .iter()
                .map(|value| field.option_label(value))
                .collect();
            strings::item_list_or(&labels)
        }
        (ValueKind::Boolean, FilterValue::Boolean(value)) => if *value {
            strings::VALUE_TRUE
        } else {
            strings::VALUE_FALSE
        }
        .to_owned(),
        (ValueKind::Text, FilterValue::Text(text)) => text.clone(),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FilterFieldType, FilterOption, NumberBounds};

    #[test]
    fn a_one_sided_range_reads_as_its_comparison() {
        let field = FilterField::new("count", "Count", FilterFieldType::Number);
        let condition = FilterCondition {
            field: "count".to_owned(),
            operator: FilterOperator::Between,
            value: FilterValue::NumberRange(NumberBounds {
                min: Some(Decimal::from(2)),
                max: None,
            }),
        };
        assert_eq!(
            filter_condition_text(&condition, &field).joined(),
            "Count is at least 2"
        );
    }

    #[test]
    fn lists_read_their_labels_and_incomplete_conditions_no_value() {
        let field = FilterField::new("status", "Status", FilterFieldType::Choice).options([
            FilterOption::new("open", "Open"),
            FilterOption::new("doing", "In progress"),
        ]);
        let mut condition = FilterCondition::new(&field);
        assert_eq!(
            filter_condition_text(&condition, &field).joined(),
            "Status is any of"
        );
        condition.value = FilterValue::List(vec!["open".to_owned(), "doing".to_owned()]);
        assert_eq!(
            filter_condition_text(&condition, &field).joined(),
            "Status is any of Open or In progress"
        );
    }
}
