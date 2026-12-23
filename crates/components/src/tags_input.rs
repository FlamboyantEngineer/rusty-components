//! Tags input: a field for a list of free-text values (`specs/TAGS-INPUT.md`, after
//! ui-components' `TagsInput`, `tag-entry.ts` and `labs/reference/tags-input.css`).

use std::borrow::Cow;
use std::collections::{BTreeSet, HashSet};
use std::fmt;

use egui::{
    Event, Id, Key, Modifiers, Rect, Response, Sense, Shape, TextEdit, Ui, UiBuilder, accesskit,
    pos2, text_edit::TextEditState, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::{
    FieldContext, FieldReport, Issue, SelectionMode, Tone, Validation,
    common::keys::{CommitRule, commit_keys},
    field::{FrameState, frame_shapes},
    field_value::{Baseline, FieldOptions, field_option_setters, restore_button, validation_shown},
    input_group::{BareText, bare_edit},
    masked_text_field::set_caret,
    strings,
    tag_group::{GAP, Tag, TagEditing, TagLook, TagsLayout, flow},
    text_match::fold_base,
};

/// When two tags are equal, so the second is a duplicate (`duplicateMatch`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DuplicateMatch {
    /// They differ at most in case or accents. The default.
    #[default]
    Similar,
    /// Their text is identical.
    Exact,
}

/// A caller's check of a new tag: a message refuses it.
type TagCheck<'a> = Box<dyn Fn(&str) -> Option<String> + 'a>;

/// What a field accepts as a new tag (`TagRules`).
pub(crate) struct TagRules<'a> {
    pub delimiters: Vec<String>,
    pub max_values: Option<usize>,
    pub allows_duplicates: bool,
    pub duplicate_match: DuplicateMatch,
    pub validate: Option<TagCheck<'a>>,
}

impl TagRules<'_> {
    /// What two equal tags share.
    fn key<'t>(&self, tag: &'t str) -> Cow<'t, str> {
        match self.duplicate_match {
            DuplicateMatch::Exact => Cow::Borrowed(tag),
            DuplicateMatch::Similar => Cow::Owned(fold_base(tag)),
        }
    }

    /// The keys of `value`, while duplicates are refused; none when they are allowed.
    fn keys<'t>(&self, value: &'t [String]) -> HashSet<Cow<'t, str>> {
        if self.allows_duplicates {
            return HashSet::new();
        }
        value.iter().map(|tag| self.key(tag)).collect()
    }

    /// Why the field refuses `tag` beside `value`: full, a duplicate, or the caller's check
    /// (RC-TAGS-INPUT-1.3).
    pub fn check(&self, tag: &str, value: &[String]) -> Option<Issue> {
        self.check_among(tag, value.len(), &self.keys(value))
    }

    /// [`Self::check`] beside `count` tags with these `keys`.
    fn check_among(&self, tag: &str, count: usize, keys: &HashSet<Cow<'_, str>>) -> Option<Issue> {
        if let Some(max) = self.max_values
            && count >= max
        {
            return Some(
                Issue::error(strings::too_many_values(max))
                    .with_validity(crate::Validity::RangeOverflow),
            );
        }
        if !self.allows_duplicates && keys.contains(&self.key(tag)) {
            return Some(Issue::error(strings::duplicate_value(tag)));
        }
        self.validate
            .as_ref()
            .and_then(|validate| validate(tag))
            .map(Issue::error)
    }

    /// The first tag a given value repeats, while duplicates are refused.
    fn check_given(&self, value: &[String]) -> Option<Issue> {
        if self.allows_duplicates {
            return None;
        }
        let mut keys = HashSet::with_capacity(value.len());
        value
            .iter()
            .find(|tag| !keys.insert(self.key(tag)))
            .map(|tag| Issue::error(strings::duplicate_value(tag)))
    }

    /// Splits text at each delimiter and line break.
    pub fn split<'t>(&self, text: &'t str) -> Vec<&'t str> {
        let mut parts = Vec::new();
        let mut start = 0;
        let mut at = 0;
        while at < text.len() {
            let rest = text.get(at..).unwrap_or_default();
            let found = if rest.starts_with("\r\n") {
                Some(2)
            } else if rest.starts_with(['\r', '\n']) {
                Some(1)
            } else {
                self.delimiters
                    .iter()
                    .filter(|delimiter| !delimiter.is_empty())
                    .find(|delimiter| rest.starts_with(delimiter.as_str()))
                    .map(String::len)
            };
            if let Some(length) = found {
                parts.push(text.get(start..at).unwrap_or_default());
                at += length;
                start = at;
            } else {
                at += rest.chars().next().map_or(1, char::len_utf8);
            }
        }
        parts.push(text.get(start..).unwrap_or_default());
        parts
    }

    /// Whether the text holds a delimiter or a line break.
    pub fn splits(&self, text: &str) -> bool {
        self.split(text).len() > 1
    }

    /// Turns entered text into tags, trimmed, skipping empty ones. With `keep_last` the text
    /// after the last delimiter stays in the input; refused tags stay too, ahead of it, joined
    /// by the first delimiter (RC-TAGS-INPUT-1.2).
    pub fn resolve(&self, text: &str, keep_last: bool, value: &[String]) -> TagEntry {
        let mut parts = self.split(text);
        let last = if keep_last { parts.pop() } else { None };
        let mut keys = self.keys(value);
        let mut added = Vec::new();
        let mut refused = Vec::new();
        for part in parts {
            let tag = part.trim();
            if tag.is_empty() {
                continue;
            }
            if self
                .check_among(tag, value.len() + added.len(), &keys)
                .is_some()
            {
                refused.push(tag.to_owned());
            } else {
                added.push(tag.to_owned());
                keys.insert(self.key(tag));
            }
        }
        let mut kept = refused.clone();
        if let Some(last) = last.filter(|last| !last.is_empty()) {
            kept.push(last.to_owned());
        }
        let joiner = self.delimiters.first().map_or(" ", String::as_str);
        TagEntry {
            added,
            input: kept.join(joiner),
            rejected: refused.into_iter().next(),
        }
    }

    /// Replaces the tag at `index` with `text`, trimmed and checked against the other tags; an
    /// empty edit removes the tag, an unchanged one keeps the value (RC-TAGS-INPUT-2.2).
    pub fn replace(
        &self,
        value: &[String],
        index: usize,
        text: &str,
    ) -> Result<Option<Vec<String>>, Issue> {
        let tag = text.trim();
        if value.get(index).is_some_and(|held| held == tag) {
            return Ok(None);
        }
        let mut others = value.to_vec();
        others.remove(index);
        if tag.is_empty() {
            return Ok(Some(others));
        }
        if let Some(issue) = self.check(tag, &others) {
            return Err(issue);
        }
        let mut next = value.to_vec();
        if let Some(slot) = next.get_mut(index) {
            tag.clone_into(slot);
        }
        Ok(Some(next))
    }
}

