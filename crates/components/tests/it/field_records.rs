//! One field over records shown in turn: what a field takes as committed when the value it shows
//! is another record's, and what it commits when no focus is there to leave it.

use egui::{Event, Key, Role, Ui};
use egui_kittest::{Harness, kittest::Queryable as _};
use rusty_components::{
    Button, CascaderField, CascaderOption, CodeField, ColorField, Combobox, ComboboxField,
    ConditionBuilder, ConditionGroup, DateTimeField, Decimal, EditorStep, ExpressionField,
    FacetList, FacetOption, FilterBar, FilterCondition, FilterField, FilterFieldType,
    FilterOperator, FilterValue, FindBar, FormatToolbar, FourSidePropertyStrip, MaskedTextField,
    MultiDateField, NumberField, PeriodField, PickerEntry, PickerOption, PinInput, PropertyPanel,
    RelativeDateField, RichTextDocument, RichTextEditor, SelectField, StepColumn, StepListEditor,
    TagsInput, TextField, TransferItem, TransferList, ZoomControl,
};
use serde_json::json;

use super::drawing::painted_rects;
use super::support::{Drive as _, fruits, now, page_of, window_of};
use Act::{Key as KeyIn, Press};

/// Two records of one value each, one of them shown, and what the field over them reported.
struct Records<T> {
    values: [T; 2],
    shown: usize,
    commits: Vec<T>,
    changes: usize,
}

/// Draws the field over a value, with its restore button; tells whether it changed and committed.
type Show<T> = fn(&mut Ui, &mut T) -> (bool, bool);

fn records<T: Clone + 'static>(values: [T; 2], show: Show<T>) -> Harness<'static, Records<T>> {
    let mut harness = page_of(
        Records {
            values,
            shown: 0,
            commits: Vec::new(),
            changes: 0,
        },
        move |ui, records: &mut Records<T>| {
            for (at, name) in ["First", "Second"].into_iter().enumerate() {
                if ui.add(Button::new(name)).clicked() {
                    records.shown = at;
                }
            }
            let value = &mut records.values[records.shown];
            let (changed, committed) = show(ui, value);
            records.changes += usize::from(changed);
            if committed {
                records.commits.push(value.clone());
            }
        },
    );
    harness.run();
    harness
}

/// Shows the second record, which is no edit: nothing to restore, and focusing the field and
/// leaving it commits nothing, with Escape or without.
fn assert_another_record_is_no_edit<T: Clone + PartialEq + std::fmt::Debug + 'static>(
    values: &[T; 2],
    (role, label): (Role, &str),
    show: Show<T>,
) {
    let mut harness = records(values.clone(), show);
    harness.click(Role::Button, "Second").run();
    assert!(
        !harness.shows(Role::Button, "Restore Field"),
        "another record is no edit"
    );
    harness.focus(role, label).run();
    harness.focus(Role::Button, "First").run();
    harness.run();
    assert_eq!(harness.state().commits, [], "leaving commits nothing");
    assert_eq!(harness.state().values, *values, "both records stand");
    harness.focus(role, label).run();
    harness.press(Key::Escape).run();
    harness.focus(Role::Button, "First").run();
    assert_eq!(harness.state().commits, [], "nor does it after Escape");
    assert_eq!(harness.state().values, *values, "Escape kept both records");
}

fn text_field(ui: &mut Ui, value: &mut String) -> (bool, bool) {
    let shown = TextField::new("Field", value)
        .show_restore_button(true)
        .show(ui);
    (shown.changed, shown.committed.is_some())
}

fn code_field(ui: &mut Ui, value: &mut String) -> (bool, bool) {
    let shown = CodeField::new("Field", value)
        .show_restore_button(true)
        .show(ui);
    (shown.changed, shown.committed.is_some())
}

fn document(text: &str) -> RichTextDocument {
    RichTextDocument::from_json(json!({
        "type": "doc",
        "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": text }] }],
    }))
    .unwrap_or_default()
}

