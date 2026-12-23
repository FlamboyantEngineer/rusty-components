//! Message display (`chat-display-cases.tsx`), Wide content (`chat-wide-content-cases.tsx`) and
//! Long conversation (`chat-long-cases.tsx`).

use egui::Ui;
use rusty_components::{
    AttachmentData, ChatCodePart, ChatFilesPart, ChatMessageData, ChatPart, ChatSource,
    ChatSourcesPart, ChatToolKind, ChatVariant, ChatWidth, Checkbox, Choice, ChoiceGroup,
    ChoiceOrientation, ScrollMode, TimePlacement, ToolCallStatus,
};

use super::agent::{ScriptedAgent, answer_script};
use super::{
    ChatLab, LAB_NOW, PLANNER, READER, assistant_people, reasoning_part, text_message, tool_part,
};
use crate::section::{caption, cycled, section};

/// The display options under the reader's control, and the demos' agents.
#[derive(Debug)]
pub(crate) struct DisplayState {
    agents: Option<[ScriptedAgent; 3]>,
    avatars: bool,
    names: bool,
    sent_bubble: bool,
    received_bubble: bool,
    collapse_footer: bool,
    every_time: bool,
    sent_full: bool,
    received_full: bool,
    time: Option<TimePlacement>,
    activity_time: Option<TimePlacement>,
    wide_bubble: bool,
    whole: bool,
    short_gap: bool,
}

impl Default for DisplayState {
    fn default() -> Self {
        Self {
            agents: None,
            avatars: false,
            names: false,
            sent_bubble: true,
            received_bubble: false,
            collapse_footer: true,
            every_time: false,
            sent_full: false,
            received_full: true,
            time: Some(TimePlacement::Footer),
            activity_time: Some(TimePlacement::None),
            wide_bubble: false,
            whole: false,
            short_gap: false,
        }
    }
}

