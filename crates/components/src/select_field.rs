//! Select field: a field whose control opens a list of options to choose one or several values,
//! with a search box for long lists and chips for several values (`specs/SELECT-FIELD.md`).

use egui::{
    EventFilter, Id, Key, Modifiers, Rect, Response, Sense, Shape, TextEdit, Ui, Vec2, WidgetInfo,
    accesskit::Role, pos2, vec2,
};
use std::borrow::Cow;

use rusty_theme::{Size, Theme, Weight};

use crate::{
    FieldReport, Glyph, Issue, PickerEntry, PickerOption, TreeNode, Validation,
    common::{focus_visible, galley, paint_focus_halo},
    field::{FrameState, control_frame_shapes},
    field_value::{FieldOptions, field_option_setters},
    overlay::abandoned,
    picker::{
        Row, RowKey, chips, entry_rows, keep_entries, list, picker_options, step_key, toggle_id,
        tree::{TreeIndex, ValueDisplay},
    },
    strings,
    text_match::{MatchOptions, normalize_match_text},
};

/// Where a multiple select draws its chips (`chipPlacement`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ChipPlacement {
    /// After the select (the default).
    #[default]
    Below,
    /// Inside the field's frame, before the trigger.
    Inside,
}

/// What a select field holds: one option or several.
pub type SelectValue<'a> = crate::PickValue<'a>;

/// What a select field reports.
#[derive(Debug)]
pub struct SelectFieldResponse {
    /// The trigger.
    pub response: Response,
    /// Whether the value changed (and was committed) this pass.
    pub changed: bool,
    /// Whether the list opened (`Some(true)`) or closed this pass (`onOpenChange`).
    pub open_changed: Option<bool>,
    /// Whether the list is open after this pass.
    pub open: bool,
    /// The chosen ids after this pass.
    pub value: Vec<String>,
    /// The field's validation, as its message line shows it.
    pub validation: Validation,
}

/// What a select keeps between passes.
#[derive(Clone, Debug, Default)]
struct Memory {
    open: bool,
    highlight: Option<RowKey>,
    scroll: bool,
    filter: String,
    focus_search: bool,
    popup: Option<Rect>,
    committed: Option<Vec<String>>,
    shown: bool,
    /// The expanded branches of an open tree.
    expanded: Vec<String>,
    /// The widest label's width and the key of the labels it was measured on
    /// (RC-SELECT-FIELD-2.2).
    widest: Option<(u64, f32)>,
    /// The trigger or the search box, when it had the keyboard as the last pass of an open list
    /// ended (RC-SELECT-FIELD-3.4).
    keyboard: Option<Id>,
}

/// The id that stands for no value in a single select's list (`emptyLabel`).
const EMPTY_ID: &str = "\u{0}empty";

/// A field that chooses one or several of its options from a list (RC-SELECT-FIELD-1 to
/// RC-SELECT-FIELD-8).
#[must_use = "show it with `.show(ui)`"]
pub struct SelectField<'a> {
    options: FieldOptions,
    value: SelectValue<'a>,
    entries: Cow<'a, [PickerEntry]>,
    placeholder: Option<String>,
    filterable: Option<bool>,
    clearable: bool,
    max_values: Option<usize>,
    empty_label: Option<String>,
    chip_placement: ChipPlacement,
    committed: Option<Vec<String>>,
    error: Option<String>,
    tree: Option<Vec<TreeNode>>,
    propagation: bool,
    selectable_branches: bool,
    value_display: ValueDisplay,
    also_named: &'a [(&'a str, &'a str)],
}

impl<'a> SelectField<'a> {
    field_option_setters!(no_restore);

    /// Takes a wrapping field's props whole.
    #[cfg(feature = "data-views")]
    pub(crate) fn with_options(mut self, options: FieldOptions) -> Self {
        self.options = options;
        self
    }

    fn new(label: impl Into<String>, value: SelectValue<'a>) -> Self {
        Self {
            options: FieldOptions::new(label.into()),
            value,
            entries: Cow::Borrowed(&[]),
            placeholder: None,
            filterable: None,
            clearable: false,
            max_values: None,
            empty_label: None,
            chip_placement: ChipPlacement::Below,
            committed: None,
            error: None,
            tree: None,
            propagation: true,
            selectable_branches: false,
            value_display: ValueDisplay::Label,
            also_named: &[],
        }
    }

    /// A field named `label` choosing one option into `value`.
    pub fn single(label: impl Into<String>, value: &'a mut Option<String>) -> Self {
        Self::new(label, SelectValue::Single(value))
    }

    /// A field named `label` choosing several options into `values`, shown as chips.
    pub fn multiple(label: impl Into<String>, values: &'a mut Vec<String>) -> Self {
        Self::new(label, SelectValue::Multiple(values))
    }

    /// The options and groups (RC-SELECT-FIELD-3.2, RC-SELECT-FIELD-7.1).
    pub fn options(mut self, entries: impl IntoIterator<Item = impl Into<PickerEntry>>) -> Self {
        self.entries = Cow::Owned(entries.into_iter().map(Into::into).collect());
        self
    }

