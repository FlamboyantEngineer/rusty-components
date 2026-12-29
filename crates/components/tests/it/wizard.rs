//! Behaviour of the wizard and the questionnaire, driven by role and label with keys and clicks as
//! a user would.

use std::collections::BTreeMap;

use egui::{Key, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{
    Answers, Question, QuestionChoice, Questionnaire, TextField, Wizard, WizardCheck, WizardStep,
};

use super::drawing::dash_ends_in;
use super::support::Drive as _;

/// A three-step wizard: a required name, an optional step and a review step.
struct WizardHost {
    steps: Vec<WizardStep>,
    current: String,
    name: String,
    /// What the check answers for the account step.
    check: WizardCheck,
    checks: u32,
    finish: WizardCheck,
    finished: u32,
    cancelled: u32,
    aborted: u32,
}

impl Default for WizardHost {
    fn default() -> Self {
        Self {
            steps: vec![
                WizardStep::new("account", "Account").description("Who you are"),
                WizardStep::new("extras", "Extras").optional(true),
                WizardStep::new("review", "Review"),
            ],
            current: String::new(),
            name: String::new(),
            check: WizardCheck::Pass,
            checks: 0,
            finish: WizardCheck::Pass,
            finished: 0,
            cancelled: 0,
            aborted: 0,
        }
    }
}

fn wizard(host: WizardHost) -> Harness<'static, WizardHost> {
    Harness::new_ui_state(
        |ui, host: &mut WizardHost| {
            let steps = host.steps.clone();
            let check = host.check.clone();
            let finish = host.finish.clone();
            let mut checks = 0;
            let name = &mut host.name;
            let response = Wizard::new("setup", &steps)
                .current(&mut host.current)
                .cancellable(true)
                .validate(|step, first| {
                    checks += u32::from(first);
                    if step.id == "account" {
                        check.clone()
                    } else {
                        WizardCheck::Pass
                    }
                })
                .on_finish(|_| finish.clone())
                .show(ui, |ui, step| {
                    if step.id == "account" {
                        let _ = TextField::new("Name", name).required(true).show(ui);
                    }
                });
            host.checks += checks;
            host.finished += u32::from(response.finished);
            host.cancelled += u32::from(response.cancelled);
            host.aborted += u32::from(response.aborted);
        },
        host,
    )
}

fn press(harness: &mut Harness<'_, impl Sized>, label: &str) {
    harness.click(Role::Button, label).run();
}

fn has_button(harness: &Harness<'_, impl Sized>, label: &str) -> bool {
    harness.shows(Role::Button, label)
}

fn heading_focused(harness: &Harness<'_, impl Sized>, label: &str) -> bool {
    harness.has_focus(Role::Heading, label)
}

// RC-WIZARD-1.1, RC-WIZARD-1.3: the first step shows its panel with Cancel and Next only.
#[test]
fn the_first_step_offers_cancel_and_next() {
    let mut harness = wizard(WizardHost::default());
    harness.run();
    assert!(harness.shows(Role::Heading, "Account"));
    assert!(has_button(&harness, "Next"));
    assert!(has_button(&harness, "Cancel"));
    assert!(!has_button(&harness, "Back"));
    assert!(!has_button(&harness, "Skip"));
    assert!(!heading_focused(&harness, "Account"));
    press(&mut harness, "Cancel");
    assert_eq!(harness.state().cancelled, 1);
}

// RC-WIZARD-2.2, RC-WIZARD-3.1: Next stops at an invalid field, then moves on once it passes and
// focuses the new heading.
#[test]
fn next_checks_the_fields_and_moves_focus_to_the_heading() {
    let mut harness = wizard(WizardHost::default());
    harness.run();
    press(&mut harness, "Next");
    assert_eq!(harness.state().current, "");
    assert_eq!(harness.state().checks, 0);
    assert!(harness.has_focus(Role::TextInput, "Name"));

    harness.type_in(Role::TextInput, "Name", "Ada").run();
    press(&mut harness, "Next");
    harness.run();
    assert_eq!(harness.state().current, "extras");
    assert_eq!(harness.state().checks, 1);
    assert!(heading_focused(&harness, "Extras"));
    assert!(has_button(&harness, "Back"));
    assert!(has_button(&harness, "Skip"));
}

