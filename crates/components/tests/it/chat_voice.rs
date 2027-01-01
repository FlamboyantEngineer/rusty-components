//! Behaviour of live voice: a scripted host answers the controller's commands through the context
//! it got, and the reader acts through the controls or the controller.

use std::cell::RefCell;
use std::rc::Rc;

use egui::accesskit::Role;
use egui::{Key, Ui, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{
    ChatController, ChatFile, ChatMessageData, ChatOutgoingMessage, ChatPart, ChatParticipant,
    ChatPreset, ChatRequestTarget, ChatSendContext, ChatSendOptions, ChatSpokenTurn, ChatStatus,
    ChatStreamEvent, ChatVoiceBar, ChatVoiceCapabilities, ChatVoiceChoices, ChatVoiceCommand,
    ChatVoiceContext, ChatVoiceCost, ChatVoiceEvent, ChatVoiceMenu, ChatVoiceMetrics,
    ChatVoiceMicrophone, ChatVoiceOption, ChatVoiceProgress, ChatVoiceRequest, ChatVoiceRole,
    ChatVoiceSetup, ChatVoiceStart, ChatVoiceState, ChatVoiceStatus, ChatVoiceSupport,
    ChatVoiceView, MessageComposer, QuestionSelection, ToolCallEvent, ToolCallStatus,
};

use super::chat_stream::{text_parts, tool};
use super::support::{Drive as _, spoken, window, window_of};

const INPUT: &str = "Message";

type Commands = Rc<RefCell<Vec<(ChatVoiceCommand, ChatVoiceContext)>>>;
type Calls = Rc<RefCell<Vec<(Vec<ChatMessageData>, ChatSendContext)>>>;

fn yes() -> ChatVoiceSupport {
    ChatVoiceSupport::Available
}

fn no(reason: &str) -> ChatVoiceSupport {
    ChatVoiceSupport::Disabled(reason.to_owned())
}

fn choices(options: &[(&str, &str)]) -> ChatVoiceChoices {
    let list = options
        .iter()
        .map(|(id, label)| ChatVoiceOption::new(*id, *label))
        .collect();
    ChatVoiceChoices::new(list, options.first().map(|(id, _)| *id))
}

/// An invented provider that rests in silence, lets the reader pick devices and shares the screen.
fn resting() -> ChatVoiceSetup {
    ChatVoiceSetup {
        capabilities: ChatVoiceCapabilities {
            microphone_mute: yes(),
            speaker_mute: yes(),
            interruption: yes(),
            input_devices: yes(),
            output_devices: yes(),
            input_activity: yes(),
            output_activity: yes(),
            standby: yes(),
            task_progress: yes(),
            settings: yes(),
            screen_share: yes(),
            ..ChatVoiceCapabilities::default()
        },
        providers: choices(&[("rest", "Restful"), ("fresh", "Fresh")]),
        models: choices(&[("rest-1", "Rest 1"), ("rest-2", "Rest 2")]),
        voices: choices(&[("fern", "Fern"), ("moss", "Moss")]),
        inputs: choices(&[("desk", "Desk"), ("headset", "Headset")]),
        outputs: choices(&[("loud", "Loudspeaker")]),
        privacy_note: Some("Audio goes to the provider.".to_owned()),
        ..ChatVoiceSetup::default()
    }
}

/// An invented provider that renews its connections and takes typed text, and does little else.
fn renewing() -> ChatVoiceSetup {
    ChatVoiceSetup {
        capabilities: ChatVoiceCapabilities {
            microphone_mute: yes(),
            speaker_mute: no("Use the headset's volume"),
            text_steering: yes(),
            renewal: yes(),
            ..ChatVoiceCapabilities::default()
        },
        providers: choices(&[("fresh", "Fresh"), ("rest", "Restful")]),
        ..ChatVoiceSetup::default()
    }
}

/// A conversation with voice and what its host received.
struct Talk {
    controller: ChatController,
    commands: Commands,
    calls: Calls,
    ctx: egui::Context,
}

impl Talk {
    fn new(setup: ChatVoiceSetup) -> Self {
        let commands = Commands::default();
        let calls = Calls::default();
        let (inbox, sends) = (Rc::clone(&commands), Rc::clone(&calls));
        let mut controller = ChatController::new("me", "bot", move |messages, context| {
            sends.borrow_mut().push((messages.to_vec(), context));
        })
        .voice(move |command, context| inbox.borrow_mut().push((command, context)));
        controller.set_voice_setup(setup);
        Self {
            controller,
            commands,
            calls,
            ctx: egui::Context::default(),
        }
    }

    /// A conversation whose session is live and hears the reader.
    fn live(setup: ChatVoiceSetup) -> Self {
        let mut talk = Self::new(setup);
        assert!(talk.controller.start_voice(), "voice starts");
        talk.report([
            ChatVoiceEvent::Microphone(ChatVoiceMicrophone::Capturing),
            ChatVoiceEvent::State(ChatVoiceState::Live),
        ]);
        talk
    }

    /// The commands so far, without their contexts.
    fn asked(&self) -> Vec<ChatVoiceCommand> {
        let commands = self.commands.borrow();
        commands
            .iter()
            .map(|(command, _)| command.clone())
            .collect()
    }

    /// The context of the last command.
    fn context(&self) -> ChatVoiceContext {
        let commands = self.commands.borrow();
        commands.last().expect("a command").1.clone()
    }

    fn poll(&mut self) {
        self.controller.poll(&self.ctx);
    }

    fn report(&mut self, events: impl IntoIterator<Item = ChatVoiceEvent>) {
        let context = self.context();
        for event in events {
            assert!(context.emit(event), "the session takes the event");
        }
        self.poll();
    }

    fn stream(&self, n: usize) -> ChatSendContext {
        self.calls.borrow()[n].1.clone()
    }

    fn reply(&mut self, n: usize, events: impl IntoIterator<Item = ChatStreamEvent>) {
        let stream = self.stream(n);
        for event in events {
            stream.emit(event);
        }
        self.poll();
    }

    fn send(&mut self, text: &str) {
        self.controller
            .send(typed(text), ChatSendOptions::default());
    }

    fn send_spoken(&mut self, id: &str) -> bool {
        self.controller.send_spoken(id, ChatSendOptions::default())
    }

    fn state(&self) -> ChatVoiceState {
        self.controller.voice_state()
    }

    /// Each message as "author: text".
    fn said(&self) -> Vec<String> {
        self.controller.messages().iter().map(line).collect()
    }
}

fn line(message: &ChatMessageData) -> String {
    let text: Vec<&str> = text_parts(message).map(|part| part.text.as_str()).collect();
    let author = message.author_id.as_deref().unwrap_or("nobody");
    format!("{author}: {}", text.join("|"))
}

fn typed(text: &str) -> ChatOutgoingMessage {
    ChatOutgoingMessage {
        text: text.to_owned(),
        ..ChatOutgoingMessage::default()
    }
}

fn piece(turn: &str, role: ChatVoiceRole, text: &str) -> ChatVoiceEvent {
    ChatVoiceEvent::TurnDelta {
        turn: turn.to_owned(),
        role,
        text: text.to_owned(),
    }
}

fn guess(turn: &str, role: ChatVoiceRole, text: &str) -> ChatVoiceEvent {
    ChatVoiceEvent::TurnText {
        turn: turn.to_owned(),
        role,
        text: text.to_owned(),
    }
}

fn last(turn: &str, role: ChatVoiceRole, text: &str) -> ChatVoiceEvent {
    ChatVoiceEvent::TurnFinal {
        turn: turn.to_owned(),
        role,
        text: text.to_owned(),
        interrupted: false,
    }
}

fn user(turn: &str, text: &str) -> ChatVoiceEvent {
    last(turn, ChatVoiceRole::User, text)
}

fn assistant(turn: &str, text: &str) -> ChatVoiceEvent {
    last(turn, ChatVoiceRole::Assistant, text)
}

fn failed(message: &str, fatal: bool) -> ChatVoiceEvent {
    ChatVoiceEvent::Error {
        message: message.to_owned(),
        fatal,
    }
}

fn progress(task: &str, text: Option<&str>) -> ChatVoiceEvent {
    ChatVoiceEvent::Progress {
        task: task.to_owned(),
        text: text.map(str::to_owned),
    }
}

fn start(setup: &ChatVoiceSetup) -> ChatVoiceCommand {
    ChatVoiceCommand::Start {
        provider: setup.providers.selected.clone(),
        model: setup.models.selected.clone(),
        voice: setup.voices.selected.clone(),
        input_device: setup.inputs.selected.clone(),
        output_device: setup.outputs.selected.clone(),
    }
}

/// A call that waits for the reader's approval.
fn wants_approval(awaits: bool) -> [ChatStreamEvent; 2] {
    [
        ChatStreamEvent::ToolCall(ToolCallEvent {
            id: "drop".to_owned(),
            name: "delete_route".to_owned(),
            ..ToolCallEvent::default()
        }),
        ChatStreamEvent::ApprovalRequest {
            id: "drop".to_owned(),
            scope_label: None,
            awaits,
        },
    ]
}

// RC-CHAT-CONTROLLER-7.1: without a handler nothing of voice starts or shows, whatever the setup.
#[test]
fn voice_is_opt_in() {
    let mut controller = ChatController::new("me", "bot", |_, _| {});
    controller.set_voice_setup(resting());
    assert!(!controller.start_voice());
    assert!(!controller.apply_voice(&ChatVoiceRequest::Start));
    assert!(!controller.apply_voice(&ChatVoiceRequest::OpenSettings));
    assert!(!controller.apply_voice(&ChatVoiceRequest::SelectProvider("fresh".to_owned())));
    assert_eq!(controller.voice_setup(), &resting());
    assert!(controller.voice_view().is_none());
    assert_eq!(controller.voice_state(), ChatVoiceState::Off);
    let people = people();
    let mut harness = window_of(vec2(700.0, 500.0), controller, move |ui, controller| {
        controller.poll(ui.ctx());
        controller.chat("chat", &people).show(ui);
    });
    harness.run_steps(3);
    assert!(!harness.shows(Role::Button, "Start voice"));
    assert!(!harness.shows(Role::Button, "Voice options"));
}

// RC-CHAT-CONTROLLER-7.4, RC-CHAT-VOICE-1.1, RC-CHAT-VOICE-1.4, RC-CHAT-VOICE-2.1: a session
// starts with what is chosen, ends once the host says so, and is one at a time.
#[test]
fn a_session_runs_from_start_to_the_hosts_end() {
    for setup in [resting(), renewing()] {
        let mut talk = Talk::new(setup.clone());
        assert!(talk.controller.start_voice());
        assert!(!talk.controller.start_voice(), "one session at a time");
        assert_eq!(talk.asked(), [start(&setup)]);
        assert_eq!(talk.state(), ChatVoiceState::Connecting);
        assert!(talk.state().is_active() && !talk.state().is_talking());
        assert_eq!(talk.controller.voice_session(), Some(1));
        talk.report([
            ChatVoiceEvent::Microphone(ChatVoiceMicrophone::Capturing),
            ChatVoiceEvent::State(ChatVoiceState::Live),
        ]);
        assert!(talk.state().is_talking());
        assert!(talk.controller.end_voice());
        assert!(!talk.controller.end_voice());
        assert_eq!(talk.state(), ChatVoiceState::Ending);
        assert_eq!(
            talk.controller.voice_microphone(),
            ChatVoiceMicrophone::Capturing,
            "the host has not stopped the capture yet"
        );
        // The last words still arrive, and nothing takes the session back.
        talk.report([
            ChatVoiceEvent::State(ChatVoiceState::Live),
            user("u1", "Bye"),
            ChatVoiceEvent::Metrics(ChatVoiceMetrics {
                active_seconds: Some(12.0),
                ..ChatVoiceMetrics::default()
            }),
        ]);
        assert_eq!(talk.state(), ChatVoiceState::Ending);
        talk.report([ChatVoiceEvent::State(ChatVoiceState::Off)]);
        assert_eq!(talk.state(), ChatVoiceState::Off);
        assert_eq!(talk.controller.voice_session(), None);
        assert_eq!(talk.controller.voice_microphone(), ChatVoiceMicrophone::Off);
        assert_eq!(talk.controller.voice_metrics().active_seconds, Some(12.0));
        assert_eq!(talk.said(), ["me: Bye"]);
        assert_eq!(talk.asked().len(), 2);
    }
}

// RC-CHAT-CONTROLLER-7.4: voice the host cannot offer does not start.
#[test]
fn unavailable_voice_does_not_start() {
    let mut talk = Talk::new(ChatVoiceSetup {
        unavailable: Some("Add a key first".to_owned()),
        ..resting()
    });
    assert!(!talk.controller.start_voice());
    assert_eq!(talk.asked(), Vec::<ChatVoiceCommand>::new());
}

// RC-CHAT-CONTROLLER-7.3: what an ended or replaced session reports late changes nothing.
#[test]
fn late_events_of_an_old_session_are_refused() {
    let mut talk = Talk::live(resting());
    let old = talk.context();
    talk.report([ChatVoiceEvent::State(ChatVoiceState::Off)]);
    assert!(!old.is_current());
    assert!(talk.controller.start_voice());
    assert_ne!(old.session(), talk.context().session());
    assert!(!old.emit(user("late", "Late words")));
    assert!(!old.emit(ChatVoiceEvent::State(ChatVoiceState::Failed)));
    talk.poll();
    assert_eq!(talk.state(), ChatVoiceState::Connecting);
    assert_eq!(talk.said(), Vec::<String>::new());
}

// RC-CHAT-CONTROLLER-7.3: a host that lets go of its session leaves none behind, and one that let
// go after the reader ended it counts as ended.
#[test]
fn letting_go_of_the_context_ends_the_session() {
    let mut talk = Talk::live(resting());
    let context = talk.context();
    talk.commands.borrow_mut().clear();
    context.emit(user("u1", "Hello"));
    drop(context);
    talk.poll();
    assert_eq!(talk.state(), ChatVoiceState::Disconnected);
    assert_eq!(talk.said(), ["me: Hello"], "its last words count");

    let mut talk = Talk::live(resting());
    talk.controller.end_voice();
    talk.commands.borrow_mut().clear();
    talk.poll();
    assert_eq!(talk.state(), ChatVoiceState::Off);
}

// RC-CHAT-CONTROLLER-7.5, RC-CHAT-VOICE-1.2, RC-CHAT-VOICE-1.3: muting is a request the host
// confirms, and what is not offered is not asked for.
#[test]
fn muting_waits_for_the_host() {
    let mut talk = Talk::live(renewing());
    let apply = |talk: &mut Talk, request| talk.controller.apply_voice(&request);
    assert!(apply(&mut talk, ChatVoiceRequest::MuteMicrophone(true)));
    assert_eq!(
        talk.controller.voice_microphone(),
        ChatVoiceMicrophone::Capturing
    );
    talk.report([ChatVoiceEvent::Microphone(ChatVoiceMicrophone::Muted)]);
    assert_eq!(
        talk.controller.voice_microphone(),
        ChatVoiceMicrophone::Muted
    );
    for request in [
        ChatVoiceRequest::MuteSpeaker(true),
        ChatVoiceRequest::Interrupt,
        ChatVoiceRequest::OpenSettings,
        ChatVoiceRequest::ScreenShare(true),
        ChatVoiceRequest::Camera(true),
        ChatVoiceRequest::SelectInput("desk".to_owned()),
        ChatVoiceRequest::SelectVoice("fern".to_owned()),
        ChatVoiceRequest::Retry,
        ChatVoiceRequest::DismissError,
    ] {
        assert!(!apply(&mut talk, request));
    }
    assert_eq!(talk.asked().len(), 2);
    assert_eq!(
        talk.asked().last(),
        Some(&ChatVoiceCommand::MuteMicrophone(true))
    );
}

// RC-CHAT-CONTROLLER-7.5, RC-CHAT-CONTROLLER-7.2: a device is chosen without a restart, and the
// devices a host reports replace the list.
#[test]
fn devices_change_within_the_session() {
    let mut talk = Talk::live(resting());
    let session = talk.controller.voice_session();
    let pick = ChatVoiceRequest::SelectInput("headset".to_owned());
    assert!(talk.controller.apply_voice(&pick));
    let chosen = |talk: &Talk| talk.controller.voice_setup().inputs.selected.clone();
    assert_eq!(chosen(&talk).as_deref(), Some("headset"));
    assert_eq!(
        talk.asked().last(),
        Some(&ChatVoiceCommand::SelectInput("headset".to_owned()))
    );
    talk.report([ChatVoiceEvent::Devices {
        inputs: choices(&[("desk", "Desk")]),
        outputs: ChatVoiceChoices::default(),
    }]);
    assert_eq!(chosen(&talk).as_deref(), Some("desk"));
    assert!(!talk.controller.apply_voice(&pick), "it was unplugged");
    assert_eq!(talk.controller.voice_session(), session);
}

// RC-CHAT-CONTROLLER-7.4: another provider, voice or model ends the session and starts a new one;
// without a session it only changes the choice.
#[test]
fn another_provider_starts_a_new_session() {
    let mut talk = Talk::live(resting());
    let old = talk.context();
    old.emit(user("u1", "Before the switch"));
    let provider = ChatVoiceRequest::SelectProvider("fresh".to_owned());
    assert!(talk.controller.apply_voice(&provider));
    assert!(!old.is_current());
    let asked = talk.asked();
    assert_eq!(
        asked.get(1..),
        Some(
            &[
                ChatVoiceCommand::End,
                ChatVoiceCommand::SelectProvider("fresh".to_owned()),
                ChatVoiceCommand::Start {
                    provider: Some("fresh".to_owned()),
                    model: None,
                    voice: None,
                    input_device: Some("desk".to_owned()),
                    output_device: Some("loud".to_owned()),
                }
            ][..]
        )
    );
    assert_eq!(talk.controller.voice_session(), Some(2));
    assert_eq!(talk.said(), ["me: Before the switch"]);

    let mut talk = Talk::new(resting());
    let voice = ChatVoiceRequest::SelectVoice("moss".to_owned());
    assert!(talk.controller.apply_voice(&voice));
    assert_eq!(
        talk.asked(),
        [ChatVoiceCommand::SelectVoice("moss".to_owned())]
    );
    assert_eq!(talk.state(), ChatVoiceState::Off);
}

// RC-CHAT-CONTROLLER-7.6: a renewed connection is the same session, and a lost one can be tried
// again at once.
#[test]
fn a_renewed_connection_keeps_the_session() {
    let mut talk = Talk::live(renewing());
    talk.report([
        guess("u1", ChatVoiceRole::User, "Half a sen"),
        ChatVoiceEvent::State(ChatVoiceState::Reconnecting),
    ]);
    assert!(talk.controller.apply_voice(&ChatVoiceRequest::Retry));
    assert_eq!(talk.asked().last(), Some(&ChatVoiceCommand::Retry));
    talk.report([ChatVoiceEvent::Renewed]);
    assert_eq!(talk.state(), ChatVoiceState::Live);
    assert_eq!(talk.controller.voice_session(), Some(1));
    assert_eq!(talk.controller.voice_turns().len(), 1);
    talk.report([user("u1", "Half a sentence")]);
    assert_eq!(talk.said(), ["me: Half a sentence"]);
}

// RC-CHAT-CONTROLLER-7.4, RC-CHAT-CONTROLLER-7.5, RC-CHAT-CONTROLLER-7.6: a problem that is not
// fatal goes on, a fatal one ends the session, and trying again starts another.
#[test]
fn a_failure_ends_the_session_and_can_be_tried_again() {
    let mut talk = Talk::live(resting());
    talk.report([failed("Say that again?", false)]);
    assert_eq!(talk.state(), ChatVoiceState::Live);
    let error = |talk: &Talk| talk.controller.voice_status().error.clone();
    assert_eq!(error(&talk).as_deref(), Some("Say that again?"));
    let dismiss = ChatVoiceRequest::DismissError;
    assert!(talk.controller.apply_voice(&dismiss));
    assert_eq!(error(&talk), None);
    talk.report([
        piece("a1", ChatVoiceRole::Assistant, "Half"),
        failed(" ", true),
    ]);
    assert_eq!(talk.state(), ChatVoiceState::Failed);
    assert_eq!(error(&talk).as_deref(), Some("Voice stopped working."));
    assert_eq!(talk.controller.voice_microphone(), ChatVoiceMicrophone::Off);
    assert_eq!(talk.controller.voice_turns(), []);
    assert!(talk.controller.apply_voice(&ChatVoiceRequest::Retry));
    assert_eq!(talk.controller.voice_session(), Some(2));
    assert_eq!(error(&talk), None);
    talk.report([ChatVoiceEvent::State(ChatVoiceState::Disconnected)]);
    assert!(talk.controller.apply_voice(&dismiss));
    assert_eq!(talk.state(), ChatVoiceState::Off);
}

// RC-CHAT-CONTROLLER-7.4: a conversation takes its voice with it, and the host hears of it once.
#[test]
fn replacing_or_dropping_the_conversation_ends_voice() {
    let mut talk = Talk::live(resting());
    let context = talk.context();
    context.emit(user("u1", "Old words"));
    talk.controller.reset_conversation(Vec::new());
    assert_eq!(talk.asked().last(), Some(&ChatVoiceCommand::End));
    assert!(!context.is_current());
    talk.poll();
    assert_eq!(talk.said(), Vec::<String>::new());
    assert_eq!(
        talk.controller.take_spoken_turns(),
        Vec::<ChatSpokenTurn>::new()
    );
    assert_eq!(talk.state(), ChatVoiceState::Off);
    // The same id is free again in the new conversation.
    talk.controller.start_voice();
    talk.report([user("u1", "New words")]);
    assert_eq!(talk.said(), ["me: New words"]);

    let commands = Rc::clone(&talk.commands);
    drop(talk);
    let commands = commands.borrow();
    let (command, context) = commands.last().expect("a command");
    assert_eq!(command, &ChatVoiceCommand::End);
    assert!(!context.is_current());
}

// RC-CHAT-CONTROLLER-8.1, RC-CHAT-VOICE-2.2: a turn is no message until it ends, and then one
// message, however its transcript came.
#[test]
fn a_turn_becomes_one_message_when_it_ends() {
    let mut talk = Talk::live(resting());
    talk.report([
        piece("u1", ChatVoiceRole::User, "Good "),
        piece("u1", ChatVoiceRole::User, "morning"),
        guess("u2", ChatVoiceRole::User, "Which *roots*"),
        guess("u2", ChatVoiceRole::User, "Which *routes*"),
    ]);
    assert_eq!(talk.said(), Vec::<String>::new());
    let turns: Vec<&str> = talk
        .controller
        .voice_turns()
        .iter()
        .map(|turn| turn.text.as_str())
        .collect();
    assert_eq!(turns, ["Good morning", "Which *routes*"]);
    talk.report([
        user("u1", "Good morning."),
        user("u1", "Good mourning."),
        user("u2", "Which *routes*?"),
        user("u3", "  "),
        ChatVoiceEvent::TurnDropped {
            turn: "u4".to_owned(),
        },
    ]);
    talk.report([
        piece("u1", ChatVoiceRole::User, " again"),
        user("u1", "Once more"),
        user("u3", "A second final"),
    ]);
    assert_eq!(talk.said(), ["me: Good morning.", "me: Which *routes*?"]);
    assert_eq!(talk.controller.voice_turns(), []);
    assert!(talk.controller.messages().iter().all(|said| said.spoken));
    // A blank final reserves its id until the end of this session only.
    assert!(talk.controller.end_voice());
    talk.report([ChatVoiceEvent::State(ChatVoiceState::Off)]);
    assert!(talk.controller.start_voice());
    talk.report([ChatVoiceEvent::State(ChatVoiceState::Live)]);
    talk.report([user("u3", "Back")]);
    assert_eq!(
        talk.said(),
        ["me: Good morning.", "me: Which *routes*?", "me: Back"]
    );
}

// RC-CHAT-CONTROLLER-7.3: a partial transcript keeps a continuous suffix across polls, even
// when a burst of deltas or one large piece overflows the mailbox. A final turn stays whole.
#[test]
fn a_trimmed_transcript_does_not_keep_words_from_before_the_cut() {
    let mut talk = Talk::live(resting());
    let delta = |words| piece("u1", ChatVoiceRole::User, words);
    let words = "x".repeat(40_000);
    talk.report([delta("old")]);
    talk.report([delta(&words), delta(&words)]);
    let suffix = &talk.controller.voice_turns()[0].text;
    assert!(suffix.starts_with('x') && suffix.ends_with('x'));
    let final_words = "y".repeat(80_000);
    talk.report([delta(&final_words)]);
    let suffix = &talk.controller.voice_turns()[0].text;
    assert!(suffix.starts_with('y') && suffix.ends_with('y'));
    talk.report([user("u1", &final_words)]);
    assert_eq!(talk.controller.take_spoken_turns()[0].text, final_words);
}

// RC-CHAT-CONTROLLER-8.1, RC-CHAT-CONTROLLER-8.4: reusing an id cannot make a typed message
// into a spoken request or duplicate a row waiting in the queue.
#[test]
fn voice_leaves_existing_message_and_queue_ids_alone() {
    let mut talk = Talk::live(resting());
    talk.controller.update_messages(|messages| {
        messages.push(ChatMessageData::new(
            "typed",
            Some("me"),
            "2026-03-02T10:00:00Z",
            vec![ChatPart::text("Keep this")],
        ));
    });
    talk.report([piece("typed", ChatVoiceRole::User, "Wait")]);
    assert_eq!(talk.controller.voice_turns(), []);
    talk.report([user("typed", "Go")]);
    assert!(!talk.send_spoken("typed"));
    assert_eq!(talk.said(), ["me: Keep this"]);

    talk.send("First");
    talk.send("Later");
    let queued = talk.controller.queue()[0].id.clone();
    talk.report([guess(&queued, ChatVoiceRole::User, "Wait")]);
    assert_eq!(talk.controller.voice_turns(), []);
    talk.report([user(&queued, "Go")]);
    assert_eq!(talk.controller.take_spoken_turns(), []);
    talk.reply(0, [ChatStreamEvent::Finish]);
    let sent = talk.calls.borrow()[1].0.last().map(line);
    assert_eq!(sent.as_deref(), Some("me: Later"));
}

// RC-CHAT-CONTROLLER-1.1, RC-CHAT-CONTROLLER-8.1: a partial turn reserves its eventual id.
#[test]
fn typed_messages_skip_ids_of_turns_still_being_spoken() {
    let mut talk = Talk::live(resting());
    talk.send("First");
    let id = &talk.controller.messages().last().expect("reply").id;
    let (prefix, count) = id.rsplit_once('-').expect("counted id");
    let turn = format!("{prefix}-{}", count.parse::<u64>().expect("counter") + 1);
    talk.report([piece(&turn, ChatVoiceRole::User, "Ask")]);
    talk.send("Later");
    assert_ne!(talk.controller.queue()[0].id, turn);
    talk.report([user(&turn, "Ask now")]);
    assert_eq!(talk.controller.take_spoken_turns()[0].id, turn);
}

// RC-CHAT-CONTROLLER-8.2: turns that overlap stand in the order they began.
#[test]
fn turns_stand_in_the_order_they_began() {
    let mut talk = Talk::live(resting());
    talk.report([
        piece("u1", ChatVoiceRole::User, "What about"),
        piece("a1", ChatVoiceRole::Assistant, "It"),
    ]);
    talk.report([assistant("a1", "It is open.")]);
    talk.report([user("u1", "What about Sunday?"), user("u2", "Thanks")]);
    assert_eq!(
        talk.said(),
        ["me: What about Sunday?", "bot: It is open.", "me: Thanks"]
    );
    assert_eq!(
        talk.controller.history(),
        rusty_components::chat_prompts(talk.controller.messages(), "me")
    );
}

// RC-CHAT-CONTROLLER-8.2, RC-CHAT-CONTROLLER-8.5: late words go before text the session took,
// in the transcript and when recalled.
#[test]
fn a_late_turn_precedes_typed_text_in_prompt_history() {
    let mut talk = Talk::live(renewing());
    talk.report([piece("u1", ChatVoiceRole::User, "What")]);
    talk.send("And Sunday?");
    talk.report([user("u1", "What about Saturday?")]);
    let prompts: Vec<_> = talk
        .controller
        .history()
        .iter()
        .map(|message| message.text.as_str())
        .collect();
    assert_eq!(prompts, ["What about Saturday?", "And Sunday?"]);
}

// RC-CHAT-CONTROLLER-8.3: the host gets each turn once to store.
#[test]
fn spoken_turns_are_taken_once() {
    let mut talk = Talk::live(resting());
    talk.report([
        user("u1", "Go on"),
        ChatVoiceEvent::TurnFinal {
            turn: "a1".to_owned(),
            role: ChatVoiceRole::Assistant,
            text: "The first".to_owned(),
            interrupted: true,
        },
    ]);
    let turns = talk.controller.take_spoken_turns();
    let told: Vec<_> = turns
        .iter()
        .map(|turn| (turn.id.as_str(), turn.session, turn.role, turn.interrupted))
        .collect();
    assert_eq!(
        told,
        [
            ("u1", 1, ChatVoiceRole::User, false),
            ("a1", 1, ChatVoiceRole::Assistant, true)
        ]
    );
    assert_eq!(
        talk.controller.take_spoken_turns(),
        Vec::<ChatSpokenTurn>::new()
    );
}

// RC-CHAT-CONTROLLER-8.4: a spoken request runs the send function once, with the conversation up
// to it, and its message is not added again.
#[test]
fn a_spoken_request_runs_once() {
    let mut talk = Talk::live(resting());
    talk.report([user("u1", "Run the tests"), assistant("a1", "On it.")]);
    assert!(talk.send_spoken("u1"));
    assert!(!talk.send_spoken("u1"));
    assert!(!talk.send_spoken("a1"), "the assistant asks nothing");
    assert!(!talk.send_spoken("unknown"));
    let sent: Vec<String> = talk.calls.borrow()[0].0.iter().map(line).collect();
    assert_eq!(sent, ["me: Run the tests"]);
    talk.reply(
        0,
        [
            ChatStreamEvent::TextDelta("All passed".to_owned()),
            ChatStreamEvent::Finish,
        ],
    );
    assert_eq!(
        talk.said(),
        ["me: Run the tests", "bot: All passed", "bot: On it."]
    );
    assert!(!talk.send_spoken("u1"));
    assert_eq!(talk.calls.borrow().len(), 1);
}

// RC-CHAT-CONTROLLER-7.1: voice and the assistant's work do not stop each other.
#[test]
fn voice_and_work_end_on_their_own() {
    let mut talk = Talk::live(resting());
    talk.report([user("u1", "Run the tests")]);
    talk.send_spoken("u1");
    let interrupt = ChatVoiceRequest::Interrupt;
    assert!(talk.controller.apply_voice(&interrupt));
    talk.report([ChatVoiceEvent::Interrupted]);
    assert!(talk.controller.is_pending());
    talk.controller.end_voice();
    talk.report([ChatVoiceEvent::State(ChatVoiceState::Off)]);
    assert!(talk.controller.is_pending() && !talk.stream(0).is_stopped());

    talk.controller.start_voice();
    talk.report([ChatVoiceEvent::State(ChatVoiceState::Live)]);
    talk.controller.stop();
    assert!(!talk.controller.is_pending() && talk.stream(0).is_stopped());
    assert_eq!(talk.state(), ChatVoiceState::Live);
    assert_ne!(talk.asked().last(), Some(&ChatVoiceCommand::End));

    talk.report([user("u2", "Again")]);
    assert!(talk.send_spoken("u2"));
    talk.report([failed("Gone", true)]);
    assert!(talk.controller.is_pending(), "a failure stops no work");
}

// RC-CHAT-CONTROLLER-8.4: saying yes approves nothing; the reader's own decision does, and what
// was said waits for it.
#[test]
fn speech_answers_no_approval() {
    let mut talk = Talk::live(resting());
    talk.report([user("u1", "Delete the old route")]);
    talk.send_spoken("u1");
    talk.reply(0, wants_approval(false));
    talk.report([user("u2", "Yes, do it")]);
    assert!(talk.send_spoken("u2"));
    let reply = |talk: &Talk| {
        let mut messages = talk.controller.messages().iter();
        let found = messages.find(|message| !message.spoken);
        found.expect("the reply").clone()
    };
    let waits =
        |talk: &Talk| tool(&reply(talk), "drop").status == ToolCallStatus::ApprovalRequested;
    assert!(waits(&talk));
    talk.reply(0, [ChatStreamEvent::Finish]);
    assert!(waits(&talk), "the finished reply still waits");
    let waiting: Vec<&str> = talk.controller.waiting_spoken().collect();
    assert_eq!(waiting, ["u2"]);
    assert_eq!(talk.calls.borrow().len(), 1);
    let target = ChatRequestTarget {
        message_id: reply(&talk).id,
        part_id: "drop".to_owned(),
    };
    talk.controller.approve(&target);
    talk.poll();
    assert!(!waits(&talk));
    assert_eq!(talk.calls.borrow().len(), 2, "the approved reply goes on");
    talk.reply(1, [ChatStreamEvent::Finish]);
    assert_eq!(talk.controller.waiting_spoken().count(), 0);
    let sent = talk.calls.borrow()[2].0.last().map(line);
    assert_eq!(sent.as_deref(), Some("me: Yes, do it"));
}

// RC-CHAT-CONTROLLER-8.4: a finished reply's open question keeps a spoken request waiting, which
// can be taken back.
#[test]
fn a_waiting_request_can_be_taken_back() {
    let mut talk = Talk::live(resting());
    talk.report([user("u1", "Plan it"), user("u2", "And hurry")]);
    talk.send_spoken("u1");
    assert!(talk.send_spoken("u2"));
    assert!(talk.controller.cancel_spoken("u2"));
    assert!(!talk.controller.cancel_spoken("u2"));
    let question =
        rusty_components::ChatQuestionItem::new("q", "Which day?", QuestionSelection::None);
    talk.reply(
        0,
        [
            ChatStreamEvent::Question {
                id: "ask".to_owned(),
                questions: vec![question],
                awaits: false,
            },
            ChatStreamEvent::Finish,
        ],
    );
    talk.report([user("u3", "Saturday")]);
    assert!(talk.send_spoken("u3"));
    assert_eq!(talk.controller.waiting_spoken().count(), 1);
    assert_eq!(talk.calls.borrow().len(), 1, "speech is no answer");
}

// RC-CHAT-CONTROLLER-8.4: edits while a spoken request waits must still meet the conditions
// under which the reader sent it.
#[test]
fn waiting_spoken_requests_are_checked_again_after_edits() {
    let mut talk = Talk::live(resting());
    talk.send("First");
    talk.report([
        user("other", "Do this"),
        user("blank", "And this"),
        user("typed", "Also this"),
        user("context", "With context"),
        user("last", "Finally"),
    ]);
    for id in ["other", "blank", "typed", "context", "last"] {
        let options = ChatSendOptions {
            allows_empty: id == "context",
        };
        assert!(talk.controller.send_spoken(id, options), "{id} should wait");
    }
    talk.controller.update_messages(|messages| {
        for message in messages {
            match message.id.as_str() {
                "other" => message.author_id = Some("other".to_owned()),
                "blank" | "context" => message.parts = vec![ChatPart::text("  ")],
                "typed" => message.spoken = false,
                _ => {}
            }
        }
    });
    talk.reply(0, [ChatStreamEvent::Finish]);
    assert_eq!(
        talk.calls.borrow()[1].0.last().expect("request").id,
        "context"
    );
    talk.reply(1, [ChatStreamEvent::Finish]);
    assert_eq!(talk.calls.borrow()[2].0.last().expect("request").id, "last");
    assert_eq!(talk.controller.waiting_spoken().count(), 0);
}

// RC-CHAT-CONTROLLER-8.4: a request said during a reply runs before what was typed for later.
#[test]
fn a_spoken_request_runs_ahead_of_the_queue() {
    let mut talk = Talk::live(resting());
    talk.send("First");
    talk.send("Typed for later");
    talk.report([user("u1", "Said meanwhile")]);
    assert!(talk.send_spoken("u1"));
    talk.reply(0, [ChatStreamEvent::Finish]);
    let sent = |n: usize| talk.calls.borrow()[n].0.last().map(line);
    assert_eq!(sent(1).as_deref(), Some("me: Said meanwhile"));
    talk.stream(1).emit(ChatStreamEvent::Finish);
    talk.controller.poll(&talk.ctx);
    let sent = talk.calls.borrow()[2].0.last().map(line);
    assert_eq!(sent.as_deref(), Some("me: Typed for later"));
}

// RC-CHAT-CONTROLLER-8.4: a host that takes steers gets what was said during its reply, once it
// is prepared.
#[test]
fn a_spoken_request_steers_a_running_reply() {
    let mut talk = Talk::live(resting());
    talk.send("Plan a walk");
    let steers = Rc::new(RefCell::new(Vec::new()));
    let taken = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let inbox = std::sync::Arc::clone(&taken);
    talk.stream(0).on_steer(move |message| {
        inbox.lock().expect("no panic").push(line(message));
    });
    talk.report([user("u1", "By the sea"), user("u2", "With a view")]);
    let refused = talk
        .controller
        .try_send_spoken("u1", ChatSendOptions::default(), |message| {
            steers.borrow_mut().push(message.id.clone());
            Err("the store is full")
        });
    assert_eq!(refused, Err("the store is full"));
    assert_eq!(*steers.borrow(), ["u1"]);
    assert!(taken.lock().expect("no panic").is_empty());
    assert_eq!(talk.controller.waiting_spoken().count(), 1);
    assert!(talk.send_spoken("u2"));
    assert_eq!(*taken.lock().expect("no panic"), ["me: With a view"]);
    assert_eq!(talk.calls.borrow().len(), 1);
}

// RC-CHAT-CONTROLLER-8.5, RC-CHAT-VOICE-4.4: typed text goes one way, never two.
#[test]
fn typed_text_reaches_one_answerer() {
    let mut talk = Talk::live(renewing());
    talk.send("Is it far?");
    assert_eq!(talk.said(), ["me: Is it far?"]);
    assert!(talk.calls.borrow().is_empty());
    let id = talk.controller.messages()[0].id.clone();
    assert_eq!(
        talk.asked().last(),
        Some(&ChatVoiceCommand::SendText {
            message_id: id.clone(),
            text: "Is it far?".to_owned()
        })
    );
    // The voice model hands it on.
    assert!(talk.send_spoken(&id));
    assert_eq!(talk.calls.borrow().len(), 1);
    // While that runs, more typed text is the text chat's.
    let asked = talk.asked().len();
    talk.send("And back?");
    assert_eq!(talk.asked().len(), asked);
    assert_eq!(talk.controller.queue().len(), 1);

    // A quote needs the text chat, and so does every message to a provider without steering.
    let mut talk = Talk::live(renewing());
    talk.report([assistant("a1", "Two hours")]);
    talk.controller.send(
        ChatOutgoingMessage {
            reply_to: Some("a1".to_owned()),
            ..typed("Really?")
        },
        ChatSendOptions::default(),
    );
    assert_eq!(talk.calls.borrow().len(), 1);
    let mut talk = Talk::live(resting());
    talk.send("Is it far?");
    assert_eq!(talk.calls.borrow().len(), 1);
    assert_eq!(talk.asked().len(), 1);
}

// RC-CHAT-CONTROLLER-7.7: the session's work shows until the host says that it is over.
#[test]
fn work_shows_until_it_is_over() {
    let mut talk = Talk::live(resting());
    talk.report([
        progress("tests", Some("Running")),
        progress("map", Some("Drawing")),
        progress("tests", Some("Nearly done")),
    ]);
    let work = |talk: &Talk| {
        let progress = &talk.controller.voice_status().progress;
        progress.iter().map(|task| task.text.clone()).collect()
    };
    let shown: Vec<String> = work(&talk);
    assert_eq!(shown.len(), 2);
    assert!(shown.contains(&"Nearly done".to_owned()));
    talk.report([progress("map", None)]);
    assert_eq!(work(&talk), ["Nearly done"]);
    talk.report([ChatVoiceEvent::State(ChatVoiceState::Off)]);
    assert_eq!(work(&talk), Vec::<String>::new());
}

// RC-CHAT-VOICE-1.4: a choice that is not listed is no choice.
#[test]
fn the_current_option_is_a_listed_one() {
    let mut list = choices(&[("a", "First"), ("b", "Second")]);
    assert_eq!(
        list.current().map(|option| option.label.as_str()),
        Some("First")
    );
    list.selected = Some("gone".to_owned());
    assert_eq!(list.current(), None);
}

fn people() -> Vec<ChatParticipant> {
    vec![
        ChatParticipant::new("me", "Sam"),
        ChatParticipant::assistant("bot", "Planner"),
    ]
}

/// The controller's chat in a window of `width`.
fn chat(talk: Talk, width: f32) -> Harness<'static, Talk> {
    let people = people();
    let mut harness = window_of(vec2(width, 560.0), talk, move |ui: &mut Ui, talk| {
        talk.controller.poll(ui.ctx());
        let response = talk
            .controller
            .chat("chat", &people)
            .preset(ChatPreset::Assistant)
            .height(540.0)
            .show(ui);
        talk.controller.apply(&response);
    });
    harness.run_steps(4);
    harness
}

