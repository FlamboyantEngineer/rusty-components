//! Spoken turns in the one conversation: they become messages in the order they began, and a
//! spoken request runs the host's send function without being added again
//! (RC-CHAT-CONTROLLER-8).

use super::reply::{create_outgoing_message, is_awaiting_reader};
use super::voice::TurnState;
use super::{ChatController, ChatSendOptions};
use crate::{
    ChatMessageData, ChatPart, ChatQueuedMessage, ChatSpokenTurn, ChatTextFormat, ChatTextPart,
    ChatVoiceCommand, ChatVoiceRole,
};

impl ChatController {
    /// Makes a turn a message of the conversation, once: where it began among the turns, whatever
    /// else came in between, so a slow transcription does not follow its own answer. Nothing else
    /// of the conversation changes, and nothing in it is answered by it.
    pub(super) fn settle_turn(
        &mut self,
        turn: String,
        role: ChatVoiceRole,
        text: String,
        interrupted: bool,
    ) {
        self.voice.turns.retain(|known| known.id != turn);
        if self.turn_id_taken(&turn) {
            return;
        }
        let place = self.voice.place(&turn);
        if place.state != TurnState::Speaking {
            return;
        }
        if text.trim().is_empty() {
            place.state = TurnState::Blank;
            return;
        }
        place.state = TurnState::Finished;
        let place = place.place;
        let author = match role {
            ChatVoiceRole::User => &self.current_user,
            ChatVoiceRole::Assistant => &self.assistant,
        };
        let created_at = self.now().to_string();
        // What was said is no markup.
        let said = ChatPart::Text(ChatTextPart {
            text: text.clone(),
            format: Some(ChatTextFormat::Plain),
            ..ChatTextPart::default()
        });
        let mut message =
            ChatMessageData::new(turn.clone(), Some(author), created_at.clone(), vec![said]);
        message.spoken = true;
        let places = &self.voice.places;
        // The newest turn can simply be appended. Only late transcripts need to find a
        // later turn among the conversation's messages.
        let at = if place + 1 == self.voice.next_place {
            None
        } else {
            self.messages.iter().position(|message| {
                places
                    .get(&message.id)
                    .is_some_and(|known| known.place > place)
            })
        };
        if let Some(at) = at {
            self.messages.insert(at, message);
            if role == ChatVoiceRole::User {
                self.refresh_history();
            }
        } else {
            if role == ChatVoiceRole::User {
                self.history.extend(crate::chat::read_prompt(&message));
            }
            self.messages.push(message);
        }
        self.voice.spoken.push(ChatSpokenTurn {
            id: turn,
            session: self.voice.serial,
            role,
            text,
            interrupted,
            created_at,
        });
    }

    /// Takes the spoken turns that became messages since the last call, for the host to store
    /// with the conversation (RC-CHAT-CONTROLLER-8.3). Take them before
    /// [`ChatController::reset_conversation`], which forgets the rest.
    pub fn take_spoken_turns(&mut self) -> Vec<ChatSpokenTurn> {
        self.drain_voice();
        std::mem::take(&mut self.voice.spoken)
    }

    /// Runs the send function for a message of the reader's that is already in the conversation:
    /// a spoken turn, or typed text a voice session took ([`ChatVoiceCommand::SendText`]). The
    /// message is not added again, and each runs once (RC-CHAT-CONTROLLER-8.4).
    ///
    /// The reply follows the message, and the send function gets the conversation up to it. While
    /// a reply runs, the message steers it as [`ChatController::send_now`] does; when the reply
    /// takes no steers, or waits for the reader, the message waits its turn ahead of the queue.
    /// Unlike a typed message it dismisses no approval and no question. The composer's files stay
    /// where they are.
    ///
    /// Says whether the message runs or waits: `false` for one that is unknown, deleted, not the
    /// reader's, blank (unless `options.allows_empty`), taken back or has run.
    pub fn send_spoken(&mut self, id: &str, options: ChatSendOptions) -> bool {
        let Ok(sent) = self.try_send_spoken(id, options, |_| Ok::<_, std::convert::Infallible>(()));
        sent
    }

    /// Like [`Self::send_spoken`], with a chance to prepare the message before it goes into a
    /// running reply whose host takes steers, as [`ChatController::try_send_now`] has.
    ///
    /// # Errors
    /// Returns the error from `prepare`; the message then waits until the reply ends.
    pub fn try_send_spoken<E>(
        &mut self,
        id: &str,
        options: ChatSendOptions,
        prepare: impl FnOnce(&ChatMessageData) -> Result<(), E>,
    ) -> Result<bool, E> {
        self.drain_voice();
        self.drain();
        if self.voice.ran.contains(id) {
            return Ok(false);
        }
        let Some(at) = self.spoken_position(id, options) else {
            return Ok(false);
        };
        self.voice.ran.insert(id.to_owned());
        if self.delivers_steers()
            && let Some(message) = self.messages.get(at)
        {
            if let Err(error) = prepare(message) {
                self.voice.waiting.push_back((id.to_owned(), options));
                return Err(error);
            }
            self.steer_spoken(at);
            return Ok(true);
        }
        self.voice.waiting.push_back((id.to_owned(), options));
        if self.run.is_none() && !self.waits_for_reader() {
            self.start_spoken();
        }
        Ok(true)
    }

