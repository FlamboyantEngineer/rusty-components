# Chat voice

Feature `conversation`. Live voice beside a text chat: the state of a session as plain data, and
the controls that show it. The widgets and the controller
([RC-CHAT-CONTROLLER-7 and 8](CHAT-CONTROLLER.md)) hold no microphone, no connection, no key and no
model. The host owns those, does what a command says and reports what happens. No provider is named
anywhere, and what one can do is told by capabilities.

Not in ui-components.

## RC-CHAT-VOICE-1 Session

- **1.1** `ChatVoiceState` is `Off`, `Connecting`, `Live`, `Standby`, `Reconnecting`, `Ending`,
  `Disconnected` or `Failed`. `is_active` holds from `Connecting` to `Ending`, and `is_talking` for
  `Live` and `Standby`. Speaking is no state: `user_speaking` and `assistant_speaking` can both be
  true. Neither are the microphone and the assistant's work, which have their own fields.
- **1.2** `ChatVoiceMicrophone` is `Off`, `Requesting`, `Capturing`, `Muted`, `Denied` or `Missing`,
  and changes only when the host reports it, never when the reader presses mute.
- **1.3** `ChatVoiceCapabilities` tells for each thing a session might do whether it is `Hidden`
  (the default), `Disabled` with the reason, or `Available`. A hidden one shows no control. A
  disabled one shows a disabled control that says why.
- **1.4** `ChatVoiceSetup` lists the providers, models, voices, microphones and speakers with the
  chosen one of each, the reason voice cannot start (`unavailable`) and a privacy note. An option
  can be disabled with a reason. `ChatVoiceChoices::current` is the option `selected` names, and
  none when it names none of them.
- **1.5** `ChatVoiceMetrics` holds the session's totals as far as the provider tells them. Unknown
  figures are none, not zero. A cost is the host's estimate.
- **1.6** `ChatVoiceStatus` holds everything the controls show, so they work without a controller.
  A `ChatVoiceView` borrows the setup, the status and the turns being spoken.

## RC-CHAT-VOICE-2 Commands and events

- **2.1** `ChatVoiceCommand` is what the host is to do. Each comes with the context of its session.
- **2.2** `ChatVoiceEvent` is what the host reports. A turn goes on by pieces (`TurnDelta`) or as a
  whole that may still change (`TurnText`), and ends once with `TurnFinal`, or with `TurnDropped`
  when nothing was said.

## RC-CHAT-VOICE-3 Controls

- **3.1** Each control takes a `ChatVoiceView` and returns a `ChatVoiceRequest`; it changes nothing
  itself.
- **3.2** `ChatVoiceStart` draws "Start voice" with the microphone's glyph, after the options menu
  while no session runs. While a session runs it stays, pressed and disabled, so the focus and the
  row keep their place. While voice is unavailable it is disabled and its tooltip and description
  give the reason. `ComposerControls::voice` places it in a composer.
- **3.3** `ChatVoiceBar` draws nothing while voice is off without an error. Otherwise it shows, from
  the start: a meter for each side, the state in words, then the error, the latest work with how
  many more there are, and what is shared and used. Its controls are mute microphone, mute speaker,
  Interrupt speech, Reconnect now while reconnecting, the options, Dismiss voice error with an
  error, and End voice. After a disconnection or a failure they are Start voice again and Dismiss.
  In less than 440 px the controls take a row of their own, which wraps where it is still too
  narrow, and the words wrap, under the meters in less than 200 px. A control keeps the focus while
  others come and go. One that goes, including a menu left without any options, hands it to the
  last visible control. The microphone's glyph is struck
  through unless it captures. A microphone that was refused or is missing is said in the danger
  color.
- **3.4** Only known usage shows: the times and the estimate on the bar, and every figure in the
  menu. A cost is called an estimate.
- **3.5** `ChatVoiceMeter` draws a level from 0 to 1, or at rest and steady (0.6) when only the
  activity is known, as ui-components does. A bad number is silence, whoever speaks. Under
  reduced motion it does not pulse by itself. Assistive technology can read each meter's
  description, "Speaking" or "Silent", without reading a level.
- **3.6** A change of the state, the microphone, the speaker, sharing or the error is announced
  politely, at most once every two seconds. Who speaks, the levels, the work and the usage are not,
  so nothing is read over the voices.
