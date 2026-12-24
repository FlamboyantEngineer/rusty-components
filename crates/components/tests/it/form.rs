//! Behaviour of the form and the problem list, driven by role and label with keys and clicks as
//! a user would.

use egui::{Key, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{
    Accordion, BooleanField, BooleanVariant, Button, CascaderField, Checkbox, Choice, ChoiceGroup,
    ColorField, Combobox, ComboboxField, DateTimeField, Decimal, Dialog, Disclosure, Form, Issue,
    LabelLayout, MaskedTextField, MultiChoiceGroup, MultiDateField, NumberField, PeoplePicker,
    PeriodField, PinInput, Problem, ProblemList, PropertySection, Radio, RatingField,
    RelativeDateField, Section, SelectField, Severity, Switch, TagsInput, TextField,
    ValidationMode,
};
#[cfg(feature = "rich-text")]
use rusty_components::{RichTextDocument, RichTextEditor};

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

/// Twenty fields in a form 300 points high, scrolled to its end: the first is required and empty.
fn long_form(list: bool) -> Harness<'static, (String, Option<f32>)> {
    Harness::builder()
        .with_size(egui::vec2(400.0, 400.0))
        .build_ui_state(
            move |ui, (first, offset): &mut (String, Option<f32>)| {
                Form::new("long").show(ui, |ui, form| {
                    if list {
                        let _ = ProblemList::new().show(ui);
                    }
                    if ui.add(Button::new("Save")).clicked() {
                        form.submit();
                    }
                    let mut area = egui::ScrollArea::vertical().max_height(300.0);
                    if let Some(offset) = offset.take() {
                        area = area.vertical_scroll_offset(offset);
                    }
                    area.show(ui, |ui| {
                        let _ = TextField::new("First", first).required(true).show(ui);
                        for index in 0..20 {
                            let _ = TextField::new(format!("Field {index}"), &mut String::new())
                                .show(ui);
                        }
                    });
                });
            },
            (String::new(), Some(5000.0)),
        )
}

fn first_in_view(harness: &Harness<'_, (String, Option<f32>)>) -> bool {
    let first = harness.get_by_role_and_label(Role::TextInput, "First");
    first.is_focused() && first.rect().min.y > 0.0 && first.rect().max.y < 400.0
}

// RC-FORM-1.2: the field a blocked submit focuses scrolls into view.
#[test]
fn a_blocked_submit_scrolls_to_the_field_it_focuses() {
    let mut harness = long_form(false);
    harness.run_steps(5);
    assert!(
        harness
            .get_by_role_and_label(Role::TextInput, "First")
            .rect()
            .max
            .y
            < 0.0
    );
    harness.get_by_role_and_label(Role::Button, "Save").click();
    harness.run_steps(60);
    assert!(first_in_view(&harness));
}

// RC-PROBLEM-LIST-1.2: a problem list outside the scrolling part brings the field into view.
#[test]
fn a_chosen_problem_scrolls_to_its_field() {
    let mut harness = long_form(true);
    harness.get_by_role_and_label(Role::Button, "Save").click();
    harness.run_steps(60);
    harness.state_mut().1 = Some(5000.0);
    harness.run_steps(5);
    assert!(!first_in_view(&harness));
    harness
        .get_all_by_role(Role::Button)
        .find(|node| {
            node.accesskit_node()
                .label()
                .is_some_and(|label| label.contains("First"))
        })
        .expect("the problem's button")
        .click();
    harness.run_steps(60);
    assert!(first_in_view(&harness));
}

