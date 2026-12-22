//! Behaviour of the form and the problem list, driven by role and label with keys and clicks as
//! a user would.

use egui::{Key, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{
    BooleanField, BooleanVariant, Button, Choice, ChoiceGroup, Decimal, Form, Issue,
    MultiChoiceGroup, MultiDateField, NumberField, PeriodField, PinInput, Problem, ProblemList,
    RatingField, RelativeDateField, Severity, SignaturePad, TagsInput, TextField, ValidationMode,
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

/// The label of what has focus after a submit that `field`, the form's only one, blocks.
fn focus_after_blocked(field: impl Fn(&mut egui::Ui) + 'static) -> Option<String> {
    let mut harness = Harness::new_ui(move |ui| {
        let response = Form::new("one").show(ui, |ui, form| {
            if ui.add(Button::new("Save")).clicked() {
                form.submit();
            }
            field(ui);
        });
        assert!(!response.submitted, "the field blocks the submit");
    });
    harness.get_by_role_and_label(Role::Button, "Save").click();
    harness.run_steps(4);
    harness
        .query_all_by(|node| node.is_focused() && node.label().is_some())
        .find_map(|node| node.accesskit_node().label())
}

// RC-FORM-1.2: a blocked submit moves focus to a stop inside the field, whatever its type: a
// group's own area takes no focus.
#[test]
fn a_blocked_submit_focuses_inside_every_group_field() {
    let choices = || [Choice::new(1, "One"), Choice::new(2, "Two")];
    let label = focus_after_blocked(move |ui| {
        let _ = ChoiceGroup::new("Plan", &mut None)
            .choices(choices())
            .required(true)
            .show(ui);
    });
    assert_eq!(label.as_deref(), Some("One"), "choice group");
    let label = focus_after_blocked(move |ui| {
        let _ = MultiChoiceGroup::new("Plan", &mut Vec::new())
            .choice(Choice::new(0, "None").disabled(true))
            .choices(choices())
            .required(true)
            .show(ui);
    });
    assert_eq!(label.as_deref(), Some("One"), "multiple choice");
    let label = focus_after_blocked(|ui| {
        let _ = RatingField::new("Score", &mut None).required(true).show(ui);
    });
    assert_eq!(label.as_deref(), Some("1 out of 5"), "rating");
    let label = focus_after_blocked(|ui| {
        let _ = BooleanField::new("Agree", &mut None)
            .variant(BooleanVariant::Segmented)
            .true_label("Yes")
            .false_label("No")
            .required(true)
            .show(ui);
    });
    assert_eq!(label.as_deref(), Some("No"), "segmented");
    let label = focus_after_blocked(|ui| {
        let _ = PinInput::new("Code", &mut "12".to_owned(), 4)
            .required(true)
            .show(ui);
    });
    assert_eq!(label.as_deref(), Some("Character 3 of 4"), "pin");
}

// RC-FORM-1.2: a chosen option that a check refuses takes the focus rather than the first one.
#[test]
fn a_blocked_submit_focuses_the_chosen_option() {
    let refuse = || vec![Issue::error("Choose another.")];
    let label = focus_after_blocked(move |ui| {
        let _ = ChoiceGroup::new("Plan", &mut Some(2))
            .choices([Choice::new(1, "One"), Choice::new(2, "Two")])
            .validate(move |_| refuse())
            .show(ui);
    });
    assert_eq!(label.as_deref(), Some("Two"), "choice group");
    let label = focus_after_blocked(move |ui| {
        let _ = RatingField::new("Score", &mut Some(3.0))
            .validate(move |_| refuse())
            .show(ui);
    });
    assert_eq!(label.as_deref(), Some("3 out of 5"), "rating");
    let label = focus_after_blocked(move |ui| {
        let _ = BooleanField::new("Agree", &mut Some(true))
            .variant(BooleanVariant::Segmented)
            .true_label("Yes")
            .false_label("No")
            .validate(move |_| refuse())
            .show(ui);
    });
    assert_eq!(label.as_deref(), Some("Yes"), "segmented");
}

// RC-FORM-1.2: the date and signature fields take focus on what the keyboard can reach in them.
#[test]
fn a_blocked_submit_focuses_inside_date_and_signature_fields() {
    let label = focus_after_blocked(|ui| {
        let _ = MultiDateField::new("Days", &mut Vec::new())
            .required(true)
            .show(ui);
    });
    let day = label.unwrap_or_default();
    assert!(day.contains("January 1, 2000"), "a day: {day}");
    let label = focus_after_blocked(|ui| {
        let _ = PeriodField::month("Month", &mut None)
            .required(true)
            .show(ui);
    });
    assert!(label.is_some(), "period");
    let label = focus_after_blocked(|ui| {
        let _ = RelativeDateField::date("Date", &mut None)
            .required(true)
            .show(ui);
    });
    assert!(label.is_some(), "relative date");
    let label = focus_after_blocked(|ui| {
        let _ = SignaturePad::new("Sign", &mut None).required(true).show(ui);
    });
    assert_eq!(label.as_deref(), Some("Draw"), "signature");
}

/// How often a form around `field` submitted after Tab into it and Enter.
fn submits_on_enter(field: impl Fn(&mut egui::Ui) + 'static) -> u32 {
    let mut harness = Harness::new_ui_state(
        move |ui, submitted: &mut u32| {
            let response = Form::new("one").show(ui, |ui, _| field(ui));
            *submitted += u32::from(response.submitted);
        },
        0,
    );
    harness.run();
    harness.key_press(Key::Tab);
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    *harness.state()
}

// RC-FORM-1.9: Enter submits from a number field, a finished code and a tags field with nothing
// typed, as from a text field.
#[test]
fn enter_in_number_code_and_tags_fields_submits() {
    let number = submits_on_enter(|ui| {
        let _ = NumberField::new("Amount", &mut Some(Decimal::from(3))).show(ui);
    });
    assert_eq!(number, 1, "number field");
    let pin = submits_on_enter(|ui| {
        let _ = PinInput::new("Code", &mut "1234".to_owned(), 4).show(ui);
    });
    assert_eq!(pin, 1, "pin input");
    let tags = submits_on_enter(|ui| {
        let _ = TagsInput::new("Labels", &mut Vec::new()).show(ui);
    });
    assert_eq!(tags, 1, "tags input");
}

// RC-FORM-1.9: Enter that adds a typed tag stays with the tags field.
#[test]
fn enter_that_adds_a_tag_does_not_submit() {
    let mut harness = Harness::new_ui_state(
        |ui, (tags, submitted): &mut (Vec<String>, u32)| {
            let response = Form::new("one").show(ui, |ui, _| {
                let _ = TagsInput::new("Labels", tags).show(ui);
            });
            *submitted += u32::from(response.submitted);
        },
        (Vec::new(), 0),
    );
    let input = harness.get_by_role_and_label(Role::TextInput, "Labels");
    input.focus();
    input.type_text("draft");
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(*harness.state(), (vec!["draft".to_owned()], 0));
}