fn rich_text(ui: &mut Ui, value: &mut RichTextDocument) -> (bool, bool) {
    let shown = RichTextEditor::new("Field", value)
        .show_restore_button(true)
        .toolbar(|ui, editor| FormatToolbar::new().show(ui, editor))
        .show(ui);
    (shown.changed, shown.committed.is_some())
}

// RC-TEXT-FIELD-2.1: a text changed while no edit was under way is the committed one, so Escape
// and leaving never bring back another record's.
#[test]
fn a_text_field_takes_another_records_text_as_committed() {
    assert_another_record_is_no_edit(
        &["alpha", "beta"].map(str::to_owned),
        (Role::TextInput, "Field"),
        text_field,
    );
}

// RC-MASKED-TEXT-FIELD-1.1: the same through a mask.
#[test]
fn a_masked_field_takes_another_records_text_as_committed() {
    assert_another_record_is_no_edit(
        &["12", "34"].map(str::to_owned),
        (Role::TextInput, "Field"),
        |ui, value| {
            let shown = MaskedTextField::new("Field", value, "99")
                .show_restore_button(true)
                .show(ui);
            (shown.text.changed, shown.committed.is_some())
        },
    );
}

// RC-TEXT-FIELD-2.1: Escape still puts back the text the record had when its edit began.
#[test]
fn escape_reverts_to_the_shown_records_text() {
    let mut harness = records(["alpha", "beta"].map(str::to_owned), text_field);
    harness.click(Role::Button, "Second").run();
    let field = harness.get_by_role_and_label(Role::TextInput, "Field");
    field.focus();
    field.type_text("!");
    harness.run();
    assert!(harness.shows(Role::Button, "Restore Field"));
    harness.press(Key::Escape).run();
    assert_eq!(harness.state().values, ["alpha", "beta"]);
}

// RC-CODE-EDITOR-11.1: a text changed while no edit was under way is the committed one.
#[test]
fn a_code_field_takes_another_records_text_as_committed() {
    assert_another_record_is_no_edit(
        &["alpha", "beta"].map(str::to_owned),
        (Role::MultilineTextInput, "Field"),
        code_field,
    );
}

// RC-PIN-INPUT-2.7: a code changed while no edit was under way is the committed one.
#[test]
fn a_pin_input_takes_another_records_code_as_committed() {
    assert_another_record_is_no_edit(
        &["12", "34"].map(str::to_owned),
        (Role::TextInput, "Character 2 of 2"),
        |ui, value| {
            let shown = PinInput::new("Field", value, 2)
                .show_restore_button(true)
                .show(ui);
            (shown.changed, shown.committed.is_some())
        },
    );
}

// RC-RICH-TEXT-EDITOR-4.2: a document changed while no edit was under way is the committed one.
#[test]
fn a_rich_text_editor_takes_another_records_document_as_committed() {
    assert_another_record_is_no_edit(
        &["alpha", "beta"].map(document),
        (Role::MultilineTextInput, "Field"),
        rich_text,
    );
}

// RC-TAGS-INPUT-1.1: tags changed while no edit was under way are the committed ones.
#[test]
fn a_tags_input_takes_another_records_tags_as_committed() {
    assert_another_record_is_no_edit(
        &["a", "b"].map(|tag| vec![tag.to_owned()]),
        (Role::TextInput, "Field"),
        |ui, value| {
            let shown = TagsInput::new("Field", value)
                .show_restore_button(true)
                .show(ui);
            (shown.changed, shown.committed.is_some())
        },
    );
}

// RC-DATE-TIME-FIELD-1.3: a date changed while no edit was under way is the committed one.
#[test]
fn a_date_field_takes_another_records_date_as_committed() {
    assert_another_record_is_no_edit(
        &["2026-03-05", "2026-04-06"].map(|date| Some(date.to_owned())),
        (Role::SpinButton, "Day, Field"),
        |ui, value| {
            let shown = DateTimeField::date("Field", value).show(ui);
            (shown.changed, shown.committed)
        },
    );
}

// RC-NUMBER-FIELD-4.3: a number changed while no edit was under way is the committed one.
#[test]
fn a_number_field_takes_another_records_number_as_committed() {
    assert_another_record_is_no_edit(
        &[1, 2].map(|number| Some(Decimal::from(number))),
        (Role::SpinButton, "Field"),
        |ui, value| {
            let shown = NumberField::new("Field", value).show(ui);
            (shown.response.changed(), shown.committed)
        },
    );
}