// RC-FORM-1.10: while a save runs, Enter and the submit button do nothing.
#[test]
fn a_pending_form_submits_once() {
    let mut harness = Harness::new_ui_state(
        |ui, (name, saving, submitted): &mut (String, bool, u32)| {
            let form = Form::new("order").pending(*saving).show(ui, |ui, form| {
                let _ = TextField::new("Name", name).show(ui);
                if ui.add(Button::new("Save")).clicked() {
                    form.submit();
                }
            });
            if form.submitted {
                *submitted += 1;
                *saving = true;
            }
        },
        (String::new(), false, 0),
    );
    harness
        .get_by_role_and_label(Role::TextInput, "Name")
        .focus();
    harness.run();
    for _ in 0..3 {
        harness.key_press(Key::Enter);
        harness.run();
        harness
            .get_by_role_and_label(Role::TextInput, "Name")
            .focus();
        harness.run();
    }
    harness.get_by_role_and_label(Role::Button, "Save").click();
    harness.run();
    assert_eq!(harness.state().2, 1);
    harness.state_mut().1 = false;
    harness
        .get_by_role_and_label(Role::TextInput, "Name")
        .focus();
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().2, 2);
}

/// How the section around the form's required field is drawn.
#[derive(Clone, Copy, Debug)]
enum Folded {
    Disclosure,
    Nested,
    Accordion,
    Section,
    PropertySection,
}

#[derive(Default)]
struct FoldedHost {
    first: String,
    needed: String,
    submitted: u32,
    blocked: u32,
}

fn folded_form(kind: Folded) -> Harness<'static, FoldedHost> {
    Harness::builder()
        .with_size(egui::vec2(500.0, 600.0))
        .build_ui_state(
            move |ui, host: &mut FoldedHost| {
                let needed = &mut host.needed;
                let first = &mut host.first;
                let form = Form::new("folded").show(ui, |ui, form| {
                    let _ = TextField::new("First", first).min_length(3).show(ui);
                    let field = |ui: &mut egui::Ui| {
                        let _ = TextField::new("Needed", needed).required(true).show(ui);
                    };
                    match kind {
                        Folded::Disclosure => {
                            Disclosure::new("more", "More").show(ui, field);
                        }
                        Folded::Nested => {
                            Disclosure::new("more", "More").show(ui, |ui| {
                                Disclosure::new("inner", "Inner").show(ui, field);
                            });
                        }
                        Folded::Accordion => Accordion::new("parts").show(ui, |parts| {
                            parts.item("a", "More", field);
                            parts.item("b", "Other", |ui| ui.label("Nothing to fill in"));
                        }),
                        Folded::Section => {
                            Section::new("More")
                                .collapsible(true)
                                .default_expanded(false)
                                .show(ui, |_| {}, field);
                        }
                        Folded::PropertySection => {
                            PropertySection::new("More")
                                .default_expanded(false)
                                .show(ui, field);
                        }
                    }
                    if ui.add(Button::new("Save")).clicked() {
                        form.submit();
                    }
                });
                host.submitted += u32::from(form.submitted);
                host.blocked += u32::from(form.blocked);
            },
            FoldedHost::default(),
        )
}

const FOLDED: [Folded; 5] = [
    Folded::Disclosure,
    Folded::Nested,
    Folded::Accordion,
    Folded::Section,
    Folded::PropertySection,
];

// RC-FORM-1.12, RC-DISCLOSURE-1.7, RC-SECTION-HEADER-2.9: a field in a collapsed section blocks a submit, and its
// section opens for it.
#[test]
fn a_field_in_a_collapsed_section_blocks_and_shows() {
    for kind in FOLDED {
        let mut harness = folded_form(kind);
        harness.run();
        harness.get_by_role_and_label(Role::Button, "Save").click();
        harness.run_steps(60);
        assert_eq!(
            (harness.state().submitted, harness.state().blocked),
            (0, 1),
            "{kind:?}"
        );
        let needed = harness.get_by_role_and_label(Role::TextInput, "Needed");
        assert!(needed.is_focused(), "{kind:?}");
        needed.type_text("Yes");
        harness.run_steps(5);
        harness.get_by_role_and_label(Role::Button, "Save").click();
        harness.run_steps(60);
        assert_eq!(
            (harness.state().submitted, harness.state().blocked),
            (1, 1),
            "{kind:?}"
        );
    }
}

