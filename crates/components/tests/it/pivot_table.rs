//! Behaviour of the pivot table, driven through its accessibility tree by role and label, with
//! presses as a user would. The harness state owns the records and the pivot's state.

use std::rc::Rc;

use egui::{Key, Modifiers, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    CellValue, PivotAggregate, PivotField, PivotKey, PivotLayout, PivotSort, PivotSortTarget,
    PivotTable, PivotTableState, PivotValue, SortDirection,
};

struct Sale {
    region: &'static str,
    fruit: &'static str,
    year: u32,
    boxes: u32,
    price: f64,
}

fn sales() -> Vec<Sale> {
    [
        ("North", "Apple", 2025, 10, 2.0),
        ("North", "Pear", 2025, 21, 3.0),
        ("North", "Apple", 2026, 32, 4.0),
        ("South", "Apple", 2025, 43, 1.0),
        ("South", "Plum", 2026, 54, 2.0),
        ("", "Plum", 2026, 7, 5.0),
    ]
    .into_iter()
    .map(|(region, fruit, year, boxes, price)| Sale {
        region,
        fruit,
        year,
        boxes,
        price,
    })
    .collect()
}

fn read(sale: &Sale, field: &str) -> CellValue {
    match field {
        "region" => sale.region.into(),
        "fruit" => sale.fruit.into(),
        "year" => CellValue::Number(f64::from(sale.year)),
        "boxes" => CellValue::Number(f64::from(sale.boxes)),
        "price" => CellValue::Number(sale.price),
        _ => CellValue::Empty,
    }
}

fn layout(rows: &[&str], columns: &[&str], values: Vec<PivotValue>) -> PivotLayout {
    PivotLayout {
        rows: rows.iter().map(|&field| field.to_owned()).collect(),
        columns: columns.iter().map(|&field| field.to_owned()).collect(),
        values,
    }
}

fn boxes() -> PivotValue {
    PivotValue::new("boxes", PivotAggregate::Sum)
}

struct Desk {
    records: Vec<Sale>,
    state: PivotTableState,
    loading: bool,
    chooser: bool,
    layout_changes: usize,
    sort_changes: usize,
    expanded_changes: usize,
}

fn desk(layout: PivotLayout) -> Desk {
    Desk {
        records: sales(),
        state: PivotTableState::new(layout),
        loading: false,
        chooser: false,
        layout_changes: 0,
        sort_changes: 0,
        expanded_changes: 0,
    }
}

fn pivot_table(desk: Desk) -> Harness<'static, Desk> {
    Harness::builder()
        .with_size(egui::vec2(900.0, 900.0))
        .build_ui_state(
            |ui, desk: &mut Desk| {
                let fields = [
                    PivotField::new("region", "Region"),
                    PivotField::new("fruit", "Fruit"),
                    PivotField::new("year", "Year").format_key(|key| match key {
                        PivotKey::Number(year) => format!("Year {year}"),
                        PivotKey::Text(_) | PivotKey::Bool(_) | PivotKey::Empty => String::new(),
                    }),
                    PivotField::new("boxes", "Boxes"),
                    PivotField::new("price", "Price").format(|price| format!("€{price:.2}")),
                ];
                let response = PivotTable::new("Sales", &desk.records, &fields, read)
                    .loading(desk.loading)
                    .field_chooser(desk.chooser)
                    .show(ui, &mut desk.state);
                desk.sort_changes += usize::from(response.sort_changed);
                desk.layout_changes += usize::from(response.layout_changed);
                desk.expanded_changes += usize::from(response.expanded_changed);
            },
            desk,
        )
}

fn row_order(harness: &Harness<'_, Desk>, names: &[&str]) -> Vec<String> {
    let mut found: Vec<(f32, String)> = names
        .iter()
        .filter_map(|name| {
            let node = harness.query_by_role_and_label(Role::Row, name)?;
            Some((node.rect().min.y, (*name).to_owned()))
        })
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|(_, name)| name).collect()
}

fn has_cell(harness: &Harness<'_, Desk>, label: &str) -> bool {
    harness
        .query_all_by_role_and_label(Role::Cell, label)
        .next()
        .is_some()
}

