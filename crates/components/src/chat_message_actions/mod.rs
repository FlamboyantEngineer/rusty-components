//! Chat message actions: a message's commands (Copy, the ratings, Reply, React, Edit, Delete) as
//! an action bar and a context menu sharing one state, with the overlays they open: the feedback
//! details, the emoji to react with and the delete confirmation
//! (`specs/CHAT-MESSAGE-ACTIONS.md`).

mod menu;
mod overlays;

use std::borrow::Cow;

use egui::{
    Context, Id, Rect, Response, Ui,
    accesskit::{HasPopup, Live, Role},
    vec2,
};
use rusty_theme::{Size, Theme};

use crate::common::access::accesskit_node;
use crate::common::memory;
use crate::{
    Button, Glyph, Submission, Variant,
    common::{live_region, rove, row_scope, setters},
    strings,
};

/// How long Copy shows its outcome (`useClipboard`'s reset).
const COPY_FEEDBACK: f64 = 2.0;

/// A command of a message's menu (`ChatMessageMenuAction`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChatMessageMenuAction {
    /// Copy.
    Copy,
    /// Good response.
    Up,
    /// Bad response.
    Down,
    /// Reply.
    Reply,
    /// Add reaction.
    React,
    /// Edit.
    Edit,
    /// Delete.
    Delete,
}

/// A reply rated good (`Up`) or bad (`Down`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChatFeedbackRating {
    /// Good response (thumbs up).
    Up,
    /// Bad response (thumbs down).
    Down,
}

/// What the reader said about a reply (`ChatFeedback`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatFeedback {
    /// The rating, or `None` when the reader cleared it.
    pub rating: Option<ChatFeedbackRating>,
    /// The reasons the reader picked from the feedback reasons, in their order.
    pub reasons: Vec<String>,
    /// The reader's comment, trimmed; `None` when they wrote none.
    pub comment: Option<String>,
}

/// What the actions did this frame.
#[derive(Debug, Default)]
pub struct ChatMessageActionsResponse {
    /// The toolbar, when this call drew it.
    pub response: Option<Response>,
    /// Copy put the text on the clipboard (`onCopy`).
    pub copied: bool,
    /// A rating, with its reasons and comment, or a cleared rating (`onFeedback`).
    pub feedback: Option<ChatFeedback>,
    /// Reply was chosen (`onReply`).
    pub replied: bool,
    /// The emoji the reader reacted with (`onReact`).
    pub reacted: Option<String>,
    /// Edit was chosen (`onEdit`).
    pub edited: bool,
    /// The reader confirmed Delete (`onDelete`); report the outcome through
    /// [`ChatMessageActions::delete_request`].
    pub deleted: bool,
    /// An overlay is open (`data-open`): keep the bar shown.
    pub open: bool,
}

impl ChatMessageActionsResponse {
    /// Takes in what another call of the same actions reported (the bar and the menu).
    pub fn merge(&mut self, other: Self) {
        self.response = self.response.take().or(other.response);
        self.copied |= other.copied;
        self.feedback = self.feedback.take().or(other.feedback);
        self.replied |= other.replied;
        self.reacted = self.reacted.take().or(other.reacted);
        self.edited |= other.edited;
        self.deleted |= other.deleted;
        self.open |= other.open;
    }
}

/// An overlay a command opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Overlay {
    Feedback,
    React,
    Delete,
}

/// The open overlay, the rectangle it is placed against and the rating it details.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Open {
    pub overlay: Overlay,
    pub anchor: Rect,
    pub rating: Option<ChatFeedbackRating>,
    /// Passes left to move focus into it.
    pub focus_passes: u8,
}