// RC-WIZARD-2.2, RC-WIZARD-2.3: a failing check keeps the step, shows its message and marks the
// step's entry as an error.
#[test]
fn a_failing_check_keeps_the_step_with_its_message() {
    let mut harness = wizard(WizardHost {
        name: "Ada".to_owned(),
        check: WizardCheck::Fail("That name is taken.".to_owned()),
        ..WizardHost::default()
    });
    harness.run();
    press(&mut harness, "Next");
    assert_eq!(harness.state().current, "");
    assert!(
        harness
            .query_by_label_contains("That name is taken.")
            .is_some()
    );
    assert!(
        harness
            .query_by_label_contains("Account Has errors")
            .is_some()
    );
}

// RC-WIZARD-2.2, RC-WIZARD-2.6: a pending check disables the other buttons; leaving through the
// held current step aborts it.
#[test]
fn a_pending_check_is_left_by_showing_another_step() {
    let mut harness = wizard(WizardHost {
        name: "Ada".to_owned(),
        check: WizardCheck::Pending,
        ..WizardHost::default()
    });
    harness.run();
    // A pending check repaints every frame, so step a few frames instead of settling.
    harness.click(Role::Button, "Next").run_steps(3);
    assert_eq!(harness.state().current, "");
    assert!(harness.is_disabled(Role::Button, "Cancel"));
    harness.state_mut().current = "review".to_owned();
    harness.run_steps(2);
    assert_eq!(harness.state().aborted, 1);
    assert!(!harness.is_disabled(Role::Button, "Cancel"));
}

// RC-WIZARD-2.4, RC-WIZARD-2.5: Skip marks the step skipped, Back returns without a check, and a
// skipped step in the list moves back to it.
#[test]
fn skip_back_and_the_steps_list_move_without_checking() {
    let mut harness = wizard(WizardHost {
        current: "extras".to_owned(),
        ..WizardHost::default()
    });
    harness.run();
    press(&mut harness, "Skip");
    assert_eq!(harness.state().current, "review");
    assert!(harness.query_by_label_contains("Extras Skipped").is_some());
    press(&mut harness, "Back");
    assert_eq!(harness.state().current, "extras");
    assert_eq!(harness.state().checks, 0);
    harness.state_mut().current = "review".to_owned();
    harness.run();
    harness.get_by_label_contains("Extras Skipped").click();
    harness.run();
    assert_eq!(harness.state().current, "extras");
}

// RC-WIZARD-2.7: Finish on the last step finishes the workflow and disables Finish.
#[test]
fn finish_finishes_the_workflow() {
    let mut harness = wizard(WizardHost {
        current: "review".to_owned(),
        ..WizardHost::default()
    });
    harness.run();
    press(&mut harness, "Finish");
    assert_eq!(harness.state().finished, 1);
    assert!(harness.is_disabled(Role::Button, "Finish"));
    assert!(
        harness
            .query_by_label_contains("Review Completed")
            .is_some()
    );
}

/// A three-question survey: a required single choice, an optional multiple choice and a required
/// input.
struct SurveyHost {
    questions: Vec<Question>,
    answers: Answers,
    stepping: bool,
    read_only: bool,
    current: String,
    submitted: Option<Answers>,
}

impl Default for SurveyHost {
    fn default() -> Self {
        Self {
            questions: vec![
                Question::choices(
                    "size",
                    "Team size",
                    [
                        QuestionChoice::new("small", "Small"),
                        QuestionChoice::new("large", "Large").description("Ten or more"),
                    ],
                    false,
                )
                .required(true),
                Question::choices(
                    "tools",
                    "Tools",
                    [
                        QuestionChoice::new("notes", "Notes"),
                        QuestionChoice::new("boards", "Boards"),
                    ],
                    true,
                ),
                Question::input("goal", "Main goal")
                    .placeholder("Type your answer")
                    .required(true),
            ],
            answers: BTreeMap::new(),
            stepping: true,
            read_only: false,
            current: String::new(),
            submitted: None,
        }
    }
}