#[test]
fn rows_columns_and_totals_read_their_aggregates() {
    // RC-PIVOT-TABLE-2.1, RC-PIVOT-TABLE-2.2, RC-PIVOT-TABLE-2.3, RC-PIVOT-TABLE-2.4
    let mut harness = pivot_table(desk(layout(&["region"], &["year"], vec![boxes()])));
    harness.run();
    harness.get_by_role_and_label(Role::Grid, "Sales");
    for header in ["Region", "Year 2025", "Year 2026", "Total", "Sum of Boxes"] {
        harness.get_by_role_and_label(Role::ColumnHeader, header);
    }
    assert_eq!(
        row_order(&harness, &["(empty)", "North", "South"]),
        ["North", "South", "(empty)"]
    );
    harness.get_by_role_and_label(Role::RowHeader, "North");
    // North: 31 in 2025, 32 in 2026, 63 in all; the summary row totals each column.
    for cell in ["31", "32", "63", "74", "93", "167"] {
        assert!(has_cell(&harness, cell), "no cell {cell}");
    }
}

#[test]
fn several_values_group_under_each_column_key() {
    // RC-PIVOT-TABLE-2.2, RC-PIVOT-TABLE-2.3
    let values = vec![boxes(), PivotValue::new("price", PivotAggregate::Average)];
    let mut harness = pivot_table(desk(layout(&["fruit"], &["year"], values)));
    harness.run();
    for header in ["Year 2025", "Year 2026", "Total"] {
        harness.get_by_role_and_label(Role::ColumnHeader, header);
    }
    assert_eq!(
        harness
            .query_all_by_role_and_label(Role::ColumnHeader, "Average of Price")
            .count(),
        3
    );
    // Apple's average price in 2025 is €1.50, counts and sums keep plain numbers.
    assert!(has_cell(&harness, "€1.50"));
    assert!(has_cell(&harness, "85"));
}

#[test]
fn outer_groups_expand_into_their_inner_groups() {
    // RC-PIVOT-TABLE-2.5
    let mut harness = pivot_table(desk(layout(&["region", "fruit"], &[], vec![boxes()])));
    harness.run();
    harness.get_by_role_and_label(Role::TreeGrid, "Sales");
    assert_eq!(row_order(&harness, &["North", "Apple", "Pear"]), ["North"]);
    harness
        .get_by_role_and_label(Role::Button, "Expand North")
        .click();
    harness.run();
    assert_eq!(
        row_order(&harness, &["North", "Apple", "Pear", "South"]),
        ["North", "Apple", "Pear", "South"]
    );
    assert!(harness.state().state.expanded.contains("[\"North\"]"));
    assert_eq!(harness.state().expanded_changes, 1);
}

#[test]
fn header_presses_sort_in_pivot_terms() {
    // RC-PIVOT-TABLE-2.6
    let mut harness = pivot_table(desk(layout(&["region"], &["year"], vec![boxes()])));
    harness.run();
    harness
        .get_by_role_and_label(Role::ColumnHeader, "Year 2026")
        .click();
    harness.run();
    assert_eq!(
        harness.state().state.sort,
        Some(PivotSort {
            target: PivotSortTarget::Value {
                value: "boxes".into(),
                column: Some(vec![PivotKey::Number(2026.0)]),
            },
            direction: SortDirection::Ascending,
        })
    );
    assert_eq!(harness.state().sort_changes, 1);
    // South has no 2025 boxes... in 2026: (empty) 7, North 32, South 54.
    assert_eq!(
        row_order(&harness, &["(empty)", "North", "South"]),
        ["(empty)", "North", "South"]
    );
    for _ in 0..2 {
        harness
            .get_by_role_and_label(Role::ColumnHeader, "Region")
            .click();
        harness.run();
    }
    assert_eq!(
        harness.state().state.sort,
        Some(PivotSort {
            target: PivotSortTarget::Rows,
            direction: SortDirection::Descending,
        })
    );
    assert_eq!(
        row_order(&harness, &["(empty)", "North", "South"]),
        ["(empty)", "South", "North"]
    );
}

#[test]
fn a_sort_leaves_with_its_column_and_waits_for_one_not_drawn_yet() {
    // RC-PIVOT-TABLE-2.6
    let waiting = PivotSort {
        target: PivotSortTarget::Value {
            value: "boxes".into(),
            column: Some(vec![PivotKey::Number(2027.0)]),
        },
        direction: SortDirection::Descending,
    };
    let mut start = desk(layout(&["region"], &["year"], vec![boxes()]));
    start.state.sort = Some(waiting.clone());
    let mut harness = pivot_table(start);
    harness.run();
    // No 2027 column yet: the sort stays and draws as unsorted.
    assert_eq!(harness.state().state.sort, Some(waiting.clone()));
    assert_eq!(harness.state().sort_changes, 0);
    harness.state_mut().records.push(Sale {
        region: "North",
        fruit: "Pear",
        year: 2027,
        boxes: 1,
        price: 1.0,
    });
    harness.run();
    assert_eq!(harness.state().state.sort, Some(waiting));
    assert_eq!(
        row_order(&harness, &["(empty)", "North", "South"])[0],
        "North"
    );
    // The column leaves: so does its sort, reported once; loading keeps it meanwhile.
    harness.state_mut().loading = true;
    harness.state_mut().records.pop();
    // The loading notice keeps repainting, so step instead of settling.
    harness.run_steps(2);
    assert!(harness.state().state.sort.is_some());
    harness.state_mut().loading = false;
    harness.run();
    assert_eq!(harness.state().state.sort, None);
    assert_eq!(harness.state().sort_changes, 1);
}