/// The outcome of entering text: the tags it adds and what stays in the input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TagEntry {
    pub added: Vec<String>,
    pub input: String,
    pub rejected: Option<String>,
}

/// A tag being edited: its place, its text, the draft, and why the field refused the draft.
#[derive(Clone, Debug)]
struct OpenEdit {
    index: usize,
    tag: String,
    draft: String,
    issue: Option<Issue>,
    /// The editor takes focus next frame.
    focus: bool,
}

/// What the input's keys asked for: text to enter as tags, or the focus on the last tag.
#[derive(Default)]
struct InputKeys {
    entered: Option<String>,
    /// The text after a paste, which the caret stays before.
    tail: Option<String>,
    to_last_tag: bool,
}

/// What a tags input keeps between frames.
#[derive(Clone, Debug, Default)]
struct Memory {
    /// The committed tags while the caller does not give them, and the focus of the edit.
    baseline: Baseline<Vec<String>>,
    text: String,
    /// The tag the field refused and the input text that still holds it.
    attempt: Option<(String, String)>,
    edit: Option<OpenEdit>,
    input_focused: bool,
    editor_focused: bool,
    /// The text edit of the tag being edited.
    editor_id: Option<Id>,
    composing: bool,
    /// The tag to focus once an edit has ended by a key.
    focus_tag: Option<usize>,
}

/// A field for a list of free-text values, as ui-components' `TagsInput` (RC-TAGS-INPUT-1):
/// typed text becomes a tag on Enter, on a delimiter (a comma by default) or when pasted as a
/// list, and shows as a tag before the input. A tag the field refuses (past
/// [`TagsInput::max_values`], a duplicate, or refused by [`TagsInput::validate_tag`]) stays in the
/// input and the field shows why. Each added, removed or edited tag commits.
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// # let mut labels = vec![String::from("draft")];
/// use rusty_components::TagsInput;
/// let field = TagsInput::new("Labels", &mut labels).placeholder("Add a label").show(ui);
/// if let Some(saved) = field.committed {
///     // Save `saved`.
/// }
/// # });
/// ```
#[must_use = "show it with `.show(ui)`"]
pub struct TagsInput<'a> {
    options: FieldOptions,
    value: &'a mut Vec<String>,
    committed: Option<&'a [String]>,
    text: Option<&'a mut String>,
    placeholder: Option<String>,
    rules: TagRules<'a>,
    add_on_blur: bool,
    allows_editing: bool,
}

