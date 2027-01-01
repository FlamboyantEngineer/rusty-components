//! Combobox: a text input with a list of suggestions, picking one option or several shown as
//! chips (`specs/COMBOBOX.md`).

mod field;

use std::borrow::Cow;

use egui::{
    Align, Event, Id, ImeEvent, Key, Layout, Modifiers, Rect, Response, Sense, Shape, Ui,
    UiBuilder, Vec2, WidgetInfo, accesskit::Role, pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

pub use field::{ComboboxField, ComboboxFieldResponse};

use crate::common::access::accesskit_node;
use crate::common::memory;
use crate::common::part::str_part;
use crate::common::text_edit::{BareText, select_chars};
use crate::common::{access::Describe as _, setters};
use crate::{
    Glyph, MatchOptions, PickerEntry, PickerOption, Spinner, TextMatchQuery,
    common::{focus_visible, press::pressed_on},
    field::{FrameState, ValidationStatus, set_control_frame},
    overlay::out_of_sight,
    picker::{
        Row, RowKey, chips, entry_rows, filtered_entries, fold_case, list, may_open,
        picker_options, small_corner, toggle_id,
    },
    strings,
};

/// The look of a combobox (`variant`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ComboboxVariant {
    /// A plain field.
    #[default]
    Default,
    /// A search field: a leading magnifying glass.
    Search,
}

/// When the list opens (`menuTrigger`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MenuTrigger {
    /// As the reader types (the default).
    #[default]
    Input,
    /// When the input takes focus, and as the reader types.
    Focus,
    /// Only on Arrow Down, Arrow Up or the button.
    Manual,
}

/// Why the value changed (`ComboboxChangeReason`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ComboboxChangeReason {
    /// An option was picked.
    Select,
    /// A chip was removed.
    Remove,
    /// The clear button, or the text of a single combobox emptied.
    Clear,
}

/// Why the typed text changed (`ComboboxInputChangeReason`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ComboboxInputChangeReason {
    /// The reader typed, inline completion included.
    Input,
    /// The clear button.
    Clear,
    /// The combobox wrote it: the chosen label after a pick, or the text reverted on leaving.
    Sync,
}

/// Why the list opened or closed (`ComboboxOpenChangeReason`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ComboboxOpenChangeReason {
    /// Typing opened it.
    Input,
    /// Focus opened it.
    Focus,
    /// The arrow keys or the button opened it.
    Manual,
    /// A pick or an added option closed it.
    Select,
    /// Escape, the button or leaving the field closed it.
    Dismiss,
    /// The field turned disabled or read-only.
    Lock,
}

/// What a combobox holds: one picked id, or several, in the order picked.
pub type ComboboxValue<'a> = crate::PickValue<'a>;

/// What a combobox reports after a pass.
#[derive(Debug)]
pub struct ComboboxResponse {
    /// The text input.
    pub response: Response,
    /// Why the value changed this pass, if it did (`onChange`).
    pub changed: Option<ComboboxChangeReason>,
    /// Why the text changed this pass, if it did (`onInputChange`).
    pub input_changed: Option<ComboboxInputChangeReason>,
    /// Whether the list opened (`true`) or closed this pass, and why (`onOpenChange`).
    pub open_changed: Option<(bool, ComboboxOpenChangeReason)>,
    /// Text the reader asked to add as an option (`onCreateOption`).
    pub created: Option<String>,
    /// The text in the input after this pass.
    pub input: String,
    /// Whether the list is open after this pass.
    pub open: bool,
    /// The chosen ids after this pass.
    pub value: Vec<String>,
    /// The whole field, buttons included.
    pub rect: Rect,
}

/// What a combobox keeps between passes.
#[derive(Clone, Debug, Default)]
struct Memory {
    text: Option<String>,
    /// The text the reader typed, which filters the list; `None` while the input shows a label
    /// the combobox wrote.
    query: Option<String>,
    /// A single value as the last pass left it, to tell when the host sets another.
    left_value: Option<String>,
    open: bool,
    highlight: Option<RowKey>,
    scroll_to_highlight: bool,
    focused: bool,
    /// The options of the current value, as they were last listed (RC-COMBOBOX-3.7).
    known: Vec<PickerOption>,
    frame_height: Option<f32>,
}

impl Memory {
    /// Remembers `option` as it is listed now, for when a search no longer lists it.
    fn remember(&mut self, option: &PickerOption) {
        match self.known.iter_mut().find(|known| known.id == option.id) {
            Some(known) if known == option => {}
            Some(known) => known.clone_from(option),
            None => self.known.push(option.clone()),
        }
    }

    /// Remembers the options of the current value, `ids` in `all`, and only those.
    fn keep_chosen(&mut self, ids: &[String], all: &[PickerEntry]) {
        self.known.retain(|option| ids.contains(&option.id));
        for id in ids {
            if let Some(option) = picker_options(all).find(|option| option.id == *id) {
                self.remember(option);
            }
        }
    }
}

/// The source of the suggestions.
enum Source<'a> {
    /// The combobox filters these by the typed text (`defaultItems`).
    Filtered(Vec<PickerEntry>),
    /// The caller filtered these (`items`).
    Given(Vec<PickerEntry>),
    /// Filtered as well, and built only for a list that is open or can open now.
    Built(Box<dyn FnOnce() -> Vec<PickerEntry> + 'a>),
}