#[test]
fn without_row_fields_one_total_row_holds_the_column_totals() {
    // RC-PIVOT-TABLE-2.4
    let mut harness = pivot_table(desk(layout(
        &[],
        &["year"],
        vec![PivotValue::new("boxes", PivotAggregate::Min)],
    )));
    harness.run();
    harness.get_by_role_and_label(Role::ColumnHeader, "Rows");
    harness.get_by_role_and_label(Role::RowHeader, "Total");
    harness.get_by_role_and_label(Role::ColumnHeader, "Minimum of Boxes");
    for cell in ["10", "7"] {
        assert!(has_cell(&harness, cell), "no cell {cell}");
    }
}

#[test]
fn a_custom_aggregation_heads_by_its_field() {
    // RC-PIVOT-TABLE-1.2, RC-PIVOT-TABLE-2.2
    let distinct = PivotAggregate::Custom(Rc::new(|values: &[CellValue]| {
        let mut texts: Vec<String> = values.iter().filter_map(CellValue::text).collect();
        texts.sort();
        texts.dedup();
        Some(texts.len() as f64)
    }));
    let mut harness = pivot_table(desk(layout(
        &["region"],
        &[],
        vec![
            PivotValue::new("fruit", distinct),
            PivotValue::new("boxes", PivotAggregate::Count).label("Sales"),
        ],
    )));
    harness.run();
    harness.get_by_role_and_label(Role::ColumnHeader, "Fruit");
    harness.get_by_role_and_label(Role::ColumnHeader, "Sales");
    // North sold two fruits over three sales.
    assert!(has_cell(&harness, "2"));
    assert!(has_cell(&harness, "3"));
}

#[test]
fn the_field_chooser_moves_fields_and_picks_aggregations() {
    // RC-PIVOT-TABLE-3.1, RC-PIVOT-TABLE-3.2, RC-PIVOT-TABLE-3.3, RC-PIVOT-TABLE-3.4
    let mut start = desk(layout(&["region"], &["year"], vec![boxes()]));
    start.chooser = true;
    let mut harness = pivot_table(start);
    harness.run();
    harness.get_by_role_and_label(Role::Group, "Pivot fields");
    for zone in ["Fields", "Rows", "Columns", "Values"] {
        harness.get_by_role_and_label(Role::Grid, zone);
    }
    // The value's card is named by its header; unused fields wait in Fields.
    harness.get_by_role_and_label(Role::Row, "Sum of Boxes");
    harness.get_by_role_and_label(Role::Row, "Fruit").focus();
    harness.run();
    harness.key_press_modifiers(Modifiers::ALT, Key::ArrowRight);
    harness.run();
    harness.run();
    assert_eq!(harness.state().state.layout.rows, ["fruit", "region"]);
    assert_eq!(harness.state().layout_changes, 1);
    harness.get_by_role_and_label(Role::ColumnHeader, "Fruit / Region");
    assert!(
        harness
            .get_by_role_and_label(Role::Row, "Fruit")
            .is_focused()
    );
    harness
        .get_by_role_and_label(Role::ComboBox, "Aggregation of Boxes")
        .click();
    harness.run();
    harness
        .get_by_role_and_label(Role::ListBoxOption, "Average")
        .click();
    harness.run();
    assert_eq!(
        harness.state().state.layout.values[0].aggregate,
        PivotAggregate::Average
    );
    harness.get_by_role_and_label(Role::ColumnHeader, "Average of Boxes");
    assert_eq!(harness.state().layout_changes, 2);
}