    /// The messages [`ChatController::send_spoken`] has yet to run, in order: they wait for the
    /// running reply to end or for the reader.
    pub fn waiting_spoken(&self) -> impl Iterator<Item = &str> {
        self.voice.waiting.iter().map(|(id, _)| id.as_str())
    }

    /// Lets a message that waits not run after all, as when the reader takes the request back. It
    /// stays in the conversation. Says whether it was waiting.
    pub fn cancel_spoken(&mut self, id: &str) -> bool {
        let before = self.voice.waiting.len();
        self.voice.waiting.retain(|(waiting, _)| waiting != id);
        self.voice.waiting.len() < before
    }

    /// Whether the message is the reader's, came through voice and has no reply of its own yet:
    /// one restored with its reply right after it ran before.
    fn spoken_position(&self, id: &str, options: ChatSendOptions) -> Option<usize> {
        let at = self.index_of(id)?;
        let (message, rest) = self.messages.get(at..)?.split_first()?;
        let answered = rest.first().is_some_and(|next| {
            !next.spoken && next.author_id.as_deref() == Some(self.assistant.as_str())
        });
        let through_voice = message.spoken
            || self
                .voice
                .places
                .get(id)
                .is_some_and(|place| place.state == TurnState::Typed);
        let has_text = || {
            message
                .parts
                .iter()
                .any(|part| matches!(part, ChatPart::Text(part) if !part.text.trim().is_empty()))
        };
        (through_voice
            && !answered
            && !message.deleted
            && message.author_id.as_deref() == Some(self.current_user.as_str())
            && (options.allows_empty || has_text()))
        .then_some(at)
    }

    /// Whether a reply that does not run waits for the reader's decision or answers.
    fn waits_for_reader(&self) -> bool {
        let waits = |message: &ChatMessageData| message.parts.iter().any(is_awaiting_reader);
        self.run.is_none()
            && (self.current_reply().is_some_and(waits)
                || self
                    .continuations
                    .keys()
                    .iter()
                    .any(|id| self.message(id).is_some_and(waits)))
    }

    /// Puts a new, empty reply right after the message at `at`.
    fn reply_after(&mut self, at: usize) -> String {
        let reply = self.create_reply();
        let id = reply.id.clone();
        self.messages
            .insert((at + 1).min(self.messages.len()), reply);
        id
    }

    /// Runs the first message that waits and is still there. Says whether one runs now.
    pub(super) fn start_spoken(&mut self) -> bool {
        while let Some((id, options)) = self.voice.waiting.pop_front() {
            // The host may have edited the message while it waited.
            if let Some(at) = self.spoken_position(&id, options) {
                let reply = self.reply_after(at);
                self.start_run(reply, at + 1, None);
                return true;
            }
        }
        false
    }

    /// Steers the running reply with a message already in the conversation: as
    /// [`ChatController::insert_steer`], without adding it.
    fn steer_spoken(&mut self, at: usize) {
        let Some(run) = &self.run else {
            return;
        };
        let running = self.index_of(&run.reply_id);
        if let Some(message) = self.messages.get_mut(at) {
            message.steer = true;
        }
        let reply = self.reply_after(running.map_or(at, |running| running.max(at)));
        self.deliver_steer(at, reply);
    }

    /// Whether a typed message goes to the voice session rather than to the send function
    /// (RC-CHAT-CONTROLLER-8.5): plain text, while the session can be talked to and its provider
    /// takes text, and nothing of the text chat runs or waits.
    pub(super) fn voice_takes(&self, message: &ChatQueuedMessage) -> bool {
        self.voice_state().is_talking()
            && self.voice_setup().capabilities.text_steering.is_available()
            && !message.text.trim().is_empty()
            && message.attachments.is_empty()
            && message.tokens.is_empty()
            && message.reply_to.is_none()
            && self.run.is_none()
            && self.queue.is_empty()
            && self.voice.waiting.is_empty()
            && !self.waits_for_reader()
    }

    /// Adds the typed message to the conversation and hands its text to the voice session.
    pub(super) fn send_voice_text(&mut self, outgoing: ChatQueuedMessage) {
        let (message_id, text) = (outgoing.id.clone(), outgoing.text.clone());
        let message = create_outgoing_message(outgoing, &self.current_user, self.now().to_string());
        self.voice.place(&message_id).state = TurnState::Typed;
        self.history.extend(crate::chat::read_prompt(&message));
        self.messages.push(message);
        self.command_voice(ChatVoiceCommand::SendText { message_id, text });
    }
}
