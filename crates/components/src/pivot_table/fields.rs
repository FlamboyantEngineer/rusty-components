//! The field chooser's model: one card per field in each zone of a pivot layout, and the layout
//! after a card moves between or within zones, or a value's aggregation changes
//! (RC-PIVOT-TABLE-3).

use std::collections::BTreeSet;

use super::{PivotAggregate, PivotField, PivotLayout, PivotValue};
use crate::{BoardMove, BoardPosition};

/// A zone of the field chooser: unused fields, row fields, column fields or values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Zone {
    Fields,
    Rows,
    Columns,
    Values,
}

impl Zone {
    pub(super) const ALL: [Self; 4] = [Self::Fields, Self::Rows, Self::Columns, Self::Values];

    pub(super) fn id(self) -> &'static str {
        match self {
            Self::Fields => "fields",
            Self::Rows => "rows",
            Self::Columns => "columns",
            Self::Values => "values",
        }
    }

    /// The zone a board column names; any other column is the fields zone.
    fn of(id: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|zone| zone.id() == id)
            .unwrap_or(Self::Fields)
    }
}

/// One card of the field chooser.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct FieldCard {
    /// Unique among the cards: the field id, or for a field's later cards its zone and place.
    pub(super) id: String,
    pub(super) zone: Zone,
    /// The field's id in the records.
    pub(super) field: String,
    /// The index in the layout's values of the value a card in the values zone stands for.
    pub(super) value: Option<usize>,
}

/// Gives each card its field id as its own, so a card keeps its key as it moves between zones and
/// focus can follow it; a field that shows more than once keys its later cards by zone and place,
/// never taking another card's key (RC-PIVOT-TABLE-3.2).
fn key_cards(cards: Vec<(Zone, String, Option<usize>)>) -> Vec<FieldCard> {
    let mut seen = BTreeSet::new();
    let mut reserved: BTreeSet<String> = cards.iter().map(|(_, field, _)| field.clone()).collect();
    cards
        .into_iter()
        .enumerate()
        .map(|(index, (zone, field, value))| {
            let id = if seen.insert(field.clone()) {
                field.clone()
            } else {
                let base = format!("{}:{field}:{index}", zone.id());
                let mut id = base.clone();
                let mut suffix = 0;
                while reserved.contains(&id) {
                    suffix += 1;
                    id = format!("{base}:{suffix}");
                }
                reserved.insert(id.clone());
                id
            };
            FieldCard {
                id,
                zone,
                field,
                value,
            }
        })
        .collect()
}