// RC-CODE-EDITOR-11.1: an edit of the second record goes back to that record's text.
#[test]
fn restore_puts_back_the_shown_records_text() {
    let mut harness = records(["alpha", "beta"].map(str::to_owned), code_field);
    harness.click(Role::Button, "Second").run();
    harness.focus(Role::MultilineTextInput, "Field").run();
    harness.event(Event::Text("x".to_owned()));
    harness.run();
    assert_ne!(harness.state().values[1], "beta");
    harness.click(Role::Button, "Restore Field").run();
    assert_eq!(harness.state().values, ["alpha", "beta"]);
}

/// Sets the first record's text as assistive technology does, without focus: it commits at once.
fn assert_a_set_text_commits(role: Role, show: Show<String>) {
    let mut harness = records(["alpha", "beta"].map(str::to_owned), show);
    harness
        .get_by_role_and_label(role, "Field")
        .set_text_value_accesskit("zeta");
    harness.run();
    assert_eq!(harness.state().values[0], "zeta", "the text set");
    assert_eq!(harness.state().commits, ["zeta"], "and committed");
}

// RC-TEXT-FIELD-2.1, RC-EXPRESSION-FIELD-1.3, RC-CODE-EDITOR-11.1: a text that assistive
// technology sets without focus commits at once.
#[test]
fn a_text_set_without_focus_commits() {
    assert_a_set_text_commits(Role::TextInput, text_field);
    assert_a_set_text_commits(Role::TextInput, |ui, value| {
        let shown = ExpressionField::new("Field", value).show(ui);
        (shown.changed, shown.committed.is_some())
    });
    assert_a_set_text_commits(Role::MultilineTextInput, code_field);
}

// RC-RICH-TEXT-EDITOR-4.2: Tab reaches the restore button of an edited document, which stays,
// and Enter on it puts the document back and returns to the text.
#[test]
fn the_keyboard_reaches_the_rich_text_restore_button() {
    let mut harness = records(["alpha", "beta"].map(document), |ui, value| {
        let shown = RichTextEditor::new("Field", value)
            .show_restore_button(true)
            .show(ui);
        (shown.changed, shown.committed.is_some())
    });
    let text = harness.get_by_role_and_label(Role::MultilineTextInput, "Field");
    text.focus();
    text.type_text("x");
    harness.run();
    assert_ne!(harness.state().values[0], document("alpha"));
    harness.press(Key::Tab).run();
    assert_eq!(harness.state().commits, [], "still inside the field");
    assert!(harness.has_focus(Role::Button, "Restore Field"));
    harness.press(Key::Enter).run();
    harness.run();
    assert_eq!(harness.state().values[0], document("alpha"));
    assert!(harness.has_focus(Role::MultilineTextInput, "Field"));
}