    /// The options and groups, borrowed: an owner that keeps its list hands it over without a
    /// copy each frame (RC-SELECT-FIELD-3.2, RC-SELECT-FIELD-7.1).
    pub fn options_ref(mut self, entries: &'a [PickerEntry]) -> Self {
        self.entries = Cow::Borrowed(entries);
        self
    }

    /// What the trigger shows without a choice; "Select an option" by default.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// Leads the list with a search box; on by default past 10 options (RC-SELECT-FIELD-3.5).
    pub fn filterable(mut self, filterable: bool) -> Self {
        self.filterable = Some(filterable);
        self
    }

    /// Ends the frame with a clear button while there is a value to clear (RC-SELECT-FIELD-8.1).
    pub fn clearable(mut self, clearable: bool) -> Self {
        self.clearable = clearable;
        self
    }

    /// Caps a multiple select's values (RC-SELECT-FIELD-8.2).
    pub fn max_values(mut self, max: usize) -> Self {
        self.max_values = Some(max);
        self
    }

    /// Lists a first option of this label that stands for no value, in a single select.
    pub fn empty_label(mut self, label: impl Into<String>) -> Self {
        self.empty_label = Some(label.into());
        self
    }

    /// Where a multiple select draws its chips (RC-SELECT-FIELD-4.4).
    pub fn chip_placement(mut self, placement: ChipPlacement) -> Self {
        self.chip_placement = placement;
        self
    }

    /// The committed value, which marks the field dirty while the value differs; the value it
    /// first showed by default.
    pub fn committed(mut self, ids: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.committed = Some(ids.into_iter().map(Into::into).collect());
        self
    }

    /// An error from outside, such as a form's.
    pub fn error(mut self, message: Option<&str>) -> Self {
        self.error = message.map(str::to_owned);
        self
    }

    /// Chooses among the nodes of a tree instead of the options (`mode="tree"`,
    /// RC-SELECT-FIELD-9.1); the list always has a search box.
    pub fn tree(mut self, nodes: impl IntoIterator<Item = TreeNode>) -> Self {
        self.tree = Some(nodes.into_iter().collect());
        self
    }

    /// In a multiple tree choice, whether choosing a node chooses its descendants and a branch
    /// is chosen exactly when all its children are; on by default (RC-SELECT-FIELD-10.2).
    pub fn selection_propagation(mut self, propagation: bool) -> Self {
        self.propagation = propagation;
        self
    }

    /// Lets a tree choice hold branches, not only leaves (RC-SELECT-FIELD-9.6).
    pub fn selectable_branches(mut self, selectable: bool) -> Self {
        self.selectable_branches = selectable;
        self
    }

    /// Other names the filter finds options by: pairs of a name and an option's id.
    #[cfg(feature = "data-views")]
    pub(crate) fn also_named(mut self, names: &'a [(&'a str, &'a str)]) -> Self {
        self.also_named = names;
        self
    }

    /// How a tree choice reads its nodes: their label or their path (RC-SELECT-FIELD-9.4).
    pub fn value_display(mut self, display: ValueDisplay) -> Self {
        self.value_display = display;
        self
    }
}

/// `true` when the option's label or description holds `filter`, ignoring case and accents.
const FILTER_MATCH: MatchOptions = MatchOptions {
    match_words: false,
    ignore_accents: true,
};

/// `true` when the option's label or description holds `needle` (already normalized), ignoring
/// case and accents.
fn matches_filter(option: &PickerOption, needle: &str) -> bool {
    let options = FILTER_MATCH;
    needle.is_empty()
        || normalize_match_text(&option.label, options).contains(needle)
        || option
            .description
            .as_deref()
            .is_some_and(|text| normalize_match_text(text, options).contains(needle))
}

/// The entries left by `filter`; groups none of whose options match are hidden. Without a
/// filter the entries are borrowed as they are.
fn filter_entries<'e>(
    entries: &'e [PickerEntry],
    filter: &str,
    also_named: &[(&str, &str)],
) -> Cow<'e, [PickerEntry]> {
    let needle = normalize_match_text(filter.trim(), FILTER_MATCH);
    if needle.is_empty() {
        return Cow::Borrowed(entries);
    }
    let named: Vec<&str> = also_named
        .iter()
        .filter(|(name, _)| normalize_match_text(name, FILTER_MATCH).contains(&needle))
        .map(|(_, id)| *id)
        .collect();
    Cow::Owned(keep_entries(entries, |option| {
        matches_filter(option, &needle) || named.contains(&option.id.as_str())
    }))
}

/// What the control decided, for the field's response.
struct Outcome {
    response: Response,
    changed: bool,
    open_changed: Option<bool>,
    open: bool,
    value: Vec<String>,
}