/// Reports `events` and draws what they change.
fn told(harness: &mut Harness<'_, Talk>, events: impl IntoIterator<Item = ChatVoiceEvent>) {
    harness.state_mut().report(events);
    harness.run_steps(4);
}

// RC-CHAT-VOICE-4.1, RC-CHAT-VOICE-3.2, RC-CHAT-VOICE-3.3, RC-CHAT-VOICE-4.5: the reader starts,
// mutes and ends voice in the chat, and the focus goes back to the composer.
#[test]
fn the_chat_starts_and_ends_voice() {
    let mut harness = chat(Talk::new(resting()), 720.0);
    assert!(!harness.shows(Role::Button, "End voice"), "no bar at rest");
    harness.click(Role::Button, "Start voice").run_steps(4);
    assert_eq!(harness.state().asked(), [start(&resting())]);
    assert!(harness.is_disabled(Role::Button, "Start voice"));
    assert!(harness.is_disabled(Role::Button, "Mute microphone"));
    let live = [
        ChatVoiceEvent::Microphone(ChatVoiceMicrophone::Capturing),
        ChatVoiceEvent::State(ChatVoiceState::Live),
    ];
    told(&mut harness, live);
    harness.click(Role::Button, "Mute microphone").run_steps(4);
    assert!(
        harness.shows(Role::Button, "Mute microphone"),
        "not muted until the host says so"
    );
    let muted = ChatVoiceEvent::Microphone(ChatVoiceMicrophone::Muted);
    told(&mut harness, [muted]);
    assert!(harness.shows(Role::Button, "Unmute microphone"));
    harness.focus(Role::Button, "End voice").run_steps(2);
    harness.press(Key::Enter).run_steps(4);
    assert_eq!(harness.state().asked().last(), Some(&ChatVoiceCommand::End));
    told(&mut harness, [ChatVoiceEvent::State(ChatVoiceState::Off)]);
    assert!(!harness.shows(Role::Button, "End voice"));
    assert!(harness.has_focus(Role::MultilineTextInput, INPUT));
    assert!(!harness.is_disabled(Role::Button, "Start voice"));
}