/// What the bar, its menu and their overlays share, kept in egui's memory.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct State {
    /// The rating while uncontrolled.
    pub own_rating: Option<ChatFeedbackRating>,
    pub open: Option<Open>,
    /// When the last copy happened.
    pub copied_at: Option<f64>,
    /// Counts copies, so a repeated outcome reads again.
    pub copies: u32,
    /// Delete was confirmed and waits for the host.
    pub deleting: bool,
    /// The host refused the delete.
    pub delete_failed: bool,
    /// The reasons picked in the feedback details.
    pub chosen: Vec<String>,
    /// The comment in the feedback details.
    pub comment: String,
}

/// A command run from the bar or the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Command {
    Copy,
    Rate(ChatFeedbackRating),
    Reply,
    React,
    Edit,
    Delete,
}

impl Command {
    /// Every command, in the order the bar and the menu offer them.
    const ALL: [Self; 7] = [
        Self::Copy,
        Self::Rate(ChatFeedbackRating::Up),
        Self::Rate(ChatFeedbackRating::Down),
        Self::Reply,
        Self::React,
        Self::Edit,
        Self::Delete,
    ];

    /// Its name for the host's menu icons, its own glyph and its label.
    fn face(self) -> (ChatMessageMenuAction, Glyph, &'static str) {
        use ChatMessageMenuAction as Action;
        match self {
            Self::Copy => (Action::Copy, Glyph::DocumentDuplicate, strings::COPY),
            Self::Rate(ChatFeedbackRating::Up) => {
                (Action::Up, Glyph::HandThumbUp, strings::GOOD_RESPONSE)
            }
            Self::Rate(ChatFeedbackRating::Down) => {
                (Action::Down, Glyph::HandThumbDown, strings::BAD_RESPONSE)
            }
            Self::Reply => (Action::Reply, Glyph::ArrowUturnLeft, strings::REPLY),
            Self::React => (Action::React, Glyph::FaceSmile, strings::ADD_REACTION),
            Self::Edit => (Action::Edit, Glyph::PencilSquare, strings::EDIT),
            Self::Delete => (Action::Delete, Glyph::Trash, strings::DELETE),
        }
    }
}

/// The commands of one message, offered as an action bar ([`ChatMessageActions::show`] or
/// [`ChatMessageActions::bar`]) and a context menu on the message ([`ChatMessageActions::menu`],
/// `ChatMessageActionsMenu`), which share one state (RC-CHAT-MESSAGE-ACTIONS-1). Each command
/// shows only when enabled. Build it once a frame and draw the bar and the menu from it.
#[derive(Clone, Debug)]
#[must_use = "show it with `.show(ui)`, or `.bar(ui)` and `.menu(&message)`"]
pub struct ChatMessageActions<'a> {
    id: Id,
    copy_text: Option<&'a str>,
    ratings: bool,
    feedback: Option<ChatFeedbackRating>,
    controlled: bool,
    feedback_reasons: Option<Cow<'a, [String]>>,
    reply: bool,
    react: bool,
    quick_emoji: Option<Vec<String>>,
    edit: bool,
    delete: bool,
    delete_request: Submission,
    size: Size,
    label: Cow<'a, str>,
    menu_icons: &'a [(ChatMessageMenuAction, Option<Glyph>)],
}

impl<'a> ChatMessageActions<'a> {
    /// The actions of the message keyed by `id_salt`, such as its id. Without commands they
    /// draw nothing. The salt is unique in the whole
    /// application: two at once that share a salt share one state, and `push_id` does not separate
    /// them.
    pub fn new(id_salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        Self {
            id: Id::unique(("chat-message-actions", id_salt)),
            copy_text: None,
            ratings: false,
            feedback: None,
            controlled: false,
            feedback_reasons: None,
            reply: false,
            react: false,
            quick_emoji: None,
            edit: false,
            delete: false,
            delete_request: Submission::Idle,
            size: Size::Sm,
            label: Cow::Borrowed(strings::MESSAGE_ACTIONS),
            menu_icons: &[],
        }
    }

