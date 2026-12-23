//! Behaviour of the expression field, driven through its accessibility tree by role and label,
//! with keys and typing as a user would.

use std::sync::LazyLock;

use egui::{Event, Key, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    Button, CodeDiagnostic, Completion, ExpressionField, ExpressionResult, Input, ValidationMode,
};

const EXACT: &str = "9007199254740993.0000000000000001";

#[derive(Default)]
struct Sheet {
    source: String,
    other: String,
    committed: Vec<String>,
    dirty: bool,
    invalid: bool,
    reverted: usize,
    applied: usize,
    result: Option<ExpressionResult>,
}

type Build = Box<dyn for<'a> Fn(ExpressionField<'a>) -> ExpressionField<'a>>;

fn harness(source: &str, build: Build) -> Harness<'static, Sheet> {
    harness_with(source, None, build)
}

fn harness_with(
    source: &str,
    result: Option<ExpressionResult>,
    build: Build,
) -> Harness<'static, Sheet> {
    Harness::new_ui_state(
        move |ui, sheet: &mut Sheet| {
            let mut field = build(ExpressionField::new("Area", &mut sheet.source));
            if let Some(result) = &sheet.result {
                field = field.result(result);
            }
            let response = field.show(ui);
            sheet.committed.extend(response.committed);
            sheet.dirty = response.dirty;
            sheet.invalid = response.validation.is_invalid();
            sheet.reverted += usize::from(response.reverted);
            ui.add(Input::new(&mut sheet.other).label("Other"));
        },
        Sheet {
            source: source.to_owned(),
            result,
            ..Sheet::default()
        },
    )
}

fn plain() -> Build {
    Box::new(|field| field)
}

fn type_text(harness: &mut Harness<'_, Sheet>, text: &str) {
    for c in text.chars() {
        harness.event(Event::Text(c.to_string()));
        harness.run();
    }
}

fn focus_end(harness: &mut Harness<'_, Sheet>) {
    harness
        .get_by_role_and_label(Role::TextInput, "Area")
        .focus();
    harness.run();
    harness.key_press(Key::End);
    harness.run();
}

// RC-EXPRESSION-FIELD-1.1, 1.2: one line named by the label; the source comes back exactly as
// typed, with every digit, through edits and commits.
#[test]
fn the_source_stays_as_typed() {
    let mut harness = harness(EXACT, plain());
    focus_end(&mut harness);
    type_text(&mut harness, "7");
    harness.key_press(Key::Enter);
    harness.run();
    let typed = format!("{EXACT}7");
    assert_eq!(harness.state().source, typed);
    assert_eq!(harness.state().committed, [typed]);
    assert!(!harness.state().dirty);
}

// RC-EXPRESSION-FIELD-1.3: Escape on a changed source restores the committed one and goes no
// further; leaving the field commits.
#[test]
fn escape_restores_and_leaving_commits() {
    let mut harness = harness("1e-100", plain());
    focus_end(&mut harness);
    type_text(&mut harness, "0");
    assert!(harness.state().dirty);
    harness.key_press(Key::Escape);
    harness.run();
    assert_eq!(harness.state().source, "1e-100");
    assert_eq!(harness.state().reverted, 1);
    assert!(
        harness
            .get_by_role_and_label(Role::TextInput, "Area")
            .accesskit_node()
            .is_focused()
    );
    type_text(&mut harness, " + 1");
    harness.key_press(Key::Tab);
    harness.run();
    harness.run();
    assert_eq!(harness.state().committed, ["1e-100 + 1"]);
}

// RC-EXPRESSION-FIELD-1.3: a read-only field refuses edits and never commits or turns dirty.
#[test]
fn read_only_refuses_edits() {
    let mut harness = harness("width", Box::new(|field| field.read_only(true)));
    focus_end(&mut harness);
    type_text(&mut harness, "2");
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().source, "width");
    assert_eq!(harness.state().committed, Vec::<String>::new());
    assert!(!harness.state().dirty);
}

// RC-EXPRESSION-FIELD-2.1, 2.2: the result reads as "Result" and the host's text, says when it
// is for older source, and describes the editor.
#[test]
fn results_show_their_state() {
    let ready = ExpressionResult::Ready {
        source: "2 * width".to_owned(),
        value: "25".to_owned(),
    };
    let mut harness = harness_with("2 * width", Some(ready), plain());
    assert!(harness.query_by_label("Result 25").is_some());
    let described = |harness: &Harness<'_, Sheet>| {
        harness
            .get_by_role_and_label(Role::TextInput, "Area")
            .accesskit_node()
            .data()
            .described_by()
            .len()
    };
    let without = harness_with("2 * width", None, plain());
    assert_eq!(described(&harness), described(&without) + 1);
    focus_end(&mut harness);
    type_text(&mut harness, "2");
    assert!(harness.query_by_label("Result 25 (Out of date)").is_some());

    let cases = [
        (
            ExpressionResult::Invalid {
                source: String::new(),
                message: "The expression ends early.".to_owned(),
            },
            "Result The expression ends early.",
        ),
        (
            ExpressionResult::Unavailable { message: None },
            "Result No result",
        ),
        (
            ExpressionResult::Unavailable {
                message: Some("Type an expression.".to_owned()),
            },
            "Result Type an expression.",
        ),
    ];
    for (result, name) in cases {
        let harness = harness_with("", Some(result), plain());
        assert!(harness.query_by_label(name).is_some(), "{name}");
    }
    assert_eq!(
        ExpressionResult::Pending {
            source: "a".to_owned()
        }
        .status(),
        "pending"
    );
}