/// What [`TagsInput::show`] reports.
pub struct TagsInputResponse {
    /// The text input's response.
    pub response: Response,
    /// The tags changed this frame: added, removed, edited or restored.
    pub changed: bool,
    /// The tags a change committed this frame (`onCommit`); a restore commits nothing.
    pub committed: Option<Vec<String>>,
    /// The restore button put the committed tags back this frame.
    pub restored: bool,
    /// The tags differ from the committed tags.
    pub dirty: bool,
    /// The validation the field shows.
    pub validation: Validation,
}

impl fmt::Debug for TagsInputResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TagsInputResponse")
            .field("changed", &self.changed)
            .field("committed", &self.committed)
            .field("restored", &self.restored)
            .field("dirty", &self.dirty)
            .field("validation", &self.validation)
            .finish_non_exhaustive()
    }
}

impl<'a> TagsInput<'a> {
    /// A field named `label` editing the tags in `value`. Unless [`Self::committed`] says
    /// otherwise, the tags it first shows are committed, and each change commits.
    pub fn new(label: impl Into<String>, value: &'a mut Vec<String>) -> Self {
        Self {
            options: FieldOptions::new(label.into()),
            value,
            committed: None,
            text: None,
            placeholder: None,
            rules: TagRules {
                delimiters: vec![",".to_owned()],
                max_values: None,
                allows_duplicates: false,
                duplicate_match: DuplicateMatch::Similar,
                validate: None,
            },
            add_on_blur: false,
            allows_editing: false,
        }
    }

    field_option_setters!();

    /// The committed tags, which the caller controls: the field is dirty while the tags differ.
    pub fn committed(mut self, committed: &'a [String]) -> Self {
        self.committed = Some(committed);
        self
    }

    /// The text typed in the input and not yet added, controlled (`inputValue`).
    pub fn text(mut self, text: &'a mut String) -> Self {
        self.text = Some(text);
        self
    }

    /// A hint in the empty input.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// The text that ends a tag besides Enter and a pasted line break; a comma by default.
    pub fn delimiters(mut self, delimiters: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.rules.delimiters = delimiters.into_iter().map(Into::into).collect();
        self
    }

    /// The most tags the field takes; a tag past it is refused.
    pub fn max_values(mut self, max_values: usize) -> Self {
        self.rules.max_values = Some(max_values);
        self
    }

    /// Accepts a tag equal to one the field already holds.
    pub fn allows_duplicates(mut self, allows: bool) -> Self {
        self.rules.allows_duplicates = allows;
        self
    }

    /// When two tags are duplicates; similar (case and accents aside) by default.
    pub fn duplicate_match(mut self, duplicate_match: DuplicateMatch) -> Self {
        self.rules.duplicate_match = duplicate_match;
        self
    }

    /// Checks a tag before it is added: a returned message refuses it.
    pub fn validate_tag(mut self, validate: impl Fn(&str) -> Option<String> + 'a) -> Self {
        self.rules.validate = Some(Box::new(validate));
        self
    }

    /// Adds the typed text as tags when focus leaves the field.
    pub fn add_on_blur(mut self, add_on_blur: bool) -> Self {
        self.add_on_blur = add_on_blur;
        self
    }

    /// Lets the reader edit a tag in place: Enter or F2 on a focused tag, or a double click
    /// (RC-TAGS-INPUT-2).
    pub fn allows_editing(mut self, allows: bool) -> Self {
        self.allows_editing = allows;
        self
    }

    /// Draws the field and reports what happened.
    pub fn show(self, ui: &mut Ui) -> TagsInputResponse {
        let (field, salt) = self.options.field();
        let enabled = self.options.enabled && ui.is_enabled();
        ui.add_enabled_ui(enabled, |ui| {
            field
                .show(ui, salt, |ui, context| self.control(ui, context, enabled))
                .inner
        })
        .inner
    }