fn survey(host: SurveyHost) -> Harness<'static, SurveyHost> {
    Harness::new_ui_state(
        |ui, host: &mut SurveyHost| {
            let response = Questionnaire::new("survey", &host.questions, &mut host.answers)
                .stepping(host.stepping)
                .read_only(host.read_only)
                .current(&mut host.current)
                .label("Survey")
                .show(ui);
            if response.submitted.is_some() {
                host.submitted = response.submitted;
            }
        },
        host,
    )
}

// RC-QUESTIONNAIRE-1.2, RC-QUESTIONNAIRE-2.2: Next stops at a required question without an
// answer, marks it invalid and focuses its first option.
#[test]
fn next_stops_at_an_unanswered_required_question() {
    let mut harness = survey(SurveyHost::default());
    harness.run();
    assert_eq!(
        harness
            .value_of(Role::ProgressIndicator, "Questions")
            .as_deref(),
        Some("Question 1 of 3")
    );
    assert!(!has_button(&harness, "Skip"));
    press(&mut harness, "Next");
    harness.run();
    assert_eq!(harness.state().current, "");
    assert!(
        harness
            .query_by_label_contains("Answer this question to continue.")
            .is_some()
    );
    assert!(harness.has_focus(Role::RadioButton, "Small"));

    harness.click(Role::RadioButton, "Large").run();
    assert!(
        harness
            .query_by_label_contains("Answer this question to continue.")
            .is_none()
    );
    press(&mut harness, "Next");
    harness.run();
    assert_eq!(harness.state().current, "tools");
    assert!(harness.has_focus(Role::CheckBox, "Notes"));
}

// RC-QUESTIONNAIRE-2.1: Skip passes over an optional question and Previous steps back.
#[test]
fn skip_and_previous_step_through_the_questions() {
    let mut harness = survey(SurveyHost {
        current: "tools".to_owned(),
        ..SurveyHost::default()
    });
    harness.run();
    press(&mut harness, "Skip");
    assert_eq!(harness.state().current, "goal");
    assert!(has_button(&harness, "Submit"));
    assert!(!has_button(&harness, "Next"));
    press(&mut harness, "Previous");
    assert_eq!(harness.state().current, "tools");
}

// RC-QUESTIONNAIRE-1.3, RC-QUESTIONNAIRE-2.3: Enter in the last input submits; a blocked submit
// steps to the first unanswered required question.
#[test]
fn submit_steps_to_the_first_blocking_question_then_reports_the_answers() {
    let mut harness = survey(SurveyHost {
        current: "goal".to_owned(),
        ..SurveyHost::default()
    });
    harness.run();
    harness.focus(Role::TextInput, "Main goal").run();
    harness.type_in(Role::TextInput, "Main goal", "Plan").run();
    harness.press(Key::Enter).run();
    harness.run();
    assert!(harness.state().submitted.is_none());
    assert_eq!(harness.state().current, "size");

    harness.click(Role::RadioButton, "Small").run();
    harness.state_mut().current = "goal".to_owned();
    harness.run();
    press(&mut harness, "Submit");
    let submitted = harness.state().submitted.clone().expect("submitted");
    assert_eq!(submitted["size"], ["small"]);
    assert_eq!(submitted["tools"].len(), 0);
    assert_eq!(submitted["goal"], ["Plan"]);
}

// RC-QUESTIONNAIRE-1.1, RC-QUESTIONNAIRE-1.3: without stepping every question shows with Submit,
// and checkboxes collect several answers.
#[test]
fn every_question_shows_without_stepping() {
    let mut harness = survey(SurveyHost {
        stepping: false,
        ..SurveyHost::default()
    });
    harness.run();
    assert!(!harness.shows(Role::ProgressIndicator, "Questions"));
    assert!(harness.shows(Role::RadioGroup, "Team size"));
    harness.click(Role::CheckBox, "Notes").run();
    harness.click(Role::CheckBox, "Boards").run();
    assert_eq!(harness.state().answers["tools"], ["notes", "boards"]);
    assert!(has_button(&harness, "Submit"));
    assert!(!has_button(&harness, "Next"));
}