// RC-FORM-1.12: a collapsed section whose fields pass stays collapsed, and one after the first
// blocking field does too.
#[test]
fn a_collapsed_section_opens_only_for_the_first_blocker() {
    for kind in FOLDED {
        let mut harness = folded_form(kind);
        harness.state_mut().needed = "Yes".to_owned();
        harness.run();
        harness.get_by_role_and_label(Role::Button, "Save").click();
        harness.run_steps(60);
        assert_eq!(harness.state().submitted, 1, "{kind:?}");
        let more = harness.get_by_role_and_label(Role::Button, "More");
        assert_eq!(
            more.accesskit_node().data().is_expanded(),
            Some(false),
            "{kind:?}"
        );

        let mut harness = folded_form(kind);
        harness.state_mut().first = "ab".to_owned();
        harness.run();
        harness.get_by_role_and_label(Role::Button, "Save").click();
        harness.run_steps(60);
        assert_eq!(harness.state().blocked, 1, "{kind:?}");
        assert!(
            harness
                .get_by_role_and_label(Role::TextInput, "First")
                .is_focused(),
            "{kind:?}"
        );
        let more = harness.get_by_role_and_label(Role::Button, "More");
        assert_eq!(
            more.accesskit_node().data().is_expanded(),
            Some(false),
            "{kind:?}"
        );
    }
}

#[derive(Default)]
struct Contact {
    name: String,
    choice: Option<bool>,
    level: Option<Decimal>,
    saved: u32,
}

fn contact_form() -> Harness<'static, Contact> {
    Harness::new_ui_state(
        |ui, contact: &mut Contact| {
            let form = Form::new("contact").show(ui, |ui, form| {
                let _ = TextField::new("Name", &mut contact.name)
                    .required(true)
                    .show(ui);
                let _ = BooleanField::new("Agree", &mut contact.choice)
                    .required(true)
                    .show(ui);
                let _ = NumberField::new("Level", &mut contact.level).show(ui);
                if ui.add(Button::new("Add")).clicked() {
                    form.submit();
                }
                if ui.add(Button::new("Reset")).clicked() {
                    contact.level = Some(Decimal::from(1));
                    form.reset();
                }
            });
            if form.submitted {
                contact.saved += 1;
                contact.name.clear();
                contact.choice = None;
                Form::reset(ui.ctx(), form.id);
            }
        },
        Contact::default(),
    )
}

fn invalid(harness: &Harness<'_, Contact>, role: Role, label: &str) -> bool {
    harness
        .get_by_role_and_label(role, label)
        .accesskit_node()
        .data()
        .invalid()
        .is_some()
}

// RC-FORM-1.11: a form started over after a save shows no validation until the next submit.
#[test]
fn a_form_started_over_shows_no_errors() {
    let mut harness = contact_form();
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Add").click();
    harness.run();
    assert!(invalid(&harness, Role::TextInput, "Name"));
    harness.state_mut().name = "Ann".to_owned();
    harness.state_mut().choice = Some(true);
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Add").click();
    harness.run();
    assert_eq!(harness.state().saved, 1);
    assert!(!invalid(&harness, Role::TextInput, "Name"));
    assert!(!invalid(&harness, Role::CheckBox, "Agree"));
    harness.get_by_role_and_label(Role::Button, "Add").click();
    harness.run();
    assert_eq!(harness.state().saved, 1);
    assert!(invalid(&harness, Role::TextInput, "Name"));
}

// RC-FORM-1.11: text a field could not read goes with the reset.
#[test]
fn a_reset_drops_text_a_field_could_not_read() {
    let mut harness = contact_form();
    harness.state_mut().level = Some(Decimal::from(1));
    harness.run();
    let level = |harness: &Harness<'_, Contact>| {
        harness
            .get_by_role_and_label(Role::TextInput, "Level")
            .value()
    };
    harness
        .get_by_role_and_label(Role::TextInput, "Level")
        .focus();
    harness.run();
    harness.key_press_modifiers(egui::Modifiers::COMMAND, Key::A);
    harness
        .get_by_role_and_label(Role::TextInput, "Level")
        .type_text("abc");
    harness.run();
    assert_eq!(level(&harness).as_deref(), Some("abc"));
    harness.get_by_role_and_label(Role::Button, "Reset").click();
    harness.run();
    assert_eq!(level(&harness).as_deref(), Some("1"));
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