impl Source<'_> {
    /// The source with its options built where the list of the combobox `id` is open or can open in
    /// this pass, and whether they are not (RC-COMBOBOX-2.9).
    fn built(self, ctx: &egui::Context, memory: &Memory, (id, input_id): (Id, Id)) -> (Self, bool) {
        let Self::Built(build) = self else {
            return (self, false);
        };
        let parts = [input_id, id.with("toggle"), id.with("frame")];
        let needed =
            memory.open || memory.query.is_some() || parts.iter().any(|part| may_open(ctx, *part));
        let options = if needed { build() } else { Vec::new() };
        (Self::Filtered(options), !needed)
    }
}

use crate::picker::list::Header;

/// A text input with a list of suggestions (RC-COMBOBOX-1 to RC-COMBOBOX-6). Name it with
/// [`Combobox::label`], or put it in a [`ComboboxField`].
#[must_use = "show it with `.show(ui)`"]
pub struct Combobox<'a> {
    id_salt: egui::IdSalt,
    value: ComboboxValue<'a>,
    source: Source<'a>,
    input: Option<&'a mut String>,
    label: String,
    placeholder: Option<String>,
    variant: ComboboxVariant,
    size: Size,
    width: Option<f32>,
    enabled: bool,
    read_only: bool,
    invalid: bool,
    dirty: bool,
    loading: bool,
    menu_trigger: MenuTrigger,
    allows_custom_value: bool,
    allows_empty_collection: bool,
    allows_create: bool,
    auto_highlight: bool,
    completes_inline: bool,
    highlight_matches: bool,
    empty_state: Option<String>,
    known_options: Vec<PickerOption>,
    list_header: Option<Header<'a>>,
    control_id: Option<Id>,
}

impl<'a> Combobox<'a> {
    /// A combobox keyed by `id_salt`, holding `value`.
    pub fn new(id_salt: impl std::hash::Hash + std::fmt::Debug, value: ComboboxValue<'a>) -> Self {
        Self {
            id_salt: egui::IdSalt::new(id_salt),
            value,
            source: Source::Filtered(Vec::new()),
            input: None,
            label: String::new(),
            placeholder: None,
            variant: ComboboxVariant::Default,
            size: Size::Md,
            width: None,
            enabled: true,
            read_only: false,
            invalid: false,
            dirty: false,
            loading: false,
            menu_trigger: MenuTrigger::Input,
            allows_custom_value: false,
            allows_empty_collection: true,
            allows_create: false,
            auto_highlight: false,
            completes_inline: false,
            highlight_matches: false,
            empty_state: None,
            known_options: Vec::new(),
            list_header: None,
            control_id: None,
        }
    }

    /// A combobox picking one option into `value`.
    pub fn single(
        id_salt: impl std::hash::Hash + std::fmt::Debug,
        value: &'a mut Option<String>,
    ) -> Self {
        Self::new(id_salt, ComboboxValue::Single(value))
    }

    /// A combobox picking several options into `values`, shown as chips.
    pub fn multiple(
        id_salt: impl std::hash::Hash + std::fmt::Debug,
        values: &'a mut Vec<String>,
    ) -> Self {
        Self::new(id_salt, ComboboxValue::Multiple(values))
    }

    setters! {
        /// Suggestions the combobox filters by the typed text (`defaultItems`, RC-COMBOBOX-2.2).
        default_items(entries: impl IntoIterator<Item = impl Into<PickerEntry>>) => source =
            Source::Filtered(entries.into_iter().map(Into::into).collect());
        /// Suggestions shown as given, which the caller filters from the typed text (`items`).
        items(entries: impl IntoIterator<Item = impl Into<PickerEntry>>) => source =
            Source::Given(entries.into_iter().map(Into::into).collect());
        /// As [`Self::default_items`], built by `build` only while the list is open or a press or key
        /// can open it, so that a closed combobox over thousands of options costs nothing. Give the
        /// chosen option with [`Self::known_options`], which names it meanwhile
        /// (RC-COMBOBOX-2.9).
        default_items_with(build: impl FnOnce() -> Vec<PickerEntry> + 'a) => source =
            Source::Built(Box::new(build));
        /// Holds the typed text in `text` (`inputValue`); the combobox keeps it otherwise.
        input_value(text: &'a mut String) => input = Some(text);
        /// Names the input (`aria-label`).
        label(label: impl Into<String>) = label.into();
        /// Muted text while the input is empty.
        placeholder(placeholder: impl Into<String>) = Some(placeholder.into());
        /// The look (RC-COMBOBOX-1.2).
        variant(variant: ComboboxVariant) = variant;
        /// The size of the field and its list's rows.
        size(size: Size) = size;
        /// The width; 240 pixels by default (`.ui-combobox { width: 240px }`).
        width(width: f32) = crate::layout::bound(width);
        /// `false` disables it.
        enabled(enabled: bool) = enabled;
        /// Shows the value without letting it change.
        read_only(read_only: bool) = read_only;
        /// Marks it invalid.
        invalid(invalid: bool) = invalid;
    }

    /// Marks the frame dirty, as a field whose value differs from its committed one.
    pub(crate) fn dirty(mut self, dirty: bool) -> Self {
        self.dirty = dirty;
        self
    }

    setters! {
        /// The caller is still fetching suggestions: a busy indicator (`loadingState="loading"`).
        loading(loading: bool) = loading;
        /// When the list opens (RC-COMBOBOX-2.3).
        menu_trigger(trigger: MenuTrigger) = trigger;
        /// Keeps typed text that names no option (RC-COMBOBOX-2.5).
        allows_custom_value(allows: bool) = allows;
        /// `false` keeps the list closed while nothing matches.
        allows_empty_collection(allows: bool) = allows;
        /// Ends the list with a row that adds the typed text as an option, reported in
        /// [`ComboboxResponse::created`] (`onCreateOption`, RC-COMBOBOX-3.2).
        allows_create(allows: bool) = allows;
        /// Highlights the first match as the text changes (RC-COMBOBOX-3.3).
        auto_highlight(auto: bool) = auto;
        /// Completes the typed text with the first matching label (RC-COMBOBOX-3.4).
        completes_inline(completes: bool) = completes;
        /// Marks the typed terms in the option labels (RC-COMBOBOX-4.3).
        highlight_matches(highlight: bool) = highlight;
        /// What an empty list says, instead of "No results" (RC-COMBOBOX-5.4).
        empty_state(text: impl Into<String>) = Some(text.into());
        /// Options that name chosen ids the suggestions do not list now (RC-COMBOBOX-3.7).
        known_options(options: impl IntoIterator<Item = PickerOption>) =
            options.into_iter().collect();
        /// Controls above the list, such as filters (RC-COMBOBOX-5.5).
        list_header(header: impl FnOnce(&mut Ui) + 'a) = Some(Box::new(header));
    }

    /// The id the input takes, for a field that names it.
    pub(crate) fn control_id(mut self, id: Id) -> Self {
        self.control_id = Some(id);
        self
    }
}

/// The picked option of `id`: listed first, then the caller's known options, then remembered.
fn name_of<'o>(
    id: &str,
    listed: &'o [PickerEntry],
    known: &'o [PickerOption],
    remembered: &'o [PickerOption],
) -> Option<&'o PickerOption> {
    picker_options(listed)
        .find(|option| option.id == id)
        .or_else(|| known.iter().find(|option| option.id == id))
        .or_else(|| remembered.iter().find(|option| option.id == id))
}

/// A pass: the memory and the text it changes, and what it decided for the response.
struct Run {
    memory: Memory,
    text: String,
    changed: Option<ComboboxChangeReason>,
    input_changed: Option<ComboboxInputChangeReason>,
    open_changed: Option<(bool, ComboboxOpenChangeReason)>,
    created: Option<String>,
}

impl Run {
    /// Starts from what the last pass kept, with the caller's `input` before the kept text.
    fn new(memory: Memory, input: Option<&String>) -> Self {
        Self {
            text: input.or(memory.text.as_ref()).cloned().unwrap_or_default(),
            memory,
            changed: None,
            input_changed: None,
            open_changed: None,
            created: None,
        }
    }

