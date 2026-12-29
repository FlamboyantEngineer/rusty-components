//! The queue sections (`chat-queue-cases.tsx`, `chat-progress-cases.tsx`): Shortcuts and queue
//! with a slow assistant, queues of two conversations saved independently, files in a queued
//! edit, and a host that takes a while to accept what the reader does.

use std::collections::VecDeque;

use egui::Ui;
use rusty_components::{
    AttachmentData, Button, ChatFile, ChatMessageData, ChatOutgoingMessage, ChatPart,
    ChatQueueOperation, ChatQueuedMessage, ChatResponse, ChatSendOptions, ChatStreamEvent,
    Checkbox, Choice, ChoiceGroup, ChoiceOrientation, ComposerShortcuts, Size, Submission,
};

use super::agent::{ScriptedAgent, Step, pause, words};
use super::{ChatLab, LAB_NOW, PLANNER, READER, assistant_people, narrow, queued};
use crate::section::{Later, caption, cycled, either_mut, section};

/// The keys of the Shortcuts and queue section (`presets`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
enum Keys {
    /// Enter sends, and queues while a reply runs; Ctrl+Enter sends now.
    #[default]
    Default,
    /// Enter sends; Ctrl+Enter queues while a reply runs and Ctrl+Shift+Enter sends now.
    Busy,
    /// Always Ctrl+Enter.
    Modifier,
}

const ENTER: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::NONE, egui::Key::Enter);
const COMMAND_ENTER: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::Enter);
const COMMAND_SHIFT_ENTER: egui::KeyboardShortcut = egui::KeyboardShortcut::new(
    egui::Modifiers::COMMAND.plus(egui::Modifiers::SHIFT),
    egui::Key::Enter,
);

impl Keys {
    /// The chords the preset gives the chat; the composer's own without them.
    fn shortcuts(self) -> ComposerShortcuts {
        match self {
            Self::Default => ComposerShortcuts::default(),
            Self::Busy => ComposerShortcuts {
                send: vec![ENTER],
                queue: vec![COMMAND_ENTER],
                send_now: vec![COMMAND_SHIFT_ENTER],
            },
            Self::Modifier => ComposerShortcuts {
                send_now: vec![COMMAND_ENTER, COMMAND_SHIFT_ENTER],
                ..ComposerShortcuts::default()
            },
        }
    }
}

/// How long the slow host takes to accept (`delays`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
enum Delay {
    Instant,
    Quick,
    #[default]
    Slow,
    Stalled,
}

impl Delay {
    fn seconds(self) -> f64 {
        match self {
            Self::Instant => 0.0,
            Self::Quick => 0.25,
            Self::Slow => 1.5,
            Self::Stalled => 6.0,
        }
    }
}

/// What the slow host has yet to accept.
#[derive(Debug)]
enum Deferred {
    Send(ChatOutgoingMessage),
    SendNow(ChatOutgoingMessage),
    Steer(String),
    Queue(Vec<ChatQueuedMessage>, ChatQueueOperation),
}

/// What a queued edit's file does (`upload`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Upload {
    Failed,
    Ready,
    #[default]
    Removed,
}

/// The conversation of Independent queues.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
enum Room {
    #[default]
    East,
    West,
}

impl Room {
    /// This room's entry of a pair kept per room.
    const fn of<T>(self, pair: &mut [T; 2]) -> &mut T {
        either_mut(pair, matches!(self, Self::West))
    }
}

#[derive(Debug, Default)]
pub(crate) struct QueueState {
    echo: Option<ScriptedAgent>,
    keys: Option<Keys>,
    /// Send now does not steer (the checkbox is on by default).
    queues_now: bool,
    pasted: usize,
    slow: Option<ScriptedAgent>,
    delay: Option<Delay>,
    spinner: Option<bool>,
    deferred: Later<Deferred>,
    room: Option<Room>,
    rooms: Option<[Vec<ChatQueuedMessage>; 2]>,
    saves: Vec<Later<(Room, Vec<ChatQueuedMessage>)>>,
    added: usize,
    files: Option<QueueFiles>,
}

/// Files in queued edits.
#[derive(Debug)]
struct QueueFiles {
    queue: Vec<ChatQueuedMessage>,
    has_map: bool,
    upload: Upload,
    result: String,
    saving: Later<Vec<ChatQueuedMessage>>,
    refused: bool,
}

