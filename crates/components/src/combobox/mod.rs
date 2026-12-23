//! Combobox: a text input with a list of suggestions, picking one option or several shown as
//! chips (`specs/COMBOBOX.md`).

mod field;

use std::borrow::Cow;

use egui::{
    Align, Event, Id, ImeEvent, Key, Layout, Modifiers, Rect, Response, Sense, Shape, TextEdit, Ui,
    UiBuilder, Vec2, WidgetInfo, accesskit::Role, pos2, text::CCursor, text::CCursorRange, vec2,
};
use rusty_theme::{Size, Theme, Weight};

pub use field::{ComboboxField, ComboboxFieldResponse};

use crate::{
    Glyph, PickerEntry, PickerOption, Spinner, TextMatchQuery,
    common::focus_visible,
    field::{FrameState, ValidationStatus, control_frame_shapes},
    overlay::out_of_sight,
    picker::{
        Row, RowKey, chips, entry_rows, filtered_entries, fold_case, list, picker_options,
        small_corner, toggle_id,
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
    open: bool,
    highlight: Option<RowKey>,
    scroll_to_highlight: bool,
    focused: bool,
    /// The options of the current value, remembered from picks (RC-COMBOBOX-3.7).
    known: Vec<PickerOption>,
    popup: Option<Rect>,
    frame_height: Option<f32>,
}

/// The source of the suggestions.
enum Source {
    /// The combobox filters these by the typed text (`defaultItems`).
    Filtered(Vec<PickerEntry>),
    /// The caller filtered these (`items`).
    Given(Vec<PickerEntry>),
}

use crate::picker::list::Header;

/// A text input with a list of suggestions (RC-COMBOBOX-1 to RC-COMBOBOX-6). Name it with
/// [`Combobox::label`], or put it in a [`ComboboxField`].
#[must_use = "show it with `.show(ui)`"]
pub struct Combobox<'a> {
    id_salt: egui::IdSalt,
    value: ComboboxValue<'a>,
    source: Source,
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

    /// Suggestions the combobox filters by the typed text (`defaultItems`, RC-COMBOBOX-2.2).
    pub fn default_items(
        mut self,
        entries: impl IntoIterator<Item = impl Into<PickerEntry>>,
    ) -> Self {
        self.source = Source::Filtered(entries.into_iter().map(Into::into).collect());
        self
    }

    /// Suggestions shown as given, which the caller filters from the typed text (`items`).
    pub fn items(mut self, entries: impl IntoIterator<Item = impl Into<PickerEntry>>) -> Self {
        self.source = Source::Given(entries.into_iter().map(Into::into).collect());
        self
    }

    /// Holds the typed text in `text` (`inputValue`); the combobox keeps it otherwise.
    pub fn input_value(mut self, text: &'a mut String) -> Self {
        self.input = Some(text);
        self
    }

    /// Names the input (`aria-label`).
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// Muted text while the input is empty.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// The look (RC-COMBOBOX-1.2).
    pub fn variant(mut self, variant: ComboboxVariant) -> Self {
        self.variant = variant;
        self
    }

    /// The size of the field and its list's rows.
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// The width; 240 pixels by default (`.ui-combobox { width: 240px }`).
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// `false` disables it.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Shows the value without letting it change.
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// Marks it invalid.
    pub fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }

    /// Marks the frame dirty, as a field whose value differs from its committed one.
    pub(crate) fn dirty(mut self, dirty: bool) -> Self {
        self.dirty = dirty;
        self
    }

    /// The caller is still fetching suggestions: a busy indicator (`loadingState="loading"`).
    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    /// When the list opens (RC-COMBOBOX-2.3).
    pub fn menu_trigger(mut self, trigger: MenuTrigger) -> Self {
        self.menu_trigger = trigger;
        self
    }

    /// Keeps typed text that names no option (RC-COMBOBOX-2.5).
    pub fn allows_custom_value(mut self, allows: bool) -> Self {
        self.allows_custom_value = allows;
        self
    }

    /// `false` keeps the list closed while nothing matches.
    pub fn allows_empty_collection(mut self, allows: bool) -> Self {
        self.allows_empty_collection = allows;
        self
    }

    /// Ends the list with a row that adds the typed text as an option, reported in
    /// [`ComboboxResponse::created`] (`onCreateOption`, RC-COMBOBOX-3.2).
    pub fn allows_create(mut self, allows: bool) -> Self {
        self.allows_create = allows;
        self
    }

    /// Highlights the first match as the text changes (RC-COMBOBOX-3.3).
    pub fn auto_highlight(mut self, auto: bool) -> Self {
        self.auto_highlight = auto;
        self
    }

    /// Completes the typed text with the first matching label (RC-COMBOBOX-3.4).
    pub fn completes_inline(mut self, completes: bool) -> Self {
        self.completes_inline = completes;
        self
    }

    /// Marks the typed terms in the option labels (RC-COMBOBOX-4.3).
    pub fn highlight_matches(mut self, highlight: bool) -> Self {
        self.highlight_matches = highlight;
        self
    }

    /// What an empty list says, instead of "No results" (RC-COMBOBOX-5.4).
    pub fn empty_state(mut self, text: impl Into<String>) -> Self {
        self.empty_state = Some(text.into());
        self
    }

    /// Options that name chosen ids the suggestions do not list now (RC-COMBOBOX-3.7).
    pub fn known_options(mut self, options: impl IntoIterator<Item = PickerOption>) -> Self {
        self.known_options = options.into_iter().collect();
        self
    }

    /// Controls above the list, such as filters (RC-COMBOBOX-5.5).
    pub fn list_header(mut self, header: impl FnOnce(&mut Ui) + 'a) -> Self {
        self.list_header = Some(Box::new(header));
        self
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

/// What a pass decided, gathered for the response.
#[derive(Default)]
struct Events {
    changed: Option<ComboboxChangeReason>,
    input_changed: Option<ComboboxInputChangeReason>,
    open_changed: Option<(bool, ComboboxOpenChangeReason)>,
    created: Option<String>,
}

impl Events {
    fn open(&mut self, memory: &mut Memory, open: bool, reason: ComboboxOpenChangeReason) {
        if memory.open != open {
            memory.open = open;
            self.open_changed = Some((open, reason));
            if !open {
                memory.highlight = None;
            }
        }
    }

    /// A chip's remove button takes its option out of the values.
    fn remove(&mut self, value: &mut ComboboxValue<'_>, chip: &str) {
        if let ComboboxValue::Multiple(values) = value {
            values.retain(|value| value != chip);
            self.changed = Some(ComboboxChangeReason::Remove);
        }
    }

    /// The toggle opens the list, or closes it.
    fn toggle(&mut self, memory: &mut Memory) {
        let open = !memory.open;
        let reason = if open {
            ComboboxOpenChangeReason::Manual
        } else {
            ComboboxOpenChangeReason::Dismiss
        };
        self.open(memory, open, reason);
    }

    /// A list opened without typing starts at the chosen option (RC-COMBOBOX-2.3).
    fn highlight_chosen(
        &self,
        memory: &mut Memory,
        value: &ComboboxValue<'_>,
        all: &[PickerEntry],
    ) {
        if let Some((true, ComboboxOpenChangeReason::Manual | ComboboxOpenChangeReason::Focus)) =
            self.open_changed
            && memory.open
            && memory.query.is_none()
            && let ComboboxValue::Single(Some(chosen)) = value
            && picker_options(all).any(|option| option.id == *chosen && !option.disabled)
        {
            memory.highlight = Some(RowKey::Option(chosen.clone()));
            memory.scroll_to_highlight = true;
        }
    }

    fn text(&mut self, text: &mut String, new: String, reason: ComboboxInputChangeReason) {
        if *text != new {
            *text = new;
            self.input_changed = Some(reason);
        }
    }
}

impl Combobox<'_> {
    /// Draws the combobox and its open list.
    pub fn show(self, ui: &mut Ui) -> ComboboxResponse {
        crate::common::upright(ui, |ui| self.show_upright(ui))
    }

    /// [`Self::show`] in a layout that runs down from the top left.
    fn show_upright(mut self, ui: &mut Ui) -> ComboboxResponse {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let id = ui.make_persistent_id(self.id_salt);
        let input_id = self.control_id.unwrap_or_else(|| id.with("input"));
        let mut memory: Memory = ui.data(|data| data.get_temp(id)).unwrap_or_default();
        let mut events = Events::default();
        let enabled = self.enabled && ui.is_enabled();
        let editable = enabled && !self.read_only;
        let multiple = self.value.is_multiple();
        let source = std::mem::replace(&mut self.source, Source::Given(Vec::new()));
        let (all, filtered): (&[PickerEntry], bool) = match &source {
            Source::Filtered(entries) => (entries, true),
            Source::Given(entries) => (entries, false),
        };
        // The entries shown for a query, borrowed when nothing is filtered out.
        let shown_for = |query: &str| -> Cow<'_, [PickerEntry]> {
            if filtered {
                filtered_entries(all, query)
            } else {
                Cow::Borrowed(all)
            }
        };
        // Whether a create row offers `create_text`: no option's label folds to it.
        let creatable = |create_text: &str| {
            if !self.allows_create || create_text.is_empty() {
                return false;
            }
            let wanted = fold_case(create_text);
            !picker_options(all).any(|option| fold_case(&option.label) == wanted)
        };
        let mut text = match &self.input {
            Some(text) => (**text).clone(),
            None => memory.text.clone().unwrap_or_default(),
        };
        // Keep only the remembered options of the current value.
        let ids = self.value.ids();
        memory.known.retain(|option| ids.contains(&option.id));
        let chosen_label = |memory: &Memory, ids: &[String]| -> String {
            match ids.first() {
                Some(id) if !multiple => name_of(id, all, &self.known_options, &memory.known)
                    .map(|option| option.label.clone())
                    .unwrap_or_default(),
                _ => String::new(),
            }
        };
        // A list open while the field locks closes, once (RC-COMBOBOX-5.6).
        if !editable && memory.open {
            events.open(&mut memory, false, ComboboxOpenChangeReason::Lock);
        }
        // The input shows the chosen label while the reader is not typing.
        if memory.query.is_none() && !(self.allows_custom_value && !multiple && ids.is_empty()) {
            let label = chosen_label(&memory, &ids);
            events.text(&mut text, label, ComboboxInputChangeReason::Sync);
        }

        let focused_before = memory.focused;
        crate::common::typing::settle_typing(ui.ctx(), input_id);
        let (keyboard, escape) = if editable {
            keyboard_focus(ui, input_id, focused_before)
        } else {
            (false, false)
        };

        // The rows of the list as they stand before this pass's keys.
        let query = memory.query.clone().unwrap_or_default();
        let shown = shown_for(&query);
        let create_text = query.trim().to_owned();
        let can_create = creatable(&create_text);

        // Keys while the input has focus (RC-COMBOBOX-2.4).
        let (activate, close_and_commit) = if keyboard {
            let rows = rows_of(&shown, can_create.then_some(create_text.as_str()));
            list_keys(ui, &mut memory, &mut events, &rows, escape)
        } else {
            (None, false)
        };

        // The frame and its parts.
        let width = self.width.unwrap_or(240.0).min(ui.available_width());
        let height = self.size.control_height(tokens);
        let frame_height = memory.frame_height.unwrap_or(height).max(height);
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
            if editable {
                Sense::CLICK
            } else {
                Sense::hover()
            },
        );
        toggle
            .widget_info(|| WidgetInfo::labeled(Role::Button, editable, strings::SHOW_SUGGESTIONS));
        let show_clear = editable && !text.is_empty();
        let clear = show_clear.then(|| {
            let rect = Rect::from_center_size(
                pos2(trailing - button_side / 2.0, row_center),
                Vec2::splat(button_side),
            );
            trailing = rect.left() - 4.0;
            let response = ui.interact(rect, id.with("clear"), Sense::CLICK);
            response.widget_info(|| WidgetInfo::labeled(Role::Button, true, strings::CLEAR));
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
        let chip_height = chips::chip_height(self.size);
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
                    let option = name_of(chosen, all, &self.known_options, &memory.known);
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
        let before = text.clone();
        crate::common::typing::before_edit(&entry, input_id, &text);
        // Read-only, the text takes focus to be read and copied, and no edit (RC-COMBOBOX-1.3).
        let locked_text = (!editable).then(|| text.clone());
        let mut fixed = locked_text.as_deref().unwrap_or_default();
        let buffer: &mut dyn egui::TextBuffer = if editable { &mut text } else { &mut fixed };
        let mut edit = TextEdit::singleline(buffer)
            .id(input_id)
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .font(font.clone())
            .text_color(text_color)
            .desired_width(input_width)
            .min_size(vec2(input_width, line_height.min(height)))
            .align(egui::Align2::LEFT_CENTER)
            .return_key(None)
            .interactive(enabled);
        if let Some(placeholder) = &self.placeholder {
            edit = edit.hint_text(crate::common::placeholder(
                &entry,
                placeholder.as_str(),
                &font,
                theme.muted(),
            ));
        }
        let output = edit.show(&mut entry);
        let response = output.response.response.clone();
        crate::common::reveal_focus(&response);
        let entry_height = entry.min_rect().height();
        let (inserts, commits) = insertion(ui);
        // A composition that ends as it stood changes no text, but completes now.
        let typed = response.changed() && text != before
            || self.completes_inline && commits && editable && response.has_focus();

        // Typing (RC-COMBOBOX-2.2, RC-COMBOBOX-3.4).
        if typed {
            let query = text.clone();
            let completed = complete_inline(
                ui,
                (input_id, output),
                &mut text,
                (self.completes_inline && inserts)
                    .then(|| shown_for(&query))
                    .as_deref(),
            );
            Self::follow_typing(
                &mut self.value,
                self.menu_trigger,
                (&mut memory, &mut events),
                (query, &text, &before),
                completed,
            );
        }
        if response.gained_focus() && self.menu_trigger == MenuTrigger::Focus && editable {
            events.open(&mut memory, true, ComboboxOpenChangeReason::Focus);
        }

        // The buttons.
        let mut keep_focus = false;
        if toggle.clicked() {
            events.toggle(&mut memory);
            keep_focus = true;
        }
        if clear.as_ref().is_some_and(Response::clicked) {
            Self::clear(
                &mut self.value,
                self.menu_trigger,
                (&mut memory, &mut events),
                &mut text,
            );
            keep_focus = true;
        }
        if let Some(chip) = removed {
            events.remove(&mut self.value, &chip);
        }

        // A list opened without typing starts at the chosen option (RC-COMBOBOX-2.3).
        events.highlight_chosen(&mut memory, &self.value, all);

        // The list, filtered again only when this pass's keys changed the query.
        let (shown, create_text, can_create) =
            if memory.query.as_deref().unwrap_or_default() == query {
                (shown, create_text, can_create)
            } else {
                let query = memory.query.clone().unwrap_or_default();
                let create_text = query.trim().to_owned();
                let can_create = creatable(&create_text);
                (shown_for(&query), create_text, can_create)
            };
        let mut rows = rows_of(&shown, can_create.then_some(create_text.as_str()));
        let listed = self.settle_rows(&mut rows, &mut memory);
        let popup_open = memory.open && editable && (listed || self.allows_empty_collection);
        let frame_rect = Rect::from_min_size(
            top_left,
            vec2(width, (entry_height + pad_block * 2.0).max(height)),
        );
        let query_marks =
            (self.highlight_matches && !query.is_empty()).then(|| TextMatchQuery::new(&query));
        let (picked_from_list, pressed_inside) = if popup_open {
            let header = self.list_header.take();
            self.show_list(
                ui,
                header,
                &mut memory,
                (id, frame_rect),
                (&rows, &ids),
                query_marks.as_ref(),
            )
        } else {
            memory.popup = None;
            (None, false)
        };
        keep_focus |= pressed_inside;
        let activate = activate.or(picked_from_list);

        // Picking (RC-COMBOBOX-2.4, RC-COMBOBOX-3.1, RC-COMBOBOX-3.2).
        if let Some(key) = activate {
            Self::pick(
                &mut self.value,
                self.allows_custom_value,
                key,
                (&mut memory, &mut events),
                &mut text,
                (all, &create_text),
            );
            keep_focus = true;
        }

        // Keeping focus in the input through presses on the list and the buttons.
        let parts = [
            memory.popup,
            Some(toggle_rect),
            clear.as_ref().map(|clear| clear.rect),
        ];
        let held = keep_focus || focused_before && pressed_on(ui, &parts);
        if editable && held {
            ui.memory_mut(|m| m.request_focus(input_id));
        }
        let focused_now = held || ui.memory(|m| m.has_focus(input_id));

        // The list closes once its input has scrolled away (RC-OVERLAY-1.7).
        if out_of_sight(&frame_hit) {
            events.open(&mut memory, false, ComboboxOpenChangeReason::Dismiss);
        }

        // Leaving or Escape: close and put back the chosen label, or keep custom text.
        let left = focused_before && !focused_now;
        // Typing the combobox locked over is given up as leaving it would.
        let interrupted = !editable && memory.query.is_some() && !self.allows_custom_value;
        if close_and_commit || left || interrupted {
            events.open(&mut memory, false, ComboboxOpenChangeReason::Dismiss);
            let label = chosen_label(&memory, &self.value.ids());
            self.leave(&mut memory, &mut events, &mut text, label);
        }
        memory.focused = focused_now;

        // Painting the frame and the trailing controls.
        let final_rect = frame_rect;
        ui.painter().set(
            frame_shape,
            Shape::Vec(control_frame_shapes(
                final_rect,
                &theme,
                FrameState {
                    focused: focused_now && enabled,
                    dirty: self.dirty,
                    status: self.status(),
                    read_only: self.read_only,
                    disabled: !enabled,
                },
            )),
        );
        self.paint_controls(
            ui,
            (&toggle, memory.open),
            clear.as_ref(),
            spinner_rect,
            editable,
        );
        ui.allocate_rect(final_rect, Sense::hover());
        memory.frame_height = Some(final_rect.height());

        // Assistive technology: a combobox input that reports the list (RC-COMBOBOX-1.1).
        let open = memory.open && editable;
        let active = memory
            .highlight
            .as_ref()
            .map(|key| list::row_id(id.with("list"), key));
        self.describe(ui, input_id, open, active);

        // Writing the text back.
        match self.input {
            Some(input) => input.clone_from(&text),
            None => memory.text = Some(text.clone()),
        }
        let result_open = memory.open;
        ui.data_mut(|data| data.insert_temp(id, memory));
        ComboboxResponse {
            response,
            changed: events.changed,
            input_changed: events.input_changed,
            open_changed: events.open_changed,
            created: events.created,
            input: text,
            open: result_open,
            value: self.value.ids(),
            rect: final_rect,
        }
    }
}