// RC-QUESTIONNAIRE-1.4, RC-CHOICE-1.3: the radios of a read-only questionnaire are edged in dashes,
// the chosen one too; those of one that can be answered are not.
#[test]
fn a_read_only_questionnaire_edges_its_radios_in_dashes() {
    for read_only in [true, false] {
        let mut answers = Answers::new();
        answers.insert("size".to_owned(), vec!["small".to_owned()]);
        let mut harness = survey(SurveyHost {
            stepping: false,
            read_only,
            answers,
            ..SurveyHost::default()
        });
        harness.run();
        let theme = rusty_components::Theme::of_ctx(&harness.ctx);
        for color in [theme.accent(), theme.border_strong()] {
            let dashes = crate::widgets::lines_in(&harness, color);
            assert_eq!(dashes.len() >= 4, read_only, "{color:?}: {dashes:?}");
        }
    }
}

// RC-QUESTIONNAIRE-1.4: a read-only questionnaire keeps its answers and never submits.
#[test]
fn a_read_only_questionnaire_never_submits() {
    let mut answers = Answers::new();
    answers.insert("size".to_owned(), vec!["small".to_owned()]);
    answers.insert("goal".to_owned(), vec!["Plan".to_owned()]);
    let mut harness = survey(SurveyHost {
        stepping: false,
        read_only: true,
        answers,
        ..SurveyHost::default()
    });
    harness.run();
    harness.click(Role::RadioButton, "Large").run();
    assert_eq!(harness.state().answers["size"], ["small"]);
    let submit = harness.get_by_role_and_label(Role::Button, "Submit");
    assert!(submit.accesskit_node().is_disabled());
    submit.click();
    harness.run();
    assert!(harness.state().submitted.is_none());
}

// RC-QUESTIONNAIRE-1.2, RC-WIZARD-3.1: a host that holds the step back ends the move: nothing
// repaints, and the step takes no focus when it shows later.
#[test]
fn a_step_the_host_holds_back_takes_no_focus_later() {
    #[derive(Default)]
    struct State {
        question: String,
        step: String,
        hold: bool,
        answers: Answers,
        note: String,
    }
    let mut harness = Harness::new_ui_state(
        |ui, state: &mut State| {
            let questions = [
                Question::input("a", "First"),
                Question::input("b", "Second"),
            ];
            let moved = Questionnaire::new("survey", &questions, &mut state.answers)
                .stepping(true)
                .current(&mut state.question)
                .show(ui)
                .moved;
            if moved && state.hold {
                state.question = "a".to_owned();
            }
            let steps = [WizardStep::new("one", "One"), WizardStep::new("two", "Two")];
            let moved = Wizard::new("setup", &steps)
                .current(&mut state.step)
                .show(ui, |_, _| ())
                .moved;
            if moved && state.hold {
                state.step = "one".to_owned();
            }
            let _ = TextField::new("Note", &mut state.note).show(ui);
        },
        State {
            hold: true,
            ..State::default()
        },
    );
    for nth in 0..2 {
        harness
            .get_all_by_role_and_label(Role::Button, "Next")
            .nth(nth)
            .expect("both offer Next")
            .click();
        assert!(harness.try_run().is_ok(), "it keeps repainting");
    }
    harness.focus(Role::TextInput, "Note").run();
    harness.state_mut().question = "b".to_owned();
    harness.state_mut().step = "two".to_owned();
    harness.run();
    harness.get_by_role_and_label(Role::TextInput, "Second");
    harness.get_by_role_and_label(Role::Heading, "Two");
    assert!(harness.has_focus(Role::TextInput, "Note"));
}

