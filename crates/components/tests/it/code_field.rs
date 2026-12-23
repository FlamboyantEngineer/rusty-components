//! Behaviour of the code field (the code editor as a field), driven through its accessibility
//! tree by role and label, with keys and typing as a user would.

use std::sync::LazyLock;

use egui::{Event, Key, Modifiers, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{CodeField, Input, JsonSchema};

#[derive(Default)]
struct Settings {
    text: String,
    other: String,
    committed: Vec<String>,
    dirty: bool,
}

fn harness(
    text: &str,
    build: impl Fn(CodeField<'_>) -> CodeField<'_> + 'static,
) -> Harness<'static, Settings> {
    Harness::new_ui_state(
        move |ui, settings: &mut Settings| {
            let response = build(CodeField::new("Settings", &mut settings.text)).show(ui);
            settings.committed.extend(response.committed);
            settings.dirty = response.dirty;
            ui.add(Input::new(&mut settings.other).label("Other"));
        },
        Settings {
            text: text.to_owned(),
            ..Settings::default()
        },
    )
}

fn json() -> impl Fn(CodeField<'_>) -> CodeField<'_> + 'static {
    |field| field.language("json")
}

fn source(harness: &Harness<'_, Settings>) -> bool {
    harness
        .get_by_role_and_label(Role::MultilineTextInput, "Settings")
        .accesskit_node()
        .data()
        .invalid()
        .is_some()
}

fn type_text(harness: &mut Harness<'_, Settings>, text: &str) {
    for c in text.chars() {
        harness.event(Event::Text(c.to_string()));
        harness.run();
    }
}

fn focus_end(harness: &mut Harness<'_, Settings>) {
    harness
        .get_by_role_and_label(Role::MultilineTextInput, "Settings")
        .focus();
    harness.run();
    harness.key_press_modifiers(Modifiers::CTRL, Key::End);
    harness.run();
}

// RC-CODE-EDITOR-8.1, 9.1: the text area is named by the field's label; text that does not parse
// makes the field invalid, naming the line and column where parsing stopped.
#[test]
fn invalid_json_names_its_place() {
    let harness = harness("{\n  \"a\": 1,\n}", json());
    assert!(
        harness
            .query_by_label("Enter valid JSON: check line 3, column 1.")
            .is_some()
    );
    assert!(source(&harness));
}

// RC-CODE-EDITOR-9.1: blank text parses as no value, valid unless the field is required.
#[test]
fn blank_text_is_valid_unless_required() {
    let optional = harness("  ", json());
    assert!(!source(&optional));
    let required = harness("", |field| field.language("json").required(true));
    assert!(
        required
            .get_by_role_and_label(Role::MultilineTextInput, "Settings")
            .accesskit_node()
            .is_required()
    );
}

// RC-CODE-EDITOR-9.3: the place where parsing stopped is a problem F8 selects.
#[test]
fn the_parse_error_is_marked() {
    let mut harness = harness("[1, }", json());
    focus_end(&mut harness);
    harness.key_press_modifiers(Modifiers::CTRL, Key::Home);
    harness.run();
    harness.key_press(Key::F8);
    harness.run();
    assert!(
        harness
            .get_by_role(Role::Tooltip)
            .query_by_label("Enter valid JSON: check line 1, column 5.")
            .is_some()
    );
}

// RC-CODE-EDITOR-10.1: Format lays valid text out and commits it; it is disabled once the text is
// formatted, and a read-only field shows none.
#[test]
fn format_lays_out_and_commits() {
    let mut harness = harness(r#"{"a":[1,2],"b":{}}"#, json());
    harness
        .get_by_role_and_label(Role::Button, "Format")
        .click();
    harness.run();
    assert_eq!(
        harness.state().text,
        "{\n  \"a\": [\n    1,\n    2\n  ],\n  \"b\": {}\n}"
    );
    assert_eq!(harness.state().committed.len(), 1);
    assert!(
        harness
            .get_by_role_and_label(Role::Button, "Format")
            .accesskit_node()
            .is_disabled()
    );
    let read_only = harness_read_only();
    assert!(read_only.query_by_label("Format").is_none());
}

fn harness_read_only() -> Harness<'static, Settings> {
    harness("[1]", |field| field.language("json").read_only(true))
}

// RC-CODE-EDITOR-10.1: Format is disabled while the text does not parse.
#[test]
fn format_waits_for_valid_text() {
    let harness = harness("[1,", json());
    assert!(
        harness
            .get_by_role_and_label(Role::Button, "Format")
            .accesskit_node()
            .is_disabled()
    );
}

// RC-CODE-EDITOR-11.1: the field commits when focus leaves it; the restore button of a dirty
// field puts the committed text back.
#[test]
fn commit_on_leave_and_restore() {
    let mut harness = harness("[1]", |field| {
        field.language("json").show_restore_button(true)
    });
    focus_end(&mut harness);
    type_text(&mut harness, " ");
    assert!(harness.state().dirty);
    harness
        .get_by_role_and_label(Role::Button, "Restore Settings")
        .click();
    harness.run();
    assert_eq!(harness.state().text, "[1]");
    assert!(!harness.state().dirty);
    type_text(&mut harness, ",2");
    harness.get_by_label("Other").focus();
    harness.run();
    assert_eq!(harness.state().committed, ["[1],2"]);
    assert!(!harness.state().dirty);
}

// RC-CODE-EDITOR-11.3: a read-only field keeps its text and is never dirty.
#[test]
fn read_only_is_never_dirty() {
    let mut harness = harness_read_only();
    focus_end(&mut harness);
    type_text(&mut harness, "x");
    assert_eq!(harness.state().text, "[1]");
    assert!(!harness.state().dirty);
}

// RC-CODE-EDITOR-14.1: a JSON field pairs brackets and keeps the indentation on Enter.
#[test]
fn json_editing_pairs_and_indents() {
    let mut harness = harness("", |field| field.language("json").auto_close_brackets(true));
    focus_end(&mut harness);
    type_text(&mut harness, "{");
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().text, "{\n  \n}");
}

