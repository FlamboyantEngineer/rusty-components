//! Comment composer: a plain-text box for writing a comment, with submit and cancel buttons and
//! optional `@` mentions (`specs/COMMENT-COMPOSER.md`, after ui-components' `CommentComposer`).

use egui::{
    Event, Id, IdSalt, ImeEvent, Key, Layout, Modifiers, Rect, Ui, UiBuilder,
    accesskit::HasPopup,
    text::{CCursor, CCursorRange},
    text_edit::TextEditState,
    vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::{
    Announcer, Button, CommentTextSegment, InlineError, MentionCandidate, Variant,
    field::{FrameState, ValidationStatus},
    picker::{PickerAvatar, PickerOption, Row, RowKey, list},
    strings,
    text_field::{TextBox, TokenBox, text_box},
    token_text::{Token, TokenLook, byte_index, char_index, repair_edit, snap_range},
};

/// Where a submitted comment or message stands, as the host reports it the frames after
/// [`CommentComposerResponse::submitted`] (`onSubmit`'s returned promise, RC-COMMENT-COMPOSER-1.3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Submission {
    /// Nothing is in flight: a submit seen through without [`Submission::Pending`] or
    /// [`Submission::Failed`] was accepted, and its unchanged draft clears.
    #[default]
    Idle,
    /// The host is still saving the submitted comment: the composer waits.
    Pending,
    /// The host could not save it: the draft stays for another try.
    Failed,
}

/// What the host's mention search answers for a query, polled each frame the list is open
/// (`search`, RC-COMMENT-COMPOSER-2.1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MentionSearch {
    /// The answer is on its way.
    Loading,
    /// The candidates matching the query, best first.
    Ready(Vec<MentionCandidate>),
    /// The search failed.
    Failed,
}

/// The host's mention search: the candidates for the text typed after `@`. It is asked every
/// frame the list is open, so a host keeps its answers by query.
pub type MentionSource<'a> = &'a mut dyn FnMut(&str) -> MentionSearch;

/// The open suggestion list: where its `@` stands and the active candidate.
#[derive(Clone, Debug, Default)]
struct Completion {
    active: Option<String>,
}

/// What a comment composer keeps between frames.
#[derive(Clone, Debug, Default)]
struct Memory {
    started: bool,
    /// The draft, uncontrolled.
    draft: Option<String>,
    /// A submitted draft whose outcome is not seen yet.
    awaiting: Option<String>,
    /// The built-in failure alert shows.
    failed: bool,
    /// Focus was in the text box last frame.
    text_focused: bool,
    /// Focus was anywhere in the composer last frame.
    focus_within: bool,
    composing: bool,
    /// The selection last frame, to snap the caret past tokens in the direction it moved.
    selection: Option<CCursorRange>,
    completion: Completion,
    /// Escape closed the list at this text and caret, until the next edit or caret move.
    dismissed: Option<(String, usize)>,
    /// A query with a space that found nobody, by the byte offset of its `@`: typing on there
    /// stops searching.
    dead: Option<usize>,
    /// The width of the buttons' row last frame, to end-align it.
    actions_width: Option<f32>,
    /// Typing that came after a choice from the list, for the next pass.
    deferred: Vec<Event>,
}

/// A plain-text comment box: a multi-line text box with submit and cancel buttons, as
/// ui-components' `CommentComposer` (RC-COMMENT-COMPOSER-1). Ctrl+Enter or Command+Enter
/// submits, Escape cancels, and with [`CommentComposer::mentions`] `@` picks a person, who shows
/// as a pill and is submitted as a token in the text (RC-COMMENT-COMPOSER-2).
///
/// The host owns saving: [`CommentComposerResponse::submitted`] carries the text, and the host
/// reports a save still running or failed with [`CommentComposer::submission`] from the next
/// frame on. A host that saves at once reports nothing and the draft clears.
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// use rusty_components::CommentComposer;
/// let composer = CommentComposer::new("reply").show(ui);
/// if let Some(text) = composer.submitted {
///     println!("posting {text}");
/// }
/// # });
/// ```
#[must_use = "show it with `.show(ui)`"]
pub struct CommentComposer<'a> {
    id_salt: IdSalt,
    value: Option<&'a mut String>,
    default_value: String,
    label: Option<String>,
    placeholder: Option<String>,
    submit_label: Option<String>,
    persist: bool,
    submission: Submission,
    failure_alert: bool,
    cancellable: bool,
    enabled: bool,
    auto_focus: bool,
    min_rows: usize,
    actions_on_focus: bool,
    mentions: Option<MentionSource<'a>>,
    width: Option<f32>,
}

