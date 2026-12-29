//! Look (`chat-look-cases.tsx`): an assistant thread as the reference stylesheet draws it, at
//! full and narrow width.

use egui::Ui;
use rusty_components::{
    Chat, ChatMessageData, ChatPart, ChatQuestionData, ChatQuestionItem, ChatQuestionOption,
    ChatQueuedMessage, ChatStatus, ChatToolKind, ChatVariant, QuestionSelection, ThinkingUntil,
    TimePlacement, ToolCallStatus,
};

use super::{
    ChatLab, LAB_NOW, PLANNER, READER, assistant_people, queued, reasoning_part, text_message,
    tool_call, tool_part,
};
use crate::section::{caption, section};

const TOGGLE_CODE: &str = "const { setTheme } = useTheme();

export function ModeToggle() {
  return <Switch onChange={(dark) => setTheme(dark ? 'dark' : 'light')}>Dark mode</Switch>;
}";

fn asked(reader: &str, time: &str) -> ChatMessageData {
    text_message(
        "look-ask",
        reader,
        time,
        "Add a dark mode toggle to the settings page.",
    )
}

/// A question of `reader` and the finished reply of `assistant`, written at `times` (in UTC):
/// what it thought, the command it ran, then the answer with a code block.
pub(crate) fn look_pair(
    [reader, assistant]: [&str; 2],
    [asked_at, replied_at]: [&str; 2],
) -> [ChatMessageData; 2] {
    let mut command = tool_call(
        "look-search",
        "run_command",
        Some("Ran"),
        Some("grep -rl ThemeProvider src"),
        ChatToolKind::Command,
        ToolCallStatus::Succeeded,
    );
    command.grouping = rusty_components::ToolGrouping::Standalone;
    command.call.duration_ms = Some(300);
    command.call.args = Some(r#"{"command":"grep -rl ThemeProvider src"}"#.to_owned());
    command.call.result = Some("src/layout.tsx".to_owned());
    let answer = [
        "The theme provider is already set up in `src/layout.tsx`, so the toggle only has to call `setTheme`.",
        "",
        "**Changes**",
        "",
        "- Added `src/mode-toggle.tsx` with a Light and Dark option.",
        "- Put `<ModeToggle />` next to the Appearance heading in `src/settings/page.tsx`.",
        "",
        "```tsx",
        TOGGLE_CODE,
        "```",
    ]
    .join("\n");
    [
        asked(reader, asked_at),
        ChatMessageData::new(
            "look-reply",
            Some(assistant),
            format!("{replied_at}Z"),
            vec![
                reasoning_part(
                    "look-thought",
                    "I need to know how themes are set up before I add a toggle. If a theme provider is already in the layout, the toggle only has to call `setTheme`.",
                    None,
                    Some(4000),
                ),
                ChatPart::ToolCall(command),
                ChatPart::text(answer),
            ],
        ),
    ]
}

pub(crate) fn look_reply() -> [ChatMessageData; 2] {
    look_pair(
        [READER, PLANNER],
        ["2026-04-20T10:20:00", "2026-04-20T10:21:00"],
    )
}

/// The same conversation with a follow-up whose reply is still at work.
fn look_running() -> Vec<ChatMessageData> {
    let mut messages = look_reply().to_vec();
    messages.push(text_message(
        "look-follow",
        READER,
        "2026-04-20T10:24:00",
        "Make it follow the system setting by default.",
    ));
    let mut working = ChatMessageData::new(
        "look-working",
        Some(PLANNER),
        "2026-04-20T10:24:30Z",
        vec![
            reasoning_part(
                "look-thinking",
                "The provider takes a default theme; `system` follows the reader's setting.",
                None,
                Some(2000),
            ),
            tool_part(
                "look-edit",
                "edit_file",
                Some("Edited"),
                Some("src/layout.tsx"),
                ChatToolKind::Edit,
                ToolCallStatus::Succeeded,
            ),
            tool_part(
                "look-build",
                "run_command",
                Some("Build"),
                Some("npm run build"),
                ChatToolKind::Command,
                ToolCallStatus::Running,
            ),
        ],
    );
    working.status = ChatStatus::Streaming;
    messages.push(working);
    messages
}

/// A reply that asks the reader to choose before it goes on.
fn look_question() -> Vec<ChatMessageData> {
    let mut heading = ChatQuestionOption::new("heading", "Next to the Appearance heading");
    heading.recommended = true;
    heading.description = Some("Where readers look for theme settings.".to_owned());
    let question = ChatQuestionItem {
        allows_other: true,
        options: vec![
            heading,
            ChatQuestionOption::new("header", "In the page header"),
            ChatQuestionOption::new("menu", "In the account menu"),
        ],
        ..ChatQuestionItem::new(
            "place",
            "Where should the toggle go?",
            QuestionSelection::Single,
        )
    };
    vec![
        asked(READER, "2026-04-20T10:20:00"),
        ChatMessageData::new(
            "look-asking",
            Some(PLANNER),
            "2026-04-20T10:21:00Z",
            vec![
                ChatPart::text("Before I add it, one choice about where it goes."),
                ChatPart::Question(ChatQuestionData {
                    id: "look-where".to_owned(),
                    questions: vec![question],
                    ..ChatQuestionData::default()
                }),
            ],
        ),
    ]
}

fn queue_one() -> Vec<ChatQueuedMessage> {
    vec![queued("look-queued-a", "Run the build before I ship it.")]
}

/// Several queued messages while a reply runs, the first waiting to steer it (RC-CHAT-4.14).
fn queue_several() -> Vec<ChatQueuedMessage> {
    let mut queue = queue_one();
    if let Some(first) = queue.first_mut() {
        first.steer = true;
    }
    queue.push(queued(
        "look-queued-b",
        "Then add a test for the toggle in both themes.",
    ));
    queue.push(queued(
        "look-queued-c",
        "And note the change in the changelog, with a short line on the system default that stays readable when it is long.",
    ));
    queue
}

/// One look demo: its conversation, its queue and whether a Steer waits.
#[derive(Debug)]
struct LookDemo {
    name: &'static str,
    messages: Vec<ChatMessageData>,
    queue: Vec<ChatQueuedMessage>,
    pending: bool,
    width: f32,
}

/// The look demos.
#[derive(Debug, Default)]
pub(crate) struct LookState {
    demos: Vec<LookDemo>,
}

/// The Look section.
pub(crate) fn look(ui: &mut Ui, lab: &mut ChatLab) {
    let demos = &mut lab.look.demos;
    if demos.is_empty() {
        let demo = |name, messages, queue, pending, width| LookDemo {
            name,
            messages,
            queue,
            pending,
            width,
        };
        demos.extend([
            demo(
                "look-reply",
                look_reply().to_vec(),
                queue_one(),
                false,
                720.0,
            ),
            demo("look-running", look_running(), queue_several(), true, 720.0),
            demo("look-question", look_question(), Vec::new(), false, 720.0),
            demo("look-narrow", look_running(), queue_several(), true, 360.0),
        ]);
    }
    section(
        ui,
        "Look",
        "An assistant thread as the reference stylesheet draws it: the reader's messages in bubbles on the right, the reply as text, reasoning and commands as trace lines that open onto a ruled panel, code in a rounded card with its copy button, a round button that jumps to the latest message, the composer as one rounded box and queued messages in a box that sits on its top edge, a little narrower than the composer. While the reply runs, the first queued message waits to steer it, its Steer glyph turned into a spinner; press Steer on another to move it first, waiting the same way, or drag one by its handle.",
        |ui| {
            let people = assistant_people();
            for demo in demos.iter_mut() {
                caption(ui, demo.name);
                let width = demo.width.min(ui.available_width());
                ui.allocate_ui(egui::vec2(width, 640.0), |ui| {
                    ui.set_width(width);
                    let out = Chat::new(demo.name, &demo.messages, &people, READER)
                        .conversation(demo.name)
                        .now(LAB_NOW)
                        .height(640.0)
                        .show_avatars(false)
                        .show_author_names(false)
                        .variants(ChatVariant::Bubble, ChatVariant::Plain)
                        .time_placement(TimePlacement::Tooltip)
                        .activity_time_placement(TimePlacement::None)
                        .thinking_until(ThinkingUntil::Content)
                        .questions(true, false)
                        .composer(true)
                        .pending(demo.pending)
                        .queue(&demo.queue)
                        .queue_changes(true)
                        .queue_steers(true)
                        .show_send_options(true)
                        .placeholder("Ask a follow-up")
                        .show(ui);
                    if let Some(message) = out.sent {
                        let id = format!("{}-{}", demo.name, demo.queue.len());
                        demo.queue.push(queued(&id, &message.text));
                    }
                    if let Some((queue, _)) = out.queue_change {
                        demo.queue = queue;
                    }
                    // The reply takes no steers: a steered message waits first in the queue, as the
                    // controller keeps it (RC-CHAT-CONTROLLER-1.9).
                    if let Some(id) = out.steered
                        && let Some(at) = demo.queue.iter().position(|entry| entry.id == id)
                    {
                        let mut entry = demo.queue.remove(at);
                        entry.steer = true;
                        demo.queue.insert(0, entry);
                    }
                });
                ui.add_space(16.0);
            }
        },
    );
}