impl Combobox<'_> {
    /// Clears the input and a single value, and opens the list unless it opens by hand only.
    fn clear(
        value: &mut ComboboxValue<'_>,
        trigger: MenuTrigger,
        (memory, events): (&mut Memory, &mut Events),
        text: &mut String,
    ) {
        if let ComboboxValue::Single(value) = value
            && value.is_some()
        {
            **value = None;
            events.changed = Some(ComboboxChangeReason::Clear);
        }
        events.text(text, String::new(), ComboboxInputChangeReason::Clear);
        memory.query = Some(String::new());
        if trigger != MenuTrigger::Manual {
            events.open(memory, true, ComboboxOpenChangeReason::Input);
        }
    }

    /// Follows typing (RC-COMBOBOX-2.2): the typed `query` filters the list, which opens unless
    /// it opens by hand only, with the option the input `completed` highlighted; emptying the
    /// input clears a single value.
    fn follow_typing(
        value: &mut ComboboxValue<'_>,
        trigger: MenuTrigger,
        (memory, events): (&mut Memory, &mut Events),
        (query, text, before): (String, &str, &str),
        completed: Option<RowKey>,
    ) {
        memory.query = Some(query);
        if text != before {
            events.input_changed = Some(ComboboxInputChangeReason::Input);
        }
        if trigger != MenuTrigger::Manual {
            events.open(memory, true, ComboboxOpenChangeReason::Input);
        }
        memory.highlight = completed;
        if let ComboboxValue::Single(value) = value
            && text.is_empty()
            && value.is_some()
        {
            **value = None;
            events.changed = Some(ComboboxChangeReason::Clear);
        }
    }

    /// Shows the open list under the frame. Gives the row picked there and whether a press
    /// landed inside it.
    fn show_list(
        &self,
        ui: &Ui,
        header: Option<Header<'_>>,
        memory: &mut Memory,
        (id, anchor): (Id, Rect),
        (rows, selected): (&[Row<'_>], &[String]),
        query: Option<&TextMatchQuery>,
    ) -> (Option<RowKey>, bool) {
        let listed = list::List {
            id: id.with("list"),
            anchor,
            rows,
            size: self.size,
            selected,
            multiple: self.value.is_multiple(),
            label: &self.label,
            query,
            header,
            checkboxes: false,
            blocked: &[],
            tree: None,
        };
        let shown = listed.show(ui.ctx(), &mut memory.highlight, memory.scroll_to_highlight);
        memory.scroll_to_highlight = false;
        memory.popup = Some(shown.rect);
        (shown.activated, shown.pressed_inside)
    }

    /// The frame's validation status.
    fn status(&self) -> ValidationStatus {
        if self.invalid {
            ValidationStatus::Invalid
        } else {
            ValidationStatus::default()
        }
    }

    /// The input's text color: muted while it is disabled.
    fn text_color(&self, theme: &Theme, editable: bool) -> egui::Color32 {
        if editable || self.read_only {
            theme.text()
        } else {
            theme.muted()
        }
    }

    /// Completes the rows: a message where none can be picked, the first row highlighted when
    /// it highlights by itself, and no highlight the list no longer shows. Tells whether a row
    /// can be picked.
    fn settle_rows(&self, rows: &mut Vec<Row<'_>>, memory: &mut Memory) -> bool {
        let listed = crate::picker::lists_options(rows);
        if !listed {
            let message = if self.loading {
                strings::LOADING.to_owned()
            } else {
                self.empty_state
                    .clone()
                    .unwrap_or_else(|| strings::NO_RESULTS.to_owned())
            };
            rows.push(Row::Message(message));
        }
        if self.auto_highlight && memory.open && memory.highlight.is_none() {
            memory.highlight = rows.iter().find_map(Row::key);
        }
        if memory
            .highlight
            .as_ref()
            .is_some_and(|key| !rows.iter().any(|row| row.key().as_ref() == Some(key)))
        {
            memory.highlight = None;
        }
        listed
    }

    /// Picks a row (RC-COMBOBOX-2.4, RC-COMBOBOX-3.1, RC-COMBOBOX-3.2): the create row offers
    /// `create_text`; an option becomes the value, or joins or leaves the values.
    fn pick(
        value: &mut ComboboxValue<'_>,
        keeps_text: bool,
        key: RowKey,
        (memory, events): (&mut Memory, &mut Events),
        text: &mut String,
        (all, create_text): (&[PickerEntry], &str),
    ) {
        let picked = match key {
            RowKey::Create => {
                events.created = Some(create_text.to_owned());
                events.open(memory, false, ComboboxOpenChangeReason::Select);
                memory.query = None;
                if value.is_multiple() || keeps_text {
                    events.text(text, String::new(), ComboboxInputChangeReason::Sync);
                }
                return;
            }
            RowKey::Option(picked) => picked,
        };
        let Some(option) = picker_options(all).find(|option| option.id == picked) else {
            return;
        };
        if !memory.known.iter().any(|known| known.id == option.id) {
            memory.known.push(option.clone());
        }
        match value {
            ComboboxValue::Single(value) => {
                if value.as_deref() != Some(picked.as_str()) {
                    **value = Some(picked.clone());
                    events.changed = Some(ComboboxChangeReason::Select);
                }
                events.open(memory, false, ComboboxOpenChangeReason::Select);
                memory.query = None;
                events.text(text, option.label.clone(), ComboboxInputChangeReason::Sync);
            }
            ComboboxValue::Multiple(values) => {
                toggle_id(values, &picked);
                events.changed = Some(ComboboxChangeReason::Select);
                memory.query = Some(String::new());
                events.text(text, String::new(), ComboboxInputChangeReason::Sync);
            }
        }
    }

    /// Leaving the input or Escape puts back the chosen `label`, or keeps custom text, which
    /// takes the place of the option it does not name (RC-COMBOBOX-2.5).
    fn leave(
        &mut self,
        memory: &mut Memory,
        events: &mut Events,
        text: &mut String,
        label: String,
    ) {
        let keep_text = self.allows_custom_value && memory.query.is_some();
        if !keep_text {
            memory.query = None;
            events.text(text, label, ComboboxInputChangeReason::Sync);
        } else if *text != label
            && let ComboboxValue::Single(value) = &mut self.value
            && value.is_some()
        {
            **value = None;
            events.changed = Some(ComboboxChangeReason::Clear);
        }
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
            theme.disabled(theme.muted())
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

    /// Assistive technology: a combobox input that reports the list (RC-COMBOBOX-1.1) and, while
    /// it is `open`, its `active` row.
    fn describe(&self, ui: &Ui, input_id: Id, open: bool, active: Option<Id>) {
        let label = self.label.clone();
        let busy = self.loading;
        let invalid = self.invalid;
        let read_only = self.read_only;
        let disabled = !self.enabled || !ui.is_enabled();
        ui.ctx().accesskit_node_builder(input_id, |node| {
            node.set_role(Role::ComboBox);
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

/// Whether a press this pass landed on one of the shown `parts`.
fn pressed_on(ui: &Ui, parts: &[Option<Rect>]) -> bool {
    ui.input(|input| {
        input.pointer.any_pressed()
            && input
                .pointer
                .interact_pos()
                .is_some_and(|pos| parts.iter().flatten().any(|part| part.contains(pos)))
    })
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

/// The keys while the input has focus (RC-COMBOBOX-2.4): arrows open the list or move its
/// highlight, Enter and Tab pick the highlighted row, Enter without one and `escape` close it.
/// Gives the row to pick and whether the list closes.
fn list_keys(
    ui: &Ui,
    memory: &mut Memory,
    events: &mut Events,
    rows: &[Row<'_>],
    escape: bool,
) -> (Option<RowKey>, bool) {
    let (down, up, enter, tab) = ui.input_mut(|input| {
        (
            input.consume_key(Modifiers::NONE, Key::ArrowDown),
            input.consume_key(Modifiers::NONE, Key::ArrowUp),
            crate::common::press::take(input, Modifiers::NONE, Key::Enter),
            input.key_pressed(Key::Tab),
        )
    });
    if down || up {
        let step = if down { 1 } else { -1 };
        if memory.open {
            memory.highlight = crate::picker::step_key(rows, memory.highlight.as_ref(), step)
                .or(memory.highlight.take());
        } else {
            events.open(memory, true, ComboboxOpenChangeReason::Manual);
            memory.highlight = crate::picker::step_key(rows, None, step);
        }
        memory.scroll_to_highlight = true;
    }
    let highlighted = memory.open && memory.highlight.is_some();
    let activate = ((enter || tab) && highlighted)
        .then(|| memory.highlight.clone())
        .flatten();
    let close = memory.open && !highlighted && enter || escape && memory.open;
    (activate, close)
}

/// Completes the typed `text` inline, with the caret at its end, by the rest of the first
/// option of `source` it starts, selected so that typing on replaces it (RC-COMBOBOX-3.4).
/// Gives the option to highlight.
fn complete_inline(
    ui: &Ui,
    (input_id, output): (Id, egui::text_edit::TextEditOutput),
    text: &mut String,
    source: Option<&[PickerEntry]>,
) -> Option<RowKey> {
    let at_end = output
        .cursor_range
        .is_some_and(|range| range.primary.index.0 == text.chars().count());
    if !at_end {
        return None;
    }
    let mut state = output.state;
    let (option, rest) = completion(source?, text)?;
    let (id, rest) = (option.id.clone(), rest.to_owned());
    if !rest.is_empty() {
        let typed = text.chars().count();
        text.push_str(&rest);
        state.cursor.set_char_range(Some(CCursorRange::two(
            CCursor::new(typed),
            CCursor::new(text.chars().count()),
        )));
        state.store(ui.ctx(), input_id);
    }
    Some(RowKey::Option(id))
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
        .find(|end| fold_case(label.get(..*end).unwrap_or_default()) == wanted)
        .map(|end| label.get(end..).unwrap_or_default())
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