/// What [`CommentComposer::show`] reports.
pub struct CommentComposerResponse {
    /// The text box's response.
    pub response: egui::Response,
    /// The full draft submitted this frame, whitespace included (`onSubmit`).
    pub submitted: Option<String>,
    /// The reader cancelled this frame, after the draft cleared (`onCancel`).
    pub cancelled: bool,
    /// The draft changed this frame (`onChange`).
    pub changed: bool,
    /// The draft after this frame.
    pub draft: String,
}

impl std::fmt::Debug for CommentComposerResponse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CommentComposerResponse")
            .field("submitted", &self.submitted)
            .field("cancelled", &self.cancelled)
            .field("changed", &self.changed)
            .field("draft", &self.draft)
            .finish_non_exhaustive()
    }
}

impl<'a> CommentComposer<'a> {
    /// A composer keyed by `id_salt`, keeping its own draft.
    pub fn new(id_salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        Self {
            id_salt: IdSalt::new(id_salt),
            value: None,
            default_value: String::new(),
            label: None,
            placeholder: None,
            submit_label: None,
            persist: false,
            submission: Submission::Idle,
            failure_alert: true,
            cancellable: false,
            enabled: true,
            auto_focus: false,
            min_rows: 2,
            actions_on_focus: false,
            mentions: None,
            width: None,
        }
    }

    /// The draft, controlled: the composer edits `value` and never keeps or stores its own.
    pub fn value(mut self, value: &'a mut String) -> Self {
        self.value = Some(value);
        self
    }

    /// The draft a new composer starts with, uncontrolled. Empty by default.
    pub fn default_value(mut self, value: impl Into<String>) -> Self {
        self.default_value = value.into();
        self
    }

    /// Names the text box; "Add a comment" by default.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// A hint shown while the draft is empty; the label by default.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// The submit button's label; "Comment" by default.
    pub fn submit_label(mut self, label: impl Into<String>) -> Self {
        self.submit_label = Some(label.into());
        self
    }

    /// Keeps an uncontrolled draft in egui's persisted memory under the composer's id, across
    /// runs (`persistKey`; needs the `persistence` feature, else the draft lasts as long as the
    /// app).
    pub fn persist(mut self, persist: bool) -> Self {
        self.persist = persist;
        self
    }

    /// Where the last submitted comment stands (RC-COMMENT-COMPOSER-1.3).
    pub fn submission(mut self, submission: Submission) -> Self {
        self.submission = submission;
        self
    }

    /// Whether a failed submit shows the built-in "could not be completed" alert; turn it off
    /// when the host reports the cause itself (`onSubmitError`). On by default.
    pub fn failure_alert(mut self, alert: bool) -> Self {
        self.failure_alert = alert;
        self
    }

    /// Shows Cancel even while the draft is empty, for a composer the host closes on cancel
    /// (`onCancel`).
    pub fn cancellable(mut self, cancellable: bool) -> Self {
        self.cancellable = cancellable;
        self
    }

    /// Refuses typing, submitting and cancelling (`isDisabled`).
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Focuses the text box when the composer first shows.
    pub fn auto_focus(mut self, auto_focus: bool) -> Self {
        self.auto_focus = auto_focus;
        self
    }

    /// The rows the text box shows at least; it grows with its text from there. 2 by default.
    pub fn min_rows(mut self, rows: usize) -> Self {
        self.min_rows = rows.max(1);
        self
    }