#[test]
fn a_revision_keeps_the_pivot_until_the_records_or_layout_change() {
    // RC-PIVOT-TABLE-1.4
    let reads = Rc::new(std::cell::Cell::new(0_usize));
    let counted = Rc::clone(&reads);
    let state = PivotTableState::new(layout(&["region"], &[], vec![boxes()]));
    let mut harness = Harness::builder()
        .with_size(egui::vec2(900.0, 600.0))
        .build_ui_state(
            move |ui, (state, revision): &mut (PivotTableState, u64)| {
                let records = sales();
                let fields = [
                    PivotField::new("region", "Region"),
                    PivotField::new("year", "Year"),
                    PivotField::new("boxes", "Boxes"),
                ];
                let counted = Rc::clone(&counted);
                let read = move |sale: &Sale, field: &str| {
                    counted.set(counted.get() + 1);
                    read(sale, field)
                };
                let _ = PivotTable::new("Sales", &records, &fields, read)
                    .revision(*revision)
                    .show(ui, state);
            },
            (state, 1),
        );
    harness.run();
    assert!(
        harness
            .query_by_role_and_label(Role::Row, "North")
            .is_some()
    );
    // An idle pass reads no record.
    reads.set(0);
    harness.run();
    assert_eq!(reads.get(), 0);
    // A new layout pivots again.
    harness.state_mut().0.layout = layout(&["region"], &["year"], vec![boxes()]);
    harness.run();
    assert!(reads.get() > 0);
    assert!(
        harness
            .query_by_role_and_label(Role::ColumnHeader, "2026")
            .is_some()
    );
    reads.set(0);
    harness.run();
    assert_eq!(reads.get(), 0);
    // So does a new revision.
    harness.state_mut().1 = 2;
    harness.run();
    assert!(reads.get() > 0);
}

// RC-LAYOUT-4.1
#[test]
fn stands_in_its_place_from_the_first_frame() {
    let mut harness = pivot_table(desk(layout(&["region"], &["year"], vec![boxes()])));
    super::first_frame::assert_stands_from_its_first_frame("PivotTable", &mut harness);
}

#[test]
fn two_values_over_one_field_sort_apart() {
    // RC-PIVOT-TABLE-2.6: boxes sum to 63, 97 and 7; the counts are 3, 2 and 1.
    let mut harness = pivot_table(desk(layout(
        &["region"],
        &[],
        vec![boxes(), PivotValue::new("boxes", PivotAggregate::Count)],
    )));
    harness.run();
    let press = |harness: &mut Harness<'_, Desk>, header: &str| {
        harness
            .get_by_role_and_label(Role::ColumnHeader, header)
            .click();
        harness.run();
    };
    let names = ["North", "South", "(empty)"];
    press(&mut harness, "Count of Boxes");
    assert_eq!(row_order(&harness, &names), ["(empty)", "South", "North"]);
    press(&mut harness, "Count of Boxes");
    assert_eq!(row_order(&harness, &names), ["North", "South", "(empty)"]);
    press(&mut harness, "Count of Boxes");
    assert_eq!(harness.state().state.sort, None);
    // The first value over a field keeps the field as its name.
    press(&mut harness, "Sum of Boxes");
    press(&mut harness, "Sum of Boxes");
    assert_eq!(row_order(&harness, &names), ["South", "North", "(empty)"]);
    assert_eq!(
        harness.state().state.sort,
        Some(PivotSort {
            target: PivotSortTarget::Value {
                value: "boxes".to_owned(),
                column: None,
            },
            direction: SortDirection::Descending,
        })
    );
}

/// Forty regions of one sale each.
fn many_sales() -> Vec<Sale> {
    (0..40)
        .map(|n| Sale {
            region: Box::leak(format!("Region {n:02}").into_boxed_str()),
            fruit: "Apple",
            year: 2025,
            boxes: n,
            price: 1.0,
        })
        .collect()
}

/// A pivot by region of `records`, built by `build`.
fn passing(
    records: Vec<Sale>,
    build: fn(PivotTable<'_, Sale>) -> PivotTable<'_, Sale>,
) -> Harness<'static, Desk> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(700.0, 2400.0))
        .build_ui_state(
            move |ui, desk: &mut Desk| {
                let fields = [
                    PivotField::new("region", "Region"),
                    PivotField::new("boxes", "Boxes"),
                ];
                let _ = build(PivotTable::new("Sales", &desk.records, &fields, read))
                    .show(ui, &mut desk.state);
            },
            Desk {
                records,
                ..desk(layout(&["region"], &[], vec![boxes()]))
            },
        );
    harness.run_steps(3);
    harness
}

