//! Behaviour of the chat activity parts (reasoning, groups of steps, plan, status line), driven
//! by role and label with clicks as a user would.

use egui::accesskit::Role;
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{
    ChatPlan, ChatPlanStep, ChatReasoning, ChatStatusLine, ChatSteps, ChatToolKind, PlanStepStatus,
    ReasoningFormat, ReasoningStatus, StatusLineActivity, StepsAction, strings,
};

struct Activity {
    status: ReasoningStatus,
    choice: Option<bool>,
    running: bool,
    plan: Vec<ChatPlanStep>,
    line: Option<&'static str>,
    writing: bool,
}

fn activity() -> Activity {
    Activity {
        status: ReasoningStatus::Streaming,
        choice: None,
        running: true,
        plan: vec![
            ChatPlanStep::new("a", "Book the hotel", PlanStepStatus::Done),
            ChatPlanStep::new("b", "Pack the bags", PlanStepStatus::InProgress),
            ChatPlanStep::new("c", "Catch the train", PlanStepStatus::Pending),
        ],
        line: Some("Searching trains\u{2026}"),
        writing: false,
    }
}

const ACTIONS: [StepsAction; 2] = [
    StepsAction {
        kind: ChatToolKind::Read,
        count: 2,
    },
    StepsAction {
        kind: ChatToolKind::Command,
        count: 1,
    },
];

fn harness(state: Activity) -> Harness<'static, Activity> {
    Harness::builder()
        .with_size(egui::vec2(600.0, 900.0))
        .build_ui_state(
            |ui, state: &mut Activity| {
                rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
                ChatReasoning::new("r", "Compare the two routes.")
                    .status(state.status)
                    .title(Some("Checking opening hours"))
                    .duration_ms(Some(4_200))
                    .format(ReasoningFormat::Plain)
                    .expanded(&mut state.choice)
                    .show(ui);
                ChatSteps::new("s")
                    .running(state.running)
                    .actions(&ACTIONS)
                    .show(ui, |ui| {
                        ui.label("Read the timetable");
                    });
                ChatSteps::new("t")
                    .duration_ms(Some(12_400))
                    .show(ui, |ui| {
                        ui.label("Quiet step");
                    });
                ChatPlan::new("p", &state.plan).title(Some("Trip")).show(ui);
                ChatStatusLine::new("l")
                    .text(state.line)
                    .activity(if state.writing {
                        StatusLineActivity::Writing
                    } else {
                        StatusLineActivity::Thinking
                    })
                    .show(ui);
            },
            state,
        )
}

fn expanded(harness: &Harness<'_, Activity>, label: &str) -> Option<bool> {
    harness
        .get_by_role_and_label(Role::Button, label)
        .accesskit_node()
        .data()
        .is_expanded()
}

// RC-CHAT-ACTIVITY-1.2, RC-CHAT-ACTIVITY-1.3: streaming reasoning is open, labelled by its title
// and busy; complete reasoning collapses to how long it took.
#[test]
fn reasoning_opens_while_streaming_and_collapses_when_complete() {
    let mut harness = harness(activity());
    harness.run_steps(3);
    assert_eq!(expanded(&harness, "Checking opening hours"), Some(true));
    harness.get_by_label("Compare the two routes.");
    let panel = harness.get_by_role_and_label(Role::Group, "Checking opening hours");
    assert!(panel.accesskit_node().is_busy());
    harness.state_mut().status = ReasoningStatus::Complete;
    harness.run_steps(3);
    assert_eq!(expanded(&harness, "Thought for 4 s"), Some(false));
    assert!(harness.query_by_label("Compare the two routes.").is_none());
}

// RC-CHAT-ACTIVITY-1.5: the reader's choice wins over the status from then on.
#[test]
fn the_readers_choice_wins_over_the_status() {
    let mut harness = harness(activity());
    harness.run_steps(3);
    harness
        .get_by_role_and_label(Role::Button, "Checking opening hours")
        .click();
    harness.run_steps(3);
    assert_eq!(harness.state().choice, Some(false));
    assert_eq!(expanded(&harness, "Checking opening hours"), Some(false));
    harness.state_mut().status = ReasoningStatus::Complete;
    harness.run_steps(3);
    harness
        .get_by_role_and_label(Role::Button, "Thought for 4 s")
        .click();
    harness.run_steps(3);
    assert_eq!(expanded(&harness, "Thought for 4 s"), Some(true));
    harness.get_by_label("Compare the two routes.");
}