    /// Shows the buttons only while focus is in the composer, the draft is not blank or a submit
    /// is pending (RC-COMMENT-COMPOSER-1.8).
    pub fn actions_on_focus(mut self, on_focus: bool) -> Self {
        self.actions_on_focus = on_focus;
        self
    }

    /// Lets `@` mention people from the host's `search` (RC-COMMENT-COMPOSER-2.1).
    pub fn mentions(mut self, search: MentionSource<'a>) -> Self {
        self.mentions = Some(search);
        self
    }

    /// The width; the space available by default.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Draws the composer.
    #[allow(clippy::too_many_lines)]
    pub fn show(mut self, ui: &mut Ui) -> CommentComposerResponse {
        crate::install_color_emoji(ui.ctx());
        let id = ui.make_persistent_id(self.id_salt);
        let control_id = id.with("text");
        let cancel_id = id.with("cancel");
        let submit_id = id.with("submit");
        let list_id = id.with("list");
        let memory_id = id.with("memory");
        let mut memory: Memory = ui.data(|d| d.get_temp(memory_id)).unwrap_or_default();
        let enabled = self.enabled && ui.is_enabled();
        let theme = Theme::of(ui);

        // The draft: the host's, or the composer's own, read from storage the first time.
        let mut draft = match self.value.as_deref() {
            Some(value) => value.clone(),
            None => memory.draft.take().unwrap_or_else(|| {
                load_draft(ui, id, self.persist).unwrap_or_else(|| self.default_value.clone())
            }),
        };
        let draft_before = draft.clone();
        let mut submitted = None;
        let mut cancelled = false;

        // The outcome of the last submit (RC-COMMENT-COMPOSER-1.3).
        if let Some(sent) = memory.awaiting.clone() {
            match self.submission {
                Submission::Pending => {}
                Submission::Failed => {
                    memory.awaiting = None;
                    memory.failed = self.failure_alert;
                }
                Submission::Idle => {
                    memory.awaiting = None;
                    if draft == sent {
                        draft.clear();
                    }
                }
            }
        }
        let pending = self.submission == Submission::Pending;
        if !memory.started {
            memory.started = true;
            if self.auto_focus && enabled {
                ui.memory_mut(|m| m.request_focus(control_id));
            }
        }

        let has_text = !draft.trim().is_empty();
        let can_act = enabled && !pending;
        let can_cancel = can_act
            && (has_text || self.cancellable || (self.actions_on_focus && memory.focus_within));
        let list_open = self.mentions.is_some() && memory.completion.active.is_some();

        // Keys, read before the text box sees them, against last frame's focus: egui drops
        // focus on Escape before the frame starts.
        let mut chord = false;
        let mut escape = false;
        let mut list_keys = ListKeys::default();
        crate::common::replay_typing(ui, &mut memory.deferred);
        if memory.text_focused && enabled {
            let mut choice_at = None;
            ui.input(|input| {
                for (index, event) in input.events.iter().enumerate() {
                    if choice_at.is_some() {
                        // What follows the choice waits for the next pass.
                        break;
                    }
                    match event {
                        Event::Ime(ImeEvent::Preedit { text, .. }) => {
                            memory.composing = !text.is_empty();
                        }
                        Event::Ime(ImeEvent::Commit(_)) => memory.composing = false,
                        Event::Key {
                            key,
                            pressed: true,
                            modifiers,
                            ..
                        } if !memory.composing => match key {
                            Key::Enter if modifiers.command => chord = true,
                            Key::Escape => escape = true,
                            Key::Enter | Key::Tab if modifiers.is_none() && list_open => {
                                list_keys.choose = true;
                                choice_at = Some(index);
                            }
                            Key::ArrowDown if modifiers.is_none() && list_open => {
                                list_keys.step = 1;
                            }
                            Key::ArrowUp if modifiers.is_none() && list_open => {
                                list_keys.step = -1;
                            }
                            _ => {}
                        },
                        _ => {}
                    }
                }
            });
            if let Some(index) = choice_at {
                memory.deferred = crate::common::defer_typing_after(ui, index);
                if !memory.deferred.is_empty() {
                    ui.ctx().request_repaint();
                }
            }
            ui.input_mut(|input| {
                if chord {
                    input.consume_key(Modifiers::COMMAND, Key::Enter);
                }
                if list_keys.choose {
                    input.consume_key(Modifiers::NONE, Key::Enter);
                    input.consume_key(Modifiers::NONE, Key::Tab);
                }
                if list_keys.step != 0 {
                    input.consume_key(Modifiers::NONE, Key::ArrowDown);
                    input.consume_key(Modifiers::NONE, Key::ArrowUp);
                }
            });
        }
        let mut dismiss_list = false;
        if escape {
            if list_open {
                dismiss_list = true;
            } else if can_cancel {
                ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));
                cancelled = true;
            } else {
                escape = false;
            }
            if dismiss_list {
                ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));
            }
            if escape {
                // Escape dropped focus at the start of the frame; keep it in the box.
                ui.memory_mut(|m| m.request_focus(control_id));
            }
        }

        // The text box, with its tokens drawn as pills.
        let width = self.width.unwrap_or_else(|| ui.available_width());
        let font = theme.control_font(Size::Md, Weight::Regular);
        let look = TokenLook::new(&theme, &font, theme.text());
        let field_label = self
            .label
            .clone()
            .unwrap_or_else(|| strings::ADD_COMMENT.to_owned());
        let placeholder = self
            .placeholder
            .clone()
            .unwrap_or_else(|| field_label.clone());
        let submit_label = self
            .submit_label
            .clone()
            .unwrap_or_else(|| strings::COMMENT.to_owned());
        let mentions_on = self.mentions.is_some();
        let tokens = if mentions_on {
            mention_tokens(&draft)
        } else {
            Vec::new()
        };
        let announcer = Announcer::new(id.with("status"));

        let outer = ui.scope_builder(
            UiBuilder::new().layout(Layout::top_down(egui::Align::Min)),
            |ui| {
                // `.ui-comment-composer { display: grid; gap: 6px }`.
                ui.spacing_mut().item_spacing = vec2(0.0, 6.0);
                let field = ui.scope(|ui| {
                    if pending {
                        // `.ui-comment-composer[data-pending] .ui-comment-composer__field`.
                        ui.multiply_opacity(0.8);
                    }
                    let options = TextBox {
                        control_id,
                        size: Size::Md,
                        placeholder: Some(&placeholder),
                        masked: false,
                        multiline: true,
                        min_rows: self.min_rows,
                        max_rows: None,
                        autosize: true,
                        read_only: false,
                        ring_on_focus: true,
                        highlight: None,
                        mono: false,
                        tokens: mentions_on.then_some(TokenBox {
                            tokens: &tokens,
                            look: &look,
                        }),
                        frame: FrameState {
                            status: ValidationStatus::Valid,
                            disabled: !enabled,
                            ..FrameState::default()
                        },
                    };
                    ui.add_enabled_ui(enabled, |ui| {
                        text_box(ui, &mut draft, width, &options, None, None)
                    })
                    .inner
                });
                let response = field.inner;
                let field_rect = field.response.rect;

                // An edit that cut into a pill takes the whole pill (RC-COMMENT-COMPOSER-2.2).
                let mut caret_to = None;
                if draft != draft_before {
                    memory.failed = false;
                    if mentions_on
                        && let Some((text, caret, removed)) =
                            repair_edit(&draft_before, &draft, &tokens)
                    {
                        draft = text;
                        caret_to = Some(caret);
                        for label in removed {
                            announcer.announce(
                                ui.ctx(),
                                strings::removed_from_message(&label),
                                crate::Politeness::Polite,
                            );
                        }
                    }
                }
                let tokens = if mentions_on {
                    mention_tokens(&draft)
                } else {
                    Vec::new()
                };
                let mut state = TextEditState::load(ui.ctx(), control_id).unwrap_or_default();
                if let Some(at) = caret_to {
                    state
                        .cursor
                        .set_char_range(Some(CCursorRange::one(CCursor::new(char_index(
                            &draft, at,
                        )))));
                }
                // The caret steps over pills whole.
                if let Some(range) = state.cursor.char_range() {
                    let snapped = snap_range(&draft, &tokens, range, memory.selection);
                    if snapped != range {
                        state.cursor.set_char_range(Some(snapped));
                    }
                }
                let selection = state.cursor.char_range();
                state.clone().store(ui.ctx(), control_id);
                memory.selection = selection;
                let text_focused = response.has_focus() || ui.memory(|m| m.has_focus(control_id));

                // The suggestion list (RC-COMMENT-COMPOSER-2.1).
                let caret = selection
                    .filter(|range| range.primary.index == range.secondary.index)
                    .map(|range| byte_index(&draft, range.primary.index.0));
                if dismiss_list {
                    memory.dismissed = caret.map(|at| (draft.clone(), at));
                }
                if memory
                    .dismissed
                    .as_ref()
                    .is_some_and(|(text, at)| Some(*at) != caret || *text != draft)
                {
                    memory.dismissed = None;
                }
                let query = match (caret, &mut self.mentions) {
                    (Some(caret), Some(_)) if text_focused && enabled => {
                        mention_query(&draft, caret).filter(|_| memory.dismissed.is_none())
                    }
                    _ => None,
                };
                if memory.dead.is_some() && query.as_ref().map(|q| q.0) != memory.dead {
                    memory.dead = None;
                }
                let query = query.filter(|(at, _)| memory.dead != Some(*at));
                let mut chosen = None;
                let mut active_row = None;
                let mut list_shown = false;
                if let (Some((at, query)), Some(search)) = (query, self.mentions.as_mut()) {
                    let answer = search(&query);
                    let candidates: Vec<MentionCandidate> = match &answer {
                        MentionSearch::Ready(found) => found
                            .iter()
                            .filter(|c| crate::serialize_mention(c).is_ok())
                            .cloned()
                            .collect(),
                        _ => Vec::new(),
                    };
                    if matches!(answer, MentionSearch::Ready(_))
                        && candidates.is_empty()
                        && query.contains(' ')
                    {
                        memory.dead = Some(at);
                    } else {
                        list_shown = true;
                        let keys: Vec<String> =
                            candidates.iter().map(MentionCandidate::key).collect();
                        let mut active = memory
                            .completion
                            .active
                            .clone()
                            .filter(|key| keys.contains(key))
                            .or_else(|| keys.first().cloned());
                        if list_keys.step != 0 && !keys.is_empty() {
                            let now = active
                                .as_ref()
                                .and_then(|key| keys.iter().position(|k| k == key))
                                .unwrap_or(0);
                            let len = keys.len().cast_signed();
                            let next = (now.cast_signed() + list_keys.step).rem_euclid(len);
                            active = keys.get(next as usize).cloned();
                        }
                        let options: Vec<PickerOption> =
                            candidates.iter().map(candidate_option).collect();
                        let mut rows: Vec<Row<'_>> = options.iter().map(Row::Option).collect();
                        if candidates.is_empty() {
                            rows.push(Row::Message(
                                match answer {
                                    MentionSearch::Loading => strings::LOADING,
                                    MentionSearch::Failed => strings::ACTION_FAILED,
                                    MentionSearch::Ready(_) => strings::NO_RESULTS,
                                }
                                .to_owned(),
                            ));
                        }
                        let mut highlight = active.clone().map(RowKey::Option);
                        let shown = list::List {
                            id: list_id,
                            anchor: field_rect,
                            rows: &rows,
                            size: Size::Md,
                            selected: &[],
                            multiple: false,
                            label: strings::SUGGESTIONS,
                            query: None,
                            header: None,
                            checkboxes: false,
                            blocked: &[],
                            tree: None,
                        }
                        .show(
                            ui.ctx(),
                            &mut highlight,
                            list_keys.step != 0,
                        );
                        active = match highlight {
                            Some(RowKey::Option(key)) => Some(key),
                            _ => active,
                        };
                        let picked = match shown.activated {
                            Some(RowKey::Option(key)) => Some(key),
                            _ if list_keys.choose => active.clone(),
                            _ => None,
                        };
                        if shown.pressed_inside {
                            ui.memory_mut(|m| m.request_focus(control_id));
                        }
                        if let Some(key) = picked {
                            chosen = candidates
                                .iter()
                                .find(|c| c.key() == key)
                                .map(|c| (at, caret.unwrap_or(at), c.clone()));
                        }
                        active_row = active
                            .clone()
                            .map(|key| list::row_id(list_id, &RowKey::Option(key)));
                        memory.completion.active = active;
                    }
                }
                if !list_shown {
                    memory.completion.active = None;
                }
                if list_keys.choose && chosen.is_none() && memory.completion.active.is_none() {
                    // Without a visible option, the consumed Enter breaks the line.
                    insert_at_caret(ui, control_id, &mut draft, caret, "\n");
                }
                if let Some((at, caret, candidate)) = chosen
                    && let Ok(token) = crate::serialize_mention(&candidate)
                {
                    // Insert the pill and a space after it, reusing one already there.
                    let reuse = draft[caret..].starts_with(' ');
                    let mut text = String::with_capacity(draft.len() + token.len() + 1);
                    text.push_str(&draft[..at]);
                    text.push_str(&token);
                    text.push(' ');
                    text.push_str(&draft[caret + usize::from(reuse)..]);
                    let after = at + token.len() + 1;
                    draft = text;
                    set_caret(ui, control_id, &draft, after);
                    memory.completion.active = None;
                    memory.selection = None;
                    ui.memory_mut(|m| m.request_focus(control_id));
                }

                let open = list_shown;
                let label = field_label.clone();
                ui.ctx().accesskit_node_builder(control_id, |node| {
                    node.set_label(label);
                    if mentions_on {
                        node.set_has_popup(HasPopup::Listbox);
                        node.set_expanded(open);
                        if let Some(row) = active_row.filter(|_| open) {
                            node.set_active_descendant(row.accesskit_id());
                        }
                    }
                    if !enabled {
                        node.set_disabled();
                    }
                });

                // The buttons (RC-COMMENT-COMPOSER-1.1, RC-COMMENT-COMPOSER-1.4).
                let has_text = !draft.trim().is_empty();
                let can_cancel = can_act
                    && (has_text
                        || self.cancellable
                        || (self.actions_on_focus && memory.focus_within));
                let shows_actions = !self.actions_on_focus
                    || memory.focus_within
                    || text_focused
                    || has_text
                    || pending;
                let mut submit_pressed = false;
                let mut cancel_pressed = false;
                let mut button_ids = Vec::new();
                if shows_actions {
                    let row_height = Size::Sm.control_height(theme.tokens);
                    let row_width = memory.actions_width.unwrap_or(0.0);
                    let (row, _) =
                        ui.allocate_exact_size(vec2(width, row_height), egui::Sense::hover());
                    let start = (row.right() - row_width).max(row.left());
                    let mut child = ui.new_child(
                        UiBuilder::new()
                            .max_rect(Rect::from_min_max(egui::pos2(start, row.top()), row.max))
                            .layout(Layout::left_to_right(egui::Align::Center)),
                    );
                    // `.ui-comment-composer__actions { gap: 6px }`.
                    child.spacing_mut().item_spacing = vec2(6.0, 0.0);
                    if can_cancel {
                        let cancel = child
                            .push_id(cancel_id, |ui| {
                                ui.add(
                                    Button::new(strings::CANCEL)
                                        .variant(Variant::Ghost)
                                        .size(Size::Sm),
                                )
                            })
                            .inner;
                        cancel_pressed = cancel.clicked();
                        button_ids.push(cancel.id);
                    }
                    let submit = child
                        .push_id(submit_id, |ui| {
                            ui.add(
                                Button::new(submit_label.clone())
                                    .variant(Variant::Primary)
                                    .size(Size::Sm)
                                    .pending(pending)
                                    .enabled(enabled && (has_text || pending))
                                    .tooltip("Ctrl+Enter"),
                            )
                        })
                        .inner;
                    button_ids.push(submit.id);
                    submit_pressed = submit.clicked() && can_submit_now(enabled, pending, has_text);
                    ui.ctx().accesskit_node_builder(submit.id, |node| {
                        node.set_keyboard_shortcut("Ctrl+Enter");
                    });
                    memory.actions_width = Some(child.min_rect().width());
                }
                if memory.failed {
                    // `.ui-comment-composer__error`.
                    InlineError::new(strings::ACTION_FAILED).show(ui);
                }
                announcer.show(ui);

                let submit_now = (chord
                    && can_submit_now(enabled, pending, !draft.trim().is_empty()))
                    || submit_pressed;
                if submit_now {
                    submitted = Some(draft.clone());
                    memory.awaiting = Some(draft.clone());
                    memory.failed = false;
                    if submit_pressed {
                        ui.memory_mut(|m| m.request_focus(control_id));
                    }
                }
                if cancel_pressed || cancelled {
                    cancelled = true;
                    draft.clear();
                    memory.failed = false;
                    memory.selection = None;
                    if self.actions_on_focus {
                        ui.memory_mut(|m| {
                            m.surrender_focus(control_id);
                            for id in &button_ids {
                                m.surrender_focus(*id);
                            }
                        });
                    } else {
                        ui.memory_mut(|m| m.request_focus(control_id));
                    }
                }
                memory.text_focused = ui.memory(|m| m.has_focus(control_id));
                memory.focus_within = ui.memory(|m| {
                    m.has_focus(control_id) || button_ids.iter().any(|id| m.has_focus(*id))
                });
                response
            },
        );

        let changed = draft != draft_before;
        if let Some(value) = self.value {
            value.clone_from(&draft);
        } else {
            if changed {
                store_draft(ui, id, self.persist, &draft);
            }
            memory.draft = Some(draft.clone());
        }
        if changed {
            ui.ctx().request_repaint();
        }
        ui.data_mut(|d| d.insert_temp(memory_id, memory));
        CommentComposerResponse {
            response: outer.inner,
            submitted,
            cancelled,
            changed,
            draft,
        }
    }
}

