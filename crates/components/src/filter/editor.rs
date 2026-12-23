//! A condition's operator select and value control, shared by the filter bar's editor and the
//! condition builder's rules (`FilterConditionFields`, RC-FILTER-BAR-2.2).

use egui::{Id, Ui};

use super::{
    FilterCondition, FilterField, FilterFieldType, FilterValue, NumberBounds, ValueKind, value_kind,
};
use crate::common::access::accesskit_node;
use crate::{
    BooleanField, BooleanVariant, ChipPlacement, DateRange, DateTimeField, Density, LabelLayout,
    MatchOptions, NumberField, PeoplePicker, PickerOption, PickerPerson, SelectField, TextField,
    normalize_match_text, strings,
};

/// How the editor lays out each control: its width and label.
#[derive(Clone, Copy, Debug)]
pub(crate) struct EditorLayout {
    pub label_layout: LabelLayout,
    /// The operator select's width.
    pub operator_width: f32,
    /// The value control's width; a range's two fields share it.
    pub width: f32,
    /// How much room each field keeps for its message.
    pub density: Density,
    /// The gap between a range's two fields.
    pub gap: f32,
    /// The clock of the date fields.
    pub now: Option<f64>,
}

/// Draws the operator select (when the field offers more than one) and the value control the
/// operator takes, writing edits into `condition`; reports whether it changed.
pub(crate) fn condition_fields(
    ui: &mut Ui,
    id: Id,
    field: &FilterField,
    condition: &mut FilterCondition,
    layout: EditorLayout,
) -> bool {
    let before = condition.clone();
    ui.push_id(id, |ui| {
        let operators = field.offered_operators();
        if operators.len() > 1 {
            let mut chosen = operators
                .iter()
                .position(|operator| *operator == condition.operator)
                .map(|index| index.to_string());
            let _ = SelectField::single(strings::FILTER_CONDITION, &mut chosen)
                .id_salt("operator")
                .label_layout(layout.label_layout)
                .density(layout.density)
                .width(layout.operator_width)
                .options(operators.iter().enumerate().map(|(index, operator)| {
                    PickerOption::new(index.to_string(), operator.words())
                }))
                .show(ui);
            if let Some(operator) = chosen
                .and_then(|index| index.parse::<usize>().ok())
                .and_then(|index| operators.get(index).copied())
                && operator != condition.operator
            {
                *condition = condition.with_operator(field, operator);
            }
        }
        value_control(ui, field, condition, layout);
    });
    *condition != before
}