    /// Reads the input's keys and paste before the text edit sees them (RC-TAGS-INPUT-1.4):
    /// Enter enters the text, or with nothing typed goes on to the form around the field; a
    /// paste the rules split enters its tags; Backspace in an empty input and Left at its start
    /// go to the last tag.
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "egui's input events: this reads only the ones it names, and egui adds more"
    )]
    fn input_keys(
        &self,
        ui: &Ui,
        input_id: Id,
        text: &str,
        (reads_keys, composing): (bool, &mut bool),
    ) -> InputKeys {
        let mut keys = InputKeys::default();
        let entry = CommitRule {
            plain_enter: true,
            ..CommitRule::default()
        };
        if commit_keys(ui, reads_keys, composing, entry).enter {
            if text.trim().is_empty() {
                crate::form::request_submit(ui);
            } else {
                keys.entered = Some(text.to_owned());
            }
        }
        if !reads_keys {
            return keys;
        }
        let caret_at_start = TextEditState::load(ui.ctx(), input_id)
            .and_then(|state| state.cursor.char_range())
            .is_none_or(|range| range.primary.index.0 == 0 && range.secondary.index.0 == 0);
        let events = ui.input(|input| input.events.clone());
        let mut drop_paste = false;
        for event in &events {
            match event {
                Event::Key {
                    key: Key::Backspace,
                    pressed: true,
                    // A key held to clear the text stops here.
                    repeat: false,
                    modifiers,
                    ..
                } if modifiers.is_none() && text.is_empty() => keys.to_last_tag = true,
                Event::Key {
                    key: Key::ArrowLeft,
                    pressed: true,
                    modifiers,
                    ..
                } if modifiers.is_none() && caret_at_start => keys.to_last_tag = true,
                Event::Paste(pasted) if self.rules.splits(pasted) => {
                    let (start, end) = selection_bytes(ui, input_id, text);
                    keys.entered = Some(format!(
                        "{}{pasted}{}",
                        text.get(..start).unwrap_or_default(),
                        text.get(end..).unwrap_or_default()
                    ));
                    keys.tail = Some(text.get(end..).unwrap_or_default().to_owned());
                    drop_paste = true;
                }
                _ => {}
            }
        }
        if drop_paste {
            ui.input_mut(|input| {
                input
                    .events
                    .retain(|event| !matches!(event, Event::Paste(_)));
            });
        }
        if keys.entered.is_some() {
            ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter));
        }
        keys.to_last_tag &= !self.value.is_empty();
        if keys.to_last_tag {
            ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::ArrowLeft));
        }
        keys
    }

    /// Opens an edit of the tag at `opened`, else follows the open edit's `draft`: a new draft
    /// clears the refusal it had.
    fn follow_edit(&self, memory: &mut Memory, opened: Option<usize>, draft: Option<String>) {
        if let Some(index) = opened
            && let Some(tag) = self.value.get(index)
        {
            memory.edit = Some(OpenEdit {
                index,
                tag: tag.clone(),
                draft: tag.clone(),
                issue: None,
                focus: true,
            });
        } else if let Some(edit) = memory.edit.as_mut() {
            edit.focus = false;
            if let Some(draft) = draft
                && draft != edit.draft
            {
                edit.draft = draft;
                edit.issue = None;
            }
        }
    }

    /// Commits the tags when `commits`, kept as the committed ones unless the caller keeps those.
    /// Gives the tags committed now, if any, and the committed tags after it.
    fn commit(
        &self,
        memory: &mut Memory,
        commits: bool,
        committed: Vec<String>,
    ) -> (Option<Vec<String>>, Vec<String>) {
        if !commits {
            return (None, committed);
        }
        let value = self.value.clone();
        if self.committed.is_some() {
            return (Some(value), committed);
        }
        memory.baseline.keep(&value);
        (Some(value.clone()), value)
    }

    /// The restore button in `rect`: a press restores the committed tags. Tells whether it did.
    fn restore(&mut self, ui: &mut Ui, id: Id, rect: Rect, committed: &[String]) -> bool {
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        let pressed =
            restore_button(&mut child, id, &self.options.label, self.options.size).clicked();
        if pressed {
            committed.clone_into(self.value);
        }
        pressed
    }

    /// Enters `entered` as tags by the rules, the last kept as text when `keep_last`; the input
    /// keeps what is left, and a refused tag is remembered with it. Gives whether tags were
    /// added and whether one was refused.
    fn enter(
        &mut self,
        memory: &mut Memory,
        text: &mut String,
        entered: &str,
        keep_last: bool,
    ) -> (bool, bool) {
        let entry = self.rules.resolve(entered, keep_last, self.value);
        let added = !entry.added.is_empty();
        self.value.extend(entry.added.iter().cloned());
        text.clone_from(&entry.input);
        memory.attempt = entry.rejected.map(|tag| (tag, entry.input.clone()));
        (added, memory.attempt.is_some())
    }

    /// Ends the open `edit` (RC-TAGS-INPUT-2.2): an accepted draft replaces its tag, unless the
    /// rules refuse it, which by a key keeps the edit open with the issue; by a key the tag then
    /// takes the focus. Gives whether the tags changed and whether a refusal shows.
    fn finish_edit(
        &mut self,
        ui: &Ui,
        memory: &mut Memory,
        edit: &OpenEdit,
        (accept, by_key): (bool, bool),
        tags_id: Id,
    ) -> (bool, bool) {
        let result = if accept {
            self.rules.replace(self.value, edit.index, &edit.draft)
        } else {
            Ok(None)
        };
        match result {
            Ok(next) => {
                memory.edit = None;
                if by_key {
                    memory.focus_tag = Some(edit.index);
                    ui.ctx().request_repaint();
                }
                let changed = next.is_some();
                if let Some(next) = next {
                    *self.value = next;
                }
                (changed, false)
            }
            Err(issue) if by_key => {
                if let Some(open) = memory.edit.as_mut() {
                    open.issue = Some(issue);
                }
                ui.memory_mut(|m| m.request_focus(tags_id.with(("editor", edit.index))));
                (false, true)
            }
            Err(_) => {
                memory.edit = None;
                (false, false)
            }
        }
    }

    fn control(
        mut self,
        ui: &mut Ui,
        context: &FieldContext,
        enabled: bool,
    ) -> (TagsInputResponse, FieldReport) {
        let theme = Theme::of(ui);
        let memory_id = context.id.with("tags");
        let input_id = context.control_id;
        let tags_id = context.id.with("tag-list");
        let mut memory: Memory = crate::form::kept(ui, memory_id).unwrap_or_default();
        let committed = memory.baseline.begin(
            self.value,
            self.committed.map(<[String]>::to_vec),
            ui.memory(|memory| memory.has_focus(input_id)),
        );
        let locked = self.options.read_only || !enabled;
        let mut text = self
            .text
            .as_deref()
            .cloned()
            .unwrap_or_else(|| memory.text.clone());
        // An edit whose tag left its place, or a field that stopped being editable, ends.
        if memory.edit.as_ref().is_some_and(|edit| {
            locked || !self.allows_editing || self.value.get(edit.index) != Some(&edit.tag)
        }) {
            memory.edit = None;
        }
        let mut changed = false;
        let mut commit = false;
        let mut reveal = false;
        let mut focus_input = false;
        let mut focus_tag: Option<usize> = memory.focus_tag.take();

        // The input's keys and paste, read before the text edit sees them (RC-TAGS-INPUT-1.4).
        let reads_keys = memory.input_focused && !locked;
        let keys = self.input_keys(ui, input_id, &text, (reads_keys, &mut memory.composing));
        if keys.to_last_tag {
            focus_tag = Some(self.value.len() - 1);
        }
        let mut enter_text = keys.entered;
        let mut tail = keys.tail;

        // The tag editor's keys: Enter accepts, Escape restores the tag (RC-TAGS-INPUT-2.2).
        let mut finish = editor_keys(ui, &memory);

        // The frame: `padding: 2px 4px 2px 6px`, tags and input `height: control-height - 6px`,
        // the input `min-width: 80px; padding: 0 2px`, wrapping onto more lines.
        let size = self.options.size;
        let control_height = size.control_height(theme.tokens);
        let inner_height = control_height - 6.0;
        let restore_space = if self.options.show_restore_button && !locked {
            crate::field_value::smaller(size).control_height(theme.tokens) + 4.0
        } else {
            0.0
        };
        let width = (ui.available_width() - restore_space).max(120.0);
        let top_left = ui.cursor().min;
        let inner_left = top_left.x + 6.0;
        let inner_width = width - 10.0;
        let tag_font = match size {
            Size::Xs | Size::Sm => theme.tokens.font_size_2xs,
            Size::Md | Size::Lg => theme.tokens.font_size_sm,
        };
        let look = TagLook {
            height: inner_height,
            pad: 8.0,
            font: theme.font(tag_font, Weight::Regular),
        };
        let frame_slot = ui.painter().add(Shape::Noop);
        let remembered: f32 = ui
            .data(|data| data.get_temp(memory_id.with("height")))
            .unwrap_or(control_height);
        let frame_hit = ui.interact(
            Rect::from_min_size(top_left, vec2(width, remembered)),
            context.id.with("frame"),
            Sense::CLICK,
        );
        if frame_hit.clicked() && enabled {
            focus_input = true;
        }

        let tags: Vec<Tag> = self
            .value
            .iter()
            .enumerate()
            .map(|(index, text)| {
                let shown = if text.trim().is_empty() {
                    "Empty".to_owned()
                } else {
                    text.clone()
                };
                Tag::new(index.to_string(), shown).disabled(!enabled)
            })
            .collect();
        let mut draft = memory.edit.as_ref().map(|edit| edit.draft.clone());
        let edit_focus = memory.edit.as_ref().is_some_and(|edit| edit.focus);
        let edit_invalid = memory
            .edit
            .as_ref()
            .is_some_and(|edit| edit.issue.is_some());
        let edit_index = memory.edit.as_ref().map(|edit| edit.index);
        let mut layout = TagsLayout {
            id: tags_id,
            tags: &tags,
            look: &look,
            tone: Tone::Neutral,
            removable: !locked && memory.edit.is_none(),
            selection_mode: SelectionMode::None,
            enabled,
            wrap_ends: false,
            editing: match (edit_index, draft.as_mut()) {
                (Some(index), Some(draft)) => Some(TagEditing {
                    index,
                    draft,
                    invalid: edit_invalid,
                    focus: edit_focus,
                }),
                _ => None,
            },
            editable: self.allows_editing && !locked,
            focus_after_remove: Some(input_id),
        };
        let widths = layout.widths(ui, inner_width);
        let places = flow(
            pos2(inner_left, top_left.y + 3.0),
            inner_width,
            &widths,
            inner_height,
            GAP,
        );
        let mut none = BTreeSet::new();
        let outcome = layout.show(ui, &places, &mut none);
        if let Some(index) = focus_tag {
            if let Some(last) = tags.len().checked_sub(1) {
                // Reached by a key: the tag shows its focus ring.
                ui.data_mut(|data| data.insert_temp(tags_id.with("keyed"), true));
                ui.memory_mut(|m| m.request_focus(layout.tag_id(index.min(last))));
            } else {
                focus_input = true;
            }
        }

        // The input after the tags, on their last line when 80 pixels fit, else on a new one.
        let (mut x, mut y) = places
            .last()
            .map_or((inner_left, top_left.y + 3.0), |last| {
                (last.max.x + GAP, last.min.y)
            });
        if inner_left + inner_width - x < 80.0 {
            x = inner_left;
            y += inner_height + GAP;
        }
        let input_rect = Rect::from_min_max(
            pos2(x + 2.0, y),
            pos2(inner_left + inner_width - 2.0, y + inner_height),
        );
        let font = theme.control_font(size, Weight::Regular);
        let line = crate::common::edit_line(ui, &font);
        let text_color = if enabled { theme.text() } else { theme.muted() };
        let hint = self
            .placeholder
            .as_ref()
            .map(|placeholder| crate::common::placeholder(ui, placeholder, &font, theme.muted()));
        crate::common::typing::before_edit(ui, input_id, &text);
        let before = text.clone();
        let mut child = ui.new_child(UiBuilder::new().max_rect(Rect::from_center_size(
            input_rect.center(),
            vec2(input_rect.width(), line),
        )));
        let look_text = BareText {
            id: input_id,
            font: &font,
            color: text_color,
            width: input_rect.width(),
            hint: hint.as_ref(),
            enabled,
        };
        let input = if locked {
            bare_edit(TextEdit::singleline(&mut before.as_str()), &look_text)
                .return_key(None)
                .show(&mut child)
                .response
                .response
        } else {
            bare_edit(TextEdit::singleline(&mut text), &look_text)
                .return_key(None)
                .show(&mut child)
                .response
                .response
        };
        let bottom = input_rect
            .max
            .y
            .max(places.iter().map(|rect| rect.max.y).fold(0.0, f32::max))
            + 3.0;
        let frame_rect = Rect::from_min_max(
            top_left,
            pos2(top_left.x + width, bottom.max(top_left.y + control_height)),
        );
        ui.data_mut(|data| data.insert_temp(memory_id.with("height"), frame_rect.height()));
        crate::common::reveal_focus_at(&input, frame_rect);

        // Typing a delimiter adds what comes before it as tags.
        // A text assistive technology sets has no focus, so no Enter to come: it is entered whole.
        let set = text != before && !input.has_focus() && !text.trim().is_empty();
        if set || text != before && !memory.composing && self.rules.splits(&text) {
            enter_text = Some(text.clone());
        }
        if let Some(entered) = enter_text.take() {
            let keep_last =
                !set && entered == text && self.rules.splits(&entered) && entered != before;
            if keep_last {
                let (_, caret) = selection_bytes(ui, input_id, &text);
                tail = text.get(caret..).map(str::to_owned);
            }
            let (added, refused) = self.enter(&mut memory, &mut text, &entered, keep_last);
            stay_before(ui, input_id, &text, tail.as_deref());
            changed |= added;
            commit |= added;
            reveal |= refused;
        }

        // The tags' outcome: removal, the arrow back to the input, opening an edit.
        if !outcome.removed.is_empty() && !locked {
            remove_tags(self.value, &outcome.removed);
            changed = true;
            commit = true;
        }
        if outcome.leave_end {
            focus_input = true;
        }
        let opened = outcome.open_edit.filter(|_| self.allows_editing && !locked);
        self.follow_edit(&mut memory, opened, draft);
        let editor_focused = outcome.editor.as_ref().is_some_and(Response::has_focus);
        if finish.is_none() && memory.editor_focused && !editor_focused && memory.edit.is_some() {
            // Leaving the editor accepts the draft, or restores the tag when it is refused.
            finish = Some((true, false));
        }
        if let Some(finish) = finish
            && let Some(edit) = memory.edit.clone()
        {
            let (edited, refused) = self.finish_edit(ui, &mut memory, &edit, finish, tags_id);
            changed |= edited;
            commit |= edited;
            reveal |= refused;
        }

        // The restore button after the frame, while the tags differ from the committed ones.
        let dirty_before = !locked && *self.value != committed;
        let restored = self.options.show_restore_button
            && dirty_before
            && enabled
            && self.restore(
                ui,
                context.id,
                Rect::from_min_size(
                    pos2(top_left.x + width + 4.0, top_left.y),
                    vec2(restore_space, control_height),
                ),
                &committed,
            );
        if restored {
            memory.edit = None;
            changed = true;
            focus_input = true;
        }
        if focus_input {
            ui.memory_mut(|m| m.request_focus(input_id));
        }

        let input_focused = input.has_focus();
        let focus_within = input_focused || outcome.focused || editor_focused;
        if memory.baseline.focus_within
            && !focus_within
            && self.add_on_blur
            && !locked
            && !text.trim().is_empty()
        {
            let entered = text.clone();
            let (added, refused) = self.enter(&mut memory, &mut text, &entered, false);
            changed |= added;
            commit |= added;
            reveal |= refused;
        }

        // Validation: a refused entry, else a refused edit, else a repeated given tag.
        let rejection = memory
            .attempt
            .as_ref()
            .filter(|(_, held)| *held == text)
            .and_then(|(tag, _)| self.rules.check(tag, self.value));
        let edit_issue = memory.edit.as_ref().and_then(|edit| edit.issue.clone());
        let issue = rejection
            .or(edit_issue)
            .or_else(|| self.rules.check_given(self.value));
        let shown = validation_shown(
            ui,
            context.id,
            self.options.validation_mode,
            changed,
            focus_within,
        ) || reveal;
        if reveal {
            ui.data_mut(|data| data.insert_temp(context.id.with("shown"), (true, focus_within)));
        }
        let (validation, actual) = crate::form::split(
            shown,
            Validation::decide(
                self.options.required,
                self.value.iter().all(|tag| tag.trim().is_empty()),
                issue.into_iter().collect(),
                false,
            ),
        );

        let (committed_value, committed_now) =
            self.commit(&mut memory, commit && !locked, committed);
        let dirty = !locked && *self.value != committed_now;
        ui.painter().set(
            frame_slot,
            Shape::Vec(frame_shapes(
                frame_rect,
                rusty_theme::radius(theme.tokens.radius),
                &theme,
                FrameState {
                    focused: focus_within && enabled,
                    dirty,
                    status: validation.status,
                    read_only: self.options.read_only,
                    disabled: !enabled,
                },
            )),
        );
        ui.allocate_rect(
            Rect::from_min_max(
                top_left,
                pos2(top_left.x + width + restore_space, frame_rect.max.y),
            ),
            Sense::hover(),
        );
        let label = strings::selected_values(&self.options.label);
        ui.ctx().accesskit_node_builder(tags_id, |node| {
            node.set_role(accesskit::Role::Grid);
            node.set_label(label);
        });

        memory.input_focused = input_focused;
        memory.editor_focused = editor_focused;
        memory.editor_id = outcome.editor.as_ref().map(|editor| editor.id);
        memory.baseline.focus_within = focus_within;
        if let Some(controlled) = self.text.as_deref_mut() {
            controlled.clone_from(&text);
        }
        memory.text = text;
        ui.data_mut(|data| data.insert_temp(memory_id, memory));

        let mut response = input;
        if changed {
            response.mark_changed();
            ui.ctx().request_repaint();
        }
        let report = FieldReport {
            validation: validation.clone(),
            note: None,
            control_id: Some(input_id),
            read_only: self.options.read_only,
            actual,
            focus_id: None,
        };
        (
            TagsInputResponse {
                response,
                changed,
                committed: committed_value,
                restored,
                dirty,
                validation,
            },
            report,
        )
    }
}