/// Keys the open suggestion list takes.
#[derive(Default)]
struct ListKeys {
    step: isize,
    choose: bool,
}

/// Whether a submit may go now.
fn can_submit_now(enabled: bool, pending: bool, has_text: bool) -> bool {
    enabled && !pending && has_text
}

/// The suggestion option a candidate draws: avatar, name, and its description with a group's
/// member count.
fn candidate_option(candidate: &MentionCandidate) -> PickerOption {
    let description = match (&candidate.description, candidate.count) {
        (Some(text), Some(count)) => Some(format!(
            "{text} \u{b7} {}",
            strings::mention_group_count(count)
        )),
        (Some(text), None) => Some(text.clone()),
        (None, Some(count)) => Some(strings::mention_group_count(count)),
        (None, None) => None,
    };
    let mut option = PickerOption::new(candidate.key(), candidate.name.clone());
    if let Some(description) = description {
        option = option.description(description);
    }
    option.avatar = Some(PickerAvatar {
        name: candidate.name.clone(),
        initials: candidate.initials.clone(),
        color_key: candidate.color_key.clone(),
        group: candidate.kind == "group",
    });
    option
}

/// The mentions of `text` as pills: each token shows its name, its quoting backslashes hidden.
fn mention_tokens(text: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut at = 0;
    for segment in crate::parse_mentions(text) {
        let raw = segment.text();
        if let CommentTextSegment::Mention { name, .. } = &segment {
            let start = at;
            // The name runs from after `[` to its unquoted `]`.
            let open = raw.find('[').map_or(0, |i| i + 1);
            let mut shown = Vec::new();
            let mut run_start = start + open;
            let bytes = raw.as_bytes();
            let mut i = open;
            while i < bytes.len() && bytes[i] != b']' {
                if bytes[i] == b'\\' {
                    if start + i > run_start {
                        shown.push(run_start..start + i);
                    }
                    run_start = start + i + 1;
                    i += 2;
                    continue;
                }
                i += 1;
            }
            if start + i > run_start {
                shown.push(run_start..start + i);
            }
            tokens.push(Token {
                range: start..start + raw.len(),
                shown,
                label: name.clone(),
            });
        }
        at += raw.len();
    }
    tokens
}

