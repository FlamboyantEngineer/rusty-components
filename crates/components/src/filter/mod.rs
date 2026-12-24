//! The filter model shared by the filter bar and the condition builder: fields, operators and
//! values (`specs/FILTER-BAR.md`, after ui-components' `filter-model`), the text a condition reads
//! as, the editor's controls and matching records.

pub(crate) mod editor;
mod format;
mod matching;

use crate::{Date, DateRange, Decimal};

pub use format::{FilterConditionText, filter_condition_text};
pub(crate) use matching::{ConditionTest, system_zone};
pub use matching::{FilterMatcher, FilterRecordValue, matches_filter_condition};

/// The kind of value a field holds, which sets its operators and its value control.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FilterFieldType {
    /// Free text.
    Text,
    /// A number.
    Number,
    /// A `YYYY-MM-DD` day.
    Date,
    /// One or more of the field's options.
    Choice,
    /// One or more people among the field's options.
    Person,
    /// True or false.
    Boolean,
}

/// How a condition compares (`FilterOperator`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FilterOperator {
    /// Text holds the value.
    Contains,
    /// Text does not hold the value.
    NotContains,
    /// Equal to the value.
    Equals,
    /// Not equal to the value.
    NotEquals,
    /// Text starts with the value.
    StartsWith,
    /// Below the value.
    LessThan,
    /// At or below the value.
    AtMost,
    /// Above the value.
    GreaterThan,
    /// At or above the value.
    AtLeast,
    /// A day before the value.
    Before,
    /// A day after the value.
    After,
    /// Within an inclusive range.
    Between,
    /// One of the listed values.
    AnyOf,
    /// None of the listed values.
    NoneOf,
    /// No value.
    Empty,
    /// Any value.
    NotEmpty,
}

impl FilterOperator {
    /// How the operator reads (`filterOperator`): "contains", "is not", "is between".
    #[must_use]
    pub fn words(self) -> &'static str {
        match self {
            Self::Contains => "contains",
            Self::NotContains => "does not contain",
            Self::StartsWith => "starts with",
            Self::Equals => "is",
            Self::NotEquals => "is not",
            Self::LessThan => "is less than",
            Self::AtMost => "is at most",
            Self::GreaterThan => "is greater than",
            Self::AtLeast => "is at least",
            Self::Before => "is before",
            Self::After => "is after",
            Self::Between => "is between",
            Self::AnyOf => "is any of",
            Self::NoneOf => "is none of",
            Self::Empty => "is empty",
            Self::NotEmpty => "is not empty",
        }
    }

    /// A negated operator fails a list when one of its entries matches.
    pub(crate) fn negated(self) -> bool {
        matches!(self, Self::NotContains | Self::NotEquals | Self::NoneOf)
    }
}

/// One value a choice or person field offers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilterOption {
    /// The stored value.
    pub value: String,
    /// The visible text, also the person's name.
    pub label: String,
    /// A secondary line, such as a person's role.
    pub description: Option<String>,
}

impl FilterOption {
    /// An option storing `value`, read as `label`.
    #[must_use]
    pub fn new(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            description: None,
        }
    }

    /// A secondary line.
    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }
}

/// A field records can be filtered by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilterField {
    /// Identifies the field in conditions.
    pub id: String,
    /// The field's name.
    pub label: String,
    /// The kind of value it holds.
    pub kind: FilterFieldType,
    /// The operators offered, in order; every operator of the kind when `None`.
    pub operators: Option<Vec<FilterOperator>>,
    /// The values a choice or person field offers.
    pub options: Vec<FilterOption>,
}