// RC-FORM-1.9, RC-CHECKBOX-1.1, RC-SWITCH-1.1, RC-BOOLEAN-FIELD-2.1: Enter on a checkbox or a
// switch submits the form and leaves the value; Space flips it.
#[test]
fn enter_on_a_checkbox_submits_the_form() {
    type State = ([bool; 2], [Option<bool>; 2], u32);
    let mut harness = Harness::new_ui_state(
        |ui, (plain, fields, submitted): &mut State| {
            let form = Form::new("consent").show(ui, |ui, _| {
                let [one, two] = plain;
                ui.add(Checkbox::new(one, "One"));
                ui.add(Switch::new(two, "Two"));
                let [three, four] = fields;
                let _ = BooleanField::new("Three", three).show(ui);
                let _ = BooleanField::new("Four", four)
                    .variant(BooleanVariant::Switch)
                    .show(ui);
            });
            *submitted += u32::from(form.submitted);
        },
        ([false; 2], [Some(false); 2], 0),
    );
    for (index, (role, label)) in [
        (Role::CheckBox, "One"),
        (Role::Switch, "Two"),
        (Role::CheckBox, "Three"),
        (Role::Switch, "Four"),
    ]
    .into_iter()
    .enumerate()
    {
        harness.get_by_role_and_label(role, label).focus();
        harness.run();
        harness.key_press(Key::Enter);
        harness.run();
        let state = harness.state();
        assert_eq!(state.2, index as u32 + 1, "{label} submits");
        let on = [
            state.0[0],
            state.0[1],
            state.1[0] == Some(true),
            state.1[1] == Some(true),
        ];
        assert!(!on[index], "{label} keeps its value");
        harness.key_press(Key::Space);
        harness.run();
        let state = harness.state();
        let on = [
            state.0[0],
            state.0[1],
            state.1[0] == Some(true),
            state.1[1] == Some(true),
        ];
        assert!(on[index], "Space flips {label}");
        assert_eq!(state.2, index as u32 + 1);
    }
}

// RC-FORM-1.9, RC-CHOICE-1.1, RC-CHOICE-GROUP-2.4, RC-RATING-FIELD-2.4: Enter on a radio or on a
// checkbox of a group submits the form and picks nothing; Space picks it.
#[test]
fn enter_on_a_choice_submits_the_form() {
    type State = (u8, Option<u8>, Vec<u8>, Option<f64>, u32);
    let mut harness = Harness::new_ui_state(
        |ui, (plain, one, many, rating, submitted): &mut State| {
            let form = Form::new("choices").show(ui, |ui, _| {
                ui.add(Radio::new(plain, 1, "Plain"));
                let _ = ChoiceGroup::new("One of", one)
                    .choice(Choice::new(1, "Red"))
                    .show(ui);
                let _ = MultiChoiceGroup::new("Many of", many)
                    .select_all("All")
                    .choice(Choice::new(1, "Monday"))
                    .choice(Choice::new(2, "Tuesday"))
                    .show(ui);
                let _ = RatingField::new("Rating", rating).show(ui);
            });
            *submitted += u32::from(form.submitted);
        },
        State::default(),
    );
    for (index, (role, label)) in [
        (Role::RadioButton, "Plain"),
        (Role::RadioButton, "Red"),
        (Role::CheckBox, "Monday"),
        (Role::CheckBox, "All"),
        (Role::RadioButton, "1 out of 5"),
    ]
    .into_iter()
    .enumerate()
    {
        harness.get_by_role_and_label(role, label).focus();
        harness.run();
        let before = harness.state().clone();
        harness.key_press(Key::Enter);
        harness.run();
        let entered = harness.state().clone();
        assert_eq!(entered.4, index as u32 + 1, "{label} submits");
        assert_eq!(
            (entered.0, entered.1, &entered.2, entered.3),
            (before.0, before.1, &before.2, before.3),
            "{label} keeps its value"
        );
        harness.key_press(Key::Space);
        harness.run();
        assert_eq!(harness.state().4, index as u32 + 1);
    }
    let (plain, one, many, rating, _) = harness.state();
    assert_eq!((*plain, *one, many.as_slice()), (1, Some(1), &[1, 2][..]));
    assert_eq!(*rating, Some(1.0));
}

