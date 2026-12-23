//! Comment composer: a plain-text box for writing a comment, with submit and cancel buttons and
//! optional `@` mentions (`specs/COMMENT-COMPOSER.md`, after ui-components' `CommentComposer`).

use egui::{
    Event, Id, IdSalt, ImeEvent, Key, Layout, Modifiers, Rect, Ui, UiBuilder,
    text::{CCursor, CCursorRange},
    text_edit::TextEditState,
    vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::{
    Announcer, Button, CommentImageData, CommentTextSegment, Glyph, ImageResolver, InlineError,
    MentionCandidate, Variant,
    comment_composer_images::{
        CommentComposerImagesResponse, DroppedImage, ImageUpload, Pictures, image_list,
        image_tokens, insert_image_line, pending_ids, rewrite_image, takes_file,
    },
    completion::set_caret,
    field::{FrameState, ValidationStatus},
    picker::{PickerAvatar, PickerOption},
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
    /// The pass the composer was last drawn in: `auto_focus` works each time it comes back.
    drawn: Option<u64>,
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
    /// The list showed last frame, with options or only a message (loading, failed, no results).
    list_shown: bool,
    /// Escape closed the list at this text and caret, until the next edit or caret move.
    dismissed: Option<(String, usize)>,
    /// A query with a space that found nobody, by the byte offset of its `@`: typing on there
    /// stops searching.
    dead: Option<usize>,
    /// The width of the buttons' row last frame, to end-align it.
    actions_width: Option<f32>,
    /// Typing that came after a choice from the list, for the next pass.
    deferred: Vec<Event>,
    /// Where the composer stood last frame, for files dropped on it.
    rect: Option<Rect>,
    /// Upload ids handed out for dropped files.
    uploads_started: u64,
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
    images: Option<ImageResolver<'a>>,
    uploads: &'a [ImageUpload],
    insert: Vec<CommentImageData>,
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
    /// What the reader did with images (RC-COMMENT-COMPOSER-3).
    pub images: CommentComposerImagesResponse,
}

impl std::fmt::Debug for CommentComposerResponse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CommentComposerResponse")
            .field("submitted", &self.submitted)
            .field("cancelled", &self.cancelled)
            .field("changed", &self.changed)
            .field("draft", &self.draft)
            .field("images", &self.images)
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
            images: None,
            uploads: &[],
            insert: Vec::new(),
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

    /// Lets the reader add images (RC-COMMENT-COMPOSER-3.2): an add-image button, image files
    /// dropped on the composer, and each image of the draft shown and edited in a list below the
    /// text box. `resolve` gives the address a stored image's source loads from (`resolve`,
    /// RC-COMMENT-COMPOSER-3.5); the host stores files and reports their uploads with
    /// [`CommentComposer::uploads`].
    pub fn images(mut self, resolve: ImageResolver<'a>) -> Self {
        self.images = Some(resolve);
        self
    }

    /// Where the uploads of the draft's pending images stand, by the ids their sources name
    /// (RC-COMMENT-COMPOSER-3.3). A stored upload's source replaces its pending one in the draft.
    pub fn uploads(mut self, uploads: &'a [ImageUpload]) -> Self {
        self.uploads = uploads;
        self
    }

    /// Puts `images` into the draft this frame, on a line of their own at the caret: the files
    /// the host's chooser answered [`CommentComposerImagesResponse::add_image`] with, each under
    /// a [`crate::pending_image_source`] until stored, or images the host already keeps.
    pub fn insert_images(mut self, images: Vec<CommentImageData>) -> Self {
        self.insert = images;
        self
    }

    /// The width; the space available by default.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Draws the composer.
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "egui's keys: only the named ones act here, and egui adds more"
    )]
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
        let draft_loaded = draft.clone();
        let mut image_events = CommentComposerImagesResponse::default();
        if self.images.is_some() {
            self.take_images(ui, id, enabled, &mut memory, &mut draft, &mut image_events);
        }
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
        let pass = ui.ctx().cumulative_pass_nr();
        let returns = memory.drawn.is_none_or(|last| pass > last + 1);
        memory.drawn = Some(pass);
        if returns && self.auto_focus && enabled {
            ui.memory_mut(|m| m.request_focus(control_id));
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
        let mut list_keys = crate::completion::ListKeys::default();
        crate::common::replay_typing(ui, &mut memory.deferred);
        if !memory.text_focused {
            // Focus left in the middle of a composition, whose end then goes unseen.
            memory.composing = false;
        }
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
                            Key::Enter if modifiers.command || modifiers.ctrl => chord = true,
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
                    crate::common::keys::consume_submit(input);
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
            // The list's Escape comes first, whatever it shows (RC-COMMENT-COMPOSER-2.2).
            if memory.list_shown {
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
        let resolve_none = |_: &str| None;
        let pictures = Pictures {
            resolve: self.images.unwrap_or(&resolve_none),
            uploads: self.uploads,
        };
        let images_on = self.images.is_some();
        let pictures = images_on.then_some(&pictures);
        let tokens = draft_tokens(&draft, mentions_on, pictures);
        let tokens_on = mentions_on || images_on;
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
                        tokens: tokens_on.then_some(TokenBox {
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
                    if tokens_on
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
                let tokens = draft_tokens(&draft, mentions_on, pictures);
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
                crate::completion::hold_dismissal(
                    &mut memory.dismissed,
                    dismiss_list,
                    &draft,
                    caret,
                );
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
                        MentionSearch::Loading | MentionSearch::Failed => Vec::new(),
                    };
                    if matches!(answer, MentionSearch::Ready(_))
                        && candidates.is_empty()
                        && query.contains(' ')
                    {
                        memory.dead = Some(at);
                    } else {
                        list_shown = true;
                        let options: Vec<PickerOption> =
                            candidates.iter().map(candidate_option).collect();
                        let message = candidates.is_empty().then_some(match answer {
                            MentionSearch::Loading => strings::LOADING,
                            MentionSearch::Failed => strings::ACTION_FAILED,
                            MentionSearch::Ready(_) => strings::NO_RESULTS,
                        });
                        let shown = crate::completion::suggestions(
                            ui,
                            control_id,
                            list_id,
                            field_rect,
                            &options,
                            message,
                            strings::SUGGESTIONS,
                            &mut memory.completion.active,
                            list_keys,
                        );
                        let picked = shown.picked;
                        if let Some(key) = picked {
                            chosen = candidates
                                .iter()
                                .find(|c| c.key() == key)
                                .map(|c| (at, caret.unwrap_or(at), c.clone()));
                        }
                        active_row = shown.active_row;
                    }
                }
                memory.list_shown = list_shown;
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
                    let reuse = draft.get(caret..).unwrap_or_default().starts_with(' ');
                    let mut text = String::with_capacity(draft.len() + token.len() + 1);
                    text.push_str(draft.get(..at).unwrap_or_default());
                    text.push_str(&token);
                    text.push(' ');
                    text.push_str(draft.get(caret + usize::from(reuse)..).unwrap_or_default());
                    let after = at + token.len() + 1;
                    draft = text;
                    set_caret(ui, control_id, &draft, after);
                    memory.completion.active = None;
                    memory.selection = None;
                    ui.memory_mut(|m| m.request_focus(control_id));
                }

                crate::completion::describe(
                    ui.ctx(),
                    control_id,
                    field_label.clone(),
                    mentions_on,
                    list_shown,
                    active_row,
                    enabled,
                );

                // The draft's images, with their uploads and menus (RC-COMMENT-COMPOSER-3.4).
                if let Some(pictures) = pictures {
                    let list = ui
                        .allocate_ui(vec2(width, 0.0), |ui| {
                            ui.set_max_width(width);
                            image_list(ui, id.with("images"), &draft, pictures, can_act)
                        })
                        .inner;
                    if let Some((range, image)) = list.rewrite {
                        draft = rewrite_image(&draft, &range, image.as_ref());
                        if image.is_none() {
                            announcer.announce(
                                ui.ctx(),
                                strings::removed_from_message(strings::REMOVE_IMAGE),
                                crate::Politeness::Polite,
                            );
                        }
                    }
                    image_events.retried = list.retried;
                }

                // The buttons (RC-COMMENT-COMPOSER-1.1, RC-COMMENT-COMPOSER-1.4); an image still
                // uploading or failed holds the submit back (RC-COMMENT-COMPOSER-3.3).
                let blocked = images_on && crate::holds_pending_image(&draft);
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
                    if images_on {
                        // `.ui-comment-composer__add-image`: the row's start.
                        let mut start_ui = ui.new_child(
                            UiBuilder::new()
                                .max_rect(row)
                                .layout(Layout::left_to_right(egui::Align::Center)),
                        );
                        let add = start_ui
                            .push_id(id.with("add-image"), |ui| {
                                ui.add(
                                    Button::icon(Glyph::Photo, strings::ADD_IMAGE)
                                        .variant(Variant::Ghost)
                                        .size(Size::Sm)
                                        .enabled(can_act)
                                        .tooltip(strings::ADD_IMAGE),
                                )
                            })
                            .inner;
                        image_events.add_image = add.clicked();
                        button_ids.push(add.id);
                    }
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
                    let submit_keys = crate::common::keys::submit_label(ui.ctx());
                    let submit = child
                        .push_id(submit_id, |ui| {
                            ui.add(
                                Button::new(submit_label.clone())
                                    .variant(Variant::Primary)
                                    .size(Size::Sm)
                                    .pending(pending)
                                    .enabled(enabled && ((has_text && !blocked) || pending))
                                    .tooltip(submit_keys.clone()),
                            )
                        })
                        .inner;
                    button_ids.push(submit.id);
                    submit_pressed =
                        submit.clicked() && can_submit_now(enabled, pending, has_text && !blocked);
                    ui.ctx().accesskit_node_builder(submit.id, |node| {
                        node.set_keyboard_shortcut(submit_keys.clone());
                    });
                    memory.actions_width = Some(child.min_rect().width());
                }
                if memory.failed {
                    // `.ui-comment-composer__error`.
                    InlineError::new(strings::ACTION_FAILED).show(ui);
                }
                announcer.show(ui);

                let submit_now = (chord
                    && can_submit_now(
                        enabled,
                        pending,
                        !draft.trim().is_empty() && !crate::holds_pending_image(&draft),
                    ))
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

        let changed = draft != draft_loaded;
        if images_on {
            let left = pending_ids(&draft);
            image_events.dropped_uploads = pending_ids(&draft_loaded)
                .into_iter()
                .filter(|id| !left.contains(id))
                .collect();
            memory.rect = Some(outer.response.rect);
        }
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
            images: image_events,
        }
    }

    /// Writes this frame's stored uploads, inserted images and dropped files into the draft.
    fn take_images(
        &mut self,
        ui: &Ui,
        id: Id,
        enabled: bool,
        memory: &mut Memory,
        draft: &mut String,
        events: &mut CommentComposerImagesResponse,
    ) {
        let uploads = self.uploads;
        *draft = crate::settle_pending_images(draft, |upload| {
            uploads
                .iter()
                .find(|u| u.id == upload)
                .and_then(|u| match &u.status {
                    crate::ImageUploadStatus::Stored { source, alt } => Some(
                        CommentImageData::new(source.clone(), alt.clone().unwrap_or_default()),
                    ),
                    crate::ImageUploadStatus::Uploading(_) | crate::ImageUploadStatus::Failed => {
                        None
                    }
                })
        });
        let mut adding = std::mem::take(&mut self.insert);
        let takes_files = enabled
            && memory.rect.is_some_and(|rect| {
                crate::common::file_drop::is_file_target(ui, id.with("files"), rect)
            });
        let files = if takes_files {
            ui.input(|i| i.raw.dropped_files.clone())
        } else {
            Vec::new()
        };
        for file in files {
            if !takes_file(&file) {
                events.refused += 1;
                continue;
            }
            memory.uploads_started += 1;
            let upload = format!("{:x}-{}", id.value(), memory.uploads_started);
            adding.push(CommentImageData::new(
                crate::pending_image_source(&upload),
                "",
            ));
            events.dropped.push(DroppedImage { id: upload, file });
        }
        if events.refused > 0 {
            Announcer::new(id.with("status")).announce(
                ui.ctx(),
                strings::images_refused(events.refused),
                crate::Politeness::Polite,
            );
        }
        if adding.is_empty() {
            return;
        }
        let state = TextEditState::load(ui.ctx(), id.with("text")).unwrap_or_default();
        let caret = state.cursor.char_range().map_or(draft.len(), |range| {
            byte_index(draft, range.primary.index.0)
        });
        let (text, after) = insert_image_line(draft, caret, &adding);
        *draft = text;
        set_caret(ui, id.with("text"), draft, after);
        memory.selection = None;
    }
}

