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

use super::support::Drive as _;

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

// RC-CHAT-ACTIVITY-1.2, RC-CHAT-ACTIVITY-1.3: streaming reasoning is open, labelled by its title
// and busy; complete reasoning collapses to how long it took.
#[test]
fn reasoning_opens_while_streaming_and_collapses_when_complete() {
    let mut harness = harness(activity());
    harness.run_steps(3);
    assert_eq!(
        harness.is_expanded(Role::Button, "Checking opening hours"),
        Some(true)
    );
    harness.get_by_label("Compare the two routes.");
    let panel = harness.get_by_role_and_label(Role::Group, "Checking opening hours");
    assert!(panel.accesskit_node().is_busy());
    harness.state_mut().status = ReasoningStatus::Complete;
    harness.run_steps(3);
    assert_eq!(
        harness.is_expanded(Role::Button, "Thought for 4 s"),
        Some(false)
    );
    assert!(!harness.shows_label("Compare the two routes."));
}

// RC-CHAT-ACTIVITY-1.5: the reader's choice wins over the status from then on.
#[test]
fn the_readers_choice_wins_over_the_status() {
    let mut harness = harness(activity());
    harness.run_steps(3);
    harness
        .click(Role::Button, "Checking opening hours")
        .run_steps(3);
    assert_eq!(harness.state().choice, Some(false));
    assert_eq!(
        harness.is_expanded(Role::Button, "Checking opening hours"),
        Some(false)
    );
    harness.state_mut().status = ReasoningStatus::Complete;
    harness.run_steps(3);
    harness.click(Role::Button, "Thought for 4 s").run_steps(3);
    assert_eq!(
        harness.is_expanded(Role::Button, "Thought for 4 s"),
        Some(true)
    );
    harness.get_by_label("Compare the two routes.");
}

// RC-CHAT-ACTIVITY-2.2, RC-CHAT-ACTIVITY-2.3: a running group is open and says it works; once the
// run ends it collapses to its actions by kind, or to how long it took.
#[test]
fn steps_sum_up_their_run() {
    let mut harness = harness(activity());
    harness.run_steps(3);
    assert_eq!(
        harness.is_expanded(Role::Button, "Working\u{2026}"),
        Some(true)
    );
    harness.get_by_label("Read the timetable");
    assert_eq!(
        harness.is_expanded(Role::Button, "Worked for 12 s"),
        Some(false)
    );
    harness.state_mut().running = false;
    harness.run_steps(3);
    assert_eq!(
        harness.is_expanded(Role::Button, "Read files, ran a command"),
        Some(false)
    );
    assert!(!harness.shows_label("Read the timetable"));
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
    while !harness.shows_label("Comparing fares\u{2026}") {
        steps += 1;
        assert!(steps < 12, "announced within the interval");
        harness.run_steps(1);
    }
    // Just announced: the next text waits for the rest of the interval.
    harness.state_mut().line = Some("Checking seats\u{2026}");
    harness.run_steps(2);
    assert!(!harness.shows_label("Checking seats\u{2026}"));
    harness.run_steps(8);
    harness.get_by_label("Checking seats\u{2026}");
    harness.state_mut().writing = true;
    harness.state_mut().line = Some("Writing the answer");
    harness.run_steps(12);
    assert!(!harness.shows_label("Writing the answer"));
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

/// Reasoning alone, complete unless `streaming`, in `format` when one is given; it keeps the
/// reader's choice.
fn reasoning(
    text: &'static str,
    format: Option<ReasoningFormat>,
) -> Harness<'static, Option<bool>> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(600.0, 300.0))
        .build_ui_state(
            move |ui, choice: &mut Option<bool>| {
                rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
                let mut reasoning = ChatReasoning::new("alone", text)
                    .status(ReasoningStatus::Streaming)
                    .title(Some("Weighing it"))
                    .expanded(choice);
                if let Some(format) = format {
                    reasoning = reasoning.format(format);
                }
                let _ = reasoning.show(ui);
            },
            None,
        );
    harness.run_steps(3);
    harness
}

/// The outline of what the trigger named `label` paints in `color` after its text.
fn after_label(
    harness: &Harness<'_, Option<bool>>,
    label: &str,
    color: egui::Color32,
) -> Vec<egui::Pos2> {
    let trigger = harness.rect_of(Role::Button, label);
    let text = crate::drawing::painted_text(harness, label).rect;
    let inside: Vec<egui::epaint::ClippedShape> = harness
        .output()
        .shapes
        .iter()
        .filter(|clipped| {
            let bounds = clipped.shape.visual_bounding_rect();
            trigger.contains_rect(bounds) && bounds.left() >= text.right()
        })
        .cloned()
        .collect();
    crate::drawing::outline(&inside, color)
}