fn press_label(harness: &mut Harness<'_, impl Sized>, label: &str) {
    harness.get_by_role_and_label(Role::Label, label).click();
    harness.run();
}

// RC-FIELD-1.10: pressing a field's label focuses its control.
#[test]
fn pressing_a_label_focuses_the_control() {
    let mut harness = Harness::new_ui(|ui| {
        let _ = TextField::new("Name", &mut String::new()).show(ui);
        let _ = NumberField::new("Level", &mut None).show(ui);
        let _ = TextField::new("Locked", &mut String::new())
            .enabled(false)
            .show(ui);
    });
    for label in ["Name", "Level"] {
        press_label(&mut harness, label);
        assert!(
            harness
                .get_by_role_and_label(Role::TextInput, label)
                .is_focused(),
            "{label}"
        );
    }
    press_label(&mut harness, "Locked");
    assert!(
        !harness
            .get_by_role_and_label(Role::TextInput, "Locked")
            .is_focused()
    );
}

// RC-BOOLEAN-FIELD-1.4: pressing the label works the checkbox or switch, unless it is locked.
#[test]
fn pressing_a_label_flips_a_checkbox_or_switch() {
    let mut harness = Harness::new_ui_state(
        |ui, values: &mut [Option<bool>; 4]| {
            let [one, two, three, four] = values;
            let _ = BooleanField::new("One", one)
                .label_layout(LabelLayout::ControlLabel)
                .show(ui);
            let _ = BooleanField::new("Two", two)
                .variant(BooleanVariant::Switch)
                .show(ui);
            let _ = BooleanField::new("Three", three).read_only(true).show(ui);
            let _ = BooleanField::new("Four", four).enabled(false).show(ui);
        },
        [Some(false); 4],
    );
    for label in ["One", "Two", "Three", "Four"] {
        press_label(&mut harness, label);
    }
    assert_eq!(
        *harness.state(),
        [Some(true), Some(true), Some(false), Some(false)]
    );
    press_label(&mut harness, "One");
    assert_eq!(harness.state()[0], Some(false));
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
    // RC-MULTI-DATE-FIELD-1.3: also on a day that may not be chosen, or a value out of bounds.
    let label = focus_after_blocked(|ui| {
        let _ = MultiDateField::new("Days", &mut Vec::new())
            .required(true)
            .unavailable(|_| true)
            .show(ui);
    });
    let day = label.unwrap_or_default();
    assert!(day.contains("January 1, 2000"), "an unavailable day: {day}");
    let label = focus_after_blocked(|ui| {
        let _ = MultiDateField::new("Days", &mut vec!["2026-03-20".to_owned()])
            .max_value("2026-03-10")
            .show(ui);
    });
    let day = label.unwrap_or_default();
    assert!(day.contains("March 10, 2026"), "the last day: {day}");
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
    #[cfg(feature = "canvas")]
    {
        let label = focus_after_blocked(|ui| {
            let _ = rusty_components::SignaturePad::new("Sign", &mut None)
                .required(true)
                .show(ui);
        });
        assert_eq!(label.as_deref(), Some("Draw"), "signature");
    }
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

#[derive(Default)]
struct OverlayHost {
    name: String,
    nickname: String,
    inner: String,
    open: bool,
    submitted: u32,
    blockers: Vec<String>,
    inner_blockers: Vec<String>,
}

// RC-FORM-1.8: a form's fields end at an overlay opened inside it: the overlay's fields belong to
// a form inside it or to none.
#[test]
fn an_overlay_inside_a_form_keeps_its_fields_apart() {
    let mut harness = Harness::new_ui_state(
        |ui, host: &mut OverlayHost| {
            let response = Form::new("outer").show(ui, |ui, form| {
                let _ = TextField::new("Name", &mut host.name)
                    .required(true)
                    .show(ui);
                let _ =
                    Dialog::new("more")
                        .title("More")
                        .show(ui.ctx(), &mut host.open, |ui, _| {
                            let _ = TextField::new("Nickname", &mut host.nickname)
                                .required(true)
                                .show(ui);
                            let inner = Form::new("inner").show(ui, |ui, _| {
                                let _ = TextField::new("Inner", &mut host.inner)
                                    .required(true)
                                    .show(ui);
                            });
                            host.inner_blockers = inner
                                .blockers
                                .iter()
                                .map(|blocker| blocker.label.clone())
                                .collect();
                        });
                if ui.add(Button::new("Save")).clicked() {
                    form.submit();
                }
            });
            host.submitted += u32::from(response.submitted);
            host.blockers = response
                .blockers
                .iter()
                .map(|blocker| blocker.label.clone())
                .collect();
        },
        OverlayHost {
            name: "Ada".to_owned(),
            open: true,
            ..OverlayHost::default()
        },
    );
    harness.run();
    assert_eq!(
        harness.state().blockers,
        Vec::<String>::new(),
        "the dialog's fields are not the form's"
    );
    assert_eq!(
        harness.state().inner_blockers,
        ["Inner"],
        "the form inside it holds its own"
    );
    harness.state_mut().open = false;
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Save").click();
    harness.run();
    assert_eq!(
        harness.state().submitted,
        1,
        "an empty nickname never blocks"
    );
}

/// Submits a form holding the one field `draw` adds: whether it went through, was blocked, and
/// whether the field's label says it is disabled.
fn submit_with(draw: fn(&mut egui::Ui)) -> (bool, bool, bool) {
    let mut harness = Harness::new_ui_state(
        move |ui, seen: &mut (bool, bool)| {
            let response = Form::new("form").show(ui, |ui, form| {
                draw(ui);
                if ui.add(Button::new("Save")).clicked() {
                    form.submit();
                }
            });
            seen.0 |= response.submitted;
            seen.1 |= response.blocked;
        },
        (false, false),
    );
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Save").click();
    harness.run();
    let label = harness.query_all_by_label("Field");
    let dimmed = label
        .filter(|node| node.accesskit_node().role() == Role::Label)
        .all(|node| node.accesskit_node().is_disabled());
    let (submitted, blocked) = *harness.state();
    (submitted, blocked, dimmed)
}

// RC-FORM-1.2: a disabled field never blocks, whatever its kind, and its label says so.
#[test]
fn a_disabled_required_field_of_any_kind_never_blocks() {
    type Draw = fn(&mut egui::Ui);
    let fields: Vec<(&str, Draw)> = vec![
        ("text", |ui| {
            let mut text = String::new();
            let field = TextField::new("Field", &mut text).required(true);
            let _ = field.enabled(false).show(ui);
        }),
        ("select", |ui| {
            let mut value = None;
            let field = SelectField::single("Field", &mut value).required(true);
            let _ = field.enabled(false).show(ui);
        }),
        #[cfg(feature = "data-views")]
        ("time zone", |ui| {
            let mut value = None;
            let field = rusty_components::TimeZoneField::new("Field", &mut value).required(true);
            let _ = field.zones(["UTC"]).enabled(false).show(ui);
        }),
        ("cascader", |ui| {
            let mut value = None;
            let field = CascaderField::new("Field", &mut value).required(true);
            let _ = field.enabled(false).show(ui);
        }),
        ("combobox", |ui| {
            let mut value = None;
            let combobox = Combobox::single("box", &mut value).enabled(false);
            let _ = ComboboxField::new("Field", combobox)
                .required(true)
                .show(ui);
        }),
        ("people", |ui| {
            let mut value = None;
            let field = PeoplePicker::single("Field", &mut value).required(true);
            let _ = field.enabled(false).show(ui);
        }),
        ("date", |ui| {
            let mut value = None;
            let field = DateTimeField::date("Field", &mut value).required(true);
            let _ = field.enabled(false).show(ui);
        }),
        ("time", |ui| {
            let mut value = None;
            let field = DateTimeField::time("Field", &mut value).required(true);
            let _ = field.enabled(false).show(ui);
        }),
        ("date range", |ui| {
            let mut value = None;
            let field = DateTimeField::date_range("Field", &mut value).required(true);
            let _ = field.enabled(false).show(ui);
        }),
        ("dates", |ui| {
            let mut value = Vec::new();
            let field = MultiDateField::new("Field", &mut value).required(true);
            let _ = field.enabled(false).show(ui);
        }),
        ("relative date", |ui| {
            let mut value = None;
            let field = RelativeDateField::date("Field", &mut value).required(true);
            let _ = field.enabled(false).show(ui);
        }),
        ("period", |ui| {
            let mut value = None;
            let field = PeriodField::month("Field", &mut value).required(true);
            let _ = field.enabled(false).show(ui);
        }),
        ("color", |ui| {
            let mut value = None;
            let field = ColorField::new("Field", &mut value).required(true);
            let _ = field.enabled(false).show(ui);
        }),
    ];
    for (kind, draw) in fields {
        assert_eq!(submit_with(draw), (true, false, true), "{kind}");
    }
}

/// The marks and messages of two required, empty fields that keep a draft of their own.
#[cfg(feature = "rich-text")]
fn required_drafts() -> Harness<'static, Vec<String>> {
    Harness::new_ui_state(
        |ui, blockers: &mut Vec<String>| {
            let response = Form::new("drafts").show(ui, |ui, form| {
                let _ = NumberField::new("Amount", &mut None)
                    .required(true)
                    .show(ui);
                let _ = RichTextEditor::new("Notes", &mut RichTextDocument::empty())
                    .required(true)
                    .show(ui);
                if ui.add(Button::new("Save")).clicked() {
                    form.submit();
                }
            });
            *blockers = response.blockers.into_iter().map(|b| b.label).collect();
        },
        Vec::new(),
    )
}

