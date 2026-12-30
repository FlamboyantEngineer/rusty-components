//! The seen messages lab: chats in a dock panel keep going while their pane is hidden, and each
//! pane's tab counts what the reader has not seen, new messages and new tool calls apart, as
//! ui-components' chat-seen lab shows (RC-CHAT-46).

use egui::Ui;
use rusty_components::{
    Button, ChatMessageData, ChatPart, ChatParticipant, ChatSeenTracker, ChatTextPart,
    ChatToolCallPart, ChatUnseenKind, DockPane, DockPanel, Glyph, SegmentedChoice, Size,
    ToolCallData, ToolCallStatus, ToolGrouping,
};

use crate::layout_labs::app_frame;
use crate::section::{caption, log, section};

/// 2026-03-02 10:30 UTC.
const NOW: f64 = 1_772_447_400.0;

/// Which unseen things a tab counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CountFilter {
    Both,
    Messages,
    ToolCalls,
}

/// One chat of the lab and what the reader has seen of it.
#[derive(Debug)]
struct LabChat {
    id: &'static str,
    label: &'static str,
    glyph: Glyph,
    author: ChatParticipant,
    messages: Vec<ChatMessageData>,
    tracker: ChatSeenTracker,
    /// Tool calls run so far, to give each its own id.
    calls: usize,
}

fn text(value: &str) -> ChatPart {
    ChatPart::Text(ChatTextPart {
        text: value.to_owned(),
        ..ChatTextPart::default()
    })
}

fn opening(author: &str, first: &str, second: &str) -> Vec<ChatMessageData> {
    vec![
        ChatMessageData::new("o1", Some("me"), "2026-03-02T10:00:00Z", vec![text(first)]),
        ChatMessageData::new(
            "o2",
            Some(author),
            "2026-03-02T11:01:00+01:00",
            vec![text(second)],
        ),
    ]
}

impl LabChat {
    fn new(
        id: &'static str,
        label: &'static str,
        glyph: Glyph,
        author: ChatParticipant,
        lines: (&str, &str),
    ) -> Self {
        let messages = opening(&author.id, lines.0, lines.1);
        Self {
            id,
            label,
            glyph,
            author,
            messages,
            tracker: ChatSeenTracker::new(),
            calls: 0,
        }
    }

    fn next_id(&self) -> String {
        format!("{}-{}", self.id, self.messages.len() + 1)
    }

    fn post_message(&mut self) {
        let words = format!(
            "Update {} from {}.",
            self.messages.len() + 1,
            self.author.name
        );
        let message = ChatMessageData::new(
            self.next_id(),
            Some(&self.author.id),
            "2026-03-02T10:20:00Z",
            vec![text(&words)],
        );
        self.messages.push(message);
    }

    /// Adds a tool call to the last message when it is the author's, else a message with one.
    fn run_tool(&mut self) {
        self.calls += 1;
        let mut call =
            ToolCallData::new(format!("{}-call-{}", self.id, self.calls), "search_places");
        call.label = Some("Searched places".to_owned());
        call.status = ToolCallStatus::Succeeded;
        let part = ChatPart::ToolCall(ChatToolCallPart {
            call,
            grouping: ToolGrouping::Standalone,
            default_expanded: None,
        });
        let author = self.author.id.clone();
        match self.messages.last_mut() {
            Some(last) if last.author_id.as_deref() == Some(author.as_str()) => {
                last.parts.push(part);
            }
            Some(_) | None => {
                let message = ChatMessageData::new(
                    self.next_id(),
                    Some(&author),
                    "2026-03-02T10:20:00Z",
                    vec![part],
                );
                self.messages.push(message);
            }
        }
    }

    fn tab_count(&self, filter: CountFilter) -> u32 {
        let count = self.tracker.count(&self.messages, "me");
        let shown = match filter {
            CountFilter::Both => count.messages + count.tool_calls,
            CountFilter::Messages => count.messages,
            CountFilter::ToolCalls => count.tool_calls,
        };
        u32::try_from(shown).unwrap_or(u32::MAX)
    }
}

/// The seen messages lab's state.
#[derive(Debug)]
pub struct SeenLab {
    filter: CountFilter,
    chats: Vec<LabChat>,
    /// The notifications the trackers reported, newest last.
    notifications: Vec<String>,
}

