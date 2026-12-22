//! Behaviour of the form and the problem list, driven by role and label with keys and clicks as
//! a user would.

use egui::{Key, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{
    Accordion, BooleanField, BooleanVariant, Button, Checkbox, Decimal, Disclosure, Form,
    LabelLayout, NumberField, Problem, ProblemList, PropertySection, Section, Severity, Switch,
    TextField, ValidationMode,
};

/// A host of one form: a required name, a code of at least three characters and a read-only
/// account that is invalid but never blocks.
#[derive(Default)]
struct Host {
    name: String,
    code: String,
    account: String,
    mode: Option<ValidationMode>,
    list: bool,
    submitted: u32,
    blocked: u32,
    blockers: Vec<String>,
    problems: Vec<String>,
    chosen: Option<String>,
}

fn harness(host: Host) -> Harness<'static, Host> {
    Harness::new_ui_state(
        |ui, host: &mut Host| {
            let mut form = Form::new("profile");
            if let Some(mode) = host.mode {
                form = form.validation_mode(mode);
            }
            let mut chosen = None;
            let response = form.show(ui, |ui, form| {
                if host.list {
                    chosen = ProblemList::new().show(ui).action;
                }
                let _ = TextField::new("Name", &mut host.name)
                    .required(true)
                    .show(ui);
                let _ = TextField::new("Code", &mut host.code)
                    .min_length(3)
                    .show(ui);
                let _ = TextField::new("Account", &mut host.account)
                    .required(true)
                    .read_only(true)
                    .show(ui);
                if ui.add(Button::new("Save")).clicked() {
                    form.submit();
                }
                if ui.add(Button::new("Check")).clicked() {
                    form.validate();
                }
            });
            if chosen.is_some() {
                host.chosen = chosen;
            }
            host.submitted += u32::from(response.submitted);
            host.blocked += u32::from(response.blocked);
            host.blockers = response
                .blockers
                .iter()
                .map(|blocker| blocker.label.clone())
                .collect();
            host.problems = response
                .problems
                .iter()
                .map(|problem| {
                    format!(
                        "{}: {}",
                        problem.label_of().unwrap_or_default(),
                        problem.message()
                    )
                })
                .collect();
        },
        host,
    )
}

fn shows_invalid(harness: &Harness<'_, Host>, label: &str) -> bool {
    harness
        .get_by_role_and_label(Role::TextInput, label)
        .accesskit_node()
        .data()
        .invalid()
        .is_some()
}

fn type_into(harness: &mut Harness<'_, Host>, label: &str, text: &str) {
    harness
        .get_by_role_and_label(Role::TextInput, label)
        .focus();
    harness.run();
    harness
        .get_by_role_and_label(Role::TextInput, label)
        .type_text(text);
    harness.run();
}

// RC-FORM-1.2, RC-FORM-1.4: fields show nothing until the first submit, which blocks on the
// first invalid field, focuses it and shows every field's validation.
#[test]
fn a_submit_blocks_and_focuses_the_first_invalid_field() {
    let mut harness = harness(Host {
        code: "ab".to_owned(),
        ..Host::default()
    });
    assert!(!shows_invalid(&harness, "Name"));
    assert!(!shows_invalid(&harness, "Code"));
    assert_eq!(harness.state().blockers, ["Name", "Code"]);

    harness.get_by_role_and_label(Role::Button, "Save").click();
    harness.run();
    assert_eq!(harness.state().submitted, 0);
    assert_eq!(harness.state().blocked, 1);
    assert!(
        harness
            .get_by_role_and_label(Role::TextInput, "Name")
            .is_focused()
    );
    assert!(shows_invalid(&harness, "Name"));
    assert!(shows_invalid(&harness, "Code"));
}

// RC-FORM-1.3, RC-FORM-1.6: a submit goes through once no enabled, editable field is invalid; a read-only
// field never blocks.
#[test]
fn a_valid_form_submits_and_read_only_fields_never_block() {
    let mut harness = harness(Host::default());
    type_into(&mut harness, "Name", "Sam");
    type_into(&mut harness, "Code", "abc");
    harness.get_by_role_and_label(Role::Button, "Save").click();
    harness.run();
    assert_eq!(harness.state().submitted, 1);
    assert_eq!(harness.state().blocked, 0);
    assert_eq!(harness.state().blockers, Vec::<String>::new());
}

// RC-FORM-1.9: Enter in a text field submits its form.
#[test]
fn enter_in_a_text_field_submits() {
    let mut harness = harness(Host {
        code: "abc".to_owned(),
        ..Host::default()
    });
    type_into(&mut harness, "Name", "Sam");
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().submitted, 1);

    let mut harness = harness_with_code("ab");
    type_into(&mut harness, "Name", "Sam");
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().submitted, 0);
    assert_eq!(harness.state().blocked, 1);
    assert!(
        harness
            .get_by_role_and_label(Role::TextInput, "Code")
            .is_focused()
    );
}

fn harness_with_code(code: &str) -> Harness<'static, Host> {
    harness(Host {
        code: code.to_owned(),
        ..Host::default()
    })
}