/// Leaves the caret before `tail`, the text that followed it, where `text` still ends with it
/// (RC-TAGS-INPUT-1.2, 1.5).
fn stay_before(ui: &Ui, id: Id, text: &str, tail: Option<&str>) {
    if let Some(tail) = tail {
        let before = text.strip_suffix(tail).unwrap_or(text);
        set_caret(ui, id, before.chars().count());
    }
}

/// The input's selection as byte offsets, or the end of the text.
fn selection_bytes(ui: &Ui, id: Id, text: &str) -> (usize, usize) {
    let byte = |chars: usize| {
        text.char_indices()
            .nth(chars)
            .map_or(text.len(), |(at, _)| at)
    };
    TextEditState::load(ui.ctx(), id)
        .and_then(|state| state.cursor.char_range())
        .map_or((text.len(), text.len()), |range| {
            let (a, b) = (range.primary.index.0, range.secondary.index.0);
            (byte(a.min(b)), byte(a.max(b)))
        })
}

/// The tag editor's keys (RC-TAGS-INPUT-2.2): Enter accepts the edit and Escape restores the
/// tag, both keeping the focus. Gives whether the edit is kept and the focus stays.
fn editor_keys(ui: &Ui, memory: &Memory) -> Option<(bool, bool)> {
    if let Some(editor) = memory.editor_id {
        crate::common::typing::settle_composition(ui.ctx(), editor);
    }
    if !memory.editor_focused || memory.edit.is_none() {
        return None;
    }
    ui.input_mut(|input| {
        if input.consume_key(Modifiers::NONE, Key::Enter) {
            Some((true, true))
        } else if input.consume_key(Modifiers::NONE, Key::Escape) {
            Some((false, true))
        } else {
            None
        }
    })
}