- **3.7** `ChatVoiceMenu` has a submenu for each list with an option in it: provider, model, voice,
  microphone and speaker. The first three say that a running session starts over. Below are the
  camera, the screen, the settings, the usage and the privacy note. Without any of these it draws
  nothing. Choosing the current option reports nothing. While a session ends, the camera and the
  screen are disabled as when no session runs, and no list says that it starts over, as the
  controller takes neither then (RC-CHAT-CONTROLLER-7.5).
- **3.8** Interrupt speech is enabled only while the assistant speaks. Its tooltip says that work in
  progress goes on. End voice and Dismiss stay enabled in a disabled chat.

## RC-CHAT-VOICE-4 In a chat

- **4.1** `Chat::voice` with a view shows the start button before the send button and the bar over
  the composer, and reports `ChatResponse::voice`. Without it the chat is as it was. A chat over a
  controller with a voice handler gets it from `ChatController::chat`.
- **4.2** Each turn being spoken shows under the messages, faded, with "Hearing you…" or
  "Speaking…". It is no message: it has no commands, announces nothing and marks nothing unread.
- **4.3** A message with `spoken` shows no label: the chat draws its text in italics
  (`ChatParts::italic`), and assistive technology hears "Spoken" as the message's description
  (UIC-CHAT-VOICE-4.3). A reader's spoken message does not take the view to the top as a sent one
  does. An assistant's spoken message is not announced while the session is on with its speaker
  unmuted, since the reader heard it. A turn whose transcript comes after its answer is not
  announced as older history.
- **4.4** Typed text can go into the session (`text_steering`, `SendText`) under the rule of
  RC-CHAT-CONTROLLER-8.5. Elsewhere it is answered by the text chat.
- **4.5** When the bar goes while the focus is in it, the focus goes to the composer, including when
  the host removes the voice view altogether. Focus that moved elsewhere stays there.

## Using it

The controller never blocks on the host. The handler passes each command to the owner of the audio,
which may live on another thread, with the context to report through.

```rust
use rusty_components::{
    ChatController, ChatVoiceCapabilities, ChatVoiceCommand, ChatVoiceContext, ChatVoiceSetup,
    ChatVoiceSupport,
};

let (commands, audio) = std::sync::mpsc::channel::<(ChatVoiceCommand, ChatVoiceContext)>();
let mut controller = ChatController::new("me", "assistant", send).voice(move |command, context| {
    // The receiver goes only when the host closes.
    let _ = commands.send((command, context));
});
controller.set_voice_setup(ChatVoiceSetup {
    capabilities: ChatVoiceCapabilities {
        microphone_mute: ChatVoiceSupport::Available,
        interruption: ChatVoiceSupport::Available,
        ..ChatVoiceCapabilities::default()
    },
    ..ChatVoiceSetup::default()
});
```

The audio owner answers a `Start` with events, and keeps a clone of the context while the session
lives:

```rust
context.emit(ChatVoiceEvent::Microphone(ChatVoiceMicrophone::Capturing));
context.emit(ChatVoiceEvent::State(ChatVoiceState::Live));
context.emit(ChatVoiceEvent::TurnDelta { turn: id.clone(), role: ChatVoiceRole::User, text });
context.emit(ChatVoiceEvent::TurnFinal { turn: id, role: ChatVoiceRole::User, text, interrupted: false });
```

A turn's id becomes its message's id, so it is unique in the conversation: a final turn whose id a
message already has changes nothing. A host whose provider counts turns from one in each session
puts `context.session()` in the id, as the lab does.

Each frame stays as it was. Two calls are new: one for the spoken turns to store, and one when the
voice model hands on a request.

```rust
controller.poll(ui.ctx());
let response = controller.chat("chat", &people).show(ui);
controller.apply(&response);
for turn in controller.take_spoken_turns() {
    store(turn);
}
if let Some(turn) = handed_on {
    controller.send_spoken(&turn, ChatSendOptions::default());
}
```

`send_spoken` starts the same reply a typed message would, with its tool calls, approvals and
questions. When it finishes, the host tells the session its result over its own connection. The lab
"Chat voice" does all of this with two invented providers.