impl FilterField {
    /// A field `id` named `label`, holding values of `kind`.
    #[must_use]
    pub fn new(id: impl Into<String>, label: impl Into<String>, kind: FilterFieldType) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            kind,
            operators: None,
            options: Vec::new(),
        }
    }

    /// The operators offered, in order.
    #[must_use]
    pub fn operators(mut self, operators: impl IntoIterator<Item = FilterOperator>) -> Self {
        self.operators = Some(operators.into_iter().collect());
        self
    }

    /// The values a choice or person field offers.
    #[must_use]
    pub fn options(mut self, options: impl IntoIterator<Item = FilterOption>) -> Self {
        self.options = options.into_iter().collect();
        self
    }

    /// The operators the field offers, in order (`getFilterOperators`, RC-FILTER-BAR-1.1).
    #[must_use]
    pub fn offered_operators(&self) -> &[FilterOperator] {
        use FilterOperator as O;
        if let Some(operators) = &self.operators {
            return operators;
        }
        match self.kind {
            FilterFieldType::Text => &[
                O::Contains,
                O::NotContains,
                O::Equals,
                O::NotEquals,
                O::StartsWith,
                O::Empty,
                O::NotEmpty,
            ],
            FilterFieldType::Number => &[
                O::Equals,
                O::NotEquals,
                O::LessThan,
                O::AtMost,
                O::GreaterThan,
                O::AtLeast,
                O::Between,
                O::Empty,
                O::NotEmpty,
            ],
            FilterFieldType::Date => &[
                O::Equals,
                O::Before,
                O::After,
                O::Between,
                O::Empty,
                O::NotEmpty,
            ],
            FilterFieldType::Choice | FilterFieldType::Person => {
                &[O::AnyOf, O::NoneOf, O::Empty, O::NotEmpty]
            }
            FilterFieldType::Boolean => &[O::Equals],
        }
    }

    /// An option's label, or the value itself when the field does not offer it.
    pub(crate) fn option_label<'a>(&'a self, value: &'a str) -> &'a str {
        self.options
            .iter()
            .find(|option| option.value == value)
            .map_or(value, |option| option.label.as_str())
    }
}

/// A range of numbers; either end may be open (`NumberBounds`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub struct NumberBounds {
    /// The lowest value kept.
    pub min: Option<Decimal>,
    /// The highest value kept.
    pub max: Option<Decimal>,
}

/// A condition's value: text, a number, a `YYYY-MM-DD` date, a boolean, a list of option values, a
/// range of numbers or dates, or `Null` for an operator that takes none (`FilterValue`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum FilterValue {
    /// No value.
    #[default]
    Null,
    /// Text.
    Text(String),
    /// A number.
    Number(Decimal),
    /// A range of numbers.
    NumberRange(NumberBounds),
    /// A `YYYY-MM-DD` day (or text that is not one yet).
    Date(String),
    /// A range of days.
    DateRange(DateRange),
    /// Option values.
    List(Vec<String>),
    /// True or false.
    Boolean(bool),
}

/// One condition on one field, as plain data.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FilterCondition {
    /// The field's id.
    pub field: String,
    /// How it compares.
    pub operator: FilterOperator,
    /// What it compares with.
    pub value: FilterValue,
}

/// The shape of value an operator takes on a field type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ValueKind {
    None,
    Text,
    Number,
    NumberRange,
    Date,
    DateRange,
    List,
    Boolean,
}

/// The shape of value `operator` takes on a field of `kind` (`getFilterValueKind`).
pub(crate) fn value_kind(kind: FilterFieldType, operator: FilterOperator) -> ValueKind {
    use FilterFieldType as T;
    if matches!(operator, FilterOperator::Empty | FilterOperator::NotEmpty) {
        return ValueKind::None;
    }
    let between = operator == FilterOperator::Between;
    match kind {
        T::Choice | T::Person => ValueKind::List,
        T::Boolean => ValueKind::Boolean,
        T::Number if between => ValueKind::NumberRange,
        T::Number => ValueKind::Number,
        T::Date if between => ValueKind::DateRange,
        T::Date => ValueKind::Date,
        T::Text => ValueKind::Text,
    }
}