/// One step a user takes to change a value.
enum Act {
    Press(Role, &'static str),
    Key(Role, &'static str, Key),
}

/// Draws a widget over a value; tells what its own `changed` and its response's say.
type Tells<T> = fn(&mut Ui, &mut T) -> (bool, bool);

/// Changes the value by `acts` and expects the response to say so in the frames `changed` does.
fn assert_a_change_marks_the_response<T: 'static>(
    name: &str,
    value: T,
    acts: &[Act],
    show: Tells<T>,
) {
    let mut harness = window_of(
        egui::vec2(800.0, 700.0),
        (value, Vec::new()),
        move |ui, (value, told): &mut (T, Vec<(bool, bool)>)| {
            let tells = show(ui, value);
            if tells != (false, false) {
                told.push(tells);
            }
        },
    );
    harness.run();
    for act in acts {
        match act {
            Act::Press(role, label) => harness.click(*role, label).run(),
            Act::Key(role, label, key) => {
                harness.focus(*role, label).run();
                harness.press(*key).run()
            }
        };
        harness.run();
    }
    let told = &harness.state().1;
    assert!(!told.is_empty(), "{name}: the value changes");
    assert!(
        told.iter().all(|told| *told == (true, true)),
        "{name}: {told:?}"
    );
}

// RC-FIELD-1.11: a widget that edits its value marks its response changed, as egui's own do.
#[test]
fn a_changed_value_marks_the_response() {
    let text = |text: &str| Some(text.to_owned());
    let fruits = || {
        ["Pear", "Plum"]
            .map(|name| PickerEntry::Option(PickerOption::new(name.to_lowercase(), name)))
    };
    let check = assert_a_change_marks_the_response::<Option<String>>;
    check(
        "select",
        None,
        &[
            Press(Role::ComboBox, "Field"),
            Press(Role::ListBoxOption, "Plum"),
        ],
        |ui, value| {
            let options = ["Pear", "Plum"]
                .map(|name| PickerEntry::Option(PickerOption::new(name.to_lowercase(), name)));
            let shown = SelectField::single("Field", value)
                .options(options)
                .show(ui);
            (shown.changed, shown.response.changed())
        },
    );
    check(
        "color",
        text("#3366ff"),
        &[Press(Role::Button, "Field"), Press(Role::Button, "Clear")],
        |ui, value| {
            let shown = ColorField::new("Field", value).show(ui);
            (shown.changed, shown.response.changed())
        },
    );
    check(
        "date",
        text("2026-03-06"),
        &[KeyIn(Role::SpinButton, "Day, Field", Key::ArrowUp)],
        |ui, value| {
            let shown = DateTimeField::date("Field", value).show(ui);
            (shown.changed, shown.response.changed())
        },
    );
    check(
        "relative date",
        None,
        &[
            Press(Role::ComboBox, "Field"),
            Press(Role::ListBoxOption, "Tomorrow"),
        ],
        |ui, value| {
            let shown = RelativeDateField::date("Field", value).now(now()).show(ui);
            (shown.changed, shown.response.changed())
        },
    );
    check(
        "period",
        text("2026-03"),
        &[
            Press(Role::Button, "Field"),
            Press(Role::ListBoxOption, "July 2026"),
        ],
        |ui, value| {
            let shown = PeriodField::month("Field", value).show(ui);
            (shown.changed, shown.response.changed())
        },
    );
    assert_a_change_marks_the_response(
        "combobox",
        (fruits().to_vec(), None),
        &[
            Press(Role::Button, "Show suggestions"),
            Press(Role::ListBoxOption, "Plum"),
        ],
        |ui, (fruits, value)| {
            let shown = Combobox::single("fruit", value)
                .label("Field")
                .items(fruits.clone())
                .show(ui);
            (shown.changed.is_some(), shown.response.changed())
        },
    );
    assert_a_change_marks_the_response(
        "cascader",
        Some(vec!["north".to_owned()]),
        &[
            Press(Role::Button, "Field"),
            Press(Role::ListBoxOption, "South"),
        ],
        |ui, value| {
            let options = [
                CascaderOption::new("north", "North"),
                CascaderOption::new("south", "South"),
            ];
            let shown = CascaderField::new("Field", value)
                .options(&options)
                .show(ui);
            (shown.changed, shown.response.changed())
        },
    );
    assert_a_change_marks_the_response(
        "dates",
        vec!["2026-03-09".to_owned()],
        &[Press(Role::Button, "Remove Mar 9, 2026")],
        |ui, value| {
            let shown = MultiDateField::new("Field", value).show(ui);
            (shown.changed, shown.response.changed())
        },
    );
}

// RC-FIELD-1.11: the controls that edit more than one value mark theirs too.
#[test]
fn a_changed_list_marks_the_response() {
    assert_a_change_marks_the_response(
        "zoom",
        100.0,
        &[Press(Role::Button, "Zoom out")],
        |ui, value| {
            let shown = ZoomControl::new(value).show(ui);
            (shown.requested.is_some(), shown.response.changed())
        },
    );
    assert_a_change_marks_the_response(
        "sides",
        ["1", "2", "3", "4"].map(str::to_owned),
        &[KeyIn(Role::TextInput, "Field top", Key::Backspace)],
        |ui, value| {
            PropertyPanel::new("panel")
                .label("Panel")
                .show(ui, |ui| {
                    let shown = FourSidePropertyStrip::new("Field", value).show(ui);
                    (shown.changed, shown.response.changed())
                })
                .inner
        },
    );
    assert_a_change_marks_the_response(
        "facets",
        Vec::new(),
        &[Press(Role::CheckBox, "Done")],
        |ui, value| {
            let options = [FacetOption::new("done", "Done")];
            let shown = FacetList::new("facet", "Field", &options).show(ui, value);
            (shown.changed, shown.response.changed())
        },
    );
    assert_a_change_marks_the_response(
        "transfer",
        Vec::new(),
        &[Press(Role::Button, "Move all to Chosen")],
        |ui, value| {
            let items = [TransferItem::new("pear", "Pear")];
            let shown = TransferList::new("fruit", "Field", &items).show(ui, value);
            (shown.changed, shown.response.changed())
        },
    );
    assert_a_change_marks_the_response(
        "steps",
        vec![EditorStep::new("one")],
        &[Press(Role::Button, "Add step")],
        |ui, value| {
            let columns = [StepColumn::new("action", "Action")];
            let shown = StepListEditor::new("steps", &columns).show(ui, value);
            (shown.changed, shown.response.changed())
        },
    );
    let name = || vec![FilterField::new("name", "Name", FilterFieldType::Text)];
    assert_a_change_marks_the_response(
        "filters",
        (
            name(),
            vec![FilterCondition {
                field: "name".to_owned(),
                operator: FilterOperator::Contains,
                value: FilterValue::Text("a".to_owned()),
            }],
        ),
        &[Press(Role::Button, "Remove filter Name contains a")],
        |ui, (fields, value)| {
            let shown = FilterBar::new("filters", fields, value).show(ui);
            (shown.changed, shown.response.changed())
        },
    );
    assert_a_change_marks_the_response(
        "conditions",
        (name(), ConditionGroup::new("root")),
        &[Press(Role::Button, "Add rule")],
        |ui, (fields, value)| {
            let shown = ConditionBuilder::new("conditions", fields, value).show(ui);
            (shown.changed, shown.response.changed())
        },
    );
    assert_a_change_marks_the_response(
        "find",
        "ab".to_owned(),
        &[KeyIn(Role::SearchInput, "Find", Key::Backspace)],
        |ui, value| {
            let shown = FindBar::new(value).show(ui);
            (shown.query_changed, shown.response.changed())
        },
    );
}

// RC-SELECT-FIELD-1.2, RC-COMBOBOX-8.1: a value the host loads later or another record's is no
// edit; the reader's pick is one until the host commits it.
#[test]
fn select_and_combobox_fields_take_a_loaded_value_as_committed() {
    type Draw = fn(&mut egui::Ui, &mut Option<String>);
    let draws: [(&str, Role, &str, Draw); 2] = [
        ("select", Role::ComboBox, "Fruit", |ui, value| {
            let _ = SelectField::single("Fruit", value)
                .options(fruits())
                .show(ui);
        }),
        ("combobox", Role::Button, "Show suggestions", |ui, value| {
            let combobox = Combobox::single("fruit", value).default_items(fruits());
            let _ = ComboboxField::new("Fruit", combobox).show(ui);
        }),
    ];
    for (name, role, opener, draw) in draws {
        let mut harness = page_of(None, draw);
        harness.run();
        let edited = |harness: &Harness<'_, Option<String>>| {
            let dirty = rusty_theme::Theme::of_ctx(&harness.ctx)
                .tokens
                .dirty
                .color();
            let rects = painted_rects(&harness.output().shapes);
            rects.iter().any(|rect| rect.stroke.color == dirty)
        };
        for value in ["apple", "banana"] {
            *harness.state_mut() = Some(value.to_owned());
            harness.run();
            assert!(!edited(&harness), "{name}: {value} was loaded");
        }
        harness.click(role, opener).run();
        harness.click(Role::ListBoxOption, "Cherry").run();
        assert!(edited(&harness), "{name}: Cherry was picked");
    }
}