impl SeenLab {
    fn new() -> Self {
        Self {
            filter: CountFilter::Both,
            notifications: Vec::new(),
            chats: vec![
                LabChat::new(
                    "planner",
                    "Trip planner",
                    Glyph::Sparkles,
                    ChatParticipant::assistant("planner", "Trip planner"),
                    (
                        "Plan Saturday in Lisbon.",
                        "Start in Alfama, then the castle.",
                    ),
                ),
                LabChat::new(
                    "team",
                    "Team",
                    Glyph::Users,
                    ChatParticipant::new("ana", "Ana Lopez"),
                    ("Are we still on for Saturday?", "Yes, nine at the gate."),
                ),
                LabChat::new(
                    "build",
                    "Build agent",
                    Glyph::CommandLine,
                    ChatParticipant::assistant("builder", "Build agent"),
                    ("Run the checks.", "All checks passed."),
                ),
            ],
        }
    }

    fn show(&mut self, ui: &mut Ui) {
        let filter = self.filter;
        app_frame(ui, 460.0, |ui| {
            let mut panel = DockPanel::new("seen-dock", "Conversations")
                .default_size(380.0)
                .min_main_size(240.0);
            for chat in &self.chats {
                panel = panel.pane(
                    DockPane::new(chat.id, chat.label)
                        .glyph(chat.glyph)
                        .count(chat.tab_count(filter)),
                );
            }
            let chats = &mut self.chats;
            let response = panel.show(ui, |pane| {
                let Some(chat) = chats.iter_mut().find(|chat| chat.id == pane.id()) else {
                    return;
                };
                pane.content_flush(|ui| {
                    let people = [
                        ChatParticipant::new("me", "Sam Rivera"),
                        chat.author.clone(),
                    ];
                    let out = rusty_components::Chat::new(chat.id, &chat.messages, &people, "me")
                        .conversation(chat.id)
                        .composer(false)
                        .now(NOW)
                        .label(format!("Conversation: {}", chat.label))
                        .seen(chat.tracker.seen())
                        .show(ui);
                    chat.tracker.apply(out.seen);
                });
            });
            response.main(ui, |ui| {
                egui::Frame::NONE.inner_margin(12).show(ui, |ui| {
                    ui.add(
                        SegmentedChoice::new(
                            &mut self.filter,
                            [
                                (CountFilter::Both, "Both"),
                                (CountFilter::Messages, "Messages"),
                                (CountFilter::ToolCalls, "Tool calls"),
                            ],
                        )
                        .label("Tabs count")
                        .size(Size::Sm),
                    );
                    for chat in &mut self.chats {
                        ui.add_space(8.0);
                        let count = chat.tracker.count(&chat.messages, "me");
                        ui.label(format!(
                            "{}: {} messages, {} tool calls unseen",
                            chat.label, count.messages, count.tool_calls
                        ));
                        ui.horizontal_wrapped(|ui| {
                            let new_message = Button::new(format!("New message in {}", chat.label));
                            if ui.add(new_message.size(Size::Sm)).clicked() {
                                chat.post_message();
                                // The tracker reports an arrival on the frame after it.
                                ui.ctx().request_repaint();
                            }
                            let new_tool = Button::new(format!("New tool call in {}", chat.label));
                            if ui.add(new_tool.size(Size::Sm)).clicked() {
                                chat.run_tool();
                                // The tracker reports an arrival on the frame after it.
                                ui.ctx().request_repaint();
                            }
                            let read = Button::new(format!("Mark {} as read", chat.label));
                            if ui.add(read.size(Size::Sm)).clicked() {
                                chat.tracker.mark_all_seen(&chat.messages);
                            }
                        });
                    }
                    ui.add_space(12.0);
                    let notes = if self.notifications.is_empty() {
                        "none".to_owned()
                    } else {
                        self.notifications.join(" · ")
                    };
                    caption(ui, &format!("Notifications: {notes}"));
                });
            });
        });
        // Every frame, drawn or not: what has just arrived unseen is a notification.
        for chat in &mut self.chats {
            for item in chat.tracker.update(&chat.messages, "me") {
                let what = match item.kind {
                    ChatUnseenKind::Message => "new message",
                    ChatUnseenKind::ToolCall => "new tool call",
                };
                let note = format!("{}: {what}", chat.label);
                log(ui, format!("Notification: {note}"));
                self.notifications.push(note);
                if self.notifications.len() > 4 {
                    self.notifications.remove(0);
                }
            }
        }
    }
}

/// The chat seen messages lab.
pub fn chat_seen(ui: &mut Ui, lab: &mut Option<SeenLab>) {
    let lab = lab.get_or_insert_with(SeenLab::new);
    section(
        ui,
        "Chats in a dock panel",
        "Each pane holds a chat that keeps going while its pane is hidden. Post a message or run a tool call in a chat whose pane is not shown: its tab counts it, as the filter says (new messages, new tool calls or both), and the event log shows the notification the tracker reports. Notifications follow the transcript order. Showing the pane marks what comes into view as seen, and the count goes. Collapse the panel and everything counts. Mark as read clears a chat without looking.",
        |ui| lab.show(ui),
    );
}