static NAMES: LazyLock<Vec<Completion>> = LazyLock::new(|| {
    vec![
        Completion::new("width").kind("constant"),
        Completion::new("height").kind("constant"),
    ]
});

static PROBLEMS: LazyLock<Vec<CodeDiagnostic>> =
    LazyLock::new(|| vec![CodeDiagnostic::error(1, "Unknown name depth.").column(9)]);

// RC-EXPRESSION-FIELD-1.4: completions reach the editor; diagnostics mark the source (the editor
// reads as invalid, as a code editor with an error does) without making the field invalid, which
// only its own checks do.
#[test]
fn the_host_language_passes_through() {
    let mut harness = harness(
        "width * depth",
        Box::new(|field| {
            field
                .completions(&NAMES)
                .diagnostics(&PROBLEMS)
                .validation_mode(ValidationMode::Immediate)
        }),
    );
    assert!(!harness.state().invalid);
    focus_end(&mut harness);
    type_text(&mut harness, " + he");
    let options: Vec<String> = harness
        .query_all_by_role(Role::ListBoxOption)
        .map(|node| node.accesskit_node().label().unwrap_or_default())
        .collect();
    assert_eq!(options, ["height"]);
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().source, "width * depth + height");
    assert_eq!(harness.state().committed, Vec::<String>::new());

    let required = harness_fn_required();
    assert!(required.state().invalid);
}

fn harness_fn_required() -> Harness<'static, Sheet> {
    harness(
        "",
        Box::new(|field| {
            field
                .required(true)
                .validation_mode(ValidationMode::Immediate)
        }),
    )
}

// RC-EXPRESSION-FIELD-1.1: the unit and the host's actions follow the source.
#[test]
fn unit_and_actions_follow_the_source() {
    let mut harness = Harness::new_ui_state(
        |ui, sheet: &mut Sheet| {
            let mut applied = false;
            let _ = ExpressionField::new("Area", &mut sheet.source)
                .unit("m2")
                .actions(|ui| applied = ui.add(Button::new("Apply rate")).clicked())
                .show(ui);
            if applied {
                sheet.source.push_str(" * rate");
                sheet.applied += 1;
            }
        },
        Sheet {
            source: "width".to_owned(),
            ..Sheet::default()
        },
    );
    let editor = harness
        .get_by_role_and_label(Role::TextInput, "Area")
        .rect();
    let unit = harness.get_by_label("m2").rect();
    assert!(unit.left() >= editor.right());
    harness
        .get_by_role_and_label(Role::Button, "Apply rate")
        .click();
    harness.run();
    assert_eq!(harness.state().source, "width * rate");
}

// RC-EXPRESSION-FIELD-2.3: two fields keep their own source and committed state.
#[test]
fn fields_are_independent() {
    let mut harness = Harness::new_ui_state(
        |ui, sheet: &mut Sheet| {
            let first = ExpressionField::new("Area", &mut sheet.source).show(ui);
            let second = ExpressionField::new("Depth", &mut sheet.other).show(ui);
            sheet.dirty = first.dirty;
            sheet.committed.extend(second.committed);
        },
        Sheet {
            source: "1".to_owned(),
            other: "2".to_owned(),
            ..Sheet::default()
        },
    );
    harness
        .get_by_role_and_label(Role::TextInput, "Depth")
        .focus();
    harness.run();
    harness.key_press(Key::End);
    type_text(&mut harness, "0");
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().committed, ["20"]);
    assert_eq!(harness.state().source, "1");
    assert!(!harness.state().dirty);
}

// RC-LAYOUT-4.1
#[test]
fn stands_in_its_place_from_the_first_frame() {
    super::first_frame::assert_stands_from_its_first_frame(
        "ExpressionField",
        &mut harness("width", plain()),
    );
}

// RC-EXPRESSION-FIELD-1.3: a source that changes while the field is not being edited is the
// committed one from then on: Escape brings back no other record's source.
#[test]
fn another_records_source_is_the_committed_one() {
    let mut harness = harness("alpha", plain());
    harness.run();
    "beta".clone_into(&mut harness.state_mut().source);
    harness.run();
    assert!(!harness.state().dirty);
    focus_end(&mut harness);
    harness.key_press(Key::Escape);
    harness.run();
    assert_eq!(harness.state().source, "beta");
    harness
        .get_by_role_and_label(Role::TextInput, "Other")
        .focus();
    harness.run();
    assert_eq!(harness.state().committed, Vec::<String>::new());
}