// RC-WIZARD-2.1: when the shown step goes, the first takes its place and stays shown when the
// step comes back.
#[test]
fn a_step_that_comes_back_does_not_take_over() {
    let mut harness = Harness::new_ui_state(
        |ui, without: &mut bool| {
            let mut steps = vec![
                WizardStep::new("a", "Contact"),
                WizardStep::new("b", "Extras"),
                WizardStep::new("c", "Review"),
            ];
            if *without {
                steps.remove(1);
            }
            let _ = Wizard::new("setup", &steps).show(ui, |_, _| ());
        },
        false,
    );
    press(&mut harness, "Next");
    harness.get_by_role_and_label(Role::Heading, "Extras");
    *harness.state_mut() = true;
    harness.run();
    harness.get_by_role_and_label(Role::Heading, "Contact");
    *harness.state_mut() = false;
    harness.run();
    harness.get_by_role_and_label(Role::Heading, "Contact");
}

// RC-QUESTIONNAIRE-1.3: the Enter that accepts a composed word is the input method's.
#[test]
fn enter_in_a_composition_stays_in_the_answer() {
    let mut harness = survey(SurveyHost {
        questions: vec![
            Question::input("goal", "Goal"),
            Question::input("why", "Why"),
        ],
        ..SurveyHost::default()
    });
    harness.focus(Role::TextInput, "Goal").run();
    harness.event(egui::Event::Ime(egui::ImeEvent::Preedit {
        text: "ka".to_owned(),
        active_range_chars: None,
    }));
    harness.run();
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().current, "");
    harness.event(egui::Event::Ime(egui::ImeEvent::Commit("ka".to_owned())));
    harness.run();
    harness.focus(Role::TextInput, "Goal").run();
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().current, "why");
}

// RC-WIZARD-2.8: a wizard started over shows its first step without errors.
#[test]
fn a_wizard_started_over_shows_no_errors() {
    let mut harness = Harness::new_ui_state(
        |ui, (name, again): &mut (String, bool)| {
            let steps = [WizardStep::new("one", "One"), WizardStep::new("two", "Two")];
            let wizard = Wizard::new("wizard", &steps).show(ui, |ui, step| {
                if step.id == "one" {
                    let _ = TextField::new("Name", name).required(true).show(ui);
                }
            });
            if std::mem::take(again) {
                name.clear();
                Wizard::reset(ui.ctx(), wizard.id);
            }
        },
        (String::new(), false),
    );
    press(&mut harness, "Next");
    let invalid = |harness: &Harness<'_, (String, bool)>| {
        harness
            .get_by_role_and_label(Role::TextInput, "Name")
            .accesskit_node()
            .data()
            .invalid()
            .is_some()
    };
    assert!(invalid(&harness));
    harness.state_mut().0 = "Ann".to_owned();
    harness.run();
    press(&mut harness, "Next");
    assert!(has_button(&harness, "Back"));
    harness.state_mut().1 = true;
    harness.run();
    assert!(!has_button(&harness, "Back"));
    assert!(!invalid(&harness));
}

/// Draws the wizard it is given inside whatever it sets up.
type Place = fn(&mut egui::Ui, &mut dyn FnMut(&mut egui::Ui));

/// The level of the wizard's heading for its current step, drawn by `place`.
fn wizard_heading_level(place: Place) -> Option<usize> {
    let steps = vec![WizardStep::new("account", "Account")];
    let mut harness = Harness::new_ui(move |ui| {
        place(ui, &mut |ui: &mut egui::Ui| {
            let _ = Wizard::new("setup", &steps).show(ui, |ui, _| ui.label("Body"));
        });
    });
    harness.run();
    harness
        .get_by_role_and_label(Role::Heading, "Account")
        .accesskit_node()
        .level()
        // accesskit counts from 0.
        .map(|level| level + 1)
}