// RC-PIVOT-TABLE-2.7: size, sticky header, max height, loading and the empty text pass to the
// table unchanged.
#[test]
fn table_options_pass_through() {
    let rows = |harness: &Harness<'_, Desk>| harness.query_all_by_role(Role::Row).count();
    let all = passing(many_sales(), |table| table);
    assert!(
        rows(&all) > 40,
        "every region and the header and total: {}",
        rows(&all)
    );
    let mut held = passing(many_sales(), |table| {
        table.max_height(200.0).sticky_header(true)
    });
    assert!(rows(&held) < 15, "only the rows in view: {}", rows(&held));
    let header = held
        .get_by_role_and_label(Role::ColumnHeader, "Region")
        .rect();
    let row = held.get_by_role_and_label(Role::Row, "Region 00").rect();
    held.hover_at(row.center());
    held.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -120.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    });
    held.run_steps(3);
    let stuck = held
        .get_by_role_and_label(Role::ColumnHeader, "Region")
        .rect();
    assert!(
        (stuck.min - header.min).length() < 0.5,
        "the header sticks: {stuck:?} {header:?}"
    );
    let height = |harness: &Harness<'_, Desk>| {
        harness
            .get_by_role_and_label(Role::Row, "Region 01")
            .rect()
            .height()
    };
    let small = passing(many_sales(), |table| table.size(rusty_components::Size::Sm));
    assert!(
        height(&small) < height(&all),
        "{} {}",
        height(&small),
        height(&all)
    );
    let loading = passing(many_sales(), |table| table.loading(true));
    assert!(loading.query_all_by_label("Loading").count() > 0);
    assert!(
        loading
            .query_by_role_and_label(Role::Row, "Region 00")
            .is_none()
    );
    let empty = passing(Vec::new(), |table| table.empty_text("Nothing sold yet"));
    assert!(empty.query_all_by_label("Nothing sold yet").count() > 0);
}

// RC-PIVOT-TABLE-4.1: the table keeps the grid semantics: a tree grid with nested groups named
// by its label, the column groups' headers, a row header naming each row, and nested groups
// carrying their level and expanded state.
#[test]
fn the_pivot_reads_as_a_tree_grid() {
    let values = vec![boxes(), PivotValue::new("price", PivotAggregate::Average)];
    let mut harness = pivot_table(desk(layout(&["region", "fruit"], &["year"], values)));
    harness.run();
    harness.get_by_role_and_label(Role::TreeGrid, "Sales");
    for header in ["Year 2025", "Year 2026", "Sum of Boxes", "Average of Price"] {
        assert!(
            harness
                .query_all_by_role_and_label(Role::ColumnHeader, header)
                .count()
                > 0,
            "no column header {header}"
        );
    }
    let north = harness.get_by_role_and_label(Role::Row, "North");
    assert_eq!(north.accesskit_node().level(), Some(1));
    assert_eq!(north.accesskit_node().data().is_expanded(), Some(false));
    harness.get_by_role_and_label(Role::RowHeader, "North");
    harness
        .get_by_role_and_label(Role::Button, "Expand North")
        .click();
    harness.run();
    let north = harness.get_by_role_and_label(Role::Row, "North");
    assert_eq!(north.accesskit_node().data().is_expanded(), Some(true));
    let pear = harness.get_by_role_and_label(Role::Row, "Pear");
    assert_eq!(pear.accesskit_node().level(), Some(2));
    harness.get_by_role_and_label(Role::RowHeader, "Pear");
}

// RC-PIVOT-TABLE-1.4, RC-PIVOT-TABLE-2.3: a format may change while the revision of the records
// holds: the cells and the total both follow it.
#[test]
fn a_new_format_reaches_the_total_under_the_same_revision() {
    let records = sales();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(900.0, 900.0))
        .build_ui_state(
            move |ui, (unit, state): &mut (&'static str, PivotTableState)| {
                let unit = *unit;
                let fields = [
                    PivotField::new("region", "Region"),
                    PivotField::new("boxes", "Boxes")
                        .format(move |boxes| format!("{unit} {boxes}")),
                ];
                let _ = PivotTable::new("Sales", &records, &fields, read)
                    .revision(1)
                    .show(ui, state);
            },
            (
                "crates",
                PivotTableState::new(layout(&["region"], &[], vec![boxes()])),
            ),
        );
    harness.run();
    let drawn = |harness: &Harness<'_, _>, text: &str| {
        harness.output().shapes.iter().any(
            |shape| matches!(&shape.shape, egui::Shape::Text(drawn) if drawn.galley.text() == text),
        )
    };
    assert!(drawn(&harness, "crates 97") && drawn(&harness, "crates 167"));
    harness.state_mut().0 = "pallets";
    harness.run();
    assert!(drawn(&harness, "pallets 97"), "a cell");
    assert!(drawn(&harness, "pallets 167"), "the total");
    assert!(!drawn(&harness, "crates 167"));
}
