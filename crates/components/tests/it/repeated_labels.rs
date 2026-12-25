//! Two widgets of one label under one parent: each keeps its own id, state and value.

use std::collections::BTreeSet;

use egui::{Event, Key, Role, Shape, Ui, Widget as _, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    AssetPicker, AttachmentData, AttachmentList, ColorField, ColorSwatchPicker, DateTimeField,
    FileUpload, FindBar, FourSidePropertyStrip, GridSizePicker, InlineEdit, InlineTextField, Input,
    InputGroup, MaskedTextField, NavigationLink, NavigationMenu, NumberField, PeoplePicker,
    Problem, ProblemList, PropertyCard, PropertyGroup, PropertyRow, PropertySection, SearchField,
    SearchPane, Section, SelectField, SwatchItem, Tag, TagGroup, TagsInput, TextField, Textarea,
};

use super::support::Drive as _;

type Show = fn(&mut Ui);

/// The widgets that take their id from their label, with the label each has by default.
const WIDGETS: &[(&str, Show)] = &[
    ("AssetPicker", |ui| {
        AssetPicker::new("Pictures").show(ui);
    }),
    ("AttachmentList", |ui| {
        let files = [AttachmentData::new("a", "notes.txt", "text/plain")];
        AttachmentList::new(&files).removes(true).show(ui);
    }),
    ("ColorField", |ui| {
        ColorField::new("Accent", &mut None).show(ui);
    }),
    ("ColorSwatchPicker", |ui| {
        ColorSwatchPicker::new(&mut None)
            .item(SwatchItem::new("#ff0000"))
            .item(SwatchItem::new("#00ff00"))
            .show(ui);
    }),
    ("DateTimeField", |ui| {
        DateTimeField::date("Day", &mut None).show(ui);
    }),
    ("FileUpload", |ui| {
        FileUpload::new("Files").show(ui);
    }),
    ("FindBar", |ui| {
        FindBar::new(&mut String::new()).show(ui);
    }),
    ("FourSidePropertyStrip", |ui| {
        FourSidePropertyStrip::new("Margin", &mut Default::default()).show(ui);
    }),
    ("GridSizePicker", |ui| {
        GridSizePicker::new().show(ui);
    }),
    ("InlineEdit", |ui| {
        InlineEdit::new("Title", "Notes").show(ui);
    }),
    ("InlineTextField", |ui| {
        InlineTextField::new("Name", "Notes").show(ui);
    }),
    ("Input", |ui| {
        Input::new(&mut String::new()).label("Name").ui(ui);
    }),
    ("InputGroup", |ui| {
        InputGroup::input(&mut String::new()).label("Amount").ui(ui);
    }),
    ("MaskedTextField", |ui| {
        MaskedTextField::new("Phone", &mut String::new(), "999-999").show(ui);
    }),
    ("NavigationMenu", |ui| {
        NavigationMenu::new("Main").show(ui, |menu| {
            menu.link(NavigationLink::new("Guide").url("https://example.com/a"));
        });
    }),
    ("NumberField", |ui| {
        NumberField::new("Count", &mut None).show(ui);
    }),
    ("PeoplePicker", |ui| {
        PeoplePicker::single("Owner", &mut None).show(ui);
    }),
    ("ProblemList", |ui| {
        let problems = [Problem::new("a", "Missing title.")];
        ProblemList::new()
            .problems(&problems)
            .actions(true)
            .show(ui);
    }),
    ("PropertyCard", |ui| {
        PropertyCard::new("Shadow").show(ui, |ui| ui.label("Body"));
    }),
    ("PropertyGroup", |ui| {
        PropertyGroup::new().show(ui, |ui| {
            PropertyRow::new("Width").show(ui, |ui| {
                Input::new(&mut String::new()).label("Width").ui(ui);
            });
        });
    }),
    ("PropertySection", |ui| {
        PropertySection::new("Layout").show(ui, |ui| ui.label("Body"));
    }),
    ("SearchField", |ui| {
        SearchField::new("Search", &mut String::new()).show(ui);
    }),
    ("SearchPane", |ui| {
        SearchPane::new(&mut String::new(), &[], &mut None).show(ui);
    }),
    ("SelectField", |ui| {
        SelectField::single("Fruit", &mut None).show(ui);
    }),
    ("TagGroup", |ui| {
        let tags = [Tag::new("a", "One"), Tag::new("b", "Two")];
        TagGroup::new("Labels").show(ui, &tags, &mut BTreeSet::new());
    }),
    ("TagsInput", |ui| {
        TagsInput::new("Labels", &mut vec!["one".to_owned()]).show(ui);
    }),
    ("TextField", |ui| {
        TextField::new("Name", &mut String::new()).show(ui);
    }),
    ("Textarea", |ui| {
        Textarea::new(&mut String::new()).label("Note").ui(ui);
    }),
    #[cfg(feature = "code")]
    ("CodeEditor", |ui| {
        rusty_components::CodeEditor::new(&mut "let a = 1;".to_owned())
            .label("Code")
            .show(ui);
    }),
    #[cfg(feature = "code")]
    ("CodeField", |ui| {
        rusty_components::CodeField::new("Source", &mut String::new()).show(ui);
    }),
    #[cfg(feature = "math")]
    ("MathField", |ui| {
        rusty_components::MathField::new("Equation", &mut "a + b".to_owned()).show(ui);
    }),
    #[cfg(feature = "rich-text")]
    ("RichTextEditor", |ui| {
        let mut document = rusty_components::RichTextDocument::empty();
        rusty_components::RichTextEditor::new("Notes", &mut document).show(ui);
    }),
    #[cfg(feature = "compare")]
    ("TextDiff", |ui| {
        rusty_components::TextDiff::new("one\ntwo", "one\nthree").show(ui);
    }),
    #[cfg(feature = "data-views")]
    ("Board", |ui| {
        let columns = [rusty_components::BoardColumn::new("todo", "To do")];
        rusty_components::Board::new(
            "Chores",
            &columns,
            &["Apples"],
            |card| (*card).to_owned(),
            |_| "todo".to_owned(),
        )
        .show(ui, |ui, card, _| {
            ui.label(*card);
        });
    }),
    #[cfg(feature = "data-views")]
    ("CalendarView", |ui| {
        let mut state =
            rusty_components::CalendarViewState::new(rusty_components::Date::from_days(20_000));
        rusty_components::CalendarView::new("Team", &[], &mut state).show(ui);
    }),
    #[cfg(feature = "data-views")]
    ("DashboardGrid", |ui| {
        let mut layout = vec![rusty_components::DashboardItem::new("a", 0, 0, 2, 1)];
        rusty_components::DashboardGrid::new("Overview", &mut layout)
            .editing(true)
            .show(ui, |ui, item| {
                ui.label(&item.id);
            });
    }),
    #[cfg(feature = "data-views")]
    ("RelationMatrix", |ui| {
        let items = [rusty_components::MatrixItem::new("a", "Item")];
        rusty_components::RelationMatrix::new("Coverage", &items, &items, &[]).show(ui);
    }),
    #[cfg(feature = "data-views")]
    ("PivotTable", |ui| {
        use rusty_components::{CellValue, PivotField, PivotLayout, PivotTable, PivotTableState};
        let fields = [PivotField::new("n", "Number")];
        let layout = PivotLayout {
            rows: vec!["n".to_owned()],
            ..PivotLayout::default()
        };
        PivotTable::new("Sales", &[1.0, 2.0], &fields, |row: &f64, _: &str| {
            CellValue::from(*row)
        })
        .show(ui, &mut PivotTableState::new(layout));
    }),
    #[cfg(feature = "data-views")]
    ("Table", |ui| {
        use rusty_components::{CellValue, Table, TableColumn, TableState};
        let rows = ["Apples".to_owned()];
        let columns = [TableColumn::new("name", "Name", |row: &String| {
            CellValue::from(row.as_str())
        })];
        Table::new("Fruit", &rows, &columns, Clone::clone).show(ui, &mut TableState::default());
    }),
    #[cfg(feature = "data-views")]
    ("Timeline", |ui| {
        let day = rusty_components::Date::from_days(20_000);
        let rows = [rusty_components::TimelineRow::new("row", "Row")];
        let items = [rusty_components::TimelineItem::bar(
            "a", "row", "Bar", day, day,
        )];
        rusty_components::Timeline::new("Plan", &rows, &items).show(ui);
    }),
    #[cfg(feature = "canvas")]
    ("DiagramCanvas", |ui| {
        rusty_components::DiagramCanvas::new("Plant", &mut Vec::new(), &mut Vec::new()).show(ui);
    }),
    #[cfg(feature = "canvas")]
    ("StateMachineGraph", |ui| {
        let mut states = vec![rusty_components::StateMachineState::new("a", "Draft")];
        rusty_components::StateMachineGraph::new(&mut states, &mut Vec::new()).show(ui);
    }),
    #[cfg(feature = "canvas")]
    ("StateMachineSequence", |ui| {
        let states = [rusty_components::StateMachineState::new("a", "Draft")];
        rusty_components::StateMachineSequence::new(&states, &[]).show(ui);
    }),
];