    fn open(&mut self, open: bool, reason: ComboboxOpenChangeReason) {
        if self.memory.open != open {
            self.memory.open = open;
            self.open_changed = Some((open, reason));
            if !open {
                self.memory.highlight = None;
            }
        }
    }

    fn write(&mut self, new: String, reason: ComboboxInputChangeReason) {
        if self.text != new {
            self.text = new;
            self.input_changed = Some(reason);
        }
    }

    /// Takes a single value away.
    fn drop_single(&mut self, value: &mut ComboboxValue<'_>) {
        if let ComboboxValue::Single(value) = value
            && value.take().is_some()
        {
            self.changed = Some(ComboboxChangeReason::Clear);
        }
    }

    /// The keys while the input has focus (RC-COMBOBOX-2.4): arrows open the list or move its
    /// highlight, Enter and Tab pick the highlighted row, Enter without one picks the option the
    /// text names, else it closes the list, as `escape` does. Gives the row to pick and whether the list closes.
    fn list_keys(&mut self, ui: &Ui, rows: &[Row<'_>], escape: bool) -> (Option<RowKey>, bool) {
        let (down, up, enter, tab) = ui.input_mut(|input| {
            (
                input.consume_key(Modifiers::NONE, Key::ArrowDown),
                input.consume_key(Modifiers::NONE, Key::ArrowUp),
                crate::common::press::take(input, Modifiers::NONE, Key::Enter),
                input.key_pressed(Key::Tab),
            )
        });
        if down || up {
            // From the first or last row when the keys open the list.
            let was_open = self.memory.open;
            self.open(true, ComboboxOpenChangeReason::Manual);
            let from = self.memory.highlight.take().filter(|_| was_open);
            let step = if down { 1 } else { -1 };
            self.memory.highlight = crate::picker::step_key(rows, from.as_ref(), step).or(from);
            self.memory.scroll_to_highlight = true;
        }
        let mut highlight = self.memory.highlight.clone().filter(|_| self.memory.open);
        if enter
            && highlight.is_none()
            && self.memory.open
            && let Some(typed) = &self.memory.query
        {
            highlight = named_by(rows, typed).map(|option| RowKey::Option(option.id.clone()));
        }
        let close = self.memory.open && (escape || enter && highlight.is_none());
        (highlight.filter(|_| enter || tab), close)
    }

    /// Completes the typed text inline, with the caret at its end, by the rest of the first
    /// option of `source` it starts, selected so that typing on replaces it (RC-COMBOBOX-3.4),
    /// and highlights that option.
    fn complete_inline(
        &mut self,
        ui: &Ui,
        input_id: Id,
        output: &egui::text_edit::TextEditOutput,
        source: Option<&[PickerEntry]>,
    ) {
        let typed = self.text.chars().count();
        let caret = output.cursor_range.map(|range| range.primary.index.0);
        let Some((option, rest)) = source
            .and_then(|source| completion(source, &self.text))
            .filter(|_| caret == Some(typed))
        else {
            return;
        };
        self.memory.highlight = Some(RowKey::Option(option.id.clone()));
        if !rest.is_empty() {
            self.text.push_str(rest);
            select_chars(ui, input_id, typed..self.text.chars().count());
        }
    }

    /// Follows typing (RC-COMBOBOX-2.2): the typed `query` filters the list, which opens unless
    /// it opens by hand only; emptying the input clears a single value.
    fn follow_typing(
        &mut self,
        value: &mut ComboboxValue<'_>,
        query: String,
        before: &str,
        trigger: MenuTrigger,
    ) {
        self.memory.query = Some(query);
        if self.text != before {
            self.input_changed = Some(ComboboxInputChangeReason::Input);
        }
        if trigger != MenuTrigger::Manual {
            self.open(true, ComboboxOpenChangeReason::Input);
        }
        if self.text.is_empty() {
            self.drop_single(value);
        }
    }

    /// The toggle opens or closes the list.
    fn toggle(&mut self) {
        if self.memory.open {
            self.open(false, ComboboxOpenChangeReason::Dismiss);
        } else {
            self.open(true, ComboboxOpenChangeReason::Manual);
        }
    }

    /// Clears the input and a single value, and opens the list unless it opens by hand only.
    fn clear(&mut self, value: &mut ComboboxValue<'_>, trigger: MenuTrigger) {
        self.drop_single(value);
        self.write(String::new(), ComboboxInputChangeReason::Clear);
        self.memory.query = Some(String::new());
        if trigger != MenuTrigger::Manual {
            self.open(true, ComboboxOpenChangeReason::Input);
        }
    }

    /// Leaving the input or Escape closes the list and puts back the chosen `label`, or
    /// `keeps_text` that is custom, typed here or set by the host, which takes the place of the
    /// option it does not name (RC-COMBOBOX-2.5).
    fn leave(&mut self, value: &mut ComboboxValue<'_>, label: String, keeps_text: bool) {
        self.open(false, ComboboxOpenChangeReason::Dismiss);
        let own_text = self.memory.query.is_some() || holds_own_text(value);
        if !(keeps_text && own_text) {
            self.memory.query = None;
            self.write(label, ComboboxInputChangeReason::Sync);
        } else if self.text != label {
            self.drop_single(value);
        }
    }

    /// Takes the `removed` chip's option out of the values.
    fn drop_chip(&mut self, value: &mut ComboboxValue<'_>, removed: Option<&str>) {
        if let Some(chip) = removed
            && let ComboboxValue::Multiple(values) = value
        {
            values.retain(|value| value != chip);
            self.changed = Some(ComboboxChangeReason::Remove);
        }
    }

    /// A list opened without typing starts at the chosen option (RC-COMBOBOX-2.3).
    fn start_at_chosen(&mut self, value: &ComboboxValue<'_>, all: &[PickerEntry]) {
        if let Some((true, ComboboxOpenChangeReason::Manual | ComboboxOpenChangeReason::Focus)) =
            self.open_changed
            && self.memory.open
            && self.memory.query.is_none()
            && let ComboboxValue::Single(Some(chosen)) = value
            && picker_options(all).any(|option| option.id == *chosen && !option.disabled)
        {
            self.memory.highlight = Some(RowKey::Option(chosen.clone()));
            self.memory.scroll_to_highlight = true;
        }
    }

    /// Picks a row (RC-COMBOBOX-2.4, RC-COMBOBOX-3.1, RC-COMBOBOX-3.2): the create row offers
    /// `create_text`; an option becomes the value, or joins or leaves the values.
    fn pick(
        &mut self,
        value: &mut ComboboxValue<'_>,
        key: RowKey,
        (all, create_text): (&[PickerEntry], String),
        keeps_text: bool,
    ) {
        let RowKey::Option(picked) = key else {
            self.created = Some(create_text);
            self.open(false, ComboboxOpenChangeReason::Select);
            self.memory.query = None;
            if value.is_multiple() || keeps_text {
                self.write(String::new(), ComboboxInputChangeReason::Sync);
            }
            return;
        };
        let Some(option) = picker_options(all).find(|option| option.id == picked) else {
            return;
        };
        self.memory.remember(option);
        match value {
            ComboboxValue::Single(value) => {
                if value.as_deref() != Some(picked.as_str()) {
                    **value = Some(picked);
                    self.changed = Some(ComboboxChangeReason::Select);
                }
                self.open(false, ComboboxOpenChangeReason::Select);
                self.memory.query = None;
                self.write(option.label.clone(), ComboboxInputChangeReason::Sync);
            }
            ComboboxValue::Multiple(values) => {
                toggle_id(values, &picked);
                self.changed = Some(ComboboxChangeReason::Select);
                self.memory.query = Some(String::new());
                self.write(String::new(), ComboboxInputChangeReason::Sync);
            }
        }
    }

    /// Completes the rows: the `empty` message where they list no option, the first row
    /// highlighted when it highlights by itself, and no highlight the list no longer shows. Tells
    /// whether they list options.
    fn settle_rows(&mut self, rows: &mut Vec<Row<'_>>, empty: &str, highlights: bool) -> bool {
        let listed = crate::picker::lists_options(rows);
        if !listed {
            rows.push(Row::Message(empty.to_owned()));
        }
        let memory = &mut self.memory;
        if highlights && memory.open && memory.highlight.is_none() {
            memory.highlight = rows.iter().find_map(Row::key);
        }
        memory
            .highlight
            .take_if(|key| !rows.iter().any(|row| row.is_at(key)));
        listed
    }
}

impl Combobox<'_> {
    /// Draws the combobox and its open list.
    pub fn show(self, ui: &mut Ui) -> ComboboxResponse {
        let enabled = self.enabled;
        crate::common::upright(ui, |ui| {
            crate::common::text_control(ui, enabled, |ui| self.show_upright(ui))
        })
    }