    setters! {
        /// Icons for the menu's commands (`menuIcons`): a glyph replaces the command's own, `None`
        /// removes it (RC-CHAT-MESSAGE-ACTIONS-4.3). The action bar keeps its own icons.
        menu_icons(icons: &'a [(ChatMessageMenuAction, Option<Glyph>)]) = icons;
        /// The text Copy puts on the clipboard; shows Copy (`copyText`).
        copy_text(text: &'a str) = Some(text);
        /// Shows the ratings, reported in [`ChatMessageActionsResponse::feedback`] (`onFeedback`).
        ratings(ratings: bool) = ratings;
    }

    /// The current rating, controlled (`feedback`; `None` for none). Left out, the actions keep
    /// it.
    pub fn feedback(mut self, rating: Option<ChatFeedbackRating>) -> Self {
        self.feedback = rating;
        self.controlled = true;
        self
    }

    /// Reasons the reader may pick after rating (`feedbackReasons`). Given, even empty, choosing
    /// a rating opens the details; without, the rating is reported at once.
    pub fn feedback_reasons<S: Into<String>>(
        mut self,
        reasons: impl IntoIterator<Item = S>,
    ) -> Self {
        self.feedback_reasons = Some(Cow::Owned(reasons.into_iter().map(Into::into).collect()));
        self
    }

    /// The reasons, borrowed: [`Self::feedback_reasons`] without a copy per frame.
    pub(crate) fn feedback_reasons_of(mut self, reasons: &'a [String]) -> Self {
        self.feedback_reasons = Some(Cow::Borrowed(reasons));
        self
    }

    setters! {
        /// Shows Reply (`onReply`).
        reply(reply: bool) = reply;
        /// Shows React (`onReact`).
        react(react: bool) = react;
    }

    /// Emoji offered in a row above the emoji picker React opens, such as [`crate::QUICK_EMOJI`];
    /// none by default.
    pub fn quick_emoji<S: Into<String>>(mut self, emoji: impl IntoIterator<Item = S>) -> Self {
        self.quick_emoji = Some(emoji.into_iter().map(Into::into).collect());
        self
    }

    setters! {
        /// Shows Edit (`onEdit`).
        edit(edit: bool) = edit;
        /// Shows Delete, which asks before it reports (`onDelete`).
        delete(delete: bool) = delete;
        /// How the host handles a confirmed delete: `Pending` keeps the confirmation waiting,
        /// `Failed` keeps it open with an error, and `Idle` closes it (`onDelete`'s promise).
        delete_request(request: Submission) = request;
        /// The bar's button size; `Sm` by default (`Xs` inside a [`crate::ChatMessage`] bar).
        size(size: Size) = size;
        /// Names the bar and the menu; "Message actions" by default.
        label(label: impl Into<Cow<'a, str>>) = label.into();
    }

    /// Whether any command shows.
    pub fn has_commands(&self) -> bool {
        Command::ALL.iter().any(|command| self.offers(*command))
    }

    fn offers(&self, command: Command) -> bool {
        match command {
            Command::Copy => self.copy_text.is_some(),
            Command::Rate(_) => self.ratings,
            Command::Reply => self.reply,
            Command::React => self.react,
            Command::Edit => self.edit,
            Command::Delete => self.delete,
        }
    }

    /// Whether one of its overlays is open (`data-open`), to keep the bar shown
    /// ([`crate::ChatMessage::actions_held`]).
    pub fn is_open(&self, ctx: &Context) -> bool {
        memory::load::<State>(ctx, self.id).is_some_and(|state| state.open.is_some())
    }

    /// Draws the action bar and the overlays it opens (`ChatMessageActions`).
    pub fn show(&self, ui: &mut Ui) -> ChatMessageActionsResponse {
        let mut out = self.bar(ui);
        out.merge(self.overlays(ui.ctx()));
        out
    }

    /// Draws the action bar alone; draw the overlays with [`Self::menu`].
    pub fn bar(&self, ui: &mut Ui) -> ChatMessageActionsResponse {
        let mut out = ChatMessageActionsResponse::default();
        if !self.has_commands() {
            return out;
        }
        let ctx = ui.ctx().clone();
        let mut state = self.state(&ctx);
        let theme = Theme::of(ui);
        let shown = self.shown_rating(&state);
        let now = ui.input(|input| input.time);
        let copied = state.copied_at.is_some_and(|at| now - at < COPY_FEEDBACK);
        if let Some(at) = state.copied_at
            && copied
        {
            ctx.request_repaint_after_secs((COPY_FEEDBACK - (now - at)) as f32);
        }
        let open = state.open.clone();
        let mut run = None;
        let size = self.size;
        let muted = theme.muted();
        let row = (size.control_height(theme.tokens), egui::Align::Center);
        let inner = row_scope(ui, egui::UiBuilder::new(), row, |ui| {
            // `.ui-chat-message-actions { gap: 2px }`
            ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
            let roves = rove::begin(ui, self.id, rove::Rove::default());
            let button = |glyph: Glyph, label: &str| {
                Button::icon(glyph, label)
                    .variant(Variant::Ghost)
                    .size(size)
                    .glyph_color(Some(muted))
            };
            let own = |command: Command| {
                let (_, glyph, label) = command.face();
                button(glyph, label)
            };
            if self.copy_text.is_some() {
                let (_, glyph, label) = Command::Copy.face();
                let (glyph, color) = if copied {
                    (Glyph::Check, theme.tokens.success.color())
                } else {
                    (glyph, muted)
                };
                let response = ui.add(button(glyph, label).glyph_color(Some(color)));
                if response.clicked() {
                    run = Some((Command::Copy, response.rect));
                }
                // The visually hidden status that reads the outcome (RC-CHAT-MESSAGE-ACTIONS-2.1).
                let status = ui.interact(
                    Rect::from_min_size(response.rect.min, egui::Vec2::ZERO),
                    self.id.with("status"),
                    egui::Sense::hover(),
                );
                let text = if copied { strings::COPIED } else { "" };
                let copy_count = state.copies;
                accesskit_node(&ctx, status.id, &mut |node| {
                    // A repeated copy reads again: the text changes by a zero-width space.
                    let mark = if copy_count.is_multiple_of(2) {
                        ""
                    } else {
                        "\u{200B}"
                    };
                    node.set_label(format!("{text}{mark}"));
                });
                live_region(ui, status.id, Role::Status, Live::Polite);
            }
            if self.ratings {
                for rating in [ChatFeedbackRating::Up, ChatFeedbackRating::Down] {
                    let (_, glyph, label) = Command::Rate(rating).face();
                    let selected = shown == Some(rating);
                    let color = if selected { theme.accent() } else { muted };
                    let response = ui.add(
                        button(glyph, label)
                            .glyph_color(Some(color))
                            .selected(selected),
                    );
                    crate::common::access::info_selected(
                        &response,
                        Role::Button,
                        true,
                        selected,
                        label,
                    );
                    if self.feedback_reasons.is_some() {
                        let expanded = open.as_ref().is_some_and(|open| {
                            open.overlay == Overlay::Feedback && open.rating == Some(rating)
                        });
                        popup_node(&ctx, &response, expanded);
                    }
                    if response.clicked() {
                        run = Some((Command::Rate(rating), response.rect));
                    }
                }
            }
            if self.reply && ui.add(own(Command::Reply)).clicked() {
                run = Some((Command::Reply, Rect::NOTHING));
            }
            if self.react {
                let response = ui.add(own(Command::React));
                popup_node(
                    &ctx,
                    &response,
                    open.as_ref().is_some_and(|o| o.overlay == Overlay::React),
                );
                if response.clicked() {
                    run = Some((Command::React, response.rect));
                }
            }
            if self.edit && ui.add(own(Command::Edit)).clicked() {
                run = Some((Command::Edit, Rect::NOTHING));
            }
            if self.delete {
                let response = ui.add(own(Command::Delete));
                popup_node(
                    &ctx,
                    &response,
                    open.as_ref().is_some_and(|o| o.overlay == Overlay::Delete),
                );
                if response.clicked() {
                    run = Some((Command::Delete, response.rect));
                }
            }
            roves.end(ui);
        });
        let response = inner.response;
        crate::common::access::info_labeled(&response, Role::Toolbar, true, &self.label);
        if let Some((command, anchor)) = run {
            let anchor = crate::common::layer::on_screen(&ctx, response.layer_id, anchor);
            self.run(&ctx, &mut state, command, anchor, &mut out);
        }
        out.open = state.open.is_some();
        out.response = Some(response);
        self.store(&ctx, state);
        out
    }

    /// The rating shown: the one being detailed, else the current one.
    fn shown_rating(&self, state: &State) -> Option<ChatFeedbackRating> {
        match &state.open {
            Some(open) if open.overlay == Overlay::Feedback => open.rating,
            _ if self.controlled => self.feedback,
            _ => state.own_rating,
        }
    }

    /// The shared state, with an overlay whose command went closed for good
    /// (RC-CHAT-MESSAGE-ACTIONS-3.4).
    fn state(&self, ctx: &Context) -> State {
        let mut state: State = memory::load(ctx, self.id).unwrap_or_default();
        if let Some(open) = &state.open {
            let offered = match open.overlay {
                Overlay::Feedback => self.ratings && self.feedback_reasons.is_some(),
                Overlay::React => self.react,
                Overlay::Delete => self.delete,
            };
            if !offered {
                state.open = None;
                state.deleting = false;
            }
        }
        state
    }

    /// Keeps `state`, unless the message has nothing to remember: egui frees no state, and most
    /// messages of a conversation are only read.
    fn store(&self, ctx: &Context, state: State) {
        ctx.data_mut(|d| {
            if state == State::default() {
                d.remove::<State>(self.id);
            } else {
                d.insert_temp(self.id, state);
            }
        });
    }

    /// Runs a command from the bar or the menu; overlays open against `anchor`.
    fn run(
        &self,
        ctx: &Context,
        state: &mut State,
        command: Command,
        anchor: Rect,
        out: &mut ChatMessageActionsResponse,
    ) {
        let open = |overlay| Open {
            overlay,
            anchor,
            rating: None,
            focus_passes: 8,
        };
        match command {
            Command::Copy => {
                ctx.copy_text(self.copy_text.unwrap_or_default().to_owned());
                state.copied_at = Some(ctx.input(|input| input.time));
                state.copies += 1;
                out.copied = true;
            }
            Command::Rate(rating) => {
                if self.shown_rating(state) == Some(rating) {
                    state.open = None;
                    Self::report(state, ChatFeedback::default(), out);
                } else if self.feedback_reasons.is_none() {
                    let feedback = ChatFeedback {
                        rating: Some(rating),
                        ..ChatFeedback::default()
                    };
                    Self::report(state, feedback, out);
                } else {
                    state.chosen.clear();
                    state.comment.clear();
                    state.open = Some(Open {
                        rating: Some(rating),
                        ..open(Overlay::Feedback)
                    });
                }
            }
            Command::Reply => out.replied = true,
            Command::Edit => out.edited = true,
            Command::React => state.open = Some(open(Overlay::React)),
            Command::Delete => {
                state.deleting = false;
                state.delete_failed = false;
                state.open = Some(open(Overlay::Delete));
            }
        }
    }

    /// Reports a rating and keeps it while uncontrolled.
    fn report(state: &mut State, feedback: ChatFeedback, out: &mut ChatMessageActionsResponse) {
        state.own_rating = feedback.rating;
        out.feedback = Some(feedback);
    }
}

/// Marks a button that opens a dialog (`aria-haspopup="dialog"`, `aria-expanded`).
fn popup_node(ctx: &Context, response: &Response, expanded: bool) {
    accesskit_node(ctx, response.id, &mut |node| {
        node.set_has_popup(HasPopup::Dialog);
        node.set_expanded(expanded);
    });
}