/// The text the reader sent last, as written.
fn latest_text(messages: &[ChatMessageData]) -> (String, Vec<String>) {
    let Some(latest) = messages
        .iter()
        .rev()
        .find(|message| message.author_id.as_deref() == Some(READER))
    else {
        return (String::new(), Vec::new());
    };
    let mut text = String::new();
    let mut files = Vec::new();
    for part in &latest.parts {
        match part {
            ChatPart::Text(part) => text.push_str(&part.text),
            ChatPart::Files(part) => files.extend(part.attachments.iter().map(|f| f.name.clone())),
            ChatPart::Reasoning(_)
            | ChatPart::ToolCall(_)
            | ChatPart::Question(_)
            | ChatPart::Plan(_)
            | ChatPart::Compaction(_)
            | ChatPart::Sources(_)
            | ChatPart::Code(_)
            | ChatPart::Diff(_)
            | ChatPart::Custom(_) => {}
        }
    }
    (text, files)
}

/// Thinks for a moment, then echoes the reader's latest message slowly (`slowEcho`).
fn slow_echo(messages: &[ChatMessageData], _turn: usize) -> VecDeque<Step> {
    let (text, files) = latest_text(messages);
    let seen = if files.is_empty() {
        String::new()
    } else {
        format!(" with {}", files.join(" and "))
    };
    let text = if text.trim().is_empty() {
        "a picture".to_owned()
    } else {
        text.trim().to_owned()
    };
    let mut steps = VecDeque::new();
    steps.extend(pause("Reading your message…", 15));
    steps.push_back(Step::Emit(ChatStreamEvent::Status(String::new())));
    let reply = format!(
        "Noted: **{text}**{seen}. I'll take my time answering, so anything you send meanwhile waits in the queue and goes out next, in order."
    );
    steps.extend(words(&reply));
    steps.push_back(Step::Emit(ChatStreamEvent::Finish));
    steps
}

/// Thinks, then answers slowly, so there is time to queue and steer (`slowAnswer`).
fn slow_answer(messages: &[ChatMessageData], _turn: usize) -> VecDeque<Step> {
    let (text, _) = latest_text(messages);
    let mut steps = VecDeque::new();
    steps.extend(pause("Reading your message…", 10));
    steps.push_back(Step::Emit(ChatStreamEvent::Status(String::new())));
    let reply = format!(
        "About **{}**: I answer slowly, so you can queue or steer meanwhile.",
        text.trim()
    );
    steps.extend(words(&reply));
    steps.push_back(Step::Emit(ChatStreamEvent::Finish));
    steps
}

/// The keys the composer answers to now (`keyHints`).
fn key_hints(keys: Keys, pending: bool, queued: bool, sends_now: bool) -> String {
    let (send, queue, now) = match keys {
        Keys::Default => ("Enter", "Enter", "Ctrl+Enter"),
        Keys::Busy => ("Enter", "Ctrl+Enter", "Ctrl+Shift+Enter"),
        Keys::Modifier => ("Ctrl+Enter", "Ctrl+Enter", "Ctrl+Shift+Enter"),
    };
    let mut hints = if pending {
        vec![
            format!("{queue} queue"),
            format!("{now} {}", if sends_now { "steer now" } else { "queue" }),
        ]
    } else {
        vec![format!("{send} send")]
    };
    hints.push(match keys {
        Keys::Default | Keys::Busy => "Shift+Enter new line".to_owned(),
        Keys::Modifier => "Enter new line".to_owned(),
    });
    hints.push(if queued {
        "↑ edit the newest queued message".to_owned()
    } else {
        "↑ recall an earlier message".to_owned()
    });
    hints.join(" · ")
}

const SAMPLE_IMAGES: [&str; 3] = ["harbour.png", "market.png", "tram.png"];

