//! A host for the chat lab's conversations between people, as ui-components' `usePeopleHost`:
//! it owns the messages, walks a sent message through its delivery, shows the other person
//! typing and has them answer, stores edits after a moment and loads older history.

use egui::Ui;
use rusty_components::{
    ChatDelivery, ChatFilesPart, ChatMessageData, ChatOutgoingMessage, ChatPart, ChatResponse,
    ChatTextPart, Submission,
};

use super::{LAB_NOW_TEXT, READER};

/// Something the host does once its moment comes.
#[derive(Debug)]
enum Timer {
    Delivery(String, ChatDelivery),
    Typing(Option<String>),
    Answer(String),
    Edit(String, ChatOutgoingMessage),
    Older,
}

/// The conversation and everything a chat between people needs from its host.
#[derive(Debug, Default)]
pub(crate) struct PeopleHost {
    pub(crate) messages: Vec<ChatMessageData>,
    /// Who is typing now.
    pub(crate) typing: Vec<String>,
    replier: Option<(String, Vec<&'static str>)>,
    replies: usize,
    sent: usize,
    timers: Vec<(f64, Timer)>,
    /// Older pages, newest first, each loading after a moment.
    older: Vec<Vec<ChatMessageData>>,
    loading_older: bool,
    /// What the host received, newest last.
    pub(crate) log: Vec<String>,
}

impl PeopleHost {
    /// A host of `messages`; `replier` answers each message the reader sends, in turn.
    pub(crate) fn new(
        messages: Vec<ChatMessageData>,
        replier: Option<(&str, &[&'static str])>,
    ) -> Self {
        Self {
            messages,
            replier: replier.map(|(id, replies)| (id.to_owned(), replies.to_vec())),
            ..Self::default()
        }
    }

    /// Older pages of history, newest page first, that load near the top.
    pub(crate) fn with_older(mut self, pages: Vec<Vec<ChatMessageData>>) -> Self {
        self.older = pages;
        self
    }

    /// Whether older messages can load, and whether they are loading.
    pub(crate) fn older(&self) -> (bool, bool) {
        (!self.older.is_empty(), self.loading_older)
    }

    /// Where the last save stands: pending while an edit is stored.
    pub(crate) fn submission(&self) -> Submission {
        if self
            .timers
            .iter()
            .any(|(_, timer)| matches!(timer, Timer::Edit(..)))
        {
            Submission::Pending
        } else {
            Submission::Idle
        }
    }

    /// Notes a line in the host's log, keeping the last six.
    pub(crate) fn record(&mut self, line: impl Into<String>) {
        self.log.push(line.into());
        if self.log.len() > 6 {
            self.log.remove(0);
        }
    }

    /// Runs what is due and keeps frames coming while anything waits.
    pub(crate) fn tick(&mut self, ui: &Ui) {
        let now = ui.input(|input| input.time);
        let (due, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.timers)
            .into_iter()
            .partition(|(at, _)| *at <= now);
        self.timers = later;
        for (_, timer) in due {
            self.run(timer, now);
        }
        if !self.timers.is_empty() {
            ui.ctx().request_repaint();
        }
    }

    fn later(&mut self, at: f64, timer: Timer) {
        self.timers.push((at, timer));
    }

    fn update(&mut self, id: &str, change: impl FnOnce(&mut ChatMessageData)) {
        if let Some(message) = self.messages.iter_mut().find(|m| m.id == id) {
            change(message);
        }
    }

    fn run(&mut self, timer: Timer, now: f64) {
        match timer {
            Timer::Delivery(id, delivery) => self.update(&id, |m| m.delivery = Some(delivery)),
            Timer::Typing(who) => self.typing = who.into_iter().collect(),
            Timer::Answer(replied) => {
                self.typing.clear();
                self.update(&replied, |m| m.delivery = Some(ChatDelivery::Read));
                if let Some((id, replies)) = &self.replier
                    && let Some(&text) = replies.iter().cycle().nth(self.replies)
                {
                    self.replies += 1;
                    let reply = ChatMessageData::new(
                        format!("reply-{}", self.replies),
                        Some(id),
                        lab_time(now),
                        vec![ChatPart::text(text)],
                    );
                    self.messages.push(reply);
                }
            }
            Timer::Edit(id, message) => self.update(&id, |m| {
                m.edited = true;
                for part in &mut m.parts {
                    if let ChatPart::Text(text) = part {
                        text.text.clone_from(&message.text);
                        text.tokens.clone_from(&message.tokens);
                    }
                }
            }),
            Timer::Older => {
                if !self.older.is_empty() {
                    let mut page = self.older.remove(0);
                    page.append(&mut self.messages);
                    self.messages = page;
                }
                self.loading_older = false;
            }
        }
    }

    /// Sends the reader's message: it walks through its delivery while the replier answers.
    pub(crate) fn send(&mut self, outgoing: &ChatOutgoingMessage, now: f64) {
        self.sent += 1;
        let mut parts = Vec::new();
        if !outgoing.attachments.is_empty() {
            parts.push(ChatPart::Files(ChatFilesPart {
                id: None,
                attachments: outgoing.attachments.clone(),
            }));
        }
        if !outgoing.text.is_empty() {
            parts.push(ChatPart::Text(ChatTextPart {
                text: outgoing.text.clone(),
                tokens: outgoing.tokens.clone(),
                ..ChatTextPart::default()
            }));
        }
        let mut message = ChatMessageData::new(
            format!("sent-{}", self.sent),
            Some(READER),
            lab_time(now),
            parts,
        );
        message.reply_to.clone_from(&outgoing.reply_to);
        message.delivery = Some(ChatDelivery::Sending);
        let id = message.id.clone();
        self.messages.push(message);
        self.deliver(id, now);
    }

    fn deliver(&mut self, id: String, now: f64) {
        self.later(now + 0.5, Timer::Delivery(id.clone(), ChatDelivery::Sent));
        self.later(
            now + 1.1,
            Timer::Delivery(id.clone(), ChatDelivery::Delivered),
        );
        if let Some((replier, _)) = &self.replier {
            let replier = replier.clone();
            self.later(now + 1.4, Timer::Typing(Some(replier)));
            self.later(now + 2.8, Timer::Answer(id));
        }
    }

    /// Applies what the reader did in the chat: sends, Retry, edits (stored after 800 ms),
    /// reactions, deletions and loading older messages.
    pub(crate) fn apply(&mut self, out: &ChatResponse, ui: &Ui) {
        let now = ui.input(|input| input.time);
        if let Some(message) = &out.sent {
            self.send(message, now);
        }
        if let Some(id) = &out.retried {
            self.update(id, |m| m.delivery = Some(ChatDelivery::Sending));
            self.deliver(id.clone(), now);
        }
        if let Some((id, message)) = &out.edited {
            self.later(now + 0.8, Timer::Edit(id.clone(), message.clone()));
        }
        if let Some((id, change)) = &out.reacted {
            rusty_components::set_message_reaction(&mut self.messages, id, change);
        }
        if let Some(id) = &out.deleted {
            self.update(id, |m| m.deleted = true);
        }
        if let Some(id) = &out.copied {
            self.record(format!("copied {id}"));
        }
        if out.load_older && !self.loading_older && !self.older.is_empty() {
            self.loading_older = true;
            self.later(now + 0.7, Timer::Older);
        }
    }
}

/// When a message sent in a live demo is written: the lab's fixed "now".
pub(crate) fn lab_time(_seconds: f64) -> String {
    LAB_NOW_TEXT.to_owned()
}
