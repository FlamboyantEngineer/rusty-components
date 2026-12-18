//! The trip planner the live sections talk to (ui-components' `agents.planner`): a script by the
//! reader's words or `/` command. `book` awaits an approval in the stream, `cancel` asks one the
//! next turn answers, `ask` asks a card of questions, `plan` works through a plan then shows a diff
//! and a terminal, `ferry` fails once, and anything else searches, then answers with a table, code
//! and sources. The planner reacts 👀 while it works and 👍 (❤️ for a thank-you) once it is done.

use std::collections::VecDeque;

use rusty_components::{
    ChatCodePart, ChatDiffPart, ChatMessageData, ChatPlanStep, ChatQuestionItem,
    ChatQuestionOption, ChatSource, ChatStreamEvent, ChatToolKind, CodeBlockVariant,
    PlanStepStatus, QuestionSelection,
};

use super::agent::{Step, last_words, pause, result, tool, words};

fn emit(event: ChatStreamEvent) -> Step {
    Step::Emit(event)
}

fn react(emoji: &str, reacted: bool) -> Step {
    emit(ChatStreamEvent::Reaction {
        emoji: emoji.to_owned(),
        message_id: None,
        reacted,
    })
}

fn status(text: &str) -> Step {
    emit(ChatStreamEvent::Status(text.to_owned()))
}

fn finish(steps: &mut VecDeque<Step>, thanked: bool) {
    steps.push_back(react("👀", false));
    steps.push_back(react(if thanked { "❤️" } else { "👍" }, true));
    steps.push_back(emit(ChatStreamEvent::Finish));
}

/// A thought the reply opens with.
fn think(steps: &mut VecDeque<Step>, turn: usize, text: &str) {
    let id = format!("planner-think-{turn}");
    steps.push_back(emit(ChatStreamEvent::ReasoningDelta {
        id: id.clone(),
        text: text.to_owned(),
    }));
    steps.extend(pause("Thinking…", 8));
    steps.push_back(emit(ChatStreamEvent::ReasoningEnd {
        id,
        duration_ms: None,
    }));
    steps.push_back(status(""));
}

fn book(steps: &mut VecDeque<Step>, turn: usize) {
    let id = format!("book-{turn}");
    steps.push_back(tool(
        &id,
        "book_table",
        "Taberna da Rua",
        ChatToolKind::Edit,
    ));
    steps.push_back(emit(ChatStreamEvent::ApprovalRequest {
        id: id.clone(),
        scope_label: Some("Booking tables".to_owned()),
        awaits: true,
    }));
    let mut approved = vec![result(&id, "Table for two at 8 pm")];
    approved.extend(words("Booked: a table for two at **8 pm** on Saturday."));
    approved.push(react("👀", false));
    approved.push(react("👍", true));
    approved.push(emit(ChatStreamEvent::Finish));
    let mut denied: Vec<Step> = words("All right, I did not book anything.").collect();
    denied.push(react("👀", false));
    denied.push(emit(ChatStreamEvent::Finish));
    steps.push_back(Step::AwaitApproval {
        id,
        approved,
        denied,
    });
}

fn cancel(steps: &mut VecDeque<Step>, turn: usize) {
    let id = format!("cancel-{turn}");
    steps.extend(words("I can cancel the old hotel once you approve. "));
    steps.push_back(tool(
        &id,
        "cancel_booking",
        "Hotel Ribeira",
        ChatToolKind::Edit,
    ));
    steps.push_back(emit(ChatStreamEvent::ApprovalRequest {
        id,
        scope_label: Some("Cancelling bookings".to_owned()),
        awaits: false,
    }));
    steps.push_back(react("👀", false));
    steps.push_back(emit(ChatStreamEvent::Finish));
}

fn ask(steps: &mut VecDeque<Step>, turn: usize) {
    let id = format!("ask-{turn}");
    steps.extend(words("Two questions first. "));
    let area = ChatQuestionItem {
        header: Some("Area".to_owned()),
        options: vec![
            ChatQuestionOption::new("ribeira", "Ribeira").description("Close to the river"),
            ChatQuestionOption::new("bonfim", "Bonfim").description("Quieter and cheaper"),
        ],
        ..ChatQuestionItem::new("area", "Which area suits you?", QuestionSelection::Single)
    };
    let nights = ChatQuestionItem {
        header: Some("Nights".to_owned()),
        options: vec![
            ChatQuestionOption::new("two", "Two"),
            ChatQuestionOption::new("three", "Three"),
        ],
        ..ChatQuestionItem::new("nights", "How many nights?", QuestionSelection::Single)
    };
    steps.push_back(emit(ChatStreamEvent::Question {
        id: id.clone(),
        questions: vec![area, nights],
        awaits: true,
    }));
    steps.push_back(Step::AwaitAnswers(id));
    steps.extend(words("Thanks, I will look for rooms there."));
}