/// Removes the tags whose keys, their places, a press removed.
fn remove_tags(value: &mut Vec<String>, removed: &[String]) {
    let removed: BTreeSet<usize> = removed.iter().filter_map(|key| key.parse().ok()).collect();
    let mut index = 0;
    value.retain(|_| {
        let keep = !removed.contains(&index);
        index += 1;
        keep
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules() -> TagRules<'static> {
        TagRules {
            delimiters: vec![",".to_owned()],
            max_values: None,
            allows_duplicates: false,
            duplicate_match: DuplicateMatch::Similar,
            validate: None,
        }
    }

    // RC-TAGS-INPUT-1.2: delimiters and line breaks split; the text after the last stays.
    #[test]
    fn resolve_splits_and_keeps_the_last_part() {
        let entry = rules().resolve("red, green\nblue,te", true, &[]);
        assert_eq!(entry.added, ["red", "green", "blue"]);
        assert_eq!(entry.input, "te");
        assert_eq!(entry.rejected, None);
    }

    // RC-TAGS-INPUT-1.3: duplicates by case and accents stay in the input, joined.
    #[test]
    fn resolve_keeps_refused_tags() {
        let held = vec!["Café".to_owned()];
        let entry = rules().resolve("cafe, tea", false, &held);
        assert_eq!(entry.added, ["tea"]);
        assert_eq!(entry.input, "cafe");
        assert_eq!(entry.rejected.as_deref(), Some("cafe"));
        let mut exact = rules();
        exact.duplicate_match = DuplicateMatch::Exact;
        assert_eq!(exact.resolve("cafe", false, &held).added, ["cafe"]);
    }

    // RC-TAGS-INPUT-2.2: an edit is checked against the other tags; empty removes the tag.
    #[test]
    fn replace_checks_against_the_others() {
        let value = vec!["a".to_owned(), "b".to_owned()];
        assert_eq!(rules().replace(&value, 0, " a "), Ok(None));
        assert_eq!(
            rules().replace(&value, 0, ""),
            Ok(Some(vec!["b".to_owned()]))
        );
        rules()
            .replace(&value, 0, "B")
            .expect_err("a replacement the rules refuse fails");
        assert_eq!(
            rules().replace(&value, 0, "c"),
            Ok(Some(vec!["c".to_owned(), "b".to_owned()]))
        );
    }

    // RC-TAGS-INPUT-1.3: the first repeated tag is reported, and a paste is checked against the
    // tags it added itself, up to the most values. Each tag is folded once, not once per pair:
    // 20,000 tags would take minutes.
    #[test]
    fn many_tags_are_each_compared_once() {
        let many: Vec<String> = (0..20_000).map(|at| format!("tag {at}")).collect();
        assert_eq!(rules().check_given(&many), None);
        let mut repeated = many;
        repeated.extend(["TAG 7".to_owned(), "tag 3".to_owned()]);
        assert_eq!(
            rules().check_given(&repeated),
            Some(Issue::error(strings::duplicate_value("TAG 7")))
        );
        let entry = rules().resolve(&repeated.join(","), false, &["Tag 0".to_owned()]);
        assert_eq!(entry.added.len(), 19_999);
        assert_eq!(entry.input, "tag 0,TAG 7,tag 3");
        let mut few = rules();
        few.max_values = Some(3);
        assert_eq!(
            few.resolve("b,B,c,d", false, &["a".to_owned()]).added,
            ["b", "c"]
        );
    }
}