// RC-WIZARD-1.2: the heading takes `heading_level`, else one below its section's, else 3.
#[test]
fn the_heading_level_follows_its_section() {
    assert_eq!(wizard_heading_level(|ui, wizard| wizard(ui)), Some(3));
    assert_eq!(
        wizard_heading_level(|ui, wizard| {
            rusty_components::heading::with_section_level(ui, 1, |ui| wizard(ui));
        }),
        Some(2)
    );
    let steps = vec![WizardStep::new("account", "Account")];
    let mut harness = Harness::new_ui(move |ui| {
        rusty_components::heading::with_section_level(ui, 1, |ui| {
            let _ = Wizard::new("setup", &steps)
                .heading_level(5)
                .show(ui, |ui, _| ui.label("Body"));
        });
    });
    harness.run();
    assert_eq!(
        harness
            .get_by_role_and_label(Role::Heading, "Account")
            .accesskit_node()
            .level(),
        Some(4)
    );
}

/// Where the step list and the panel sit, across or down.
fn wizard_parts(vertical: bool) -> (egui::Rect, egui::Rect) {
    let steps = vec![
        WizardStep::new("account", "Account"),
        WizardStep::new("review", "Review"),
    ];
    let mut harness = Harness::builder()
        .with_size(egui::vec2(800.0, 500.0))
        .build_ui_state(
            move |ui, panel: &mut egui::Rect| {
                let _ = Wizard::new("setup", &steps)
                    .vertical(vertical)
                    .show(ui, |ui, _| {
                        *panel = ui.label("Body").rect;
                    });
            },
            egui::Rect::NOTHING,
        );
    harness.run();
    let list = harness
        .get_all_by_role(Role::ListItem)
        .map(|item| item.rect())
        .reduce(egui::Rect::union)
        .unwrap_or(egui::Rect::NOTHING);
    (list, *harness.state())
}

// RC-WIZARD-1.4: vertical steps stand in a column at least 140 px wide beside the panel;
// otherwise they sit above it.
#[test]
fn vertical_steps_stand_beside_the_panel() {
    let (steps, panel) = wizard_parts(true);
    assert!(steps.right() < panel.left(), "{steps:?} beside {panel:?}");
    assert!(
        panel.left() - steps.left() >= 140.0,
        "the column is at least 140 wide"
    );
    let (steps, panel) = wizard_parts(false);
    assert!(
        steps.bottom() + 16.0 <= panel.top() + 0.5,
        "{steps:?} above {panel:?}"
    );
}

// RC-WIZARD-3.1: when the host shows another step, or takes the shown one out, the new heading
// takes the focus the old step held.
#[test]
fn a_step_the_host_shows_takes_the_focus_of_the_old_one() {
    let mut harness = wizard(WizardHost::default());
    harness.focus(Role::TextInput, "Name").run();
    harness.state_mut().current = "extras".to_owned();
    harness.run();
    assert!(heading_focused(&harness, "Extras"));
    harness.focus(Role::Button, "Skip").run();
    harness.state_mut().steps.remove(1);
    harness.run();
    assert!(heading_focused(&harness, "Account"));
}

// RC-WIZARD-1.3: without steps, such as while they load, the wizard offers only Cancel.
#[test]
fn a_wizard_without_steps_offers_cancel() {
    let mut harness = wizard(WizardHost {
        steps: Vec::new(),
        ..WizardHost::default()
    });
    harness.run();
    assert!(!has_button(&harness, "Next"));
    press(&mut harness, "Cancel");
    assert_eq!(harness.state().cancelled, 1);
}

// RC-WIZARD-2.3: a failure is over once the next attempt starts.
#[test]
fn a_new_attempt_clears_the_failure() {
    let mut harness = wizard(WizardHost {
        name: "Ada".to_owned(),
        check: WizardCheck::Fail("That name is taken.".to_owned()),
        ..WizardHost::default()
    });
    harness.run();
    press(&mut harness, "Next");
    let taken = |harness: &Harness<'_, WizardHost>| {
        ["That name is taken.", "Account Has errors"]
            .map(|text| harness.query_by_label_contains(text).is_some())
    };
    assert_eq!(taken(&harness), [true, true]);
    harness.state_mut().check = WizardCheck::Pending;
    harness.click(Role::Button, "Next").run_steps(3);
    assert_eq!(taken(&harness), [false, false]);
}