    /// [`Self::show`] in a layout that runs down from the top left.
    fn show_upright(mut self, ui: &mut Ui) -> ComboboxResponse {
        self.read_only |= crate::form::read_only(ui);
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let id = ui.make_persistent_id(self.id_salt);
        let input_id = self.control_id.unwrap_or_else(|| id.with("input"));
        let memory: Memory = memory::load(ui.ctx(), id).unwrap_or_default();
        let mut run = Run::new(memory, self.input.as_deref());
        let enabled = self.enabled && ui.is_enabled();
        let editable = enabled && !self.read_only;
        let multiple = self.value.is_multiple();
        let source = std::mem::replace(&mut self.source, Source::Given(Vec::new()));
        let (source, unbuilt) = source.built(ui.ctx(), &run.memory, (id, input_id));
        let (all, filtered): (&[PickerEntry], bool) = match &source {
            Source::Filtered(entries) => (entries, true),
            Source::Given(entries) => (entries, false),
            Source::Built(_) => (&[], true),
        };
        // The entries shown for a query, borrowed when nothing is filtered out.
        let shown_for = |query: &str| -> Cow<'_, [PickerEntry]> {
            if filtered {
                filtered_entries(all, query)
            } else {
                Cow::Borrowed(all)
            }
        };
        let creates = self.allows_create;
        let creatable = |create_text: &str| creates && creatable(create_text, all);
        let ids = self.value.ids();
        run.memory.keep_chosen(&ids, all);
        let chosen_label = |memory: &Memory, ids: &[String]| -> String {
            match ids.first() {
                Some(id) if !multiple => name_of(id, all, &self.known_options, &memory.known)
                    .map(|option| option.label.clone())
                    .unwrap_or_default(),
                _ => String::new(),
            }
        };
        // A list open while the field locks closes, once (RC-COMBOBOX-5.6).
        if !editable && run.memory.open {
            run.open(false, ComboboxOpenChangeReason::Lock);
        }
        // A value the host sets takes the place of the text typed before it.
        if let ComboboxValue::Single(Some(value)) = &self.value
            && run.memory.left_value.as_ref() != Some(value)
        {
            run.memory.query = None;
        }
        // The input shows the chosen label while the reader is not typing.
        if run.memory.query.is_none() && !(self.allows_custom_value && holds_own_text(&self.value))
        {
            let label = chosen_label(&run.memory, &ids);
            run.write(label, ComboboxInputChangeReason::Sync);
        }