// RC-CHAT-VOICE-4.5: a host may remove voice altogether while the bar has focus.
#[test]
fn removing_the_voice_view_hands_focus_to_the_composer() {
    let people = people();
    let talk = Talk::live(resting());
    let mut harness = window_of(vec2(720.0, 560.0), true, move |ui, shown| {
        let voice = talk.controller.voice_view().filter(|_| *shown);
        talk.controller
            .chat("chat", &people)
            .preset(ChatPreset::Assistant)
            .height(540.0)
            .voice(voice)
            .show(ui);
    });
    harness.run_steps(4);
    harness.focus(Role::Button, "End voice").run_steps(3);
    assert!(harness.has_focus(Role::Button, "End voice"));
    *harness.state_mut() = false;
    harness.run_steps(4);
    assert!(harness.has_focus(Role::MultilineTextInput, INPUT));
}

// RC-CHAT-VOICE-4.2, RC-CHAT-VOICE-4.3, RC-CHAT-PARTS-2.1: a turn being spoken shows without being a message, and
// its message reads in italics, with no label but for assistive technology.
#[test]
fn a_spoken_turn_shows_while_and_after_it_is_said() {
    let mut harness = chat(Talk::live(resting()), 720.0);
    told(
        &mut harness,
        [
            piece("u1", ChatVoiceRole::User, "Which way"),
            piece("a1", ChatVoiceRole::Assistant, "North"),
        ],
    );
    assert!(harness.shows_label("Which way") && harness.shows_label("Hearing you\u{2026}"));
    assert!(harness.shows_label("North") && harness.shows_label("Speaking\u{2026}"));
    assert!(harness.query_by_label("Spoken").is_none());
    let turns = [user("u1", "Which way?"), assistant("a1", "Northward.")];
    told(&mut harness, turns);
    assert!(harness.shows_label("Which way?") && harness.shows_label("Northward."));
    assert!(!harness.shows_label("Hearing you\u{2026}"));
    let words = harness.rect_of_label("Which way?").width();
    assert!(words < 120.0, "the bubble closes around them: {words}");
    // No label shows; the text is in italics and assistive technology hears "Spoken".
    assert!(harness.query_by_label("Spoken").is_none());
    let spoken_articles = harness
        .query_all_by_role(Role::Article)
        .filter(|article| article.accesskit_node().description().as_deref() == Some("Spoken"))
        .count();
    assert_eq!(spoken_articles, 2);
    for text in ["Which way?", "Northward."] {
        assert!(italic_text(&harness, text), "{text} is in italics");
    }
}