/// The Shortcuts and queue section.
pub(crate) fn shortcuts_and_queue(ui: &mut Ui, lab: &mut ChatLab) {
    let state = &mut lab.queue;
    let agent = state
        .echo
        .get_or_insert_with(|| ScriptedAgent::new(READER, PLANNER, LAB_NOW, Vec::new(), slow_echo));
    agent.tick(ui);
    section(
        ui,
        "Shortcuts and queue",
        "A slow assistant that echoes each message, to try the send keys and the queue. Attach a picture (Attach a sample image, or drop one on the composer): it uploads in a second and a half and goes out with the next message, or waits with it in the queue. Pick the keys: by default Enter sends (Shift+Enter breaks the line) and, while a reply runs, Enter queues and Ctrl+Enter steers with the message at once; or Enter sends while idle and Ctrl+Enter queues while a reply runs (Ctrl+Shift+Enter sends now); or Ctrl+Enter always. In that last preset, queueing takes Ctrl+Enter, so the placeholder shows the next available shortcut for sending now. Without Send now steers, the send-now chord queues too. Queued messages wait above the composer in order; Up in the empty composer edits the newest one (Escape cancels, Save keeps the change), Steer hands that message to the running reply at once without stopping it (the assistant notes it in a new reply below it and goes on; with the assistant not taking steers, it waits first in the queue, its Steer glyph turned into a spinner until the reply ends), Edit and Remove act on any one, its handle drags it to another place (or Alt with an arrow key on the focused handle), and once the reply ends the first goes out, then the next. The send button is Send while there is text and Stop while the composer is empty. The legend shows the keys for the current state.",
        |ui| {
            let keys = *state.keys.get_or_insert(Keys::Default);
            let _ = ChoiceGroup::new("Keys", &mut state.keys)
                .orientation(ChoiceOrientation::Horizontal)
                .choices([
                    Choice::new(Keys::Default, "Enter sends, and queues while a reply runs"),
                    Choice::new(Keys::Busy, "Enter sends; Ctrl+Enter while a reply runs"),
                    Choice::new(Keys::Modifier, "Always Ctrl+Enter"),
                ])
                .show(ui);
            ui.horizontal(|ui| {
                let mut sends_now = !state.queues_now;
                ui.add(Checkbox::new(&mut sends_now, "Send now steers"));
                state.queues_now = !sends_now;
                let mut takes = agent.takes_steers.get();
                ui.add(Checkbox::new(
                    &mut takes,
                    "The assistant takes steers while it runs",
                ));
                agent.takes_steers.set(takes);
                if ui
                    .add(Button::new("Attach a sample image").size(Size::Sm))
                    .clicked()
                {
                    let name = *cycled(&SAMPLE_IMAGES, state.pasted);
                    state.pasted += 1;
                    agent.controller.attach(vec![
                        ChatFile::new(name).media_type("image/png").size(18_432),
                    ]);
                }
            });
            let controller = &agent.controller;
            caption(
                ui,
                &key_hints(
                    keys,
                    controller.is_pending(),
                    !controller.queue().is_empty(),
                    !state.queues_now,
                ),
            );
            let people = assistant_people();
            let now = agent.now();
            let controller = &mut agent.controller;
            let pending = controller.is_pending();
            let out = narrow(ui, 560.0, |ui| {
                controller
                    .chat("lab-queue", &people)
                    .label("Slow assistant")
                    .title("Slow assistant")
                    .now(now)
                    .height(520.0)
                    .sends_now(!state.queues_now)
                    .sends_with_modifier(keys == Keys::Modifier)
                    .shortcuts(keys.shortcuts())
                    .steers_while_pending(false)
                    .placeholder_with(move |hint| match (pending, &hint.send_now_shortcut) {
                        (true, Some(now)) => format!("{} · {now} to send now", hint.text),
                        _ => "Send a few messages in a row…".to_owned(),
                    })
                    .composer_start_controls(|ui, controls| {
                        controls.attach(ui);
                    })
                    .show(ui)
            });
            controller.apply(&out);
            if out.attach {
                let name = *cycled(&SAMPLE_IMAGES, state.pasted);
                state.pasted += 1;
                controller.attach(vec![
                    ChatFile::new(name).media_type("image/png").size(18_432),
                ]);
            }
            caption(
                ui,
                &format!(
                    "Reply: {} · Queued: {}",
                    if controller.is_pending() {
                        "running"
                    } else {
                        "idle"
                    },
                    controller.queue().len()
                ),
            );
        },
    );
}

/// Takes what the slow host accepts later out of `out`.
fn defer(out: &mut ChatResponse) -> Option<Deferred> {
    if let Some(message) = out.sent.take() {
        return Some(Deferred::Send(message));
    }
    if let Some(message) = out.sent_now.take() {
        return Some(Deferred::SendNow(message));
    }
    if let Some(id) = out.steered.take() {
        return Some(Deferred::Steer(id));
    }
    out.queue_change
        .take()
        .map(|(queue, operation)| Deferred::Queue(queue, operation))
}