/// The chooser's cards: every offered field the layout does not use in the fields zone, then the
/// layout's row fields, column fields and values in order (RC-PIVOT-TABLE-3.2).
pub(super) fn field_cards(fields: &[PivotField<'_>], layout: &PivotLayout) -> Vec<FieldCard> {
    let used: BTreeSet<&str> = layout
        .rows
        .iter()
        .chain(&layout.columns)
        .map(String::as_str)
        .chain(layout.values.iter().map(|value| value.field.as_str()))
        .collect();
    let mut cards: Vec<(Zone, String, Option<usize>)> = fields
        .iter()
        .filter(|field| !used.contains(field.id.as_str()))
        .map(|field| (Zone::Fields, field.id.clone(), None))
        .collect();
    cards.extend(layout.rows.iter().map(|id| (Zone::Rows, id.clone(), None)));
    cards.extend(
        layout
            .columns
            .iter()
            .map(|id| (Zone::Columns, id.clone(), None)),
    );
    cards.extend(
        layout
            .values
            .iter()
            .enumerate()
            .map(|(index, value)| (Zone::Values, value.field.clone(), Some(index))),
    );
    key_cards(cards)
}

/// The layout after a card moves: it leaves its zone and lands in the target zone beside the
/// target card. A field landing in the values becomes a value with its field's aggregation; a
/// value landing in the rows or columns becomes that field unless the zone holds it already; a
/// card landing in the fields zone leaves the layout (RC-PIVOT-TABLE-3.3).
pub(super) fn apply_field_move(
    layout: &PivotLayout,
    fields: &[PivotField<'_>],
    moved: &BoardMove,
) -> PivotLayout {
    let cards = field_cards(fields, layout);
    let Some(card) = cards.iter().find(|card| card.id == moved.key) else {
        return layout.clone();
    };
    let zone = Zone::of(&moved.column);
    let peers: Vec<&FieldCard> = cards
        .iter()
        .filter(|entry| entry.zone == zone && entry.id != card.id)
        .collect();
    let at = moved
        .target
        .as_ref()
        .and_then(|target| peers.iter().position(|entry| entry.id == *target))
        .map_or(peers.len(), |target| match moved.position {
            BoardPosition::Before => target,
            BoardPosition::After => target + 1,
        });
    let id = &card.field;
    let keep = |zone: Zone, list: &[String]| -> Vec<String> {
        if card.zone == zone {
            list.iter().filter(|entry| *entry != id).cloned().collect()
        } else {
            list.to_vec()
        }
    };
    let mut next = PivotLayout {
        rows: keep(Zone::Rows, &layout.rows),
        columns: keep(Zone::Columns, &layout.columns),
        values: layout
            .values
            .iter()
            .enumerate()
            .filter(|(index, _)| Some(*index) != card.value)
            .map(|(_, value)| value.clone())
            .collect(),
    };
    match zone {
        Zone::Values => {
            let value = card
                .value
                .and_then(|index| layout.values.get(index).cloned())
                .unwrap_or_else(|| {
                    let aggregate = fields
                        .iter()
                        .find(|field| field.id == *id)
                        .map_or(PivotAggregate::Count, |field| field.aggregate.clone());
                    PivotValue::new(id.clone(), aggregate)
                });
            next.values.insert(at.min(next.values.len()), value);
        }
        Zone::Rows | Zone::Columns => {
            let list = if zone == Zone::Rows {
                &mut next.rows
            } else {
                &mut next.columns
            };
            if !list.contains(id) {
                list.insert(at.min(list.len()), id.clone());
            }
        }
        Zone::Fields => {}
    }
    next
}

/// The layout with the value at `index` aggregating by `aggregate` (RC-PIVOT-TABLE-3.4).
pub(super) fn set_value_aggregate(
    layout: &PivotLayout,
    index: usize,
    aggregate: PivotAggregate,
) -> PivotLayout {
    let mut next = layout.clone();
    if let Some(value) = next.values.get_mut(index) {
        value.aggregate = aggregate;
    }
    next
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields() -> Vec<PivotField<'static>> {
        vec![
            PivotField::new("region", "Region"),
            PivotField::new("year", "Year"),
            PivotField::new("boxes", "Boxes").aggregate(PivotAggregate::Sum),
        ]
    }

    fn moved(key: &str, column: &str, target: Option<&str>, position: BoardPosition) -> BoardMove {
        BoardMove {
            key: key.to_owned(),
            column: column.to_owned(),
            lane: None,
            target: target.map(str::to_owned),
            position,
        }
    }

    #[test]
    fn cards_list_unused_fields_then_each_zone() {
        // RC-PIVOT-TABLE-3.2
        let layout = PivotLayout {
            rows: vec!["region".into()],
            columns: vec![],
            values: vec![
                PivotValue::new("region", PivotAggregate::Count),
                PivotValue::new("boxes", PivotAggregate::Sum),
            ],
        };
        let cards: Vec<(String, Zone)> = field_cards(&fields(), &layout)
            .into_iter()
            .map(|card| (card.id, card.zone))
            .collect();
        assert_eq!(
            cards,
            [
                ("year".to_owned(), Zone::Fields),
                ("region".to_owned(), Zone::Rows),
                ("values:region:2".to_owned(), Zone::Values),
                ("boxes".to_owned(), Zone::Values),
            ]
        );
    }

    #[test]
    fn repeated_fields_never_take_another_cards_key() {
        // RC-PIVOT-TABLE-3.2
        let fields = vec![
            PivotField::new("a", "Amount"),
            PivotField::new("values:a:2", "Other"),
        ];
        let layout = PivotLayout {
            rows: vec!["a".into()],
            columns: vec![],
            values: vec![PivotValue::new("a", PivotAggregate::Sum)],
        };
        let ids: Vec<String> = field_cards(&fields, &layout)
            .into_iter()
            .map(|card| card.id)
            .collect();
        assert_eq!(ids, ["values:a:2", "a", "values:a:2:1"]);
    }

    #[test]
    fn moves_add_remove_and_convert_fields() {
        // RC-PIVOT-TABLE-3.3
        let fields = fields();
        let start = PivotLayout::default();
        let layout = apply_field_move(
            &start,
            &fields,
            &moved("boxes", "values", None, BoardPosition::After),
        );
        assert_eq!(
            layout.values,
            [PivotValue::new("boxes", PivotAggregate::Sum)]
        );
        let layout = apply_field_move(
            &layout,
            &fields,
            &moved("region", "rows", None, BoardPosition::After),
        );
        let layout = apply_field_move(
            &layout,
            &fields,
            &moved("year", "rows", Some("region"), BoardPosition::Before),
        );
        assert_eq!(layout.rows, ["year", "region"]);
        // A value moving into the rows becomes its field; a card moving to the fields leaves.
        let layout = apply_field_move(
            &layout,
            &fields,
            &moved("boxes", "rows", None, BoardPosition::After),
        );
        assert_eq!(layout.rows, ["year", "region", "boxes"]);
        assert_eq!(layout.values, Vec::<PivotValue>::new());
        let layout = apply_field_move(
            &layout,
            &fields,
            &moved("year", "fields", None, BoardPosition::After),
        );
        assert_eq!(layout.rows, ["region", "boxes"]);
        // A field without its own aggregation counts.
        let layout = apply_field_move(
            &layout,
            &fields,
            &moved("region", "values", None, BoardPosition::After),
        );
        assert_eq!(layout.rows, ["boxes"]);
        assert_eq!(
            layout.values,
            [PivotValue::new("region", PivotAggregate::Count)]
        );
        let layout = set_value_aggregate(&layout, 0, PivotAggregate::Max);
        assert_eq!(layout.values[0].aggregate, PivotAggregate::Max);
    }
}
