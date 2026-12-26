//! The field chooser: a board whose columns are the unused fields, the row fields, the column
//! fields and the values, its cards moving between them by drag and drop or Alt+Arrow keys; a
//! value's card picks its aggregation (RC-PIVOT-TABLE-3).

use egui::{Id, Ui};
use rusty_theme::{Theme, Weight};

use super::columns::{field_label, value_label};
use super::fields::{FieldCard, Zone, apply_field_move, field_cards, set_value_aggregate};
use super::{PivotAggregate, PivotField, PivotTableState};
use crate::{Board, BoardColumn, Density, LabelLayout, PickerOption, SelectField, Size, strings};

/// `.ui-pivot-table__chooser .ui-board__column { width: 200px }`.
const COLUMN_WIDTH: f32 = 200.0;

fn zone_title(zone: Zone) -> &'static str {
    match zone {
        Zone::Fields => strings::PIVOT_FIELDS,
        Zone::Rows => strings::PIVOT_ROWS,
        Zone::Columns => strings::PIVOT_COLUMNS,
        Zone::Values => strings::PIVOT_VALUES,
    }
}

/// Draws the chooser and applies its moves and aggregation picks to `state.layout`; whether the
/// layout changed.
pub(super) fn show(
    ui: &mut Ui,
    id: Id,
    fields: &[PivotField<'_>],
    state: &mut PivotTableState,
) -> bool {
    let columns: Vec<BoardColumn> = Zone::ALL
        .into_iter()
        .map(|zone| BoardColumn::new(zone.id(), zone_title(zone)))
        .collect();
    let cards = field_cards(fields, &state.layout);
    let layout = &state.layout;
    let text = |card: &FieldCard| match card.value.and_then(|index| layout.values.get(index)) {
        Some(value) => value_label(value, fields),
        None => field_label(fields, &card.field).to_owned(),
    };
    let mut picked = None;
    let theme = Theme::of(ui);
    let shown = ui
        .push_id(id.with("chooser"), |ui| {
            Board::new(
                strings::PIVOT_FIELD_CHOOSER,
                &columns,
                &cards,
                |card| card.id.clone(),
                |card| card.zone.id().to_owned(),
            )
            .text(text)
            .reorder(true)
            .column_width(COLUMN_WIDTH)
            .empty_text(strings::PIVOT_NO_FIELDS)
            .show(ui, |ui, card, _| {
                let label = field_label(fields, &card.field);
                // `.ui-pivot-table__field[data-zone='values'] { font-weight: strong }`.
                let weight = if card.zone == Zone::Values {
                    Weight::Strong
                } else {
                    Weight::Regular
                };
                ui.vertical(|ui| {
                    ui.label(crate::common::rich(
                        &theme,
                        label,
                        theme.font(theme.tokens.font_size_md, weight),
                    ));
                    let Some(index) = card.value else {
                        return;
                    };
                    let Some(value) = layout.values.get(index) else {
                        return;
                    };
                    if matches!(value.aggregate, PivotAggregate::Custom(_)) {
                        return;
                    }
                    let mut chosen = Some(value.aggregate.name().to_owned());
                    let options = PivotAggregate::BUILT_IN.map(|aggregate| {
                        PickerOption::new(
                            aggregate.name(),
                            strings::pivot_aggregate(aggregate.name()),
                        )
                    });
                    let response =
                        SelectField::single(strings::pivot_aggregation_of(label), &mut chosen)
                            .id_salt((id, "aggregate", &card.id))
                            .options(options)
                            .label_layout(LabelLayout::ControlOnly)
                            .density(Density::Compact)
                            .size(Size::Sm)
                            .width(ui.available_width())
                            .show(ui);
                    if response.changed
                        && let Some(aggregate) = PivotAggregate::BUILT_IN
                            .into_iter()
                            .find(|aggregate| Some(aggregate.name()) == chosen.as_deref())
                    {
                        picked = Some((index, aggregate));
                    }
                });
            })
        })
        .inner;
    if let Some(moved) = &shown.moved {
        state.layout = apply_field_move(&state.layout, fields, moved);
        return true;
    }
    if let Some((index, aggregate)) = picked {
        state.layout = set_value_aggregate(&state.layout, index, aggregate);
        return true;
    }
    false
}