        let focused_before = run.memory.focused;
        crate::common::typing::settle_typing(ui.ctx(), input_id);
        let (keyboard, escape) = if editable {
            keyboard_focus(ui, input_id, focused_before)
        } else {
            (false, false)
        };

        // The rows of the list as they stand before this pass's keys.
        let query = run.memory.query.clone().unwrap_or_default();
        let shown = shown_for(&query);
        let create_text = query.trim().to_owned();
        let can_create = creatable(&create_text);

        // Keys while the input has focus (RC-COMBOBOX-2.4).
        let (activate, close_and_commit) = if keyboard {
            let rows = rows_of(&shown, can_create.then_some(create_text.as_str()));
            run.list_keys(ui, &rows, escape)
        } else {
            (None, false)
        };

        // The frame and its parts.
        let width = self.width.unwrap_or(240.0).min(ui.available_width());
        let height = self.size.control_height(tokens);
        let frame_height = run.memory.frame_height.unwrap_or(height).max(height);
        let top_left = ui.cursor().min;
        let frame_rect = Rect::from_min_size(top_left, vec2(width, frame_height));
        let frame_shape = ui.painter().add(Shape::Noop);
        // A press on the frame focuses the input; registered first, so the parts take presses
        // over it.
        let frame_hit = ui.interact(frame_rect, id.with("frame"), Sense::CLICK);
        if frame_hit.clicked() && enabled {
            ui.memory_mut(|m| m.request_focus(input_id));
        }
        let button_side = height - 6.0;
        // `.ui-combobox__field { padding-inline: 8px 4px; gap: 4px }`.
        let mut trailing = frame_rect.right() - 4.0;
        let row_center = frame_rect.center().y;
        let toggle_rect = Rect::from_center_size(
            pos2(trailing - button_side / 2.0, row_center),
            Vec2::splat(button_side),
        );
        trailing = toggle_rect.left() - 4.0;
        let toggle = ui.interact(
            toggle_rect,
            id.with("toggle"),
            crate::common::mark_sense(editable),
        );
        toggle.describe(&|| WidgetInfo::labeled(Role::Button, editable, strings::SHOW_SUGGESTIONS));
        let show_clear = editable && !run.text.is_empty();
        let clear = show_clear.then(|| {
            let rect = Rect::from_center_size(
                pos2(trailing - button_side / 2.0, row_center),
                Vec2::splat(button_side),
            );
            trailing = rect.left() - 4.0;
            let response = ui.interact(rect, id.with("clear"), Sense::CLICK);
            response.describe(&|| WidgetInfo::labeled(Role::Button, true, strings::CLEAR));
            response
        });
        let spinner_rect = self.loading.then(|| {
            let side = self.size.icon_size(tokens);
            let rect =
                Rect::from_center_size(pos2(trailing - side / 2.0, row_center), Vec2::splat(side));
            trailing = rect.left() - 4.0;
            rect
        });