// RC-FORM-1.5: a check shows every field's validation and focuses the first blocker without
// submitting.
#[test]
fn a_check_validates_without_submitting() {
    let mut harness = harness(Host::default());
    harness.get_by_role_and_label(Role::Button, "Check").click();
    harness.run();
    assert_eq!(harness.state().submitted, 0);
    assert_eq!(harness.state().blocked, 1);
    assert!(shows_invalid(&harness, "Name"));

    type_into(&mut harness, "Name", "Sam");
    harness.get_by_role_and_label(Role::Button, "Check").click();
    harness.run();
    assert_eq!(harness.state().submitted, 0);
    assert_eq!(harness.state().blocked, 1);
}

// RC-FORM-1.4: a form's mode reaches the fields inside it; in change mode a field shows its
// validation once edited.
#[test]
fn the_form_mode_reaches_its_fields() {
    let mut harness = harness(Host {
        mode: Some(ValidationMode::Change),
        ..Host::default()
    });
    assert!(!shows_invalid(&harness, "Code"));
    type_into(&mut harness, "Code", "a");
    assert!(shows_invalid(&harness, "Code"));
    assert!(!shows_invalid(&harness, "Name"));

    let harness = harness_with_mode(ValidationMode::Immediate);
    assert!(shows_invalid(&harness, "Name"));
}

fn harness_with_mode(mode: ValidationMode) -> Harness<'static, Host> {
    harness(Host {
        mode: Some(mode),
        ..Host::default()
    })
}

// RC-PROBLEM-LIST-1.4, RC-PROBLEM-LIST-1.3, RC-FORM-1.7: inside a form the list follows the problems the
// fields show; choosing one focuses its field.
#[test]
fn the_problem_list_follows_its_form() {
    let mut harness = harness(Host {
        list: true,
        code: "ab".to_owned(),
        ..Host::default()
    });
    assert!(harness.query_by_label("No problems").is_some());
    harness.get_by_role_and_label(Role::Button, "Save").click();
    harness.run();
    harness.run();
    assert_eq!(
        harness.state().problems,
        [
            "Name: A value is required.",
            "Code: Use at least 3 characters.",
            "Account: A value is required."
        ]
    );
    // A read-only field lists the problem it shows, though it never blocks.
    assert_eq!(harness.state().blockers, ["Name", "Code"]);
    assert!(harness.query_by_label("3 errors").is_some());
    harness
        .get_by_role_and_label(Role::Button, "Error: Code Use at least 3 characters.")
        .click();
    harness.run();
    assert!(
        harness
            .get_by_role_and_label(Role::TextInput, "Code")
            .is_focused()
    );
    assert_eq!(harness.state().chosen.as_deref(), Some("1-0"));
}

/// A host of one problem list over given problems.
struct ListHost {
    problems: Vec<Problem>,
    actions: bool,
    chosen: Vec<String>,
}

fn list_harness(problems: Vec<Problem>, actions: bool) -> Harness<'static, ListHost> {
    Harness::new_ui_state(
        |ui, host: &mut ListHost| {
            let response = ProblemList::new()
                .title("Checks")
                .problems(&host.problems)
                .actions(host.actions)
                .show(ui);
            if let Some(action) = response.action {
                host.chosen.push(action);
            }
        },
        ListHost {
            problems,
            actions,
            chosen: Vec::new(),
        },
    )
}

// RC-PROBLEM-LIST-1.1, RC-PROBLEM-LIST-1.2, RC-PROBLEM-LIST-2.1: the summary counts errors and
// warnings; RC-PROBLEM-LIST-1.3: a problem with no target is not a button unless actions are on.
#[test]
fn the_summary_counts_and_actions_report() {
    let problems = vec![
        Problem::new("a", "Missing title.").label("Title"),
        Problem::new("b", "Long line.").severity(Severity::Warning),
        Problem::new("c", "Empty cell.").severity(Severity::Warning),
    ];
    let harness = list_harness(problems.clone(), false);
    assert!(harness.query_by_label("1 error, 2 warnings").is_some());
    assert!(harness.query_by_label("Checks").is_some());
    assert_eq!(harness.query_all_by_role(Role::Button).count(), 0);
    assert!(
        harness
            .query_by_role_and_label(Role::ListItem, "Warning: Long line.")
            .is_some()
    );

    let mut harness = list_harness(problems, true);
    harness
        .get_by_role_and_label(Role::Button, "Error: Title Missing title.")
        .click();
    harness.run();
    assert_eq!(harness.state().chosen, ["a"]);
}





// RC-FIELD-1.9: fields side by side start at the top of their row.
#[test]
fn fields_in_a_row_stay_level() {
    for wrapped in [false, true] {
        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 300.0))
            .build_ui(move |ui| {
                let fields = |ui: &mut egui::Ui| {
                    for index in 0..3 {
                        let _ = TextField::new(format!("Field {index}"), &mut String::new())
                            .width(150.0)
                            .show(ui);
                    }
                    let _ = NumberField::new("Field 3", &mut None).width(150.0).show(ui);
                };
                if wrapped {
                    ui.horizontal_wrapped(fields);
                } else {
                    ui.horizontal(fields);
                }
            });
        harness.run();
        let tops: Vec<f32> = (0..4)
            .map(|index| {
                harness
                    .get_by_role_and_label(Role::TextInput, &format!("Field {index}"))
                    .rect()
                    .min
                    .y
            })
            .collect();
        assert!(
            tops.iter().all(|top| (top - tops[0]).abs() < 0.6),
            "wrapped {wrapped}: {tops:?}"
        );
    }
}