/// The `@` query at `caret`: the byte offset of its `@` and the text typed after it, when the
/// `@` starts a line or follows a space and no quoting covers it (RC-COMMENT-COMPOSER-2.1).
fn mention_query(text: &str, caret: usize) -> Option<(usize, String)> {
    let line_start = text[..caret].rfind('\n').map_or(0, |i| i + 1);
    let line = &text[line_start..caret];
    // The last `@` that starts a word; a query may hold spaces (`@Ana Lo`).
    let mut found = None;
    for (i, _) in line.match_indices('@') {
        let starts = i == 0 || line[..i].ends_with([' ', '\t']);
        if starts {
            found = Some(i);
        }
    }
    let at = line_start + found?;
    let query = &text[at + 1..caret];
    if query.contains(['[', ']', '(', ')', '@']) || query.starts_with(' ') {
        return None;
    }
    if !crate::can_mention_at(text, at) {
        return None;
    }
    // A complete token before the caret is not a query.
    if mention_tokens(text)
        .iter()
        .any(|t| t.range.start <= at && at < t.range.end)
    {
        return None;
    }
    Some((at, query.to_owned()))
}

/// Places the caret at byte `at`.
fn set_caret(ui: &Ui, control_id: Id, text: &str, at: usize) {
    let mut state = TextEditState::load(ui.ctx(), control_id).unwrap_or_default();
    state
        .cursor
        .set_char_range(Some(CCursorRange::one(CCursor::new(char_index(text, at)))));
    state.store(ui.ctx(), control_id);
}