// RC-QUESTIONNAIRE-1.4, RC-CHECKBOX-1.6: the boxes of a read-only question are edged in dashes, the
// ticked one too, and a press leaves them; those of one that can be answered are not.
#[test]
fn a_read_only_questionnaire_edges_its_boxes_in_dashes() {
    for read_only in [true, false] {
        let mut host = SurveyHost {
            stepping: false,
            read_only,
            ..SurveyHost::default()
        };
        host.questions.retain(|question| question.name == "tools");
        host.answers
            .insert("tools".to_owned(), vec!["notes".to_owned()]);
        let mut harness = survey(host);
        harness.run();
        let theme = rusty_components::Theme::of_ctx(&harness.ctx);
        for color in [theme.accent(), theme.border_strong()] {
            let dashes = dash_ends_in(&harness, color);
            assert_eq!(dashes.len() >= 16, read_only, "{color:?}: {dashes:?}");
        }
        harness.click(Role::CheckBox, "Boards").run();
        let answers = harness.state().answers["tools"].len();
        assert_eq!(answers, if read_only { 1 } else { 2 });
    }
}

// RC-WIZARD-1.4: a line in the border color crosses the wizard over its footer.
#[test]
fn a_line_stands_over_the_footer() {
    let steps = [WizardStep::new("account", "Account")];
    let mut harness = Harness::new_ui(move |ui| {
        let _ = Wizard::new("setup", &steps).show(ui, |ui, _| ui.label("Body"));
    });
    harness.run();
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let body = harness.rect_of_label("Body");
    let button = harness.rect_of(Role::Button, "Finish");
    let ends = dash_ends_in(&harness, theme.border());
    let between: Vec<egui::Pos2> = ends
        .into_iter()
        .filter(|end| end.y > body.bottom() && end.y < button.top())
        .collect();
    assert!(
        matches!(between[..], [start, end] if (start.y - end.y).abs() < 0.01 && end.x - start.x > 400.0),
        "{between:?}"
    );
}

/// A wizard whose check runs until the harness lets it fail, over the step `draw` draws.
fn pending_step<T: 'static>(
    value: T,
    draw: impl Fn(&mut egui::Ui, &mut T) + 'static,
) -> Harness<'static, (WizardCheck, T)> {
    let steps = [WizardStep::new("only", "Only")];
    let mut harness = Harness::builder()
        .with_size(egui::vec2(700.0, 900.0))
        .build_ui_state(
            move |ui, (check, value): &mut (WizardCheck, T)| {
                let _ = Wizard::new("pending", &steps)
                    .validate(|_, _| check.clone())
                    .show(ui, |ui, _| draw(ui, value));
            },
            (WizardCheck::Pending, value),
        );
    harness.run_steps(3);
    harness
}

// RC-WIZARD-2.2, RC-FORM-1.13: while the step's check runs its field keeps focus and refuses
// edits, so the check answers for the value that moves on; a failed check opens it again.
#[test]
fn a_field_keeps_focus_and_refuses_edits_while_the_check_runs() {
    let mut harness = pending_step(String::new(), |ui, name| {
        let _ = TextField::new("Name", name).show(ui);
    });
    harness.click(Role::TextInput, "Name").run_steps(2);
    harness.type_in(Role::TextInput, "Name", "Ana").run_steps(2);
    harness.key_press(Key::Enter);
    harness.run_steps(3);
    harness.event(egui::Event::Text("Bob".to_owned()));
    harness.run_steps(3);
    assert_eq!(harness.state().1, "Ana");
    assert!(harness.has_focus(Role::TextInput, "Name"));

    harness.state_mut().0 = WizardCheck::Fail("Taken".to_owned());
    harness.run_steps(3);
    harness.event(egui::Event::Text("Bob".to_owned()));
    harness.run_steps(3);
    assert_eq!(harness.state().1, "AnaBob");
}