fn display_messages() -> Vec<ChatMessageData> {
    let cafes = ChatSource {
        id: Some("cafes".to_owned()),
        snippet: Some("Three cafes serve lunch from noon, with tables on the square.".to_owned()),
        ..ChatSource::new("Cafes on Castle square").url("https://example.com/castle-square/cafes")
    };
    let gardens = ChatSource {
        id: Some("gardens".to_owned()),
        snippet: Some("The gardens open at nine every day except Monday.".to_owned()),
        ..ChatSource::new("Castle gardens opening hours").url("https://example.com/castle/gardens")
    };
    let ChatPart::ToolCall(mut search) = tool_part(
        "display-4-search",
        "search_places",
        Some("Searched cafes near the castle"),
        None,
        ChatToolKind::Search,
        ToolCallStatus::Succeeded,
    ) else {
        unreachable!("tool_part makes a tool call")
    };
    search.call.args = Some(r#"{"near":"Castle square","type":"cafe"}"#.to_owned());
    search.call.result = Some(r#"{"count":3}"#.to_owned());
    let sources = |source: ChatSource| {
        ChatPart::Sources(ChatSourcesPart {
            id: None,
            sources: vec![source],
        })
    };
    vec![
        text_message(
            "display-1",
            READER,
            "2026-04-20T10:00:00",
            "Which day suits the castle best?",
        ),
        text_message(
            "display-2",
            PLANNER,
            "2026-04-20T10:01:00",
            "Go on **Tuesday** morning: the queues are shortest before ten, and the gardens open at nine.",
        ),
        text_message(
            "display-3",
            READER,
            "2026-04-20T10:02:00",
            "And where should we eat after?",
        ),
        ChatMessageData::new(
            "display-4",
            Some(PLANNER),
            "2026-04-20T10:02:30Z",
            vec![
                reasoning_part(
                    "display-4-reasoning",
                    "Lunch near the castle: look for cafes on the square below it.",
                    None,
                    Some(1800),
                ),
                ChatPart::ToolCall(search),
            ],
        ),
        ChatMessageData::new(
            "display-5",
            Some(PLANNER),
            "2026-04-20T10:03:00Z",
            vec![
                ChatPart::text(
                    "The square below the castle has a few small cafes with lunch menus [1].",
                ),
                sources(cafes),
            ],
        ),
        ChatMessageData::new(
            "display-6",
            Some(PLANNER),
            "2026-04-20T10:03:10Z",
            vec![sources(gardens)],
        ),
    ]
}

const PROMPT: [&str; 7] = [
    "Plan a three-day walking trip along the coast for two people who like quiet villages, good coffee and short ferry crossings between the islands.",
    "",
    "1. Daily routes",
    "Keep each day under fifteen kilometres, start every route at a railway station or a ferry pier, and list the cafes and bakeries along the way with their opening hours.",
    "",
    "2. Rainy-day plans",
    "For each day, suggest an indoor alternative within one stop of the route: a museum, a covered market or a library reading room that welcomes visitors.",
];

fn wide_messages() -> Vec<ChatMessageData> {
    let mut reply = vec!["Here is the prompt, as plain text:", "", "```text"];
    reply.extend(PROMPT);
    reply.extend([
        "```",
        "",
        "And the script that checks each route against the timetable:",
        "",
        "```ts",
        "export async function checkRoute(route: Route, timetable: Timetable): Promise<RouteCheck> {",
        "  const departures = timetable.departuresFrom(route.start).filter((departure) => departure.time >= route.earliestStart && departure.time <= route.latestStart); // keep the morning window",
        "  return { route: route.id, departures, isWalkable: route.lengthKm <= 15 };",
        "}",
        "```",
        "",
        "It reads `timetable.departuresFromStationOrPierWithinTheMorningWindowAndWithoutChanges()` and stores its results under https://example.com/trips/coast/three-days/routes/checked/2026-04-20/summary-with-every-departure.json.",
        "",
        "| Day | Start | Finish | Length | Ferry | Cafes | Indoor alternative |",
        "| --- | --- | --- | --- | --- | --- | --- |",
        "| Friday | Harbour station | North pier | 12 km | 09:40 | Three on the quay | Maritime museum |",
        "| Saturday | North pier | Lighthouse village | 14 km | 10:15 | Two in the square | Covered market |",
        "| Sunday | Lighthouse village | Harbour station | 11 km | 08:55 | One bakery | Library reading room |",
    ]);
    vec![
        text_message(
            "wide-1",
            READER,
            "2026-04-20T10:00:00",
            "Write the trip prompt and a script to check it. The draft is in drafts/coast-trip-three-days-quiet-villages-good-coffee-short-ferries-final-final.md",
        ),
        text_message("wide-2", PLANNER, "2026-04-20T10:01:00", &reply.join("\n")),
        ChatMessageData::new(
            "wide-3",
            Some(PLANNER),
            "2026-04-20T10:01:30Z",
            vec![ChatPart::Code(ChatCodePart {
                id: Some("wide-3-code".to_owned()),
                language: Some("py".to_owned()),
                title: Some("check_routes.py".to_owned()),
                code: [
                    "def check(routes, limit_km=15):",
                    "    \"\"\"Keep the routes short enough to walk in a day, with a ferry in the morning window.\"\"\"",
                    "    return [route for route in routes if route.length_km <= limit_km and route.ferry_departs_between(\"08:30\", \"10:30\")]",
                ]
                .join("\n"),
                ..ChatCodePart::default()
            })],
        ),
    ]
}

const LONG_QUESTIONS: [&str; 3] = [
    "Could you plan a **weekend** by the sea? We like walking and good coffee.",
    "Sounds good. What about rain?",
    "Is there a market on Sunday?",
];

const LONG_ANSWERS: [&str; 3] = [
    "Here is a plan:\n\n1. Arrive on Friday evening and walk the harbour.\n2. Saturday: the coast path, about 12 km, with a stop at the lighthouse café.\n3. Sunday: the market, then the train home.",
    "If it rains, swap the coast path for the maritime museum and the covered market. Both are a short walk from the harbour.",
    "Yes, the market hall opens at eight on Sunday, and the bakery beside it an hour earlier.",
];

const LONG_TOOLS: [(&str, ChatToolKind); 5] = [
    ("read_file", ChatToolKind::Read),
    ("edit_file", ChatToolKind::Edit),
    ("run_command", ChatToolKind::Command),
    ("search_places", ChatToolKind::Search),
    ("fetch_page", ChatToolKind::Fetch),
];

/// `count` photos the reader or the planner shared in message `index`.
fn pictures(index: usize, count: usize) -> ChatPart {
    let attachments = (0..count)
        .map(|at| {
            let mut photo = AttachmentData::new(
                format!("long-{index}-picture-{at}"),
                format!("photo-{index}-{at}.jpg"),
                "image/jpeg",
            );
            photo.size = Some(48_000);
            photo
        })
        .collect();
    ChatPart::Files(ChatFilesPart {
        id: None,
        attachments,
    })
}

/// One message of the long conversation: a question, or a reply with reasoning, three to six
/// tool calls (one in eleven failed), the answer, and now and then a photo or JSON.
fn long_message(index: usize) -> ChatMessageData {
    // 2026-04-01 08:00 UTC, then one message every ten minutes.
    let at = jiff::Timestamp::from_second(1_775_030_400 + 600 * i64::try_from(index).unwrap_or(0))
        .map(|t| t.strftime("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_default();
    let id = format!("long-{}", index + 1);
    if index.is_multiple_of(2) {
        let mut parts = vec![ChatPart::text(*cycled(&LONG_QUESTIONS, index))];
        if index.is_multiple_of(6) {
            parts.push(pictures(index, 2));
        }
        return ChatMessageData::new(id, Some(READER), at, parts);
    }
    let mut parts = vec![reasoning_part(
        &format!("long-{index}-reasoning"),
        "A quiet weekend: look for cafés that open late and a walk that fits a day.",
        None,
        Some(4200),
    )];
    for call in 0..3 + index % 4 {
        let (name, kind) = *cycled(&LONG_TOOLS, index + call);
        let failed = (index + call).is_multiple_of(11);
        let ChatPart::ToolCall(mut part) = tool_part(
            &format!("long-{index}-call-{call}"),
            name,
            None,
            Some(&format!("notes/day-{}.md", (index + call) % 9)),
            kind,
            if failed {
                ToolCallStatus::Failed
            } else {
                ToolCallStatus::Succeeded
            },
        ) else {
            unreachable!("tool_part makes a tool call")
        };
        part.call.error = failed.then(|| "The page did not answer.".to_owned());
        part.call.duration_ms = Some(300 + ((index * 37 + call * 91) % 4000) as u64);
        part.call.args = Some(format!(
            r#"{{"query":"harbour café","day":{},"filters":["open late","quiet"]}}"#,
            (index + call) % 9
        ));
        part.call.result =
            Some(r#"{"count":2,"places":["Lighthouse café","Market hall"]}"#.to_owned());
        parts.push(ChatPart::ToolCall(part));
    }
    parts.push(ChatPart::text(*cycled(&LONG_ANSWERS, index)));
    if index % 4 == 1 {
        parts.push(pictures(index, 1));
    }
    if index % 8 == 3 {
        parts.push(ChatPart::Code(ChatCodePart {
            language: Some("json".to_owned()),
            code: "{\n  \"day\": \"Saturday\",\n  \"walk\": \"12 km\"\n}".to_owned(),
            ..ChatCodePart::default()
        }));
    }
    ChatMessageData::new(id, Some(PLANNER), at, parts)
}

fn agents(state: &mut DisplayState) -> &mut [ScriptedAgent; 3] {
    state.agents.get_or_insert_with(|| {
        let agent =
            |messages| ScriptedAgent::new(READER, PLANNER, LAB_NOW, messages, answer_script);
        [
            agent(display_messages()),
            agent(wide_messages()),
            agent((0..1000).map(long_message).collect()),
        ]
    })
}

fn placement_choices() -> [Choice<TimePlacement>; 4] {
    [
        Choice::new(TimePlacement::None, "Hidden"),
        Choice::new(TimePlacement::Header, "Beside the name"),
        Choice::new(TimePlacement::Footer, "Under the message, on hover"),
        Choice::new(TimePlacement::Tooltip, "In a tooltip, on hover"),
    ]
}

/// The Message display section.
pub(crate) fn display(ui: &mut Ui, lab: &mut ChatLab) {
    let state = &mut lab.display;
    agents(state)[0].tick(ui);
    section(
        ui,
        "Message display",
        "Avatars, author names, times and message backgrounds are each optional. The demo starts minimal: no avatars or names, each time under its message only while the message is hovered or holds focus, with its actions, its line taking no room until it opens after a short pause (the day separators stay), and no time on the planner's entries without written text, such as its reasoning, tool calls and sources, your messages in bubbles and the planner's replies as plain text across the width. Each message keeps its author and time in its accessible name. Messages without written text take their own time placement; a written reply with sources keeps its one time. Without room for the time only on hover, each message keeps the time's line. A tooltip shows the time over a message after the tooltip delay. Only the last message of a burst (one author's messages within five minutes of each other) shows a time; Time on every message shows each one. Toggle the options to compare with the default look.",
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.add(Checkbox::new(&mut state.avatars, "Avatars"));
                ui.add(Checkbox::new(&mut state.names, "Names"));
                ui.add(Checkbox::new(
                    &mut state.sent_bubble,
                    "Background on my messages",
                ));
                ui.add(Checkbox::new(
                    &mut state.collapse_footer,
                    "Room for the time only on hover",
                ));
                ui.add(Checkbox::new(
                    &mut state.received_bubble,
                    "Background on replies",
                ));
                ui.add(Checkbox::new(
                    &mut state.every_time,
                    "Time on every message",
                ));
                ui.add(Checkbox::new(
                    &mut state.sent_full,
                    "Full width for my messages",
                ));
                ui.add(Checkbox::new(
                    &mut state.received_full,
                    "Full width for replies",
                ));
            });
            ui.add(Checkbox::new(
                &mut state.short_gap,
                "One-minute bursts (group_gap; five minutes by default)",
            ));
            let _ = ChoiceGroup::new("Message times", &mut state.time)
                .orientation(ChoiceOrientation::Horizontal)
                .choices(placement_choices())
                .show(ui);
            let _ = ChoiceGroup::new("Times without written text", &mut state.activity_time)
                .orientation(ChoiceOrientation::Horizontal)
                .choices(placement_choices())
                .show(ui);
            let variant = |bubble| {
                if bubble {
                    ChatVariant::Bubble
                } else {
                    ChatVariant::Plain
                }
            };
            let width = |full| {
                if full {
                    ChatWidth::Full
                } else {
                    ChatWidth::Inset
                }
            };
            let people = assistant_people();
            let (time, activity) = (
                state.time.unwrap_or_default(),
                state.activity_time.unwrap_or_default(),
            );
            let gap = if state.short_gap { 60.0 } else { 300.0 };
            let (avatars, names, every, collapse) = (
                state.avatars,
                state.names,
                state.every_time,
                state.collapse_footer,
            );
            let sent = (variant(state.sent_bubble), width(state.sent_full));
            let received = (variant(state.received_bubble), width(state.received_full));
            let agent = &mut agents(state)[0];
            let now = agent.now();
            ui.allocate_ui(egui::vec2(ui.available_width().min(640.0), 460.0), |ui| {
                let out = agent
                    .controller
                    .chat("lab-display", &people)
                    .label("Conversation with the trip planner")
                    .now(now)
                    .height(460.0)
                    .show_avatars(avatars)
                    .show_author_names(names)
                    .time_placement(time)
                    .activity_time_placement(activity)
                    .collapse_footer_time(collapse)
                    .shows_every_time(every)
                    .group_gap(gap)
                    .variants(sent.0, received.0)
                    .widths(sent.1, received.1)
                    .copies(true)
                    .placeholder("Ask the trip planner…")
                    .show(ui);
                agent.controller.apply(&out);
            });
        },
    );
}

/// The Wide content section.
pub(crate) fn wide_content(ui: &mut Ui, lab: &mut ChatLab) {
    let state = &mut lab.display;
    agents(state)[1].tick(ui);
    section(
        ui,
        "Wide content",
        "Content wider than the chat stays inside it. Prose, a long file name, a long link and long inline code wrap; a text fence holds prose, so it wraps too; code keeps its lines and scrolls sideways inside its own frame; a wide table scrolls sideways in its frame. Fenced code and code parts are highlighted by their language (ts, py and the other Code Editor presets and their short names).",
        |ui| {
            ui.add(Checkbox::new(
                &mut state.wide_bubble,
                "Background on replies",
            ));
            let received = if state.wide_bubble {
                ChatVariant::Bubble
            } else {
                ChatVariant::Plain
            };
            let people = assistant_people();
            let agent = &mut agents(state)[1];
            let now = agent.now();
            ui.allocate_ui(egui::vec2(ui.available_width().min(520.0), 1250.0), |ui| {
                let out = agent
                    .controller
                    .chat("lab-wide", &people)
                    .label("Conversation with wide content")
                    .now(now)
                    .height(1250.0)
                    .variants(ChatVariant::Bubble, received)
                    .scroll_mode(ScrollMode::Follow)
                    .placeholder("Ask the trip planner…")
                    .show(ui);
                agent.controller.apply(&out);
            });
        },
    );
}

/// The Long conversation section.
pub(crate) fn long_conversation(ui: &mut Ui, lab: &mut ChatLab) {
    let state = &mut lab.display;
    agents(state)[2].tick(ui);
    section(
        ui,
        "Long conversation",
        "A thousand messages with tool calls, reasoning, code and photos. The chat draws only the messages near the view, so it opens, scrolls and shows a message's time on hover as quickly as a short one. The header's search finds text anywhere in the history. Drawing every message, every frame, puts the whole history through layout and slows each frame down.",
        |ui| {
            ui.add(Checkbox::new(&mut state.whole, "Draw every message"));
            let whole = state.whole;
            let people = assistant_people();
            let agent = &mut agents(state)[2];
            let now = agent.now();
            ui.allocate_ui(egui::vec2(ui.available_width().min(720.0), 520.0), |ui| {
                let out = agent
                    .controller
                    .chat("lab-long", &people)
                    .label("Long conversation with the trip planner")
                    .title("Trip planner")
                    .now(now)
                    .height(520.0)
                    .time_placement(TimePlacement::Tooltip)
                    .searchable(true)
                    .virtualized(!whole)
                    .copies(true)
                    .placeholder("Ask the trip planner…")
                    .show(ui);
                agent.controller.apply(&out);
            });
            caption(
                ui,
                &format!("{} messages", agent.controller.messages().len()),
            );
        },
    );
}