// RC-FORM-1.4, RC-FIELD-3.3: an empty required number field and rich text editor say nothing
// before the first submit, which they block, and both say why after it.
#[cfg(feature = "rich-text")]
#[test]
fn number_and_rich_text_fields_wait_for_the_submit() {
    let mut harness = required_drafts();
    harness.run();
    let marked = |harness: &Harness<'_, Vec<String>>| {
        [
            (Role::TextInput, "Amount"),
            (Role::MultilineTextInput, "Notes"),
        ]
        .map(|(role, label)| {
            let node = harness.get_by_role_and_label(role, label);
            node.accesskit_node().data().invalid().is_some()
        })
    };
    let messages = |harness: &Harness<'_, Vec<String>>| {
        harness.query_all_by_label("A value is required.").count()
    };
    assert_eq!(*harness.state(), ["Amount", "Notes"]);
    assert_eq!(marked(&harness), [false, false]);
    assert_eq!(messages(&harness), 0);
    harness.get_by_role_and_label(Role::Button, "Save").click();
    harness.run();
    assert_eq!(marked(&harness), [true, true]);
    assert_eq!(messages(&harness), 2);
}

// RC-FORM-1.11: a masked field started over no longer says that a paste was refused.
#[test]
fn a_reset_drops_the_refusal_of_a_masked_paste() {
    let mut harness = Harness::new_ui_state(
        |ui, value: &mut String| {
            Form::new("call").show(ui, |ui, form| {
                let _ = MaskedTextField::new("Phone", value, "(999) 999-9999").show(ui);
                if ui.add(Button::new("Clear")).clicked() {
                    value.clear();
                    form.reset();
                }
            });
        },
        String::new(),
    );
    harness
        .get_by_role_and_label(Role::TextInput, "Phone")
        .focus();
    harness.run();
    harness.event(egui::Event::Paste("123456789012345678".to_owned()));
    harness.run();
    harness.get_by_label("Too long for this format. Nothing was pasted.");
    harness.get_by_role_and_label(Role::Button, "Clear").click();
    harness.run();
    harness.run();
    assert!(
        harness
            .query_by_label("Too long for this format. Nothing was pasted.")
            .is_none()
    );
}