fn plan_schema() -> JsonSchema {
    JsonSchema::object()
        .property(
            "beds",
            JsonSchema::integer()
                .maximum(20.0)
                .description("How many beds"),
        )
        .property(
            "soil",
            JsonSchema::string()
                .enumeration(["loam", "clay"])
                .description("Bed soil"),
        )
        .required(["name"])
}

fn with_schema() -> impl Fn(CodeField<'_>) -> CodeField<'_> + 'static {
    static SCHEMA: LazyLock<JsonSchema> = LazyLock::new(plan_schema);
    |field| field.language("json").schema(&SCHEMA)
}

fn option_names(harness: &Harness<'_, Settings>) -> Vec<String> {
    harness
        .query_all_by_role(Role::ListBoxOption)
        .map(|node| node.accesskit_node().label().unwrap_or_default())
        .collect()
}

// RC-CODE-EDITOR-13.1, 13.5: text that parses is checked against the schema: the field reports
// the first problem with its place, F8 steps through each one marked, and the tip adds the
// value's description.
#[test]
fn schema_problems_are_marked_and_reported() {
    let mut harness = harness("{\"beds\": 40}", with_schema());
    assert!(
        harness
            .query_by_label("Line 1, column 1: Missing property \"name\".")
            .is_some()
    );
    assert!(source(&harness));
    harness
        .get_by_role_and_label(Role::MultilineTextInput, "Settings")
        .focus();
    harness.run();
    harness.key_press(Key::F8);
    harness.run();
    let tip = harness.get_by_role(Role::Tooltip);
    assert!(tip.query_by_label("Missing property \"name\".").is_some());
    harness.key_press(Key::F8);
    harness.run();
    let tip = harness.get_by_role(Role::Tooltip);
    assert!(tip.query_by_label("Enter 20 or less.").is_some());
    assert!(tip.query_by_label("How many beds").is_some());
}

// RC-CODE-EDITOR-13.2, 13.4: typing a key lists the properties the object lacks, with their
// types; one inserts its key and a starting value to fill in.
#[test]
fn schema_completes_keys() {
    let mut harness = harness("{\n  \n}", with_schema());
    focus_end(&mut harness);
    harness.key_press_modifiers(Modifiers::CTRL, Key::Home);
    harness.key_press(Key::ArrowDown);
    harness.key_press(Key::End);
    harness.run();
    type_text(&mut harness, "\"b");
    assert_eq!(option_names(&harness), ["\"beds\" integer"]);
    harness.key_press(Key::Enter);
    harness.run();
    type_text(&mut harness, "5");
    assert_eq!(harness.state().text, "{\n  \"beds\": 5\n}");
}

// RC-CODE-EDITOR-13.3, 13.4: after a colon the values the schema lists are offered.
#[test]
fn schema_completes_values() {
    let mut harness = harness("{\"soil\"}", with_schema());
    focus_end(&mut harness);
    harness.key_press_modifiers(Modifiers::CTRL, Key::Home);
    for _ in 0..7 {
        harness.key_press(Key::ArrowRight);
    }
    harness.run();
    type_text(&mut harness, ":");
    assert_eq!(option_names(&harness), ["\"loam\"", "\"clay\""]);
    harness.key_press(Key::ArrowDown);
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().text, "{\"soil\":\"clay\"}");
}

// RC-CODE-EDITOR-1.11: an edit before a problem beside a character of several bytes moves its
// mark, and never ends the application.
#[test]
fn an_edit_before_a_marked_problem_moves_its_mark() {
    let mut harness = harness("{\n  \"a\": 1\n  \"é\": 2\n}", json());
    focus_end(&mut harness);
    harness.key_press_modifiers(Modifiers::CTRL, Key::Home);
    harness.run();
    harness.key_press(Key::ArrowDown);
    harness.run();
    harness.key_press(Key::Delete);
    harness.run();
    assert_eq!(harness.state().text, "{\n \"a\": 1\n  \"é\": 2\n}");
    assert!(source(&harness), "the problem is still marked");
    // The mark went a byte back with the text: F8 selects the second key's quote, which the next
    // letter replaces.
    harness.key_press(Key::F8);
    harness.run();
    type_text(&mut harness, "x");
    assert_eq!(harness.state().text, "{\n \"a\": 1\n  xé\": 2\n}");
}