// RC-FORM-1.13: a locked step refuses edits in every kind of control, one without a field around
// it too.
#[cfg(all(feature = "code", feature = "data-views"))]
#[test]
fn every_control_refuses_edits_while_the_check_runs() {
    #[derive(Clone, Debug, Default, PartialEq)]
    struct Values {
        ticked: bool,
        on: bool,
        agreed: Option<bool>,
        choice: u8,
        segment: u8,
        code: String,
        note: String,
        plain: String,
        search: String,
        number: Option<rusty_components::Decimal>,
        facets: Vec<String>,
        filters: Vec<rusty_components::FilterCondition>,
    }
    let mut harness = pending_step(Values::default(), |ui, values| {
        ui.add(rusty_components::Checkbox::new(&mut values.ticked, "Tick"));
        ui.add(rusty_components::Switch::new(&mut values.on, "Turn"));
        ui.add(rusty_components::Radio::new(&mut values.choice, 1, "Pick"));
        ui.add(rusty_components::SegmentedChoice::new(
            &mut values.segment,
            [(0, "Left"), (1, "Right")],
        ));
        let _ = rusty_components::BooleanField::new("Agree", &mut values.agreed).show(ui);
        let _ = rusty_components::CodeField::new("Code", &mut values.code).show(ui);
        ui.add(rusty_components::Textarea::new(&mut values.note).label("Note"));
        ui.add(rusty_components::Input::new(&mut values.plain).label("Plain"));
        let _ = rusty_components::SearchField::new("Search", &mut values.search).show(ui);
        let _ = rusty_components::NumberField::new("Count", &mut values.number).show(ui);
        let facets = [rusty_components::FacetOption::new("red", "Red")];
        let _ = rusty_components::FacetList::new("colors", "Colors", &facets)
            .show(ui, &mut values.facets);
        let fields = [rusty_components::FilterField::new(
            "name",
            "Name",
            rusty_components::FilterFieldType::Text,
        )];
        let _ = rusty_components::FilterBar::new("filters", &fields, &mut values.filters).show(ui);
    });
    harness.click(Role::Button, "Finish").run_steps(3);
    for (role, label) in [
        (Role::CheckBox, "Tick"),
        (Role::Switch, "Turn"),
        (Role::RadioButton, "Pick"),
        (Role::RadioButton, "Right"),
        (Role::CheckBox, "Red"),
        (Role::CheckBox, "Agree"),
    ] {
        harness.click(role, label).run_steps(2);
    }
    for (role, label) in [
        (Role::MultilineTextInput, "Code"),
        (Role::MultilineTextInput, "Note"),
        (Role::TextInput, "Plain"),
        (Role::SearchInput, "Search"),
        (Role::SpinButton, "Count"),
    ] {
        harness.click(role, label).run_steps(2);
        harness.type_in(role, label, "1").run_steps(2);
    }
    assert_eq!(harness.state().1, Values::default());
}

// RC-FORM-1.13: a locked step reads out its tags and its two lists without letting them change, by
// their own read-only state: they stay reachable.
#[cfg(feature = "data-views")]
#[test]
fn a_locked_step_keeps_tags_and_lists_readable() {
    use rusty_components::{SelectionMode, Tag, TagGroup, TransferItem, TransferList};
    use std::collections::BTreeSet;
    type Values = (BTreeSet<String>, Vec<String>);
    let items = [("a", "Apple"), ("b", "Banana")].map(|(id, name)| TransferItem::new(id, name));
    let mut harness = pending_step(Values::default(), move |ui, (picked, chosen)| {
        let _ = TagGroup::new("Labels")
            .removable(true)
            .selection_mode(SelectionMode::Multiple)
            .show(ui, &[Tag::new("x", "Ripe")], picked);
        let _ = TransferList::new("fruit", "Fruit", &items).show(ui, chosen);
    });
    assert!(harness.shows(Role::Button, "Remove Ripe"));
    harness.click(Role::Button, "Finish").run_steps(3);
    assert!(!harness.shows(Role::Button, "Remove Ripe"));
    harness.click(Role::Row, "Ripe").run_steps(2);
    assert!(harness.has_focus(Role::Row, "Ripe"));
    assert!(!harness.is_disabled(Role::Row, "Banana"));
    harness.click(Role::Row, "Banana").run_steps(2);
    harness.key_press(Key::Enter);
    harness.run_steps(2);
    assert_eq!(harness.state().1, Values::default());
}