        // The entry: chips, the search glyph and the input, wrapping within the frame.
        let entry_rect = Rect::from_min_max(
            pos2(frame_rect.left() + 8.0, frame_rect.top()),
            pos2(trailing.max(frame_rect.left() + 40.0), frame_rect.top()),
        );
        let chip_height = chips::chip_look(&theme, self.size).height;
        let has_chips = multiple && !ids.is_empty();
        // `.ui-combobox:has(.ui-combobox__chips) .ui-combobox__field { padding-block: 3px }`.
        let (pad_block, line_height) = if has_chips {
            (3.0, chip_height.max(22.0))
        } else {
            (0.0, height)
        };
        let entry_rect = Rect::from_min_size(
            entry_rect.min + vec2(0.0, pad_block),
            vec2(entry_rect.width(), line_height),
        );
        let mut entry = ui.new_child(
            UiBuilder::new()
                .id_salt(id.with("entry"))
                .max_rect(entry_rect)
                .layout(Layout::left_to_right(Align::Center).with_main_wrap(true)),
        );
        entry.spacing_mut().item_spacing = vec2(4.0, 4.0);
        entry.set_row_height(line_height);
        let mut removed: Option<String> = None;
        if has_chips {
            let named: Vec<crate::picker::chips::Chip> = ids
                .iter()
                .map(|chosen| {
                    let option = name_of(chosen, all, &self.known_options, &run.memory.known);
                    (
                        chosen.clone(),
                        option.map_or_else(|| chosen.clone(), |option| option.label.clone()),
                        option.and_then(|option| option.icon),
                        option.and_then(|option| option.avatar.clone()),
                    )
                })
                .collect();
            removed = chips::chips(&mut entry, id, &named, self.size, editable, input_id);
        }
        if self.variant == ComboboxVariant::Search {
            let side = 16.0;
            let (rect, _) = entry.allocate_exact_size(Vec2::splat(side), Sense::hover());
            Glyph::MagnifyingGlass.paint(entry.painter(), rect, theme.muted());
        }
        let font = theme.control_font(self.size, Weight::Regular);
        let room = entry.available_size_before_wrap().x;
        // `.ui-combobox__input { flex-basis: 4rem }` beside chips.
        let input_width = if has_chips && room < 64.0 {
            entry.max_rect().width()
        } else {
            room.max(20.0)
        };
        let text_color = self.text_color(&theme, editable);
        let before = run.text.clone();
        // Read-only, the text takes focus to be read and copied, and no edit (RC-COMBOBOX-1.3).
        let look = BareText {
            color: Some(text_color),
            placeholder: self.placeholder.as_deref(),
            min_size: vec2(input_width, line_height.min(height)),
            align: Some(egui::Align2::LEFT_CENTER),
            enabled,
            locked: !editable,
            ..BareText::new(input_id, &font, input_width)
        };
        let output = look.show(&mut entry, &mut run.text);
        let response = output.response.response.clone();
        crate::common::reveal_focus(&response);
        let entry_height = entry.min_rect().height();
        let (inserts, commits) = insertion(ui);
        // A composition that ends as it stood changes no text, but completes now.
        let typed = response.changed()
            || self.completes_inline && commits && editable && response.has_focus();

        // Typing (RC-COMBOBOX-2.2, RC-COMBOBOX-3.4).
        if typed {
            let query = run.text.clone();
            run.memory.highlight = None;
            let completions = (self.completes_inline && inserts).then(|| shown_for(&query));
            run.complete_inline(ui, input_id, &output, completions.as_deref());
            run.follow_typing(&mut self.value, query, &before, self.menu_trigger);
        }
        if response.gained_focus() && self.menu_trigger == MenuTrigger::Focus && editable {
            run.open(true, ComboboxOpenChangeReason::Focus);
        }

        // The buttons.
        let mut keep_focus = false;
        let asked = crate::common::access::asked_open(ui.ctx(), input_id)
            .is_some_and(|open| editable && open != run.memory.open);
        if toggle.clicked() || asked {
            run.toggle();
            keep_focus = true;
        }
        if clear.as_ref().is_some_and(Response::clicked) {
            run.clear(&mut self.value, self.menu_trigger);
            keep_focus = true;
        }
        run.drop_chip(&mut self.value, removed.as_deref());

        run.start_at_chosen(&self.value, all);

        // The list, filtered again only when this pass's keys changed the query.
        let (shown, create_text, can_create) =
            if run.memory.query.as_deref().unwrap_or_default() == query {
                (shown, create_text, can_create)
            } else {
                let query = run.memory.query.clone().unwrap_or_default();
                let create_text = query.trim().to_owned();
                let can_create = creatable(&create_text);
                (shown_for(&query), create_text, can_create)
            };
        let mut rows = rows_of(&shown, can_create.then_some(create_text.as_str()));
        let listed = run.settle_rows(&mut rows, self.empty_text(), self.auto_highlight);
        let popup_open = run.memory.open && editable && (listed || self.allows_empty_collection);
        let frame_rect = Rect::from_min_size(
            top_left,
            vec2(width, (entry_height + pad_block * 2.0).max(height)),
        );
        let query_marks = (self.highlight_matches && !query.is_empty()).then(|| {
            // As the filter compares: without accents.
            let options = MatchOptions {
                ignore_accents: true,
                ..MatchOptions::default()
            };
            TextMatchQuery::with_options(&query, options)
        });
        let mut picked_from_list = None;
        if popup_open {
            let listed = list::List {
                id: id.with("list"),
                anchor: crate::common::layer::on_screen(ui.ctx(), ui.layer_id(), frame_rect),
                rows: &rows,
                size: self.size,
                selected: &ids,
                multiple,
                label: &self.label,
                query: query_marks.as_ref(),
                header: self.list_header.take(),
                checkboxes: false,
                full: None,
                tree: None,
            };
            let scroll = std::mem::take(&mut run.memory.scroll_to_highlight);
            let listed = listed.show(ui.ctx(), &mut run.memory.highlight, scroll);
            keep_focus |= listed.pressed_inside;
            picked_from_list = listed.activated;
        }