/// A fresh empty value of a kind.
fn empty_value(kind: ValueKind) -> FilterValue {
    match kind {
        ValueKind::Text => FilterValue::Text(String::new()),
        ValueKind::NumberRange => FilterValue::NumberRange(NumberBounds::default()),
        ValueKind::List => FilterValue::List(Vec::new()),
        ValueKind::Boolean => FilterValue::Boolean(true),
        ValueKind::None | ValueKind::Number | ValueKind::Date | ValueKind::DateRange => {
            FilterValue::Null
        }
    }
}

impl FilterCondition {
    /// A new condition on `field`: its first operator and that operator's empty value
    /// (`createFilterCondition`, RC-FILTER-BAR-1.2).
    #[must_use]
    pub fn new(field: &FilterField) -> Self {
        let operator = field
            .offered_operators()
            .first()
            .copied()
            .unwrap_or(FilterOperator::Equals);
        Self {
            field: field.id.clone(),
            operator,
            value: empty_value(value_kind(field.kind, operator)),
        }
    }

    /// The condition with another operator, keeping its value when the new operator takes the
    /// same shape and emptying it otherwise (`changeFilterOperator`).
    #[must_use]
    pub fn with_operator(&self, field: &FilterField, operator: FilterOperator) -> Self {
        let kind = value_kind(field.kind, operator);
        let same = kind == value_kind(field.kind, self.operator);
        Self {
            field: self.field.clone(),
            operator,
            value: if same {
                self.value.clone()
            } else {
                empty_value(kind)
            },
        }
    }

    /// Whether the condition holds every value its operator needs, so it filters
    /// (`isFilterConditionComplete`, RC-FILTER-BAR-1.2).
    #[must_use]
    pub fn is_complete(&self, field: &FilterField) -> bool {
        if !field.offered_operators().contains(&self.operator) {
            return false;
        }
        match (value_kind(field.kind, self.operator), &self.value) {
            (ValueKind::None, _)
            | (ValueKind::Number, FilterValue::Number(_))
            | (ValueKind::Boolean, FilterValue::Boolean(_)) => true,
            (ValueKind::Text, FilterValue::Text(text)) => !text.trim().is_empty(),
            (ValueKind::NumberRange, FilterValue::NumberRange(bounds)) => match bounds {
                NumberBounds {
                    min: Some(min),
                    max: Some(max),
                } => min <= max,
                NumberBounds { min, max } => min.is_some() || max.is_some(),
            },
            (ValueKind::Date, FilterValue::Date(day)) => is_day(day),
            (ValueKind::DateRange, FilterValue::DateRange(range)) => {
                is_day(&range.start) && is_day(&range.end) && range.start <= range.end
            }
            (ValueKind::List, FilterValue::List(values)) => !values.is_empty(),
            _ => false,
        }
    }

    /// The value in the shape its operator takes on `field`, for an editor to show: a value of
    /// another shape reads as that shape's empty value (`readFilterValue`). `None` stands for an
    /// unanswered boolean.
    pub(crate) fn shown_value(&self, field: &FilterField) -> FilterValue {
        let kind = value_kind(field.kind, self.operator);
        match (kind, &self.value) {
            (ValueKind::Text, FilterValue::Text(_))
            | (ValueKind::Number, FilterValue::Number(_))
            | (ValueKind::NumberRange, FilterValue::NumberRange(_))
            | (ValueKind::Date, FilterValue::Date(_))
            | (ValueKind::DateRange, FilterValue::DateRange(_))
            | (ValueKind::List, FilterValue::List(_))
            | (ValueKind::Boolean, FilterValue::Boolean(_)) => self.value.clone(),
            (
                ValueKind::Boolean
                | ValueKind::Number
                | ValueKind::Date
                | ValueKind::DateRange
                | ValueKind::None,
                _,
            ) => FilterValue::Null,
            (kind, _) => empty_value(kind),
        }
    }
}