// RC-CHAT-ACTIVITY-2.2, RC-CHAT-ACTIVITY-2.3: a running group is open and says it works; once the
// run ends it collapses to its actions by kind, or to how long it took.
#[test]
fn steps_sum_up_their_run() {
    let mut harness = harness(activity());
    harness.run_steps(3);
    assert_eq!(expanded(&harness, "Working\u{2026}"), Some(true));
    harness.get_by_label("Read the timetable");
    assert_eq!(expanded(&harness, "Worked for 12 s"), Some(false));
    harness.state_mut().running = false;
    harness.run_steps(3);
    assert_eq!(expanded(&harness, "Read files, ran a command"), Some(false));
    assert!(harness.query_by_label("Read the timetable").is_none());
}

// RC-CHAT-ACTIVITY-3.1 to RC-CHAT-ACTIVITY-3.4: the plan lists its steps with their status
// words, says its progress, and announces changes together at most every two seconds.
#[test]
fn plan_lists_steps_and_announces_changes() {
    let mut harness = harness(activity());
    harness.run_steps(3);
    let list = harness.get_by_role_and_label(Role::List, "Trip");
    assert_eq!(
        list.accesskit_node().data().description(),
        Some("1 of 3 done")
    );
    let current = harness.get_by_label("Pack the bags, In progress");
    assert_eq!(
        current.accesskit_node().data().aria_current(),
        Some(egui::accesskit::AriaCurrent::Step)
    );
    harness.get_by_label("Catch the train, Pending");
    assert!(
        harness
            .query_by_label_contains("Book the hotel: done")
            .is_none()
    );
    {
        let plan = &mut harness.state_mut().plan;
        plan[1].status = PlanStepStatus::Done;
        plan[2].status = PlanStepStatus::InProgress;
    }
    harness.run_steps(12);
    harness.get_by_label("Pack the bags: done, Catch the train: in progress");
}

// RC-CHAT-ACTIVITY-4.1, RC-CHAT-ACTIVITY-4.2: the line announces its text when it appears and a
// new text once the interval ends; while the assistant writes nothing is announced.
#[test]
fn status_line_announces_what_the_assistant_does() {
    let mut harness = harness(activity());
    harness.run_steps(2);
    harness.get_by_label("Searching trains\u{2026}");
    harness.state_mut().line = Some("Comparing fares\u{2026}");
    let mut steps = 0;
    while harness.query_by_label("Comparing fares\u{2026}").is_none() {
        steps += 1;
        assert!(steps < 12, "announced within the interval");
        harness.run_steps(1);
    }
    // Just announced: the next text waits for the rest of the interval.
    harness.state_mut().line = Some("Checking seats\u{2026}");
    harness.run_steps(2);
    assert!(harness.query_by_label("Checking seats\u{2026}").is_none());
    harness.run_steps(8);
    harness.get_by_label("Checking seats\u{2026}");
    harness.state_mut().writing = true;
    harness.state_mut().line = Some("Writing the answer");
    harness.run_steps(12);
    assert!(harness.query_by_label("Writing the answer").is_none());
}

// RC-CHAT-ACTIVITY-1.3, RC-CHAT-ACTIVITY-2.3: durations read in whole seconds, then minutes.
#[test]
fn durations_read_in_seconds_and_minutes() {
    assert_eq!(strings::chat_reasoning_complete(Some(4)), "Thought for 4 s");
    assert_eq!(
        strings::chat_reasoning_complete(Some(65)),
        "Thought for 1 min 5 s"
    );
    assert_eq!(
        strings::chat_reasoning_complete(Some(120)),
        "Thought for 2 min"
    );
    assert_eq!(
        strings::chat_reasoning_complete(None),
        "Thought for a moment"
    );
    assert_eq!(
        strings::chat_steps_complete(&[], Some(0)),
        "Worked for a moment"
    );
    assert_eq!(
        strings::chat_steps_complete(
            &["edited files".to_owned(), "ran a command".to_owned()],
            None
        ),
        "Edited files, ran a command"
    );
}