// RC-PROBLEM-LIST-1.5: past 100 problems, one out of view keeps its room only and is not laid out
// again; up to 100, each keeps its button and its name.
#[test]
fn a_problem_list_lays_out_the_problems_in_view() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut problems: Vec<Problem> = (0..200)
        .map(|n| {
            Problem::new(format!("p{n}"), format!("Row {n} has no amount"))
                .label(format!("Row {n}"))
        })
        .collect();
    let frame = |problems: &[Problem]| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(400.0, 200.0),
            )),
            ..egui::RawInput::default()
        };
        let mut height = 0.0;
        let mut out = ctx.run_ui(input, |ui| {
            let area = egui::ScrollArea::vertical().show(ui, |ui| {
                let _ = ProblemList::new().problems(problems).actions(true).show(ui);
            });
            height = area.content_size.y;
        });
        out.textures_delta.clear();
        let nodes = out
            .platform_output
            .accesskit_update
            .map_or_else(Vec::new, |update| update.nodes);
        let named = nodes
            .iter()
            .filter(|(_, node)| node.role() == Role::Button && node.label().is_some())
            .count();
        #[expect(
            clippy::redundant_closure_for_method_calls,
            reason = "The method alone is not general enough over the lifetime of the fonts"
        )]
        let laid_out = ctx.fonts(|fonts| fonts.num_galleys_in_cache());
        (height, named, laid_out)
    };
    let (first_height, _, all) = frame(&problems);
    frame(&problems);
    frame(&problems);
    let (height, named, few) = frame(&problems);
    assert!(
        (height - first_height).abs() < 0.5,
        "{height} for {first_height}"
    );
    assert!((8..20).contains(&named), "{named} problems are drawn");
    assert!(few < all / 4, "{few} of {all} texts were laid out");
    // A text that changes while it is out of view takes its new room at once.
    problems[150] = Problem::new(
        "p150",
        "Several words in a row that take more lines. ".repeat(8),
    );
    let (longer, _, _) = frame(&problems);
    assert!(longer > height + 30.0, "{longer} after {height}");
    problems.truncate(100);
    frame(&problems);
    let (_, named, _) = frame(&problems);
    assert_eq!(named, 100, "a list of 100 keeps every button");
}

// RC-PROBLEM-LIST-1.5: Tab walks past the end of the view, which follows.
#[test]
fn tab_walks_through_a_long_problem_list() {
    let problems: Vec<Problem> = (0..150)
        .map(|n| Problem::new(format!("p{n}"), format!("Row {n} has no amount")))
        .collect();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(400.0, 200.0))
        .build_ui(|ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                let _ = ProblemList::new()
                    .problems(&problems)
                    .actions(true)
                    .show(ui);
            });
        });
    for _ in 0..30 {
        harness.key_press(egui::Key::Tab);
        harness.run();
    }
    let last = harness.get_by_role_and_label(Role::Button, "Error: Row 29 has no amount");
    assert!(last.is_focused());
    assert!(last.rect().bottom() <= 200.0, "{:?}", last.rect());
    assert!(
        harness
            .query_by_label("Error: Row 0 has no amount")
            .is_none()
    );
}