/// A real `YYYY-MM-DD` day, not any other text.
pub(crate) fn is_day(text: &str) -> bool {
    text.len() == 10 && Date::parse(text).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number() -> FilterField {
        FilterField::new("count", "Count", FilterFieldType::Number)
    }

    fn read(field: &FilterField) -> Vec<&'static str> {
        field
            .offered_operators()
            .iter()
            .map(|operator| operator.words())
            .collect()
    }

    // RC-FILTER-BAR-1.1: each kind offers its operators in ui-components' order, or the field's
    // own, and they read as words.
    #[test]
    fn each_kind_offers_its_operators() {
        let of = |kind| FilterField::new("f", "F", kind);
        assert_eq!(
            read(&of(FilterFieldType::Text)),
            [
                "contains",
                "does not contain",
                "is",
                "is not",
                "starts with",
                "is empty",
                "is not empty"
            ]
        );
        assert_eq!(
            read(&number()),
            [
                "is",
                "is not",
                "is less than",
                "is at most",
                "is greater than",
                "is at least",
                "is between",
                "is empty",
                "is not empty"
            ]
        );
        assert_eq!(
            read(&of(FilterFieldType::Date)),
            [
                "is",
                "is before",
                "is after",
                "is between",
                "is empty",
                "is not empty"
            ]
        );
        assert_eq!(
            read(&of(FilterFieldType::Choice)),
            ["is any of", "is none of", "is empty", "is not empty"]
        );
        assert_eq!(
            read(&of(FilterFieldType::Person)),
            read(&of(FilterFieldType::Choice))
        );
        assert_eq!(read(&of(FilterFieldType::Boolean)), ["is"]);
        assert_eq!(
            number()
                .operators([FilterOperator::Between])
                .offered_operators(),
            [FilterOperator::Between]
        );
    }

    // RC-FILTER-BAR-1.2: a new condition takes the first operator and its empty value; a boolean
    // starts true.
    #[test]
    fn a_new_condition_takes_the_first_operator_and_its_empty_value() {
        let condition = FilterCondition::new(&number());
        assert_eq!(condition.operator, FilterOperator::Equals);
        assert_eq!(condition.value, FilterValue::Null);
        let flag = FilterField::new("flag", "Flag", FilterFieldType::Boolean);
        assert_eq!(
            FilterCondition::new(&flag).value,
            FilterValue::Boolean(true)
        );
    }

    // RC-FILTER-BAR-1.2: another operator keeps a value of its shape, else empties it.
    #[test]
    fn changing_the_operator_keeps_a_value_of_the_same_shape() {
        let field = number();
        let condition = FilterCondition {
            value: FilterValue::Number(Decimal::from(3)),
            ..FilterCondition::new(&field)
        };
        let kept = condition.with_operator(&field, FilterOperator::AtLeast);
        assert_eq!(kept.value, FilterValue::Number(Decimal::from(3)));
        let range = condition.with_operator(&field, FilterOperator::Between);
        assert_eq!(
            range.value,
            FilterValue::NumberRange(NumberBounds::default())
        );
    }

    // RC-FILTER-BAR-1.2: completeness needs every part of the value: a range in order, a real
    // day; a value of another shape is incomplete and shows as that shape's empty value.
    #[test]
    fn completeness_follows_the_value_shape() {
        let field = number();
        let mut condition =
            FilterCondition::new(&field).with_operator(&field, FilterOperator::Between);
        assert!(!condition.is_complete(&field));
        condition.value = FilterValue::NumberRange(NumberBounds {
            min: Some(Decimal::from(5)),
            max: Some(Decimal::from(2)),
        });
        assert!(!condition.is_complete(&field));
        condition.value = FilterValue::NumberRange(NumberBounds {
            min: Some(Decimal::from(2)),
            max: None,
        });
        assert!(condition.is_complete(&field));
        let date = FilterField::new("due", "Due", FilterFieldType::Date);
        let mut due = FilterCondition::new(&date);
        due.value = FilterValue::Date("next week".to_owned());
        assert!(!due.is_complete(&date));
        due.value = FilterValue::Date("2024-02-29".to_owned());
        assert!(due.is_complete(&date));
        due.value = FilterValue::List(Vec::new());
        assert!(!due.is_complete(&date));
        assert_eq!(due.shown_value(&date), FilterValue::Null);
    }
}