// RC-CHAT-ACTIVITY-1.1: the trigger holds the label at the small text size and, after it, the
// chevron, right while collapsed and down while open; it reports `expanded`; the panel is a group
// named by the label holding the text.
#[test]
fn rc_chat_activity_1_1_the_disclosure() {
    let mut harness = reasoning("Compare the routes.", None);
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let label = crate::drawing::painted_text(&harness, "Weighing it");
    assert!((label.format.font_id.size - theme.tokens.font_size_sm).abs() < 0.01);
    let icon = theme.tokens.icon_size_sm;
    assert_eq!(harness.is_expanded(Role::Button, "Weighing it"), Some(true));
    crate::drawing::assert_draws_glyph(
        &after_label(&harness, "Weighing it", theme.muted()),
        rusty_components::Glyph::ChevronDown,
        icon,
        theme.muted(),
        "open",
    );
    let panel = harness.get_by_role_and_label(Role::Group, "Weighing it");
    panel.get_by_label("Compare the routes.");
    harness.click(Role::Button, "Weighing it").run_steps(3);
    harness.hover_at(egui::pos2(590.0, 290.0));
    harness.run_steps(2);
    crate::drawing::assert_draws_glyph(
        &after_label(&harness, "Weighing it", theme.muted()),
        rusty_components::Glyph::ChevronRight,
        icon,
        theme.muted(),
        "collapsed",
    );
    assert!(!harness.shows(Role::Group, "Weighing it"));
}

// RC-CHAT-ACTIVITY-1.4: the text is Markdown in muted type by default; `Plain` shows it as
// written.
#[test]
fn rc_chat_activity_1_4_markdown_or_plain() {
    let markdown = reasoning("Take the **coast** road.", None);
    let theme = rusty_theme::Theme::of_ctx(&markdown.ctx);
    let coast = crate::drawing::painted_texts(&markdown)
        .into_iter()
        .find(|text| text.text.contains("coast"))
        .expect("the text draws");
    assert!(!coast.text.contains("**"), "Markdown: {:?}", coast.text);
    assert_eq!(coast.color, theme.muted());
    let plain = reasoning("Take the **coast** road.", Some(ReasoningFormat::Plain));
    assert!(
        crate::drawing::painted_texts(&plain)
            .iter()
            .any(|text| text.text.contains("**coast**")),
        "as written"
    );
}

// RC-CHAT-ACTIVITY-2.4: a group of steps keeps the reader's choice over its run: a press closes
// a running group, which stays closed; `default_expanded` starts it as chosen; a held choice
// reports each press.
#[test]
fn rc_chat_activity_2_4_the_readers_choice_over_steps() {
    struct Run {
        running: bool,
        choice: Option<bool>,
        toggled: Vec<bool>,
    }
    let mut harness = Harness::builder()
        .with_size(egui::vec2(600.0, 400.0))
        .build_ui_state(
            |ui, run: &mut Run| {
                rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
                let out = ChatSteps::new("held")
                    .running(run.running)
                    .duration_ms(Some(3_000))
                    .expanded(&mut run.choice)
                    .show(ui, |ui| {
                        ui.label("Held step");
                    });
                run.toggled.extend(out.toggled);
                let _ = ChatSteps::new("closed")
                    .duration_ms(Some(5_000))
                    .default_expanded(true)
                    .show(ui, |ui| {
                        ui.label("Opened step");
                    });
            },
            Run {
                running: true,
                choice: None,
                toggled: Vec::new(),
            },
        );
    harness.run_steps(3);
    harness.get_by_label("Opened step");
    harness.get_by_label("Held step");
    harness.click(Role::Button, "Working\u{2026}").run_steps(3);
    assert!(!harness.shows_label("Held step"), "closed while running");
    assert_eq!(harness.state().choice, Some(false));
    assert_eq!(harness.state().toggled, [false]);
    harness.state_mut().running = false;
    harness.run_steps(3);
    harness.click(Role::Button, "Worked for 3 s").run_steps(3);
    harness.get_by_label("Held step");
    assert_eq!(harness.state().toggled, [false, true]);
}

// RC-CHAT-ACTIVITY-1.4: a duration as long as they come is still written.
#[test]
fn the_longest_duration_is_written() {
    let mut harness = Harness::new_ui(|ui| {
        ChatSteps::new("long")
            .duration_ms(Some(u64::MAX))
            .show(ui, |ui| {
                ui.label("Endless step");
            });
    });
    harness.run();
    let shown = super::drawing::painted_texts(&harness);
    assert!(
        shown.iter().any(|text| text.text.starts_with("Worked for")),
        "{:?}",
        shown.iter().map(|text| &text.text).collect::<Vec<_>>()
    );
}
