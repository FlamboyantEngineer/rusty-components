//! A condition's operator select and value control, shared by the filter bar's editor and the
//! condition builder's rules (`FilterConditionFields`, RC-FILTER-BAR-2.2).

use egui::{Id, Ui};

use super::{
    FilterCondition, FilterField, FilterFieldType, FilterValue, NumberBounds, ValueKind, value_kind,
};
use crate::common::access::accesskit_node;
use crate::common::memory;
use crate::{
    BooleanField, BooleanVariant, ChipPlacement, DateTimeField, Density, LabelLayout, NumberField,
    PeoplePicker, PickerOption, PickerPerson, SelectField, TextField, strings,
    text_match::text_filter,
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
    /// Shows the controls without letting them edit.
    pub read_only: bool,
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
                .read_only(layout.read_only)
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
            let mut text = if let FilterValue::Text(value) = shown {
                value
            } else {
                String::new()
            };
            let before = text.clone();
            let _ = TextField::new(label, &mut text)
                .id_salt("value")
                .label_layout(layout.label_layout)
                .read_only(layout.read_only)
                .density(layout.density)
                .width(layout.width)
                .show(ui);
            if text != before {
                condition.value = FilterValue::Text(text);
            }
        }
        ValueKind::Number => {
            let mut number = if let FilterValue::Number(value) = shown {
                Some(value)
            } else {
                None
            };
            let before = number;
            let _ = NumberField::new(label, &mut number)
                .id_salt("value")
                .label_layout(layout.label_layout)
                .read_only(layout.read_only)
                .density(layout.density)
                .width(layout.width)
                .show(ui);
            if number != before {
                condition.value = number.map_or(FilterValue::Null, FilterValue::Number);
            }
        }
        ValueKind::NumberRange => {
            let mut bounds = if let FilterValue::NumberRange(value) = shown {
                value
            } else {
                NumberBounds::default()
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
                    .read_only(layout.read_only)
                    .density(layout.density)
                    .width(column)
                    .show(ui);
                let _ = NumberField::new(strings::RANGE_TO, &mut bounds.max)
                    .id_salt("max")
                    .label_layout(layout.label_layout)
                    .read_only(layout.read_only)
                    .density(layout.density)
                    .width(column)
                    .show(ui);
            });
            if bounds != before {
                condition.value = FilterValue::NumberRange(bounds);
            }
        }
        ValueKind::Date => {
            let mut day = if let FilterValue::Date(value) = shown
                && !value.is_empty()
            {
                Some(value)
            } else {
                None
            };
            let before = day.clone();
            show_date(DateTimeField::date(label, &mut day), ui, layout);
            if day != before {
                condition.value = day.map_or(FilterValue::Null, FilterValue::Date);
            }
        }
        ValueKind::DateRange => {
            let mut range = if let FilterValue::DateRange(value) = shown {
                Some(value)
            } else {
                None
            };
            let before = range.clone();
            show_date(DateTimeField::date_range(label, &mut range), ui, layout);
            if range != before {
                condition.value = range.map_or(FilterValue::Null, FilterValue::DateRange);
            }
        }
        ValueKind::List => {
            let mut values = if let FilterValue::List(value) = shown {
                value
            } else {
                Vec::new()
            };
            let before = values.clone();
            if field.kind == FilterFieldType::Person {
                person_value(ui, field, &mut values, layout);
            } else {
                let _ = SelectField::multiple(label, &mut values)
                    .id_salt("value")
                    .label_layout(layout.label_layout)
                    .read_only(layout.read_only)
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
            let mut value = if let FilterValue::Boolean(value) = shown {
                Some(value)
            } else {
                None
            };
            let before = value;
            let _ = BooleanField::new(label, &mut value)
                .id_salt("value")
                .label_layout(layout.label_layout)
                .read_only(layout.read_only)
                .density(layout.density)
                .variant(BooleanVariant::Segmented)
                .show(ui);
            if value != before {
                condition.value = FilterValue::Boolean(value.unwrap_or(true));
            }
        }
    }
}

/// The editor of a date or a range of dates.
fn show_date(mut editor: DateTimeField<'_>, ui: &mut Ui, layout: EditorLayout) {
    if let Some(now) = layout.now {
        editor = editor.now(now);
    }
    let _ = editor
        .id_salt("value")
        .label_layout(layout.label_layout)
        .read_only(layout.read_only)
        .density(layout.density)
        .width(layout.width)
        .show(ui);
}

/// A person's entry from a field option.
fn person(option: &super::FilterOption) -> PickerPerson {
    let mut person = PickerPerson::new(option.value.clone(), option.label.clone());
    person.description.clone_from(&option.description);
    person
}

/// A multiple people picker of the field's options, searching their names for the typed text
/// (every word of it, as the other filters do); the chosen people are known, so their chips read names.
fn person_value(ui: &mut Ui, field: &FilterField, values: &mut Vec<String>, layout: EditorLayout) {
    let query_id = ui.make_persistent_id("people-query");
    let query: String = memory::load(ui.ctx(), query_id).unwrap_or_default();
    let filter = text_filter(&query);
    let results: Vec<PickerPerson> = field
        .options
        .iter()
        .filter(|option| filter.as_ref().is_none_or(|keeps| keeps(&option.label)))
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
        .read_only(layout.read_only)
        .density(layout.density)
        .width(layout.width)
        .results(results)
        .known_people(known)
        .show(ui);
    if response.query != query {
        memory::store(ui.ctx(), query_id, response.query);
        ui.ctx().request_repaint();
    }
}