/// The Slow host section.
pub(crate) fn slow_host(ui: &mut Ui, lab: &mut ChatLab) {
    let state = &mut lab.queue;
    let agent = state.slow.get_or_insert_with(|| {
        ScriptedAgent::new(READER, PLANNER, LAB_NOW, Vec::new(), slow_answer)
    });
    agent.tick(ui);
    if let Some(deferred) = state.deferred.take(ui) {
        let controller = &mut agent.controller;
        let options = ChatSendOptions { allows_empty: true };
        match deferred {
            Deferred::Send(message) => controller.send(message, options),
            Deferred::SendNow(message) => controller.send_now(message, options),
            Deferred::Steer(id) => controller.steer(&id),
            Deferred::Queue(queue, operation) => controller.set_queue(queue, Some(&operation)),
        }
    }
    section(
        ui,
        "Slow host",
        "The host takes a while to accept what the reader does, as a server would. Once it has waited 400 ms, the line above the composer says what the chat waits for (Sending…, Queuing… while a reply runs, Steering…, Saving… an edit of a queued message, Removing…) with the clock a message waiting for delivery shows, or the spinner with Progress icon; the pressed button shows itself busy too, and the line is announced once. A host that answers within 400 ms shows nothing. The + menu always holds the reader's sending options, stored for every conversation, whether or not a reply runs: Steer automatically sends a message written during a reply at once instead of queuing it, and Send with Ctrl+Enter makes Enter break the line.",
        |ui| {
            let delay = *state.delay.get_or_insert(Delay::Slow);
            let _ = ChoiceGroup::new("The host accepts", &mut state.delay)
                .orientation(ChoiceOrientation::Horizontal)
                .choices([
                    Choice::new(Delay::Instant, "At once"),
                    Choice::new(Delay::Quick, "In 250 ms"),
                    Choice::new(Delay::Slow, "In 1.5 s"),
                    Choice::new(Delay::Stalled, "In 6 s"),
                ])
                .show(ui);
            let spinner = *state.spinner.get_or_insert(false);
            let _ = ChoiceGroup::new("Progress icon", &mut state.spinner)
                .orientation(ChoiceOrientation::Horizontal)
                .choices([
                    Choice::new(false, "Clock (default)"),
                    Choice::new(true, "Spinner"),
                ])
                .show(ui);
            let people = assistant_people();
            let now = agent.now();
            let controller = &mut agent.controller;
            let mut out = narrow(ui, 560.0, |ui| {
                controller
                    .chat("lab-slow-host", &people)
                    .label("Slow host")
                    .title("Slow host")
                    .now(now)
                    .height(480.0)
                    .placeholder("Send, queue or steer…")
                    .show_send_options(true)
                    .progress_spinner(spinner)
                    .submission(if state.deferred.is_waiting() {
                        Submission::Pending
                    } else {
                        Submission::Idle
                    })
                    .show(ui)
            });
            if delay != Delay::Instant
                && let Some(deferred) = defer(&mut out)
            {
                state.deferred = Later::due_in(ui, delay.seconds(), deferred);
            }
            controller.apply(&out);
        },
    );
}

/// The Independent queues section.
pub(crate) fn independent_queues(ui: &mut Ui, lab: &mut ChatLab) {
    let state = &mut lab.queue;
    let rooms = state.rooms.get_or_insert_with(|| {
        [
            vec![
                queued("1", "East · Check dates"),
                queued("2", "East · Find seats"),
            ],
            vec![
                queued("1", "West · Save notes"),
                queued("2", "West · Print map"),
            ],
        ]
    });
    for save in &mut state.saves {
        if let Some((room, queue)) = save.take(ui) {
            *room.of(rooms) = queue;
        }
    }
    state.saves.retain(Later::is_waiting);
    section(
        ui,
        "Independent queues",
        "Remove the first East message. While East takes six seconds to save, switch to West and remove its second message. Both queues reuse the same ids. West keeps Save notes, and East keeps Find seats.",
        |ui| {
            let room = *state.room.get_or_insert(Room::East);
            let _ = ChoiceGroup::new("Conversation", &mut state.room)
                .orientation(ChoiceOrientation::Horizontal)
                .choices([
                    Choice::new(Room::East, "East"),
                    Choice::new(Room::West, "West"),
                ])
                .show(ui);
            let people = assistant_people();
            let (name, conversation) = match room {
                Room::East => ("East", "east"),
                Room::West => ("West", "west"),
            };
            let mut saves = state.saves.iter().filter_map(Later::waiting);
            let saving = saves.any(|(saved, _)| *saved == room);
            let out = narrow(ui, 560.0, |ui| {
                rusty_components::Chat::new("lab-queue-rooms", &[], &people, READER)
                    .composer(true)
                    .conversation(conversation)
                    .title(name)
                    .label(name)
                    .height(320.0)
                    .queue(room.of(rooms))
                    .queue_changes(true)
                    .submission(if saving {
                        Submission::Pending
                    } else {
                        Submission::Idle
                    })
                    .show(ui)
            });
            if let Some((queue, _)) = out.queue_change {
                let delay = if room == Room::East { 6.0 } else { 0.0 };
                state.saves.push(Later::due_in(ui, delay, (room, queue)));
            }
            if let Some(message) = out.sent {
                state.added += 1;
                room.of(rooms)
                    .push(queued(&format!("added-{}", state.added), &message.text));
            }
        },
    );
}