/// The draft's pills: its images, when the composer takes them, and its mentions outside them.
fn draft_tokens(text: &str, mentions: bool, pictures: Option<&Pictures<'_>>) -> Vec<Token> {
    let mut tokens = pictures.map_or_else(Vec::new, |pictures| image_tokens(text, pictures));
    if mentions {
        let images = tokens.clone();
        tokens.extend(mention_tokens(text).into_iter().filter(|mention| {
            !images.iter().any(|image| {
                image.range.start < mention.range.end && mention.range.start < image.range.end
            })
        }));
        tokens.sort_by_key(|token| token.range.start);
    }
    tokens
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
            while let Some(&byte) = bytes.get(i)
                && byte != b']'
            {
                if byte == b'\\' {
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
                picture: None,
            });
        }
        at += raw.len();
    }
    tokens
}

/// The `@` query at `caret`: the byte offset of its `@` and the text typed after it, when the
/// `@` starts a line or follows a space and no quoting covers it (RC-COMMENT-COMPOSER-2.1).
fn mention_query(text: &str, caret: usize) -> Option<(usize, String)> {
    let line_start = text
        .get(..caret)
        .unwrap_or_default()
        .rfind('\n')
        .map_or(0, |i| i + 1);
    let line = text.get(line_start..caret).unwrap_or_default();
    // The last `@` that starts a word; a query may hold spaces (`@Ana Lo`).
    let mut found = None;
    for (i, _) in line.match_indices('@') {
        let starts = i == 0 || line.get(..i).unwrap_or_default().ends_with([' ', '\t']);
        if starts {
            found = Some(i);
        }
    }
    let at = line_start + found?;
    let query = text.get(at + 1..caret).unwrap_or_default();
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
        let shown: String = tokens[0]
            .shown
            .iter()
            .map(|r| text.get(r.clone()).unwrap_or_default())
            .collect();
        assert_eq!(shown, "A]b");
        assert_eq!(tokens[0].label, "A]b");
    }
}