/// Whether the frame draws `text` in italics, every section of it.
fn italic_text<S>(harness: &Harness<'_, S>, text: &str) -> bool {
    super::drawing::flat(&harness.output().shapes).any(|shape| {
        if let egui::Shape::Text(drawn) = shape {
            drawn.galley.text() == text
                && drawn
                    .galley
                    .job
                    .sections
                    .iter()
                    .all(|section| section.format.italics)
        } else {
            false
        }
    })
}

// RC-CHAT-VOICE-4.1, RC-CHAT-CONTROLLER-8.4: a spoken request's approval is the chat's own card,
// which the reader presses while voice goes on.
#[test]
fn a_spoken_request_is_approved_in_the_chat() {
    let mut harness = chat(Talk::live(resting()), 720.0);
    told(&mut harness, [user("u1", "Delete the old route")]);
    harness.state_mut().send_spoken("u1");
    harness.state_mut().reply(0, wants_approval(true));
    harness.run_steps(4);
    told(&mut harness, [user("u2", "Yes")]);
    harness.click(Role::Button, "Approve").run_steps(4);
    let talk = harness.state();
    let mut messages = talk.controller.messages().iter();
    let reply = messages.find(|message| !message.spoken).expect("the reply");
    let approved = tool(reply, "drop").status != ToolCallStatus::ApprovalRequested;
    assert!(approved);
    assert_eq!(talk.state(), ChatVoiceState::Live);
    assert!(
        talk.controller
            .messages()
            .iter()
            .all(|said| said.status != ChatStatus::Error)
    );
}