/// egui's warnings that two widgets share an id, which a debug build paints over them.
fn id_clashes(harness: &Harness<'_>) -> Vec<String> {
    fn texts(shape: &Shape, found: &mut Vec<String>) {
        if let Shape::Vec(shapes) = shape {
            for shape in shapes {
                texts(shape, found);
            }
        } else if let Shape::Text(text) = shape
            && text.galley.text().contains(" use of ")
        {
            found.push(text.galley.text().to_owned());
        }
    }
    let mut found = Vec::new();
    for clipped in &harness.output().shapes {
        texts(&clipped.shape, &mut found);
    }
    found
}

fn twice(show: impl Fn(&mut Ui) + 'static) -> Harness<'static> {
    let mut harness = Harness::builder()
        .with_size(vec2(900.0, 1600.0))
        .build_ui(move |ui| {
            show(ui);
            show(ui);
        });
    harness.run_steps(4);
    harness
}

// RC-FIELD-6.8: a widget named by its label, drawn twice under one parent, is two widgets to egui.
#[test]
fn two_widgets_of_one_label_have_ids_of_their_own() {
    let same_salt = twice(|ui| {
        TextField::new("Name", &mut String::new())
            .id_salt("record")
            .show(ui);
    });
    assert!(!id_clashes(&same_salt).is_empty(), "a clash is seen");
    let clashing: Vec<_> = WIDGETS
        .iter()
        .map(|(name, show)| (name, id_clashes(&twice(show))))
        .filter(|(_, clashes)| !clashes.is_empty())
        .collect();
    assert!(clashing.is_empty(), "{clashing:?}");
}

/// Two values under fields of one label, and what the draw does with them.
struct Pair {
    values: [String; 2],
    draw: fn(&mut Ui, &mut [String; 2]),
}

fn pair(draw: fn(&mut Ui, &mut [String; 2])) -> Harness<'static, Pair> {
    let mut harness = Harness::new_ui_state(
        |ui, pair: &mut Pair| (pair.draw)(ui, &mut pair.values),
        Pair {
            values: ["Anna", "Boris"].map(str::to_owned),
            draw,
        },
    );
    harness.run();
    harness
}