        // Picking (RC-COMBOBOX-2.4, RC-COMBOBOX-3.1, RC-COMBOBOX-3.2).
        if let Some(key) = activate.or(picked_from_list) {
            let offered = (all, create_text);
            run.pick(&mut self.value, key, offered, self.allows_custom_value);
            keep_focus = true;
        }

        // Keeping focus in the input through presses on the list and the buttons.
        let clear_rect = clear.as_ref().map_or(toggle_rect, |clear| clear.rect);
        let on_a_button =
            || pressed_on(ui.ctx(), ui.layer_id(), &[toggle_rect, clear_rect]) == Some(true);
        let held = keep_focus || focused_before && on_a_button();
        if editable && held {
            ui.memory_mut(|m| m.request_focus(input_id));
        }
        let focused_now = held || ui.memory(|m| m.has_focus(input_id));

        // The list closes once its input has scrolled away (RC-OVERLAY-1.7).
        if out_of_sight(&frame_hit) {
            run.open(false, ComboboxOpenChangeReason::Dismiss);
        }

        // Leaving or Escape: close and put back the chosen label, or keep custom text.
        let left = focused_before && !focused_now;
        // Typing the combobox locked over is given up as leaving it would.
        let interrupted = !editable && run.memory.query.is_some() && !self.allows_custom_value;
        if close_and_commit || left || interrupted {
            let label = chosen_label(&run.memory, &self.value.ids());
            run.leave(&mut self.value, label, self.allows_custom_value);
        }
        run.memory.focused = focused_now;

        // Painting the frame and the trailing controls.
        let final_rect = frame_rect;
        set_control_frame(
            ui,
            &theme,
            frame_shape,
            final_rect,
            FrameState {
                focused: focused_now && enabled,
                dirty: self.dirty,
                status: ValidationStatus::invalid_if(self.invalid),
                read_only: self.read_only,
                disabled: !enabled,
            },
        );
        self.paint_controls(
            ui,
            (&toggle, run.memory.open),
            clear.as_ref(),
            spinner_rect,
            editable,
        );
        ui.allocate_rect(final_rect, Sense::hover());
        run.memory.frame_height = Some(final_rect.height());

        // Assistive technology: a combobox input that reports the list (RC-COMBOBOX-1.1).
        let open = run.memory.open && editable;
        let active = run
            .memory
            .highlight
            .as_ref()
            .map(|key| list::row_id(id.with("list"), key));
        self.describe(ui, input_id, open, active);

        // Writing the text back.
        match self.input {
            Some(input) => input.clone_from(&run.text),
            None => run.memory.text = Some(run.text.clone()),
        }
        run.memory.left_value = match &self.value {
            ComboboxValue::Single(value) => (*value).clone(),
            ComboboxValue::Multiple(_) => None,
        };
        let result_open = run.memory.open;
        crate::picker::ask_for_options(ui.ctx(), result_open && unbuilt);
        memory::store(ui.ctx(), id, run.memory);
        ComboboxResponse {
            response: crate::common::marked(response, run.changed.is_some()),
            changed: run.changed,
            input_changed: run.input_changed,
            open_changed: run.open_changed,
            created: run.created,
            input: run.text,
            open: result_open,
            value: self.value.ids(),
            rect: final_rect,
        }
    }
}

impl Combobox<'_> {
    /// What the list says when it lists no option.
    fn empty_text(&self) -> &str {
        match &self.empty_state {
            _ if self.loading => strings::LOADING,
            Some(text) => text.as_str(),
            None => strings::NO_RESULTS,
        }
    }

    /// The input's text color: muted while it is disabled.
    fn text_color(&self, theme: &Theme, editable: bool) -> egui::Color32 {
        crate::common::control_ink(theme, editable || self.read_only)
    }

    /// Paints the trailing controls: the toggle, hovered or while the list is `open`, the clear
    /// button and the spinner.
    fn paint_controls(
        &self,
        ui: &Ui,
        (toggle, open): (&Response, bool),
        clear: Option<&Response>,
        spinner: Option<Rect>,
        editable: bool,
    ) {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let painter = ui.painter();
        let icon_color = if editable {
            theme.text()
        } else {
            theme.muted()
        };
        if toggle.hovered() || open {
            painter.rect_filled(toggle.rect, small_corner(&theme), theme.hover());
        }
        let toggle_glyph =
            Rect::from_center_size(toggle.rect.center(), Vec2::splat(tokens.icon_size_lg));
        Glyph::ChevronDown.paint(painter, toggle_glyph, icon_color);
        if let Some(clear) = clear {
            if clear.hovered() {
                painter.rect_filled(clear.rect, small_corner(&theme), theme.hover());
            }
            let glyph = Rect::from_center_size(
                clear.rect.center(),
                Vec2::splat(self.size.icon_size(tokens)),
            );
            Glyph::XMark.paint(painter, glyph, theme.muted());
        }
        if let Some(rect) = spinner {
            Spinner::new().color(theme.muted()).paint(ui, rect);
        }
        if focus_visible(toggle) {
            crate::common::paint_focus_halo(painter, toggle.rect, small_corner(&theme), &theme);
        }
    }

    /// Assistive technology: a combobox one types into that reports the list (RC-COMBOBOX-1.1) and,
    /// while it is `open`, its `active` row.
    fn describe(&self, ui: &Ui, input_id: Id, open: bool, active: Option<Id>) {
        let label = self.label.clone();
        let busy = self.loading;
        let invalid = self.invalid;
        let read_only = self.read_only;
        let disabled = !self.enabled || !ui.is_enabled();
        accesskit_node(ui.ctx(), input_id, &mut |node| {
            node.set_role(Role::EditableComboBox);
            if !label.is_empty() {
                node.set_label(label.clone());
            }
            node.set_expanded(open);
            // egui calls every text box that takes no text read only.
            node.clear_read_only();
            if disabled {
                node.set_disabled();
            } else if read_only {
                node.set_read_only();
            }
            if busy {
                node.set_busy();
            }
            if invalid {
                node.set_invalid(egui::accesskit::Invalid::True);
            }
            if let Some(active) = active.filter(|_| open) {
                node.set_active_descendant(active.accesskit_id());
            }
        });
    }
}