// RC-CHAT-VOICE-4.4: text typed in the composer while voice is live goes into the session.
#[test]
fn the_composer_talks_to_the_session() {
    let mut harness = chat(Talk::live(renewing()), 720.0);
    harness.click(Role::MultilineTextInput, INPUT).run_steps(2);
    harness
        .type_in(Role::MultilineTextInput, INPUT, "Is it far?")
        .run_steps(3);
    harness.press(Key::Enter).run_steps(4);
    let talk = harness.state();
    assert!(matches!(
        talk.asked().last(),
        Some(ChatVoiceCommand::SendText { text, .. }) if text == "Is it far?"
    ));
    assert!(talk.calls.borrow().is_empty());
}

// RC-CHAT-VOICE-3.5, RC-CHAT-VOICE-3.6: a meter describes its side's activity when queried.
// A change of the session is announced, the speakers and levels are not.
#[test]
fn the_session_is_announced_and_the_speakers_are_not() {
    let mut harness = chat(Talk::live(resting()), 720.0);
    let heard = |harness: &Harness<'_, Talk>, words: &str| {
        spoken(harness).iter().any(|(_, text)| text.contains(words))
    };
    assert!(heard(&harness, "Listening"));
    let activity = |harness: &Harness<'_, Talk>, label: &str| {
        harness
            .get_by_role_and_label(Role::Image, label)
            .accesskit_node()
            .description()
    };
    assert_eq!(activity(&harness, "Your voice").as_deref(), Some("Silent"));
    told(
        &mut harness,
        [
            ChatVoiceEvent::Activity {
                user_speaking: true,
                assistant_speaking: true,
            },
            ChatVoiceEvent::Level {
                input: 0.5,
                output: 0.5,
            },
        ],
    );
    assert!(harness.shows_label("You and the assistant are speaking"));
    for label in ["Your voice", "Assistant's voice"] {
        assert_eq!(activity(&harness, label).as_deref(), Some("Speaking"));
    }
    assert!(!heard(&harness, "speaking"));
    told(&mut harness, [failed("The line dropped", true)]);
    let mut steps = 0;
    while !heard(&harness, "The line dropped") {
        harness.run_steps(1);
        steps += 1;
        assert!(steps < 60, "the failure is announced");
    }
}