fn click_nth(harness: &mut Harness<'_, Pair>, nth: usize) {
    let fields: Vec<_> = harness
        .get_all_by_role_and_label(Role::TextInput, "Name")
        .collect();
    fields[nth].click();
    drop(fields);
    harness.run();
}

// RC-FIELD-6.8, RC-TEXT-FIELD-1.4: two fields of one label, side by side or each in a group of its
// own, take a click, typing and Escape apart.
#[test]
fn two_text_fields_of_one_label_edit_their_own_values() {
    let draws: [fn(&mut Ui, &mut [String; 2]); 3] = [
        |ui, values| {
            for value in values {
                TextField::new("Name", value).show(ui);
            }
        },
        |ui, values| {
            for value in values {
                ui.horizontal(|ui| TextField::new("Name", value).show(ui));
            }
        },
        |ui, values| {
            for (value, title) in values.iter_mut().zip(["Billing", "Shipping"]) {
                Section::new(title).show(ui, |_| {}, |ui| TextField::new("Name", value).show(ui));
            }
        },
    ];
    for draw in draws {
        let mut harness = pair(draw);
        for (nth, expected) in [["AnnaX", "Boris"], ["AnnaX", "BorisX"]].iter().enumerate() {
            click_nth(&mut harness, nth);
            harness.press(Key::End).run();
            harness.event(Event::Text("X".to_owned()));
            harness.run();
            assert_eq!(harness.state().values, *expected);
        }
        harness.press(Key::Escape).run();
        assert_eq!(harness.state().values, ["AnnaX", "Boris"]);
    }
}

// RC-FIELD-6.8: fields of two kinds with one label open and pick apart.
#[test]
fn a_select_and_a_color_field_of_one_label_open_apart() {
    let mut harness = Harness::new_ui(|ui| {
        SelectField::single("Color", &mut None)
            .options(super::support::fruits())
            .show(ui);
        ColorField::new("Color", &mut None).show(ui);
    });
    harness.run();
    let select = harness.get_by_role_and_label(Role::ComboBox, "Color");
    select.click();
    harness.run();
    let expanded: Vec<_> = harness
        .get_all_by_label("Color")
        .filter_map(|node| node.accesskit_node().data().is_expanded())
        .collect();
    assert_eq!(expanded, [true, false]);
}