/// Whether the text of a combobox that takes custom text is its own: it picks one option and none
/// is chosen, so no label takes the text's place.
fn holds_own_text(value: &ComboboxValue<'_>) -> bool {
    matches!(value, ComboboxValue::Single(None))
}

/// The option `typed` names: the one enabled option with it as its label, else the one that differs
/// only in case or composition. None when several do.
fn named_by<'e>(rows: &[Row<'e>], typed: &str) -> Option<&'e PickerOption> {
    let typed = typed.trim();
    if typed.is_empty() {
        return None;
    }
    let only = |fits: &dyn Fn(&str) -> bool| {
        let mut options = rows.iter().filter_map(|row| match row {
            Row::Option(option) if !option.disabled && fits(&option.label) => Some(*option),
            Row::Option(_) | Row::Header(_) | Row::Create(_) | Row::Message(_) => None,
        });
        options.next().filter(|_| options.next().is_none())
    };
    let folded = fold_case(typed);
    only(&|label| label == typed).or_else(|| only(&|label| fold_case(label) == folded))
}

/// Whether a create row offers `text`: no option's label folds to it.
fn creatable(text: &str, all: &[PickerEntry]) -> bool {
    let wanted = fold_case(text);
    !text.is_empty() && !picker_options(all).any(|option| fold_case(&option.label) == wanted)
}

/// Whether the input takes keys: it has focus, or Escape just took it, which egui drops before
/// widgets run, so the input asks for it back. Gives that and whether Escape was pressed.
fn keyboard_focus(ui: &Ui, input_id: Id, focused_before: bool) -> (bool, bool) {
    let has_focus = ui.memory(|m| m.has_focus(input_id));
    let escape = focused_before && ui.input(|input| input.key_pressed(Key::Escape));
    if escape && !has_focus {
        ui.memory_mut(|m| m.request_focus(input_id));
    }
    (has_focus || escape, escape)
}

/// Whether this pass's keys insert text for good (typing, a paste, the end of a composition, not a
/// deletion nor text still being composed), and whether they end a composition.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "egui's input events: this reads only the ones it names, and egui adds more"
)]
fn insertion(ui: &Ui) -> (bool, bool) {
    ui.input(|input| {
        let (mut inserts, mut commits) = (false, false);
        for event in &input.events {
            match event {
                Event::Text(text) | Event::Paste(text) => inserts |= !text.is_empty(),
                Event::Ime(ImeEvent::Commit(text)) => {
                    commits = !text.is_empty();
                    inserts |= commits;
                }
                Event::Ime(ImeEvent::Preedit { text, .. }) if !text.is_empty() => {
                    (inserts, commits) = (false, false);
                }
                _ => {}
            }
        }
        (inserts, commits)
    })
}

/// The option that completes `typed` and what it adds: the first enabled one whose label starts
/// with it, ignoring case and composition, and goes on (RC-COMBOBOX-3.4). With none, an option
/// that `typed` spells out whole, which adds nothing.
fn completion<'e>(entries: &'e [PickerEntry], typed: &str) -> Option<(&'e PickerOption, &'e str)> {
    let mut whole = None;
    for option in picker_options(entries).filter(|option| !option.disabled) {
        match rest_after(&option.label, typed) {
            Some("") => whole = whole.or(Some((option, ""))),
            Some(rest) => return Some((option, rest)),
            None => {}
        }
    }
    whole
}

/// What follows `prefix` in `label`, where the label starts with it once both are folded.
fn rest_after<'l>(label: &'l str, prefix: &str) -> Option<&'l str> {
    let wanted = fold_case(prefix);
    if wanted.is_empty() || !fold_case(label).starts_with(&wanted) {
        return None;
    }
    label
        .char_indices()
        .map(|(start, letter)| start + letter.len_utf8())
        .find(|end| fold_case(str_part(label, ..*end)) == wanted)
        .map(|end| str_part(label, end..))
}

/// The rows of `entries`, then the add row when there is one.
fn rows_of<'e>(entries: &'e [PickerEntry], create: Option<&str>) -> Vec<Row<'e>> {
    let mut rows = entry_rows(entries);
    if let Some(text) = create {
        rows.push(Row::Create(text.to_owned()));
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multiple_values_count_once() {
        let mut values = vec!["a".to_owned(), "b".to_owned(), "a".to_owned()];
        assert_eq!(ComboboxValue::Multiple(&mut values).ids(), ["a", "b"]);
    }
}