fn view<'a>(setup: &'a ChatVoiceSetup, status: &'a ChatVoiceStatus) -> ChatVoiceView<'a> {
    ChatVoiceView {
        setup,
        status,
        turns: &[],
    }
}

fn live() -> ChatVoiceStatus {
    ChatVoiceStatus {
        state: ChatVoiceState::Live,
        microphone: ChatVoiceMicrophone::Capturing,
        ..ChatVoiceStatus::default()
    }
}

/// The bar alone in a window of `width`, with what it asked for.
fn bar(
    setup: ChatVoiceSetup,
    status: ChatVoiceStatus,
    width: f32,
) -> Harness<'static, Vec<ChatVoiceRequest>> {
    let mut harness = window_of(vec2(width, 300.0), Vec::new(), move |ui, asked| {
        let shown = ChatVoiceBar::new("bar", view(&setup, &status)).show(ui);
        asked.extend(shown.request);
    });
    harness.run_steps(3);
    harness
}

// RC-CHAT-VOICE-1.3, RC-CHAT-VOICE-3.1, RC-CHAT-VOICE-3.8: a control shows by capability, and the
// bar reports without changing anything.
#[test]
fn the_bar_shows_what_the_provider_can_do() {
    let speaking = ChatVoiceStatus {
        assistant_speaking: true,
        ..live()
    };
    let mut harness = bar(resting(), speaking, 700.0);
    harness.click(Role::Button, "Interrupt speech").run_steps(3);
    harness.click(Role::Button, "Mute speaker").run_steps(3);
    assert_eq!(
        *harness.state(),
        [
            ChatVoiceRequest::Interrupt,
            ChatVoiceRequest::MuteSpeaker(true)
        ]
    );
    let quiet = bar(resting(), live(), 700.0);
    assert!(quiet.is_disabled(Role::Button, "Interrupt speech"));

    let mut harness = bar(renewing(), live(), 700.0);
    assert!(!harness.shows(Role::Button, "Interrupt speech"));
    assert!(harness.is_disabled(Role::Button, "Mute speaker"));
    let mute = harness.get_by_role_and_label(Role::Button, "Mute speaker");
    let why = mute.accesskit_node().description();
    assert_eq!(why.as_deref(), Some("Use the headset's volume"));
    harness.click(Role::Button, "Mute speaker").run_steps(3);
    assert_eq!(harness.state().as_slice(), []);
}

// RC-CHAT-VOICE-1.6, RC-CHAT-VOICE-3.3, RC-CHAT-VOICE-3.4, RC-CHAT-VOICE-1.5: what goes on and
// what was used, where it is known.
#[test]
fn the_bar_tells_work_and_usage() {
    let task = |task: &str, text: &str| ChatVoiceProgress {
        task: task.to_owned(),
        text: text.to_owned(),
    };
    let status = ChatVoiceStatus {
        progress: vec![task("a", "Drawing"), task("b", "Running")],
        screen_share: true,
        metrics: ChatVoiceMetrics {
            active_seconds: Some(65.0),
            cost: Some(ChatVoiceCost {
                amount: 1.5,
                currency: "USD".to_owned(),
                note: None,
            }),
            ..ChatVoiceMetrics::default()
        },
        ..live()
    };
    let harness = bar(resting(), status, 700.0);
    let usage = "Screen shared \u{b7} 1:05 active \u{b7} Estimate 1.50 USD";
    assert!(harness.shows_label(usage));
    let work = harness.query_all_by_label_contains("Running").count();
    assert!(work > 0);
    let bare = bar(resting(), live(), 700.0);
    assert!(bare.query_by_label_contains("active").is_none());
}

// RC-CHAT-VOICE-3.3: a narrow bar moves its controls under the words and keeps every one inside.
#[test]
fn a_narrow_bar_keeps_its_controls() {
    let harness = bar(resting(), live(), 300.0);
    let words = harness.rect_of(Role::Label, "Listening");
    for name in [
        "Mute microphone",
        "Mute speaker",
        "Interrupt speech",
        "Voice options",
        "End voice",
    ] {
        let control = harness.rect_of(Role::Button, name);
        assert!(control.top() >= words.bottom(), "{name} is under the words");
        assert!(control.right() <= 300.0, "{name} is inside");
    }
    let wide = bar(resting(), live(), 700.0);
    let end = wide.rect_of(Role::Button, "End voice");
    assert!(end.top() < wide.rect_of(Role::Label, "Listening").bottom());
}

// RC-CHAT-VOICE-3.3: the bar is as high as what it says, also once it says less.
#[test]
fn the_bar_shrinks_with_its_words() {
    let status = ChatVoiceStatus {
        error: Some("Say that again?".to_owned()),
        screen_share: true,
        ..live()
    };
    let mut harness = window_of(vec2(700.0, 300.0), (status, 0.0), |ui, (status, height)| {
        let shown = ChatVoiceBar::new("bar", view(&resting(), status)).show(ui);
        *height = shown.response.map_or(0.0, |bar| bar.rect.height());
    });
    harness.run_steps(3);
    let tall = harness.state().1;
    harness.state_mut().0 = live();
    harness.run_steps(3);
    let low = harness.state().1;
    assert!(low + 20.0 < tall, "{low} is well under {tall}");
}

// RC-CHAT-VOICE-3.3: a refused microphone is said, and an ended session offers another.
#[test]
fn the_bar_says_what_went_wrong() {
    let refused = ChatVoiceStatus {
        microphone: ChatVoiceMicrophone::Denied,
        ..live()
    };
    let harness = bar(resting(), refused, 700.0);
    assert!(harness.shows(Role::Label, "Microphone access was refused"));
    assert!(harness.is_disabled(Role::Button, "Mute microphone"));

    let failure = ChatVoiceStatus {
        state: ChatVoiceState::Failed,
        error: Some("The line dropped".to_owned()),
        ..ChatVoiceStatus::default()
    };
    let mut harness = bar(resting(), failure, 700.0);
    assert!(harness.shows_label("The line dropped"));
    assert!(!harness.shows(Role::Button, "End voice"));
    harness
        .click(Role::Button, "Start voice again")
        .run_steps(3);
    harness
        .click(Role::Button, "Dismiss voice error")
        .run_steps(3);
    assert_eq!(
        *harness.state(),
        [ChatVoiceRequest::Retry, ChatVoiceRequest::DismissError]
    );

    let lost = ChatVoiceStatus {
        state: ChatVoiceState::Reconnecting,
        ..live()
    };
    let mut harness = bar(resting(), lost, 700.0);
    harness.click(Role::Button, "Reconnect now").run_steps(3);
    assert_eq!(*harness.state(), [ChatVoiceRequest::Retry]);
}