/// Inserts `insert` at the caret, as a key the list consumed would have.
fn insert_at_caret(ui: &Ui, control_id: Id, text: &mut String, caret: Option<usize>, insert: &str) {
    let at = caret.unwrap_or(text.len()).min(text.len());
    text.insert_str(at, insert);
    set_caret(ui, control_id, text, at + insert.len());
}

/// The stored draft of an uncontrolled composer.
fn load_draft(ui: &Ui, id: Id, persist: bool) -> Option<String> {
    let key = id.with("draft");
    #[cfg(feature = "persistence")]
    if persist {
        return ui.data_mut(|d| d.get_persisted::<String>(key));
    }
    let _ = persist;
    ui.data(|d| d.get_temp::<String>(key))
}

/// Stores an uncontrolled composer's draft.
fn store_draft(ui: &Ui, id: Id, persist: bool, draft: &str) {
    let key = id.with("draft");
    #[cfg(feature = "persistence")]
    if persist {
        ui.data_mut(|d| d.insert_persisted(key, draft.to_owned()));
        return;
    }
    let _ = persist;
    ui.data_mut(|d| d.insert_temp(key, draft.to_owned()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queries_start_at_a_word() {
        assert_eq!(mention_query("Hi @an", 6), Some((3, "an".to_owned())));
        assert_eq!(mention_query("@Ana Lo", 7), Some((0, "Ana Lo".to_owned())));
        assert_eq!(mention_query("mail@an", 7), None);
        assert_eq!(mention_query("`@an", 4), None);
        assert_eq!(mention_query("@[Ana](1) x", 11), None);
    }

    #[test]
    fn tokens_show_their_names() {
        let text = r"Hi @[A\]b](1)";
        let tokens = mention_tokens(text);
        assert_eq!(tokens.len(), 1);
        let shown: String = tokens[0].shown.iter().map(|r| &text[r.clone()]).collect();
        assert_eq!(shown, "A]b");
        assert_eq!(tokens[0].label, "A]b");
    }
}