impl SelectField<'_> {
    /// Draws the field.
    pub fn show(self, ui: &mut Ui) -> SelectFieldResponse {
        let (field, salt) = self.options.field();
        let response = field.show(ui, salt, |ui, context| {
            let read_only = self.options.read_only;
            let (outcome, validation, actual) = self.control(ui, context.id, context.control_id);
            let report = FieldReport {
                validation,
                note: None,
                control_id: Some(context.control_id),
                read_only,
                actual,
                focus_id: None,
            };
            (outcome, report)
        });
        let outcome = response.inner;
        SelectFieldResponse {
            response: outcome.response,
            changed: outcome.changed,
            open_changed: outcome.open_changed,
            open: outcome.open,
            value: outcome.value,
            validation: response.validation,
        }
    }

    /// The select: its trigger, clear button, chips and open list.
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "an egui enum: only the named variants act here, and egui adds more"
    )]
    fn control(
        mut self,
        ui: &mut Ui,
        id: Id,
        trigger_id: Id,
    ) -> (Outcome, Validation, Option<Validation>) {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let memory_id = id.with("select");
        let mut memory: Memory = crate::form::kept(ui, memory_id).unwrap_or_default();
        let editable = self.options.enabled && !self.options.read_only && ui.is_enabled();
        let multiple = matches!(self.value, SelectValue::Multiple(_));
        let options = std::mem::take(&mut self.entries);
        let mut entries: Cow<'_, [PickerEntry]> = match (&self.empty_label, multiple) {
            (Some(label), false) => {
                let mut with_empty = Vec::with_capacity(options.len() + 1);
                with_empty.push(PickerOption::new(EMPTY_ID, label.clone()).into());
                with_empty.extend(options.iter().cloned());
                Cow::Owned(with_empty)
            }
            _ => Cow::Borrowed(&options),
        };
        let ids = self.value.ids();
        // A tree lists its visible nodes as options; every node, read as the value display
        // asks, names the chosen ones (RC-SELECT-FIELD-9.2, RC-SELECT-FIELD-9.4).
        let tree_nodes = self.tree.take();
        let index = tree_nodes.as_deref().map(TreeIndex::new);
        let mut tree_looks = None;
        let mut lookup: Cow<'_, [PickerEntry]> = Cow::Borrowed(&entries);
        if let Some(index) = &index {
            if !memory.open {
                memory.expanded = index.expanded_for(&ids);
            }
            let visible = index.visible(&memory.expanded, &memory.filter);
            let chosen = index.chosen(&ids, multiple && self.propagation);
            let (options, looks) = index.row_options(&visible, &chosen);
            entries = Cow::Owned(options.into_iter().map(PickerEntry::from).collect());
            tree_looks = Some(looks);
            lookup = index
                .nodes
                .iter()
                .map(|indexed| {
                    let node = indexed.node;
                    let mut option = PickerOption::new(
                        node.id.clone(),
                        index
                            .display(&node.id, self.value_display)
                            .unwrap_or_default(),
                    );
                    option.icon = node.icon;
                    option.disabled = node.disabled;
                    option.into()
                })
                .collect::<Vec<_>>()
                .into();
        }
        let option_count = picker_options(&lookup).count();
        let filterable = index.is_some() || self.filterable.unwrap_or(option_count > 10);
        let chip_ids = match &index {
            Some(index) if multiple => index.chip_ids(&ids, self.propagation),
            _ => ids.clone(),
        };
        let committed = self
            .committed
            .clone()
            .or_else(|| memory.committed.clone())
            .unwrap_or_else(|| ids.clone());
        memory.committed.get_or_insert_with(|| ids.clone());
        let mut changed = false;
        let mut open_changed = None;
        let set_open = |memory: &mut Memory, open: bool, open_changed: &mut Option<bool>| {
            if memory.open != open {
                memory.open = open;
                *open_changed = Some(open);
                if !open {
                    memory.filter.clear();
                    memory.highlight = None;
                }
            }
        };
        if memory.open && (!editable || crate::overlay::left_open(ui.ctx(), memory_id)) {
            set_open(&mut memory, false, &mut open_changed);
        }
        let find = |chosen: &str| picker_options(&lookup).find(|option| option.id == chosen);
        let height = self.options.size.control_height(tokens);
        let font = theme.control_font(self.options.size, Weight::Regular);
        let has_icons = picker_options(&lookup).any(|option| option.icon.is_some());
        let placeholder = self
            .placeholder
            .clone()
            .or_else(|| self.empty_label.clone())
            .unwrap_or_else(|| strings::SELECT_PLACEHOLDER.to_owned());

        // The trigger's text: the chosen label, a count, or the placeholder (RC-SELECT-FIELD-2.1).
        let (shown, shown_icon, placeholder_shown, missing) = match &self.value {
            SelectValue::Single(value) => match value.as_deref() {
                Some(chosen) => match find(chosen) {
                    Some(option) => (option.label.clone(), option.icon, false, false),
                    None => (chosen.to_owned(), None, false, true),
                },
                None => (placeholder.clone(), None, true, false),
            },
            SelectValue::Multiple(_) if ids.is_empty() => (placeholder.clone(), None, true, false),
            SelectValue::Multiple(_) => {
                (strings::selected_count(chip_ids.len()), None, false, false)
            }
        };

        // Width: the widest label, the padding, the 6 px gap, the chevron and the border
        // (RC-SELECT-FIELD-2.2).
        // Measured again only when a label, the font or the count changes, as ui-components'
        // `useWidestTextWidth` memoizes it.
        let widest_key = {
            use std::hash::{Hash, Hasher};
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            for option in picker_options(&lookup) {
                option.label.hash(&mut hasher);
            }
            placeholder.hash(&mut hasher);
            multiple.hash(&mut hasher);
            option_count.hash(&mut hasher);
            font.size.to_bits().hash(&mut hasher);
            font.family.hash(&mut hasher);
            ui.ctx().pixels_per_point().to_bits().hash(&mut hasher);
            hasher.finish()
        };
        let widest = match memory.widest {
            Some((key, width)) if key == widest_key => width,
            _ => {
                let width = picker_options(&lookup)
                    .map(|option| option.label.as_str())
                    .chain([placeholder.as_str()])
                    .map(|label| galley(ui, label, font.clone()).size().x)
                    .chain(multiple.then(|| {
                        galley(ui, strings::selected_count(option_count), font.clone())
                            .size()
                            .x
                    }))
                    .fold(0.0, f32::max);
                memory.widest = Some((widest_key, width));
                width
            }
        };
        let icon_room = if has_icons { 16.0 + 6.0 } else { 0.0 };
        let clear_shown = self.clearable && editable && !self.options.required && !ids.is_empty();
        let clear_side = height - 8.0;
        let room = ui.available_width() - if clear_shown { clear_side + 4.0 } else { 0.0 };
        let inside = multiple && self.chip_placement == ChipPlacement::Inside;
        let trigger_width = if inside {
            ui.available_width()
        } else {
            (widest + icon_room + 8.0 + 32.0).min(room).max(48.0)
        };

        // Keys on the trigger and in the list (RC-SELECT-FIELD-3.1, RC-SELECT-FIELD-3.6).
        let search_id = id.with("search");
        let trigger_focused = ui.memory(|m| m.has_focus(trigger_id));
        crate::common::typing::settle_typing(ui.ctx(), search_id);
        let search_focused = ui.memory(|m| m.has_focus(search_id));
        let filtered = filter_entries(
            &entries,
            if filterable && index.is_none() {
                &memory.filter
            } else {
                ""
            },
            self.also_named,
        );
        let mut rows = entry_rows(&filtered);
        let mut activate = None;
        let mut focus_trigger = false;
        let blocked: Vec<String> = match (self.max_values, &self.value) {
            (Some(max), SelectValue::Multiple(_)) if ids.len() >= max => picker_options(&entries)
                .filter(|option| !ids.contains(&option.id))
                .map(|option| option.id.clone())
                .collect(),
            _ => Vec::new(),
        };
        let navigable: Vec<Row<'_>> = rows
            .iter()
            .filter(|row| match row {
                Row::Option(option) => !blocked.contains(&option.id),
                Row::Header(_) | Row::Create(_) | Row::Message(_) => true,
            })
            .cloned()
            .collect();
        if editable && (trigger_focused || search_focused) {
            let (down, up, enter, space) = ui.input_mut(|input| {
                (
                    input.consume_key(Modifiers::NONE, Key::ArrowDown),
                    input.consume_key(Modifiers::NONE, Key::ArrowUp),
                    memory.open && input.consume_key(Modifiers::NONE, Key::Enter),
                    memory.open && !filterable && input.consume_key(Modifiers::NONE, Key::Space),
                )
            });
            if down || up {
                let step = if down { 1 } else { -1 };
                if memory.open {
                    memory.highlight = step_key(&navigable, memory.highlight.as_ref(), step)
                        .or(memory.highlight.take());
                } else {
                    set_open(&mut memory, true, &mut open_changed);
                }
                memory.scroll = true;
            }
            // Home, End, Page Up and Page Down are the list's, with the search box focused too.
            if memory.open && ui.input(|input| input.modifiers.is_none()) {
                let height = self.options.size.control_height(tokens) + 1.0;
                let page = (list::MAX_HEIGHT / height).floor().max(1.0) as isize;
                let from = memory.highlight.clone();
                let target = ui.input_mut(|input| {
                    [
                        (Key::Home, None, 1),
                        (Key::End, None, -1),
                        (Key::PageDown, from.as_ref(), page),
                        (Key::PageUp, from.as_ref(), -page),
                    ]
                    .into_iter()
                    .find(|(key, ..)| input.consume_key(Modifiers::NONE, *key))
                    .and_then(|(_, from, step)| step_key(&navigable, from, step))
                });
                if target.is_some() {
                    memory.highlight = target;
                    memory.scroll = true;
                }
            }
            if enter || space {
                // The filter changed last pass: its first option takes the highlight below.
                activate = memory.highlight.clone().or_else(|| {
                    (!memory.filter.is_empty())
                        .then(|| step_key(&navigable, None, 1))
                        .flatten()
                });
            }
            // Right expands a branch or steps into it, Left collapses it or steps to its parent,
            // while the search box is empty (RC-SELECT-FIELD-9.6).
            if let Some(index) = &index
                && memory.open
                && memory.filter.is_empty()
                && let Some(RowKey::Option(at_id)) = memory.highlight.clone()
                && let Some(at) = index.find(&at_id)
            {
                let (right, left) = ui.input_mut(|input| {
                    (
                        input.consume_key(Modifiers::NONE, Key::ArrowRight),
                        input.consume_key(Modifiers::NONE, Key::ArrowLeft),
                    )
                });
                let (children, parent) = index.at(at).map_or((&[][..], None), |node| {
                    (node.children.as_slice(), node.parent)
                });
                let open = memory.expanded.contains(&at_id);
                if right && let Some(&first) = children.first() {
                    if open {
                        memory.highlight = index.id_at(first).map(RowKey::Option);
                    } else {
                        memory.expanded.push(at_id.clone());
                        ui.ctx().request_repaint();
                    }
                    memory.scroll = true;
                }
                if left {
                    if open {
                        memory.expanded.retain(|branch| *branch != at_id);
                        ui.ctx().request_repaint();
                    } else if let Some(parent) = parent {
                        memory.highlight = index.id_at(parent).map(RowKey::Option);
                        memory.scroll = true;
                    }
                }
            }
        }
        // egui drops focus on Escape before the pass, so an open list closes on it wherever
        // focus was (RC-SELECT-FIELD-3.6).
        if editable && memory.open && ui.input(|input| input.key_pressed(Key::Escape)) {
            set_open(&mut memory, false, &mut open_changed);
            focus_trigger = true;
        }
        if editable && (trigger_focused || search_focused) {
            // A printable key on the closed trigger opens the list with it in the filter, or
            // picks the next option it starts.
            if trigger_focused && !memory.open {
                let typed: String = ui.input(|input| {
                    input
                        .events
                        .iter()
                        .filter_map(|event| match event {
                            egui::Event::Text(text) if text.trim() == text.as_str() => {
                                Some(text.clone())
                            }
                            _ => None,
                        })
                        .collect()
                });
                if !typed.is_empty() {
                    if filterable {
                        set_open(&mut memory, true, &mut open_changed);
                        memory.filter = typed;
                    } else if let SelectValue::Single(_) = &self.value {
                        let lowered = typed.to_lowercase();
                        let start = ids.first().cloned();
                        let options: Vec<&PickerOption> = picker_options(&entries)
                            .filter(|option| !option.disabled)
                            .collect();
                        let at = start
                            .and_then(|chosen| {
                                options.iter().position(|option| option.id == chosen)
                            })
                            .map_or(0, |at| at + 1);
                        if let Some(option) = options
                            .iter()
                            .cycle()
                            .skip(at)
                            .take(options.len())
                            .find(|option| option.label.to_lowercase().starts_with(&lowered))
                        {
                            activate = Some(RowKey::Option(option.id.clone()));
                        }
                    }
                }
            }
        }

        // The frame: chips inside it, or the trigger alone.
        let top_left = ui.cursor().min;
        let mut removed = None;
        let trigger_rect;
        let frame_rect;
        let frame_shape = ui.painter().add(Shape::Noop);
        let named: Vec<crate::picker::chips::Chip> = chip_ids
            .iter()
            .map(|chosen| match find(chosen) {
                Some(option) => (
                    chosen.clone(),
                    option.label.clone(),
                    option.icon,
                    option.avatar.clone(),
                ),
                None => (chosen.clone(), chosen.clone(), None, None),
            })
            .collect();
        if inside {
            // `.ui-select-field__chip-frame`: the chips wrap before the trigger's chevron.
            let chevron_room = 8.0 + 16.0 + 8.0;
            let chips_rect = Rect::from_min_size(
                top_left + vec2(4.0, 3.0),
                vec2(trigger_width - chevron_room - 4.0, height - 6.0),
            );
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt(id.with("chips-inside"))
                    .max_rect(chips_rect)
                    .layout(egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true)),
            );
            child.spacing_mut().item_spacing = vec2(4.0, 4.0);
            child.set_row_height(height - 6.0);
            if !named.is_empty() {
                removed = chips::chips(
                    &mut child,
                    id,
                    &named,
                    self.options.size,
                    editable,
                    trigger_id,
                );
            }
            let used = if named.is_empty() {
                height
            } else {
                (child.min_rect().height() + 6.0).max(height)
            };
            frame_rect = Rect::from_min_size(top_left, vec2(trigger_width, used));
            trigger_rect = frame_rect;
        } else {
            trigger_rect = Rect::from_min_size(top_left, vec2(trigger_width, height));
            frame_rect = trigger_rect;
        }
        // The trigger takes presses on the frame not taken by a chip.
        let trigger = ui.interact(
            trigger_rect,
            trigger_id,
            if self.options.enabled && ui.is_enabled() {
                Sense::click()
            } else {
                Sense::hover()
            },
        );
        let label = self.options.label.clone();
        let shown_for_info = shown.clone();
        trigger.widget_info(|| {
            let mut info =
                WidgetInfo::labeled(Role::ComboBox, editable || self.options.read_only, &label);
            info.current_text_value = Some(shown_for_info.clone());
            info
        });
        if trigger.clicked() {
            // A press focuses the trigger, as a button on the web, so the keys work in the list it
            // opens (RC-SELECT-FIELD-3.1).
            focus_trigger = true;
            if editable {
                let open = !memory.open;
                set_open(&mut memory, open, &mut open_changed);
            }
        }
        let clear = clear_shown.then(|| {
            let rect = Rect::from_min_size(
                pos2(frame_rect.right() + 4.0, frame_rect.top() + 4.0),
                Vec2::splat(clear_side),
            );
            let response = ui.interact(rect, id.with("clear"), Sense::click());
            let name = strings::clear_value(&self.options.label);
            response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
            response
        });
        if let Some(clear) = &clear
            && clear.clicked()
        {
            match &mut self.value {
                SelectValue::Single(value) => **value = None,
                SelectValue::Multiple(values) => values.clear(),
            }
            changed = true;
            focus_trigger = true;
        }
        if memory.open && open_changed == Some(true) {
            // Opening highlights the chosen option, else the first (RC-SELECT-FIELD-3.1).
            memory.highlight = ids
                .first()
                .map(|chosen| RowKey::Option(chosen.clone()))
                .filter(|key| navigable.iter().any(|row| row.key().as_ref() == Some(key)))
                .or_else(|| step_key(&navigable, None, 1));
            memory.scroll = true;
            memory.focus_search = filterable;
            if filterable {
                // A new filter starts with a fresh caret, after any text typed on the trigger.
                TextEdit::store_state(
                    ui.ctx(),
                    search_id,
                    egui::text_edit::TextEditState::default(),
                );
                ui.ctx().request_repaint();
            }
        }

        // The open list.
        if memory.highlight.is_none() && memory.open && !memory.filter.is_empty() {
            memory.highlight = step_key(&navigable, None, 1);
        }
        if !rows.iter().any(|row| row.key().is_some()) {
            rows.push(Row::Message(strings::NO_RESULTS.to_owned()));
        }
        let mut pressed_inside = false;
        let mut expand_pressed = None;
        let mut check_pressed = None;
        if memory.open {
            let mut filter = std::mem::take(&mut memory.filter);
            let focus_search = &mut memory.focus_search;
            let mut filter_changed = false;
            let filter_label = strings::filter_label(&self.options.label);
            let header: Option<list::Header<'_>> = filterable.then(|| {
                let filter = &mut filter;
                let changed = &mut filter_changed;
                let header: list::Header<'_> = Box::new(move |ui: &mut Ui| {
                    // The opening pass can be a disabled sizing pass. Focus before TextEdit
                    // handles the next keystroke, without replaying a key that opened the list.
                    if *focus_search && open_changed.is_none() && ui.is_enabled() {
                        ui.memory_mut(|m| m.request_focus(search_id));
                        *focus_search = false;
                    }
                    *changed = search_box(ui, search_id, filter, &filter_label);
                });
                header
            });
            let selected: Vec<String> = match (&self.value, &index) {
                (SelectValue::Single(None), None) if self.empty_label.is_some() => {
                    vec![EMPTY_ID.to_owned()]
                }
                // A branch whose children are all chosen reads as chosen (RC-SELECT-FIELD-10.2).
                (SelectValue::Multiple(_), Some(index)) => index
                    .chosen(&ids, self.propagation)
                    .into_iter()
                    .filter_map(|at| index.id_at(at))
                    .collect(),
                _ => ids.clone(),
            };
            // A tree's popover fits its deepest rows: indent, expand button, checkbox, icon,
            // label, the rows' 8 px padding and the list's 4 px padding on both sides.
            let mut anchor = frame_rect;
            if let Some(index) = &index {
                let fit = index
                    .nodes
                    .iter()
                    .map(|indexed| {
                        let node = indexed.node;
                        indexed.depth as f32 * 20.0
                            + 20.0
                            + if multiple { 24.0 } else { 0.0 }
                            + node
                                .icon
                                .map_or(0.0, |_| self.options.size.icon_size(tokens) + 8.0)
                            + galley(ui, node.label.as_str(), font.clone()).size().x
                            + 4.0
                            + 8.0
                            + 8.0
                    })
                    .fold(0.0, f32::max);
                anchor.max.x = anchor.max.x.max(anchor.min.x + fit);
            }
            let shown_list = list::List {
                id: id.with("list"),
                anchor,
                rows: &rows,
                size: self.options.size,
                selected: &selected,
                multiple,
                label: &self.options.label,
                query: None,
                header,
                checkboxes: multiple,
                blocked: &blocked,
                tree: tree_looks.as_ref(),
            }
            .show(ui.ctx(), &mut memory.highlight, memory.scroll);
            memory.scroll = false;
            memory.filter = filter;
            if filter_changed {
                memory.highlight = None;
            }
            memory.popup = Some(shown_list.rect);
            pressed_inside = shown_list.pressed_inside;
            if shown_list.activated.is_some() {
                activate = shown_list.activated;
            }
            expand_pressed = shown_list.expand;
            check_pressed = shown_list.check;
        } else {
            memory.popup = None;
        }

        // Picking in a tree: a branch row expands or collapses unless it is an expanded,
        // choosable branch; a checkbox chooses (RC-SELECT-FIELD-9.3, RC-SELECT-FIELD-9.6,
        // RC-SELECT-FIELD-10.2).
        if let Some(index) = &index {
            let mut choose = check_pressed;
            let mut toggle = expand_pressed;
            if let Some(RowKey::Option(picked)) = activate.take() {
                let expanded =
                    !memory.filter.trim().is_empty() || memory.expanded.contains(&picked);
                if index.is_branch(&picked) && (!self.selectable_branches || !expanded) {
                    toggle = Some(picked);
                } else {
                    choose = Some(picked);
                }
            }
            if let Some(branch) = toggle
                && memory.filter.trim().is_empty()
            {
                if memory.expanded.contains(&branch) {
                    memory.expanded.retain(|open| *open != branch);
                } else {
                    memory.expanded.push(branch.clone());
                }
                memory.highlight = Some(RowKey::Option(branch));
                ui.ctx().request_repaint();
            }
            if let Some(picked) = choose
                && editable
                && index.node(&picked).is_some_and(|node| !node.disabled)
            {
                let branch = index.is_branch(&picked);
                match &mut self.value {
                    SelectValue::Single(value) => {
                        if !branch || self.selectable_branches {
                            if value.as_deref() != Some(picked.as_str()) {
                                **value = Some(picked);
                                changed = true;
                            }
                            set_open(&mut memory, false, &mut open_changed);
                            focus_trigger = true;
                        }
                    }
                    SelectValue::Multiple(values) => {
                        let new = index.toggle(
                            values,
                            &picked,
                            self.propagation,
                            self.selectable_branches,
                        );
                        if new != **values {
                            **values = new;
                            changed = true;
                        }
                        memory.highlight = Some(RowKey::Option(picked));
                    }
                }
            }
        }

        // Picking (RC-SELECT-FIELD-3.3, RC-SELECT-FIELD-3.4).
        if let Some(RowKey::Option(picked)) = activate
            && editable
            && find(&picked).is_some_and(|option| !option.disabled)
        {
            match &mut self.value {
                SelectValue::Single(value) => {
                    let new = (picked != EMPTY_ID).then_some(picked);
                    if **value != new {
                        **value = new;
                        changed = true;
                    }
                    set_open(&mut memory, false, &mut open_changed);
                    focus_trigger = true;
                }
                SelectValue::Multiple(values) => {
                    if !blocked.contains(&picked) {
                        toggle_id(values, &picked);
                        changed = true;
                    }
                }
            }
        }

        // A press outside the trigger and the list closes it.
        let pressed_outside = ui.input(|input| {
            input.pointer.any_pressed()
                && input
                    .pointer
                    .interact_pos()
                    .is_some_and(|pos| !frame_rect.contains(pos))
        });
        if memory.open && pressed_outside && !pressed_inside && open_changed.is_none() {
            set_open(&mut memory, false, &mut open_changed);
        }
        // So do the keyboard moving on and the trigger scrolling away (RC-OVERLAY-1.7).
        if memory.open
            && open_changed.is_none()
            && let Some(refocus) =
                abandoned(&trigger, &[id.with("list").with("popup")], &[trigger_id])
        {
            set_open(&mut memory, false, &mut open_changed);
            focus_trigger |= refocus;
        }
        if focus_trigger {
            ui.memory_mut(|m| m.request_focus(trigger_id));
        } else if memory.open
            && ui.memory(|m| m.focused().is_none())
            && let Some(kept) = memory.keyboard
        {
            // egui takes focus away on a press elsewhere; one on the open list keeps the keyboard
            // where it was (RC-SELECT-FIELD-3.4). Whatever reads the focused widget first gives
            // the focus up, a page that scrolls to it for one, so it is the last pass that tells.
            ui.memory_mut(|m| m.request_focus(kept));
        }
        memory.keyboard = [search_id, trigger_id]
            .into_iter()
            .find(|held| memory.open && ui.memory(|m| m.has_focus(*held)));

        // Chips after the select (RC-SELECT-FIELD-4.1, RC-SELECT-FIELD-4.2).
        let mut used = frame_rect.union(clear.as_ref().map_or(frame_rect, |clear| clear.rect));
        if multiple && !inside && !named.is_empty() {
            let chips_top = used.bottom() + 4.0;
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt(id.with("chips"))
                    .max_rect(Rect::from_min_size(
                        pos2(top_left.x, chips_top),
                        vec2(ui.available_width(), chips::chip_height(self.options.size)),
                    ))
                    .layout(egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true)),
            );
            child.spacing_mut().item_spacing = vec2(4.0, 4.0);
            removed = removed.or(chips::chips(
                &mut child,
                id.with("below"),
                &named,
                self.options.size,
                editable,
                trigger_id,
            ));
            used = used.union(child.min_rect());
        }
        if let Some(chip) = removed
            && let SelectValue::Multiple(values) = &mut self.value
        {
            // With propagation a tree chip takes its descendants and ancestors along
            // (RC-SELECT-FIELD-10.3).
            match &index {
                Some(index) if self.propagation && index.find(&chip).is_some() => {
                    **values = index.toggle(values, &chip, true, self.selectable_branches);
                }
                _ => values.retain(|value| *value != chip),
            }
            changed = true;
        }
        if memory.open {
            crate::common::rove::keep_arrows(ui.ctx(), trigger_id);
        }
        // Without the lock egui moves focus to a neighbour on an arrow key, before the select reads
        // it (RC-SELECT-FIELD-3.1).
        ui.memory_mut(|m| {
            if m.has_focus(trigger_id) {
                m.set_focus_lock_filter(
                    trigger_id,
                    EventFilter {
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        ..EventFilter::default()
                    },
                );
            }
        });

        // Validation (RC-SELECT-FIELD-1.3). Focus moving into the open list stays in the field.
        let value = self.value.ids();
        let dirty = value != committed;
        let left = open_changed == Some(false) || (trigger.lost_focus() && !memory.open);
        let mode = crate::form::field_mode(ui, self.options.validation_mode);
        if crate::form::starts_showing(mode, changed, left) {
            memory.shown = true;
        }
        let issues: Vec<Issue> = self.error.iter().map(Issue::error).collect();
        let (validation, actual) = crate::form::split(
            crate::form::shows(ui, mode, memory.shown),
            Validation::decide(self.options.required, value.is_empty(), issues, false),
        );

        // Painting the trigger.
        let focused = memory.open || (focus_visible(&trigger) && trigger.has_focus());
        let disabled = !self.options.enabled || !ui.is_enabled();
        ui.painter().set(
            frame_shape,
            Shape::Vec(control_frame_shapes(
                frame_rect,
                &theme,
                FrameState {
                    focused,
                    dirty,
                    status: validation.status,
                    read_only: self.options.read_only,
                    disabled,
                },
            )),
        );
        let painter = ui.painter();
        let chevron = Rect::from_center_size(
            pos2(
                trigger_rect.right() - 8.0 - 8.0,
                trigger_rect.top() + height / 2.0,
            ),
            Vec2::splat(16.0),
        );
        let muted = if disabled {
            theme.disabled(theme.muted())
        } else {
            theme.muted()
        };
        Glyph::ChevronDown.paint(painter, chevron, muted);
        if !inside || named.is_empty() {
            let mut x = trigger_rect.left() + 8.0;
            let center = trigger_rect.top() + height / 2.0;
            if let Some(glyph) = shown_icon {
                glyph.paint(
                    painter,
                    Rect::from_min_size(pos2(x, center - 8.0), Vec2::splat(16.0)),
                    muted,
                );
                x += 16.0 + 6.0;
            }
            let color = if placeholder_shown || disabled {
                theme.muted()
            } else {
                theme.text()
            };
            let mut font = font;
            if missing {
                font = theme.font(font.size, Weight::Regular);
            }
            let text = galley(ui, shown.as_str(), font);
            let clip = Rect::from_min_max(
                pos2(x, trigger_rect.top()),
                pos2(chevron.left() - 6.0, trigger_rect.top() + height),
            );
            painter
                .with_clip_rect(clip)
                .galley(pos2(x, center - text.size().y / 2.0), text, color);
        }
        if let Some(clear) = &clear {
            if clear.hovered() {
                ui.painter()
                    .circle_filled(clear.rect.center(), clear_side / 2.0, theme.hover());
            }
            Glyph::XMark.paint(
                ui.painter(),
                Rect::from_center_size(
                    clear.rect.center(),
                    Vec2::splat(self.options.size.icon_size(tokens)),
                ),
                theme.muted(),
            );
            if focus_visible(clear) {
                paint_focus_halo(
                    ui.painter(),
                    clear.rect,
                    rusty_theme::radius(clear_side / 2.0),
                    &theme,
                );
            }
        }
        ui.allocate_rect(used, Sense::hover());
        let expanded = memory.open;
        ui.ctx().accesskit_node_builder(trigger_id, |node| {
            node.set_expanded(expanded);
        });
        // Focus stays on the trigger or the search box, which names the highlighted option
        // (RC-SELECT-FIELD-3.1).
        if memory.open
            && let Some(active) =
                list::active_row(id.with("list"), &rows, memory.highlight.as_ref())
        {
            let input = if filterable { search_id } else { trigger_id };
            ui.ctx().accesskit_node_builder(input, |node| {
                node.set_active_descendant(active.accesskit_id());
            });
        }
        let open = memory.open;
        crate::overlay::note_open(ui.ctx(), memory_id, memory.open);
        ui.data_mut(|data| data.insert_temp(memory_id, memory));
        (
            Outcome {
                response: trigger,
                changed,
                open_changed,
                open,
                value,
            },
            validation,
            actual,
        )
    }
}

/// `.ui-select-field__search`: a framed search input above the list, `padding: 4px` and a rule
/// under it; returns whether its text changed.
fn search_box(ui: &mut Ui, id: Id, text: &mut String, label: &str) -> bool {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let height = tokens.control_height_md;
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    ui.painter().extend(control_frame_shapes(
        rect,
        &theme,
        FrameState {
            focused: ui.memory(|m| m.has_focus(id)),
            ..FrameState::default()
        },
    ));
    let font = theme.control_font(Size::Md, Weight::Regular);
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(vec2(8.0, 0.0)))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    let hint = crate::common::placeholder(&child, strings::SEARCH, &font, theme.muted());
    crate::common::typing::before_edit(ui, id, text);
    let response = child.add(
        TextEdit::singleline(text)
            .id(id)
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .font(font)
            .desired_width(width - 16.0)
            .min_size(vec2(width - 16.0, height))
            .align(egui::Align2::LEFT_CENTER)
            .return_key(None)
            .hint_text(hint),
    );
    crate::common::reveal_focus_at(&response, rect);
    let label = label.to_owned();
    ui.ctx().accesskit_node_builder(id, |node| {
        node.set_label(label.clone());
    });
    response.changed()
}