/// The value control of the operator's shape; it shows the value in that shape and the first
/// edit replaces a value of another shape.
fn value_control(
    ui: &mut Ui,
    field: &FilterField,
    condition: &mut FilterCondition,
    layout: EditorLayout,
) {
    let shown = condition.shown_value(field);
    let label = strings::FILTER_VALUE;
    match value_kind(field.kind, condition.operator) {
        ValueKind::None => {}
        ValueKind::Text => {
            let mut text = match shown {
                FilterValue::Text(text) => text,
                FilterValue::Null
                | FilterValue::Number(_)
                | FilterValue::NumberRange(_)
                | FilterValue::Date(_)
                | FilterValue::DateRange(_)
                | FilterValue::List(_)
                | FilterValue::Boolean(_) => String::new(),
            };
            let before = text.clone();
            let _ = TextField::new(label, &mut text)
                .id_salt("value")
                .label_layout(layout.label_layout)
                .density(layout.density)
                .width(layout.width)
                .show(ui);
            if text != before {
                condition.value = FilterValue::Text(text);
            }
        }
        ValueKind::Number => {
            let mut number = match shown {
                FilterValue::Number(number) => Some(number),
                FilterValue::Null
                | FilterValue::Text(_)
                | FilterValue::NumberRange(_)
                | FilterValue::Date(_)
                | FilterValue::DateRange(_)
                | FilterValue::List(_)
                | FilterValue::Boolean(_) => None,
            };
            let before = number;
            let _ = NumberField::new(label, &mut number)
                .id_salt("value")
                .label_layout(layout.label_layout)
                .density(layout.density)
                .width(layout.width)
                .show(ui);
            if number != before {
                condition.value = number.map_or(FilterValue::Null, FilterValue::Number);
            }
        }
        ValueKind::NumberRange => {
            let mut bounds = match shown {
                FilterValue::NumberRange(bounds) => bounds,
                FilterValue::Null
                | FilterValue::Text(_)
                | FilterValue::Number(_)
                | FilterValue::Date(_)
                | FilterValue::DateRange(_)
                | FilterValue::List(_)
                | FilterValue::Boolean(_) => NumberBounds::default(),
            };
            let before = bounds;
            // `.ui-filter-bar__value[role='group']`: two equal columns, 8 apart (6 in a rule).
            let column = ((layout.width - layout.gap) / 2.0).max(0.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = layout.gap;
                accesskit_node(ui.ctx(), ui.unique_id(), &mut |node| {
                    node.set_role(egui::accesskit::Role::Group);
                    node.set_label(label);
                });
                let _ = NumberField::new(strings::RANGE_FROM, &mut bounds.min)
                    .id_salt("min")
                    .label_layout(layout.label_layout)
                    .density(layout.density)
                    .width(column)
                    .show(ui);
                let _ = NumberField::new(strings::RANGE_TO, &mut bounds.max)
                    .id_salt("max")
                    .label_layout(layout.label_layout)
                    .density(layout.density)
                    .width(column)
                    .show(ui);
            });
            if bounds != before {
                condition.value = FilterValue::NumberRange(bounds);
            }
        }
        ValueKind::Date => {
            let mut day = match shown {
                FilterValue::Date(day) if !day.is_empty() => Some(day),
                FilterValue::Null
                | FilterValue::Text(_)
                | FilterValue::Number(_)
                | FilterValue::NumberRange(_)
                | FilterValue::Date(_)
                | FilterValue::DateRange(_)
                | FilterValue::List(_)
                | FilterValue::Boolean(_) => None,
            };
            let before = day.clone();
            let mut editor = DateTimeField::date(label, &mut day)
                .id_salt("value")
                .label_layout(layout.label_layout)
                .density(layout.density)
                .width(layout.width);
            if let Some(now) = layout.now {
                editor = editor.now(now);
            }
            let _ = editor.show(ui);
            if day != before {
                condition.value = day.map_or(FilterValue::Null, FilterValue::Date);
            }
        }
        ValueKind::DateRange => {
            let mut range: Option<DateRange> = match shown {
                FilterValue::DateRange(range) => Some(range),
                FilterValue::Null
                | FilterValue::Text(_)
                | FilterValue::Number(_)
                | FilterValue::NumberRange(_)
                | FilterValue::Date(_)
                | FilterValue::List(_)
                | FilterValue::Boolean(_) => None,
            };
            let before = range.clone();
            let mut editor = DateTimeField::date_range(label, &mut range)
                .id_salt("value")
                .label_layout(layout.label_layout)
                .density(layout.density)
                .width(layout.width);
            if let Some(now) = layout.now {
                editor = editor.now(now);
            }
            let _ = editor.show(ui);
            if range != before {
                condition.value = range.map_or(FilterValue::Null, FilterValue::DateRange);
            }
        }
        ValueKind::List => {
            let mut values = match shown {
                FilterValue::List(values) => values,
                FilterValue::Null
                | FilterValue::Text(_)
                | FilterValue::Number(_)
                | FilterValue::NumberRange(_)
                | FilterValue::Date(_)
                | FilterValue::DateRange(_)
                | FilterValue::Boolean(_) => Vec::new(),
            };
            let before = values.clone();
            if field.kind == FilterFieldType::Person {
                person_value(ui, field, &mut values, layout);
            } else {
                let _ = SelectField::multiple(label, &mut values)
                    .id_salt("value")
                    .label_layout(layout.label_layout)
                    .density(layout.density)
                    .width(layout.width)
                    .chip_placement(ChipPlacement::Inside)
                    .options(field.options.iter().map(|option| {
                        let mut entry =
                            PickerOption::new(option.value.clone(), option.label.clone());
                        entry.description.clone_from(&option.description);
                        entry
                    }))
                    .show(ui);
            }
            if values != before {
                condition.value = FilterValue::List(values);
            }
        }
        ValueKind::Boolean => {
            let mut value = match shown {
                FilterValue::Boolean(value) => Some(value),
                FilterValue::Null
                | FilterValue::Text(_)
                | FilterValue::Number(_)
                | FilterValue::NumberRange(_)
                | FilterValue::Date(_)
                | FilterValue::DateRange(_)
                | FilterValue::List(_) => None,
            };
            let before = value;
            let _ = BooleanField::new(label, &mut value)
                .id_salt("value")
                .label_layout(layout.label_layout)
                .density(layout.density)
                .variant(BooleanVariant::Segmented)
                .show(ui);
            if value != before {
                condition.value = FilterValue::Boolean(value.unwrap_or(true));
            }
        }
    }
}

/// A person's entry from a field option.
fn person(option: &super::FilterOption) -> PickerPerson {
    let mut person = PickerPerson::new(option.value.clone(), option.label.clone());
    person.description.clone_from(&option.description);
    person
}

/// A multiple people picker of the field's options, searching their names for the typed text
/// (normalized as text match does); the chosen people are known, so their chips read names.
fn person_value(ui: &mut Ui, field: &FilterField, values: &mut Vec<String>, layout: EditorLayout) {
    let query_id = ui.make_persistent_id("people-query");
    let query: String = ui.data(|data| data.get_temp(query_id)).unwrap_or_default();
    let options = MatchOptions::default();
    let needle = normalize_match_text(query.trim(), options);
    let results: Vec<PickerPerson> = field
        .options
        .iter()
        .filter(|option| {
            needle.is_empty() || normalize_match_text(&option.label, options).contains(&needle)
        })
        .map(person)
        .collect();
    let known: Vec<PickerPerson> = field
        .options
        .iter()
        .filter(|option| values.contains(&option.value))
        .map(person)
        .collect();
    let response = PeoplePicker::multiple(strings::FILTER_VALUE, values)
        .id_salt("value")
        .label_layout(layout.label_layout)
        .density(layout.density)
        .width(layout.width)
        .results(results)
        .known_people(known)
        .show(ui);
    if response.query != query {
        ui.data_mut(|data| data.insert_temp(query_id, response.query));
        ui.ctx().request_repaint();
    }
}