// RC-CHAT-VOICE-3.2, RC-CHAT-VOICE-1.4: where voice cannot start the button says why.
#[test]
fn the_start_button_says_why_it_is_off() {
    let setup = ChatVoiceSetup {
        unavailable: Some("Add a key first".to_owned()),
        ..ChatVoiceSetup::default()
    };
    let mut harness = window_of(vec2(300.0, 200.0), None, move |ui, asked| {
        let status = ChatVoiceStatus::default();
        let shown = ChatVoiceStart::new(view(&setup, &status)).show(ui);
        *asked = shown.or(asked.take());
    });
    harness.run_steps(2);
    assert!(harness.is_disabled(Role::Button, "Start voice"));
    let start = harness.get_by_role_and_label(Role::Button, "Start voice");
    let why = start.accesskit_node().description();
    assert_eq!(why.as_deref(), Some("Add a key first"));
    harness.click(Role::Button, "Start voice").run_steps(3);
    assert_eq!(*harness.state(), None);
    assert!(
        !harness.shows(Role::Button, "Voice options"),
        "nothing to offer"
    );
}

// RC-CHAT-VOICE-3.7: the menu holds the lists, says that a choice restarts, and reports another
// choice only.
#[test]
fn the_menu_offers_what_the_session_uses() {
    let status = live();
    let mut harness = window_of(vec2(600.0, 600.0), Vec::new(), move |ui, asked| {
        let setup = resting();
        asked.extend(ChatVoiceMenu::new(view(&setup, &status)).show(ui));
    });
    harness.run_steps(2);
    let open = |harness: &mut Harness<'_, Vec<ChatVoiceRequest>>| {
        harness.click(Role::Button, "Voice options").run_steps(4);
    };
    open(&mut harness);
    assert!(harness.shows_label("Audio goes to the provider."));
    let row = harness.query_all_by_label_contains("Provider").next();
    row.expect("the providers").click();
    harness.run_steps(4);
    let note = "Changing this ends the session and starts a new one.";
    assert!(harness.shows_label(note));
    harness.click_label("Fresh").run_steps(4);
    open(&mut harness);
    harness.click_label("Voice settings").run_steps(4);
    assert_eq!(
        *harness.state(),
        [
            ChatVoiceRequest::SelectProvider("fresh".to_owned()),
            ChatVoiceRequest::OpenSettings
        ]
    );
}

// RC-CHAT-VOICE-3.7, RC-CHAT-CONTROLLER-7.5: while a session ends, the menu offers no sharing
// and says no choice starts over, since the controller takes neither then.
#[test]
fn an_ending_session_offers_no_sharing_or_restart() {
    let status = ChatVoiceStatus {
        state: ChatVoiceState::Ending,
        ..live()
    };
    let mut harness = window_of(vec2(600.0, 600.0), Vec::new(), move |ui, asked| {
        let setup = resting();
        asked.extend(ChatVoiceMenu::new(view(&setup, &status)).show(ui));
    });
    harness.run_steps(2);
    harness.click(Role::Button, "Voice options").run_steps(4);
    let disabled = harness
        .get_by_label_contains("Share screen")
        .accesskit_node()
        .is_disabled();
    assert!(disabled, "sharing the screen is off while the session ends");
    let row = harness.query_all_by_label_contains("Provider").next();
    row.expect("the providers").click();
    harness.run_steps(4);
    assert!(harness.shows_label("Fresh"));
    assert!(!harness.shows_label("Changing this ends the session and starts a new one."));
}

// RC-CHAT-VOICE-3.2: a composer places the start button among its own controls.
#[test]
fn a_composer_places_the_start_button() {
    let mut harness = window_of(
        vec2(500.0, 200.0),
        (String::new(), None),
        |ui, (text, asked): &mut (String, Option<ChatVoiceRequest>)| {
            let setup = ChatVoiceSetup::default();
            let status = ChatVoiceStatus::default();
            MessageComposer::new(text)
                .end_controls(|ui, controls| {
                    let request = controls.voice(ui, view(&setup, &status));
                    *asked = request.or(asked.take());
                })
                .show(ui);
        },
    );
    harness.run_steps(3);
    harness.click(Role::Button, "Start voice").run_steps(3);
    assert_eq!(harness.state().1, Some(ChatVoiceRequest::Start));
}

// RC-CHAT-VOICE-3.3, RC-CHAT-VOICE-3.5: every state draws at every width, bad levels included.
#[test]
fn every_state_draws_at_any_width() {
    let every = [
        ChatVoiceState::Off,
        ChatVoiceState::Connecting,
        ChatVoiceState::Live,
        ChatVoiceState::Standby,
        ChatVoiceState::Reconnecting,
        ChatVoiceState::Ending,
        ChatVoiceState::Disconnected,
        ChatVoiceState::Failed,
    ];
    for width in [1.0, 40.0, 180.0, 900.0] {
        let mut harness = window(vec2(width, 900.0), move |ui| {
            for state in every {
                let status = ChatVoiceStatus {
                    state,
                    input_level: f32::NAN,
                    output_level: f32::INFINITY,
                    ..live()
                };
                ChatVoiceBar::new(state, view(&resting(), &status)).show(ui);
            }
        });
        harness.run_steps(3);
        let ends = harness.query_all_by_label("End voice").count();
        assert!(width < 900.0 || ends == 5, "one for each active state");
    }
}

// RC-CHAT-CONTROLLER-8.5: a file needs the text chat, voice or not.
#[test]
fn a_message_with_files_is_the_text_chats() {
    let mut talk = Talk::live(renewing());
    let file = ChatFile::new("map.png");
    let attachment = file.attachment("map");
    talk.controller.send(
        ChatOutgoingMessage {
            attachments: vec![attachment],
            ..typed("What is this?")
        },
        ChatSendOptions::default(),
    );
    assert_eq!(talk.calls.borrow().len(), 1);
    assert_eq!(talk.asked().len(), 1);
}

// RC-CHAT-CONTROLLER-8.5: a session that ended since the last poll takes no typed text, and what
// was said before the text stands before it.
#[test]
fn typed_text_sees_what_the_session_reported_last() {
    let mut talk = Talk::live(renewing());
    let context = talk.context();
    context.emit(user("u1", "Hello"));
    context.emit(ChatVoiceEvent::State(ChatVoiceState::Disconnected));
    talk.send("Is it far?");
    assert_eq!(talk.calls.borrow().len(), 1, "the text chat answers");
    assert_eq!(talk.asked().len(), 1, "no session is there to take it");
    assert_eq!(talk.said()[..2], ["me: Hello", "me: Is it far?"]);

    let mut talk = Talk::live(resting());
    talk.context().emit(user("u1", "Hello"));
    talk.controller
        .send_now(typed("Is it far?"), ChatSendOptions::default());
    assert_eq!(talk.said()[..2], ["me: Hello", "me: Is it far?"]);
}

// RC-CHAT-CONTROLLER-7.4, RC-CHAT-CONTROLLER-7.6: what went wrong is still there to read once the
// session is over, and an older problem goes when the reader ends voice.
#[test]
fn an_error_outlives_its_session() {
    let error = |talk: &Talk| talk.controller.voice_status().error.clone();
    let over = || ChatVoiceEvent::State(ChatVoiceState::Off);
    let mut talk = Talk::live(resting());
    talk.report([failed("The quota is used up", false), over()]);
    assert_eq!(talk.state(), ChatVoiceState::Off);
    assert_eq!(error(&talk).as_deref(), Some("The quota is used up"));

    let mut talk = Talk::live(resting());
    talk.report([failed("Say that again?", false)]);
    talk.controller.end_voice();
    assert_eq!(error(&talk), None);
    talk.report([failed("The last words are missing", false), over()]);
    assert_eq!(error(&talk).as_deref(), Some("The last words are missing"));
}

// RC-CHAT-VOICE-3.3: a control that has the focus keeps it while others come and go around it, and
// one that goes hands it to the last of those that stay.
#[test]
fn the_bar_keeps_the_focus() {
    for width in [300.0, 700.0] {
        let mut harness = window_of(vec2(width, 300.0), live(), |ui, status| {
            ChatVoiceBar::new("bar", view(&resting(), status)).show(ui);
        });
        harness.run_steps(3);
        harness.focus(Role::Button, "Voice options").run_steps(3);
        *harness.state_mut() = ChatVoiceStatus {
            state: ChatVoiceState::Reconnecting,
            error: Some("The line is bad".to_owned()),
            progress: vec![ChatVoiceProgress {
                task: "tests".to_owned(),
                text: "Running".to_owned(),
            }],
            ..live()
        };
        harness.run_steps(3);
        assert!(harness.has_focus(Role::Button, "Voice options"), "{width}");
        harness.focus(Role::Button, "End voice").run_steps(3);
        *harness.state_mut() = live();
        harness.run_steps(3);
        assert!(harness.has_focus(Role::Button, "End voice"), "{width}");
        *harness.state_mut() = ChatVoiceStatus {
            state: ChatVoiceState::Failed,
            ..ChatVoiceStatus::default()
        };
        harness.run_steps(4);
        assert!(harness.has_focus(Role::Button, "Dismiss voice error"));
        // Escape still lets go of it.
        harness.press(Key::Escape).run_steps(4);
        assert!(!harness.has_focus(Role::Button, "Dismiss voice error"));
    }
}

// RC-CHAT-VOICE-3.3, RC-CHAT-VOICE-3.7: losing the last option removes the menu button too.
#[test]
fn a_voice_menu_that_disappears_hands_focus_to_end() {
    let mut harness = window_of(vec2(700.0, 300.0), resting(), |ui, setup| {
        ChatVoiceBar::new("bar", view(setup, &live())).show(ui);
    });
    harness.run_steps(3);
    harness.focus(Role::Button, "Voice options").run_steps(3);
    assert!(harness.has_focus(Role::Button, "Voice options"));
    *harness.state_mut() = ChatVoiceSetup::default();
    harness.run_steps(4);
    assert!(!harness.shows(Role::Button, "Voice options"));
    assert!(harness.has_focus(Role::Button, "End voice"));
}