fn plan(steps: &mut VecDeque<Step>, turn: usize) {
    let id = format!("plan-{turn}");
    let labels = [
        ("trains", "Check the trains"),
        ("rooms", "Compare the rooms"),
        ("notes", "Update the trip notes"),
    ];
    let make = |done: usize| {
        labels
            .iter()
            .enumerate()
            .map(|(index, (step, label))| {
                let status = match index.cmp(&done) {
                    std::cmp::Ordering::Less => PlanStepStatus::Done,
                    std::cmp::Ordering::Equal => PlanStepStatus::InProgress,
                    std::cmp::Ordering::Greater => PlanStepStatus::Pending,
                };
                ChatPlanStep::new(*step, *label, status)
            })
            .collect()
    };
    steps.push_back(emit(ChatStreamEvent::Plan {
        id: id.clone(),
        title: Some("Weekend plan".to_owned()),
        steps: make(0),
    }));
    for (index, (step, _)) in labels.iter().enumerate() {
        steps.extend(pause("Working through the plan…", 10));
        steps.push_back(emit(ChatStreamEvent::PlanStep {
            plan_id: id.clone(),
            step_id: (*step).to_owned(),
            status: PlanStepStatus::Done,
        }));
        if let Some((next, _)) = labels.get(index + 1) {
            steps.push_back(emit(ChatStreamEvent::PlanStep {
                plan_id: id.clone(),
                step_id: (*next).to_owned(),
                status: PlanStepStatus::InProgress,
            }));
        }
    }
    steps.push_back(status(""));
    steps.push_back(emit(ChatStreamEvent::Diff(ChatDiffPart {
        id: Some(format!("plan-diff-{turn}")),
        title: Some("trip-notes.md".to_owned()),
        old_text: "Saturday: castle\nSunday: free\n".to_owned(),
        new_text: "Saturday: castle at nine\nSunday: ferry to Cacilhas\n".to_owned(),
    })));
    steps.push_back(emit(ChatStreamEvent::Code(ChatCodePart {
        id: Some(format!("plan-terminal-{turn}")),
        code: "$ trip check\n3 bookings, 0 clashes".to_owned(),
        language: None,
        title: Some("Terminal".to_owned()),
        variant: CodeBlockVariant::Terminal,
    })));
    steps.extend(words("The plan is done and the notes are updated."));
}

fn summarize(steps: &mut VecDeque<Step>, turn: usize) {
    let id = format!("search-{turn}");
    steps.push_back(tool(
        &id,
        "web_search",
        "Lisbon weekend",
        ChatToolKind::Search,
    ));
    steps.extend(pause("Searching the web…", 14));
    steps.push_back(result(&id, "2 results"));
    let weather = format!("weather-{turn}");
    steps.push_back(tool(&weather, "get_weather", "Lisbon", ChatToolKind::Fetch));
    steps.extend(pause("Checking the forecast…", 10));
    steps.push_back(result(&weather, "Sunny, 22 °C"));
    steps.push_back(status(""));
    steps.extend(words(
        "Here is the weekend in short:\n\n| Day | Morning | Afternoon |\n| --- | --- | --- |\n| Saturday | Castle | Alfama walk |\n| Sunday | Belém | Ferry |\n\n",
    ));
    steps.push_back(emit(ChatStreamEvent::Code(ChatCodePart {
        id: Some(format!("summary-code-{turn}")),
        code: "{ \"castle\": \"09:00\", \"ferry\": \"16:30\" }".to_owned(),
        language: Some("json".to_owned()),
        title: Some("times.json".to_owned()),
        variant: CodeBlockVariant::Code,
    })));
    steps.extend(words(
        "Book the castle early: the queue is short before ten.",
    ));
    for (index, (title, site)) in [
        (
            "Castelo de São Jorge: opening hours",
            "castelodesaojorge.pt",
        ),
        ("Ferries to Cacilhas", "ttsl.pt"),
    ]
    .into_iter()
    .enumerate()
    {
        steps.push_back(emit(ChatStreamEvent::Source(
            ChatSource::new(title)
                .id(format!("source-{turn}-{index}"))
                .url(format!("https://{site}/"))
                .site_name(site),
        )));
    }
}

/// The planner's script, for a conversation whose reader is `reader`.
pub(crate) fn planner_script(
    reader: &'static str,
) -> impl FnMut(&[ChatMessageData], usize) -> VecDeque<Step> + 'static {
    let mut ferry_failed = false;
    move |messages, turn| {
        let mut steps = VecDeque::new();
        // A turn after a decision: the last message is the planner's own.
        if messages
            .last()
            .is_some_and(|message| message.author_id.as_deref() != Some(reader))
        {
            steps.extend(words("Done: the old hotel is cancelled."));
            steps.push_back(emit(ChatStreamEvent::Finish));
            return steps;
        }
        let asked = last_words(messages);
        steps.push_back(react("👀", true));
        think(
            &mut steps,
            turn,
            "The reader is planning a weekend; keep it practical.",
        );
        if asked.contains("book") {
            book(&mut steps, turn);
            return steps;
        }
        if asked.contains("cancel") {
            cancel(&mut steps, turn);
            return steps;
        }
        if asked.contains("ask") {
            ask(&mut steps, turn);
        } else if asked.contains("plan") {
            plan(&mut steps, turn);
        } else if asked.contains("ferry") {
            steps.extend(words("The ferries leave every twenty minutes"));
            if !ferry_failed {
                ferry_failed = true;
                steps.push_back(react("👀", false));
                steps.push_back(emit(ChatStreamEvent::Error(
                    "The ferry timetable did not answer.".to_owned(),
                )));
                return steps;
            }
            steps.extend(words(", the last one at 21:40."));
        } else {
            summarize(&mut steps, turn);
        }
        finish(&mut steps, asked.contains("thank"));
        steps
    }
}