const MAP: (&str, &str) = ("map", "Map.pdf");
const TICKETS: (&str, &str) = ("tickets", "Tickets.pdf");

fn pdf((id, name): (&str, &str)) -> AttachmentData {
    AttachmentData::new(id, name, "application/pdf")
}

/// The Files in queued edits section.
pub(crate) fn queue_files(ui: &mut Ui, lab: &mut ChatLab) {
    let files = lab.queue.files.get_or_insert_with(|| QueueFiles {
        queue: vec![queued("trip", "Check the return ferry")],
        has_map: true,
        upload: Upload::Removed,
        result: "Ready to send".to_owned(),
        saving: Later::default(),
        refused: false,
    });
    let mut submission = Submission::Idle;
    if files.refused {
        files.refused = false;
    }
    if let Some(queue) = files.saving.take(ui) {
        if files.upload == Upload::Failed {
            "Queue unchanged. Retry or remove Tickets.pdf.".clone_into(&mut files.result);
            submission = Submission::Failed;
            files.refused = true;
        } else {
            files.queue = queue;
            "Queue updated".clone_into(&mut files.result);
        }
    } else if files.saving.is_waiting() {
        submission = Submission::Pending;
    }
    section(
        ui,
        "Files in queued edits",
        "Send Map.pdf without typing. Edit the queued message to simulate a failed upload. Change the text and save. Retry and Remove disappear until the host declines the edit after two seconds. Retry the file and save again.",
        |ui| {
            let mut attachments = Vec::new();
            if files.has_map {
                attachments.push(pdf(MAP));
            }
            match files.upload {
                Upload::Failed => {
                    let mut file = pdf(TICKETS);
                    file.error = Some("Connection lost".to_owned());
                    attachments.push(file);
                }
                Upload::Ready => attachments.push(pdf(TICKETS)),
                Upload::Removed => {}
            }
            let has_tickets = files
                .queue
                .iter()
                .any(|entry| entry.attachments.iter().any(|file| file.id == TICKETS.0));
            let people = assistant_people();
            let out = narrow(ui, 560.0, |ui| {
                rusty_components::Chat::new("lab-queue-files", &[], &people, READER)
                    .composer(true)
                    .title("Trip files")
                    .label("Trip files")
                    .height(380.0)
                    .queue(&files.queue)
                    .queue_changes(true)
                    .accepts_files(true)
                    .attachments(&attachments)
                    .submission(submission)
                    .show(ui)
            });
            if let Some(id) = out.attachment_removed {
                if id == MAP.0 {
                    files.has_map = false;
                } else {
                    files.upload = Upload::Removed;
                }
            }
            if out.attachment_retried.is_some() {
                files.upload = Upload::Ready;
            }
            if let Some(editing) = out.queued_edit_changed {
                files.upload = if editing.is_some() && !has_tickets {
                    Upload::Failed
                } else {
                    Upload::Removed
                };
            }
            if let Some((queue, _)) = out.queue_change {
                files.saving = Later::due_in(ui, 2.0, queue);
            }
            if let Some(message) = out.sent {
                let mut parts = vec![message.text];
                if files.has_map {
                    parts.push(MAP.1.to_owned());
                }
                parts.retain(|part| !part.is_empty());
                files.result = format!("Sent {}", parts.join(" with "));
                files.has_map = false;
            }
            caption(ui, &files.result);
        },
    );
}