// RC-CHAT-VOICE-3.2: the start button keeps the focus although the options leave its side and the
// bar comes and goes above it.
#[test]
fn starting_by_keyboard_keeps_the_focus() {
    let mut harness = chat(Talk::new(resting()), 720.0);
    harness.focus(Role::Button, "Start voice").run_steps(3);
    harness.press(Key::Enter).run_steps(4);
    assert_eq!(harness.state().state(), ChatVoiceState::Connecting);
    assert!(harness.has_focus(Role::Button, "Start voice"));
    told(&mut harness, [ChatVoiceEvent::State(ChatVoiceState::Off)]);
    assert!(!harness.shows(Role::Button, "End voice"));
    assert!(harness.has_focus(Role::Button, "Start voice"));
}

// RC-CHAT-VOICE-3.3: the controls wrap where not even a row of their own holds them, and the
// words stand under the meters.
#[test]
fn a_tiny_bar_wraps_its_controls() {
    let status = ChatVoiceStatus {
        state: ChatVoiceState::Reconnecting,
        error: Some("The line is bad".to_owned()),
        ..live()
    };
    let harness = bar(resting(), status, 180.0);
    for name in ["Mute microphone", "Dismiss voice error", "End voice"] {
        let control = harness.rect_of(Role::Button, name);
        assert!(control.right() <= 180.0, "{name} is inside: {control}");
    }
    let meter = harness.rect_of(Role::Image, "Your voice");
    let words = harness.rect_of(Role::Label, "Reconnecting voice\u{2026}");
    assert!(words.top() >= meter.bottom() && words.left() < meter.right());
}

// RC-CHAT-VOICE-3.8: a disabled chat still lets the reader end voice.
#[test]
fn a_disabled_bar_can_still_end_voice() {
    let mut harness = window_of(vec2(700.0, 300.0), Vec::new(), |ui, asked| {
        let (setup, status) = (resting(), live());
        let bar = ChatVoiceBar::new("bar", view(&setup, &status)).enabled(false);
        asked.extend(bar.show(ui).request);
    });
    harness.run_steps(3);
    assert!(harness.is_disabled(Role::Button, "Mute microphone"));
    harness.click(Role::Button, "End voice").run_steps(3);
    assert_eq!(*harness.state(), [ChatVoiceRequest::End]);
}

/// Everything read out while `steps` frames go by.
fn read_out(harness: &mut Harness<'_, Talk>, steps: usize) -> String {
    let mut heard = String::new();
    for _ in 0..steps {
        harness.run_steps(1);
        for (_, text) in spoken(harness) {
            heard.push_str(&text);
            heard.push('\n');
        }
    }
    heard
}

// RC-CHAT-VOICE-4.2, RC-CHAT-VOICE-4.3: what the reader just heard is not read out over the next
// words, a turn being spoken never is, and with the speaker muted its message is.
#[test]
fn heard_speech_is_not_read_out() {
    let mut harness = chat(Talk::live(resting()), 720.0);
    harness.state_mut().report([user("u1", "Which way?")]);
    let _ = read_out(&mut harness, 90);
    let half = piece("a1", ChatVoiceRole::Assistant, "Half a word");
    harness.state_mut().report([half]);
    assert!(!read_out(&mut harness, 90).contains("Half"));
    harness.state_mut().report([assistant("a1", "Northward.")]);
    assert!(!read_out(&mut harness, 90).contains("Northward"));
    harness.state_mut().report([
        ChatVoiceEvent::SpeakerMuted(true),
        assistant("a2", "Then east."),
    ]);
    assert!(read_out(&mut harness, 90).contains("Then east."));
}

// RC-CHAT-VOICE-4.3, RC-CHAT-CONTROLLER-8.2: a transcript that comes after its answer is no older
// message that loaded.
#[test]
fn a_late_transcript_is_no_older_history() {
    let mut harness = chat(Talk::live(resting()), 720.0);
    harness.state_mut().report([
        piece("u1", ChatVoiceRole::User, "Which"),
        assistant("a1", "Northward."),
    ]);
    let _ = read_out(&mut harness, 90);
    harness.state_mut().report([user("u1", "Which way?")]);
    let heard = read_out(&mut harness, 90);
    assert_eq!(harness.state().said()[0], "me: Which way?");
    assert!(!heard.contains("older"), "{heard}");
}

// RC-CHAT-VOICE-4.3: a spoken message joins at the end of the view, where a sent one goes to its
// top.
#[test]
fn a_spoken_message_does_not_take_the_view() {
    let mut talk = Talk::live(resting());
    let turns: Vec<_> = (0..30)
        .map(|turn| assistant(&format!("a{turn}"), &format!("Sentence {turn}")))
        .collect();
    talk.report(turns);
    let mut harness = chat(talk, 720.0);
    harness.run_steps(60);
    harness.state_mut().report([user("u1", "Which way?")]);
    harness.run_steps(60);
    let said = harness.rect_of_label("Which way?");
    assert!(said.top() > 200.0, "it stands at the end: {said}");
    harness.state_mut().send("And back?");
    harness.run_steps(60);
    let sent = harness.rect_of_label("And back?");
    assert!(sent.top() < 200.0, "it goes to the top: {sent}");
}

// RC-CHAT-CONTROLLER-8.4: a request taken back does not run when it is handed on again.
#[test]
fn a_cancelled_request_stays_cancelled() {
    let mut talk = Talk::live(resting());
    talk.report([user("u1", "Plan it"), user("u2", "And hurry")]);
    talk.send_spoken("u1");
    talk.send_spoken("u2");
    assert!(talk.controller.cancel_spoken("u2"));
    assert!(!talk.send_spoken("u2"));
    talk.reply(0, [ChatStreamEvent::Finish]);
    assert_eq!(talk.calls.borrow().len(), 1);
}

// RC-CHAT-VOICE-4.1: the composer keeps its voice controls inside a narrow chat.
#[test]
fn a_narrow_chat_holds_the_voice_controls() {
    for talk in [Talk::new(resting()), Talk::live(resting())] {
        let harness = chat(talk, 280.0);
        for button in harness.query_all_by_role(Role::Button) {
            let (rect, name) = (button.rect(), button.accesskit_node().label());
            assert!(
                rect.left() >= 0.0 && rect.right() <= 280.0,
                "{name:?}: {rect}"
            );
        }
    }
}

// RC-CHAT-PARTS-2.1, RC-CHAT-VOICE-4.3: the bubble of a wrapped spoken message settles: its lines
// do not break again once it closed around them.
#[test]
fn a_wrapped_bubble_settles() {
    let words = "The coastal path starts at the harbour and follows the cliffs to the second cove, \
                 where a boat goes back in the evening";
    for width in [333.0, 401.0, 577.0] {
        let mut talk = Talk::live(resting());
        talk.report([user("u1", words)]);
        let mut harness = chat(talk, width);
        let first = harness.rect_of_label(words);
        harness.run_steps(5);
        assert_eq!(harness.rect_of_label(words), first);
        assert!(first.width() > width * 0.5, "{first}");
    }
}

// RC-CHAT-CONTROLLER-7.6: a host that tells the same state again leaves the error up.
#[test]
fn the_same_state_told_again_keeps_the_error() {
    let mut talk = Talk::live(resting());
    talk.report([failed("Say that again?", false)]);
    talk.report([ChatVoiceEvent::State(ChatVoiceState::Live)]);
    let error = |talk: &Talk| talk.controller.voice_status().error.clone();
    assert_eq!(error(&talk).as_deref(), Some("Say that again?"));
    talk.report([ChatVoiceEvent::State(ChatVoiceState::Standby)]);
    assert_eq!(error(&talk), None);

    // The same rules apply when all three events arrive between polls.
    let live = ChatVoiceEvent::State(ChatVoiceState::Live);
    talk.report([live.clone(), failed("Speak", false), live.clone()]);
    assert_eq!(error(&talk).as_deref(), Some("Speak"));
    talk.report([
        failed("Again", false),
        ChatVoiceEvent::State(ChatVoiceState::Standby),
        live,
    ]);
    assert_eq!(error(&talk), None);
}

// RC-CHAT-CONTROLLER-8.2: a turn an earlier session left unsaid holds no place, so a later
// session that uses its id again puts it after everything before.
#[test]
fn a_later_session_may_use_the_id_of_an_unsaid_turn() {
    let mut talk = Talk::live(resting());
    talk.report([piece("t1", ChatVoiceRole::User, "Half")]);
    talk.report([user("t0", "First")]);
    assert!(talk.controller.end_voice());
    talk.report([ChatVoiceEvent::State(ChatVoiceState::Off)]);
    talk.send("Typed");
    talk.reply(
        0,
        [
            ChatStreamEvent::TextDelta("Done".to_owned()),
            ChatStreamEvent::Finish,
        ],
    );
    assert!(talk.controller.start_voice());
    talk.report([ChatVoiceEvent::State(ChatVoiceState::Live)]);
    // The abandoned turn left a gap in the turn numbers. Even when its id is
    // reused, a late transcript still belongs before its own answer.
    talk.report([piece("t1", ChatVoiceRole::User, "Second")]);
    talk.report([assistant("a1", "Answer")]);
    talk.report([user("t1", "Second session")]);
    assert_eq!(
        talk.said(),
        [
            "me: First",
            "me: Typed",
            "bot: Done",
            "me: Second session",
            "bot: Answer"
        ]
    );
}
