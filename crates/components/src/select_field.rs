//! Select field: a field whose control opens a list of options to choose one or several values,
//! with a search box for long lists and chips for several values (`specs/SELECT-FIELD.md`).

use egui::{
    Color32, EventFilter, Id, Key, Modifiers, Rect, Response, Sense, Shape, TextEdit, Ui, Vec2,
    WidgetInfo, accesskit::Role, pos2, text_edit::TextEditState, vec2,
};
use std::{borrow::Cow, collections::HashMap};

use rusty_theme::{Size, Theme, Weight};

use crate::common::access::accesskit_node;
use crate::common::memory;
use crate::common::text_edit::BareText;
use crate::common::{access::Describe as _, setters};
use crate::fit::{TYPEAHEAD_PAUSE, Typeahead};
use crate::{
    Glyph, PickerEntry, PickerOption, TreeNode, Validation,
    common::{focus_visible, galley, paint_focus_halo},
    field::{FrameState, control_frame_shapes, set_control_frame},
    field_value::{FieldOptions, PickBaseline, field_option_setters},
    overlay::left_popup,
    picker::{
        self, Row, RowKey, chips, entry_rows, keep_entries, list, picker_options, step_key,
        toggle_id,
        tree::{TreeIndex, TreeLook, ValueDisplay},
    },
    strings,
    text_match::{FILTER_MATCH, normalize_match_text},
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
    baseline: PickBaseline,
    shown: bool,
    /// The expanded branches of an open tree.
    expanded: Vec<String>,
    /// The widest label's width and the key of the labels it was measured on
    /// (RC-SELECT-FIELD-2.2).
    widest: Option<(u64, f32)>,
    /// The trigger or the search box, when it had the keyboard as the last pass of an open list
    /// ended (RC-SELECT-FIELD-3.4).
    keyboard: Option<Id>,
    /// The letters typed on the closed trigger (RC-SELECT-FIELD-3.6).
    typeahead: Typeahead,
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
    full_width: bool,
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
    known: Known,
    dirty: Option<bool>,
}

/// The options of the values chosen, for an owner that may not list its options now.
#[derive(Debug, Default)]
pub(crate) struct Known {
    pub entries: Vec<PickerEntry>,
    /// The trigger is as wide as these ask, since the others are not built while the list is closed.
    pub sets_width: bool,
}

impl Known {
    /// The options the trigger's width comes from, and how many could be chosen.
    fn measured<'e>(
        &'e self,
        listed: &'e [PickerEntry],
        count: usize,
    ) -> (&'e [PickerEntry], usize) {
        if self.sets_width {
            (&self.entries, self.entries.len())
        } else {
            (listed, count)
        }
    }

    /// The option of the id `chosen`: of those `listed`, else of these.
    fn find<'e>(&'e self, listed: &'e [PickerEntry], chosen: &str) -> Option<&'e PickerOption> {
        picker_options(listed)
            .chain(picker_options(&self.entries))
            .find(|option| option.id == chosen)
    }
}

impl<'a> SelectField<'a> {
    field_option_setters!(no_restore);

    /// The options of the chosen values that the options may lack (RC-SELECT-FIELD-11.3).
    pub(crate) fn known(mut self, known: Known) -> Self {
        self.known = known;
        self
    }

    /// Whether the field is dirty, for an owner that compares the values itself.
    pub(crate) fn dirty(mut self, dirty: bool) -> Self {
        self.dirty = Some(dirty);
        self
    }

    /// Takes a wrapping field's props whole.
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
            full_width: false,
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
            known: Known::default(),
            dirty: None,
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

    setters! {
        /// The options and groups (RC-SELECT-FIELD-3.2, RC-SELECT-FIELD-7.1).
        options(entries: impl IntoIterator<Item = impl Into<PickerEntry>>) => entries =
            Cow::Owned(entries.into_iter().map(Into::into).collect());
        /// The options and groups, borrowed: an owner that keeps its list hands it over without a
        /// copy each frame (RC-SELECT-FIELD-3.2, RC-SELECT-FIELD-7.1).
        options_ref(entries: &'a [PickerEntry]) => entries = Cow::Borrowed(entries);
        /// What the trigger shows without a choice; "Select an option" by default.
        placeholder(placeholder: impl Into<String>) = Some(placeholder.into());
        /// Leads the list with a search box; on by default past 10 options (RC-SELECT-FIELD-3.5).
        filterable(filterable: bool) = Some(filterable);
        /// Ends the frame with a clear button while there is a value to clear (RC-SELECT-FIELD-8.1).
        clearable(clearable: bool) = clearable;
        /// Makes the trigger as wide as the field instead of its longest option
        /// (RC-SELECT-FIELD-2.3).
        full_width(full_width: bool) = full_width;
        /// Caps a multiple select's values (RC-SELECT-FIELD-8.2).
        max_values(max: usize) = Some(max);
        /// Lists a first option of this label that stands for no value, in a single select.
        empty_label(label: impl Into<String>) = Some(label.into());
        /// Where a multiple select draws its chips (RC-SELECT-FIELD-4.4).
        chip_placement(placement: ChipPlacement) = placement;
        /// The committed value, which marks the field dirty while the value differs. Without
        /// it, a value set while the field has no focus is the committed one.
        committed(ids: impl IntoIterator<Item = impl Into<String>>) =
            Some(ids.into_iter().map(Into::into).collect());
        /// An error from outside, such as a form's.
        error(message: Option<&str>) = message.map(str::to_owned);
        /// Chooses among the nodes of a tree instead of the options (`mode="tree"`,
        /// RC-SELECT-FIELD-9.1); the list always has a search box.
        tree(nodes: impl IntoIterator<Item = TreeNode>) = Some(nodes.into_iter().collect());
        /// In a multiple tree choice, whether choosing a node chooses its descendants and a branch
        /// is chosen exactly when all its children are; on by default (RC-SELECT-FIELD-10.2).
        selection_propagation(propagation: bool) => propagation = propagation;
        /// Lets a tree choice hold branches, not only leaves (RC-SELECT-FIELD-9.6).
        selectable_branches(selectable: bool) = selectable;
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

/// `true` when the option's label or description holds `needle` (already normalized), ignoring
/// case and accents.
fn matches_filter(option: &PickerOption, needle: &str) -> bool {
    needle.is_empty()
        || normalize_match_text(&option.label, FILTER_MATCH).contains(needle)
        || option
            .description
            .as_deref()
            .is_some_and(|text| normalize_match_text(text, FILTER_MATCH).contains(needle))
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

impl SelectField<'_> {
    crate::field_value::show_field_control!(SelectFieldResponse);

    /// The trigger's width in `room`: its `natural` one (RC-SELECT-FIELD-2.2) or all of the room
    /// (RC-SELECT-FIELD-2.3).
    fn fitted(&self, natural: f32, room: f32) -> f32 {
        let wanted = if self.full_width { room } else { natural };
        wanted.min(room).max(48.0)
    }

    /// The select: its trigger, clear button, chips and open list.
    fn control(
        mut self,
        ui: &mut Ui,
        id: Id,
        trigger_id: Id,
    ) -> (SelectFieldResponse, Option<Validation>) {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let memory_id = id.with("select");
        let mut run = Run {
            memory: crate::form::kept(ui, memory_id).unwrap_or_default(),
            open_changed: None,
            changed: false,
            focus_trigger: false,
            activate: None,
        };
        let enabled = self.options.enabled && ui.is_enabled();
        let editable = enabled && !self.options.read_only;
        let multiple = self.value.is_multiple();
        let options = std::mem::take(&mut self.entries);
        let mut entries = self.with_empty(&options);
        let ids = self.value.ids();
        // A tree lists its visible nodes as options; every node, read as the value display
        // asks, names the chosen ones (RC-SELECT-FIELD-9.2, RC-SELECT-FIELD-9.4).
        let tree_nodes = self.tree.take();
        let index = tree_nodes.as_deref().map(TreeIndex::new);
        let mut tree_looks = None;
        let mut lookup: Cow<'_, [PickerEntry]> = Cow::Borrowed(&entries);
        if let Some(index) = &index {
            let (rows, looks, named) = self.tree_entries(index, &mut run.memory, &ids);
            entries = Cow::Owned(rows);
            tree_looks = Some(looks);
            lookup = Cow::Owned(named);
        }
        let option_count = picker_options(&lookup).count();
        let filterable = index.is_some() || self.filterable.unwrap_or(option_count > 10);
        let chip_ids = index.as_ref().filter(|_| multiple).map_or_else(
            || ids.clone(),
            |index| index.chip_ids(&ids, self.propagation),
        );
        let committed = run.memory.baseline.begin(&ids, self.committed.as_ref());
        if run.memory.open && (!editable || crate::overlay::left_open(ui.ctx(), memory_id)) {
            run.set_open(false);
        }
        let known = std::mem::take(&mut self.known);
        let find = |chosen: &str| known.find(&lookup, chosen);
        let height = self.options.size.control_height(tokens);
        let font = theme.control_font(self.options.size, Weight::Regular);
        let placeholder = self
            .placeholder
            .clone()
            .or_else(|| self.empty_label.clone())
            .unwrap_or_else(|| strings::SELECT_PLACEHOLDER.to_owned());
        let shown = TriggerText::of(&self.value, find, chip_ids.len(), &placeholder);

        // Beside the clear button, or around the chips.
        let measured = known.measured(&lookup, option_count);
        let measured = (measured.0, multiple.then_some(measured.1));
        let clear_shown = self.clearable && editable && !self.options.required && !ids.is_empty();
        let clear_side = height - 8.0;
        let inside = multiple && self.chip_placement == ChipPlacement::Inside;
        let trigger_width = if inside {
            ui.available_width()
        } else {
            let room = ui.available_width() - if clear_shown { clear_side + 4.0 } else { 0.0 };
            let natural = natural_width(ui, &mut run.memory, measured, &placeholder, &font);
            self.fitted(natural, room)
        };

        // Keys on the trigger and in the list (RC-SELECT-FIELD-3.1, RC-SELECT-FIELD-3.6).
        let search_id = id.with("search");
        let trigger_focused = ui.memory(|m| m.has_focus(trigger_id));
        crate::common::typing::settle_typing(ui.ctx(), search_id);
        let search_focused = ui.memory(|m| m.has_focus(search_id));
        let filter = if index.is_none() && filterable {
            run.memory.filter.clone()
        } else {
            String::new()
        };
        let filtered = filter_entries(&entries, &filter, self.also_named);
        let mut rows = entry_rows(&filtered);
        let full = self.is_full(&ids);
        let navigable: Vec<Row<'_>> = rows
            .iter()
            .filter(|row| !matches!(row, Row::Option(option) if full && !ids.contains(&option.id)))
            .cloned()
            .collect();
        if editable && (trigger_focused || search_focused) {
            run.list_keys(ui, &navigable, (filterable, height + 1.0), index.as_ref());
        }
        // egui drops focus on Escape before the pass, so an open list closes on it wherever
        // focus was (RC-SELECT-FIELD-3.6).
        if editable && run.memory.open && ui.input(|input| input.key_pressed(Key::Escape)) {
            run.set_open(false);
            run.focus_trigger = true;
        }
        if editable && trigger_focused && !run.memory.open {
            run.memory.typeahead.hold_space(ui, TYPEAHEAD_PAUSE);
            run.typed_on_trigger(
                ui,
                filterable,
                (!multiple).then_some(&*entries),
                ids.first(),
            );
        }

        // The frame: chips inside it, or the trigger alone.
        let top_left = ui.cursor().min;
        let mut removed = None;
        let mut frame_rect = Rect::from_min_size(top_left, vec2(trigger_width, height));
        let frame_shape = ui.painter().add(Shape::Noop);
        let named: Vec<chips::Chip> = chip_ids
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
            let room = Rect::from_min_size(
                top_left + vec2(4.0, 3.0),
                vec2(trigger_width - chevron_room - 4.0, height - 6.0),
            );
            let salts = (id.with("chips-inside"), id);
            let (used, chip) = self.chips(
                ui,
                salts,
                (room, Some(height - 6.0)),
                &named,
                (editable, trigger_id),
            );
            frame_rect.max.y = frame_rect.max.y.max(top_left.y + used.height() + 6.0);
            removed = chip;
        }
        // The trigger takes presses on the frame not taken by a chip.
        let reads_enabled = editable || self.options.read_only;
        let trigger = picker::trigger(
            ui,
            (frame_rect, trigger_id),
            enabled,
            (
                Role::ComboBox,
                reads_enabled,
                &self.options.label,
                &shown.text,
            ),
        );
        if trigger.clicked() {
            // A press focuses the trigger, as a button on the web, so the keys work in the list it
            // opens (RC-SELECT-FIELD-3.1).
            run.focus_trigger = true;
            run.set_open(editable && !run.memory.open);
        }
        let clear = clear_shown.then(|| {
            let rect = Rect::from_min_size(
                pos2(frame_rect.right() + 4.0, frame_rect.top() + 4.0),
                Vec2::splat(clear_side),
            );
            let response = crate::common::press::button(ui, rect, id.with("clear"));
            let name = strings::clear_value(&self.options.label);
            response.describe(&|| WidgetInfo::labeled(Role::Button, true, &name));
            response
        });
        if clear.as_ref().is_some_and(Response::clicked) {
            self.value.clear();
            run.changed = true;
            run.focus_trigger = true;
        }
        if run.memory.open && run.open_changed == Some(true) {
            run.highlight_on_open(ui, &ids, &navigable, filterable.then_some(search_id));
        }

        // The open list.
        // The rows of an opening pass are not filtered yet: the next one takes its first match.
        if run.memory.highlight.is_none()
            && run.memory.open
            && !run.memory.filter.is_empty()
            && run.open_changed != Some(true)
        {
            run.memory.highlight = step_key(&navigable, None, 1);
        }
        if !crate::picker::lists_options(&rows) {
            rows.push(Row::Message(strings::NO_RESULTS.to_owned()));
        }
        let mut pressed_inside = false;
        let mut parts = (None, None);
        if run.memory.open {
            let selected = self.list_selected(&ids, index.as_ref());
            let mut anchor = frame_rect;
            if let Some(index) = &index {
                let fit = tree_fit(ui, index, (multiple, self.options.size), &font);
                anchor.max.x = anchor.max.x.max(anchor.min.x + fit);
            }
            let list = list::List {
                id: id.with("list"),
                anchor: crate::common::layer::on_screen(ui.ctx(), ui.layer_id(), anchor),
                rows: &rows,
                size: self.options.size,
                selected: &selected,
                multiple,
                label: &self.options.label,
                query: None,
                header: None,
                checkboxes: multiple,
                full: full.then_some(&ids),
                tree: tree_looks.as_ref(),
            };
            let shown = run.show_list(ui, &list, filterable.then_some(search_id));
            pressed_inside = shown.pressed_inside;
            run.activate = shown.activated.or(run.activate.take());
            parts = (shown.check, shown.expand);
        }
        if let Some(index) = &index {
            self.pick_in_tree(ui, &mut run, index, parts, editable);
        }

        // Picking (RC-SELECT-FIELD-3.3, RC-SELECT-FIELD-3.4).
        if let Some(RowKey::Option(picked)) = run.activate.take()
            && editable
            && find(&picked).is_some_and(|option| !option.disabled)
        {
            self.pick(&mut run, picked);
        }

        // A press outside the trigger and the list closes it, as do the keyboard moving on and
        // the trigger scrolling away (RC-OVERLAY-1.7).
        if run.memory.open && run.open_changed.is_none() {
            let popup = id.with("list").with("popup");
            run.close_on_leave(&trigger, frame_rect, popup, pressed_inside);
        }
        run.follow_keyboard(ui, search_id, trigger_id);

        // Chips after the select (RC-SELECT-FIELD-4.1, RC-SELECT-FIELD-4.2).
        let mut used = frame_rect.union(clear.as_ref().map_or(frame_rect, |clear| clear.rect));
        if multiple && !inside && !named.is_empty() {
            let room = Rect::from_min_size(
                pos2(top_left.x, used.bottom() + 4.0),
                vec2(
                    ui.available_width(),
                    chips::chip_look(&theme, self.options.size).height,
                ),
            );
            let salts = (id.with("chips"), id.with("below"));
            let (below, chip) = self.chips(ui, salts, (room, None), &named, (editable, trigger_id));
            used = used.union(below);
            removed = removed.or(chip);
        }
        if let Some(chip) = removed {
            run.changed |= self.remove_chip(&chip, index.as_ref());
        }
        hold_arrows(ui, trigger_id, run.memory.open);

        // The problems show once the mode says so, after a change or once the field is left
        // (RC-SELECT-FIELD-1.3). Focus moving into the open list stays in the field.
        let value = self.value.ids();
        let left = run.open_changed == Some(false) || (trigger.lost_focus() && !run.memory.open);
        let (validation, actual) = crate::field_value::settle(
            ui,
            &self.options,
            &mut run.memory.shown,
            (run.changed, left),
            value.is_empty(),
            Vec::new(),
            self.error.as_ref(),
        );

        let mut cut = false;
        // Painting the trigger: the chips of a disabled field keep their strength.
        crate::common::text_control(ui, enabled, |ui| {
            set_control_frame(
                ui,
                &theme,
                frame_shape,
                frame_rect,
                FrameState {
                    focused: run.memory.open || (focus_visible(&trigger) && trigger.has_focus()),
                    dirty: self.dirty.unwrap_or(value != committed),
                    status: validation.status,
                    read_only: self.options.read_only,
                    disabled: !enabled,
                },
            );
            let line = Rect::from_min_size(frame_rect.min, vec2(frame_rect.width(), height));
            cut = shown.paint(ui, line, font, (!enabled, !inside || named.is_empty()));
        });
        crate::tooltip::whole_text(&trigger, cut && !run.memory.open, &shown.text);
        if let Some(clear) = &clear {
            paint_clear(ui, clear, self.options.size);
        }
        ui.allocate_rect(used, Sense::hover());
        // Focus stays on the trigger or the search box, which names the highlighted option
        // (RC-SELECT-FIELD-3.1).
        let open = run.memory.open;
        accesskit_node(ui.ctx(), trigger_id, &mut |node| node.set_expanded(open));
        let highlight = run.memory.highlight.as_ref().filter(|_| open);
        if let Some(active) = list::active_row(id.with("list"), &rows, highlight) {
            let input = if filterable { search_id } else { trigger_id };
            accesskit_node(ui.ctx(), input, &mut |node| {
                node.set_active_descendant(active.accesskit_id());
            });
        }
        crate::overlay::note_open(ui.ctx(), memory_id, open);
        let focused = open || ui.memory(|m| m.has_focus(trigger_id));
        run.memory.baseline.end(&value, focused);
        memory::store(ui.ctx(), memory_id, run.memory);
        (
            SelectFieldResponse {
                response: crate::common::marked(trigger, run.changed),
                changed: run.changed,
                open_changed: run.open_changed,
                open,
                value,
                validation,
            },
            actual,
        )
    }

    /// Whether the most values are chosen, which blocks every other option.
    fn is_full(&self, ids: &[String]) -> bool {
        self.value.is_multiple() && self.max_values.is_some_and(|max| ids.len() >= max)
    }

    /// The options with the empty option first, for a single value that has one.
    fn with_empty<'o>(&self, options: &'o [PickerEntry]) -> Cow<'o, [PickerEntry]> {
        let Some(label) = self
            .empty_label
            .as_ref()
            .filter(|_| !self.value.is_multiple())
        else {
            return Cow::Borrowed(options);
        };
        let empty = PickerOption::new(EMPTY_ID, label.clone()).into();
        std::iter::once(empty)
            .chain(options.iter().cloned())
            .collect()
    }

    /// The rows of a tree's visible nodes, opened for the chosen ones while the list is closed,
    /// their looks, and every node as the value display names it.
    fn tree_entries(
        &self,
        index: &TreeIndex<'_>,
        memory: &mut Memory,
        ids: &[String],
    ) -> (
        Vec<PickerEntry>,
        HashMap<String, TreeLook>,
        Vec<PickerEntry>,
    ) {
        if !memory.open {
            memory.expanded = index.expanded_for(ids);
        }
        let visible = index.visible(&memory.expanded, &memory.filter);
        let chosen = index.chosen(ids, self.value.is_multiple() && self.propagation);
        let (options, looks) = index.row_options(&visible, &chosen);
        let rows = options.into_iter().map(PickerEntry::from).collect();
        let named = index
            .nodes
            .iter()
            .map(|indexed| {
                let node = indexed.node;
                let name = index.display(&node.id, self.value_display);
                let mut option = PickerOption::new(node.id.clone(), name.unwrap_or_default());
                option.icon = node.icon;
                option.disabled = node.disabled;
                option.into()
            })
            .collect();
        (rows, looks, named)
    }

    /// The chips in `room`, wrapping (RC-SELECT-FIELD-4.1, RC-SELECT-FIELD-4.2). Gives the room
    /// they take and the chip removed.
    fn chips(
        &self,
        ui: &mut Ui,
        (area, id): (Id, Id),
        (room, row): (Rect, Option<f32>),
        named: &[chips::Chip],
        (editable, trigger_id): (bool, Id),
    ) -> (Rect, Option<String>) {
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(area)
                .max_rect(room)
                .layout(egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true)),
        );
        child.spacing_mut().item_spacing = vec2(4.0, 4.0);
        if let Some(row) = row {
            child.set_row_height(row);
        }
        let size = self.options.size;
        let removed = chips::chips(&mut child, id, named, size, editable, trigger_id);
        (child.min_rect(), removed)
    }

    /// The options the open list marks chosen: the empty option for no value, and in a tree a
    /// branch whose children are all chosen (RC-SELECT-FIELD-10.2).
    fn list_selected(&self, ids: &[String], index: Option<&TreeIndex<'_>>) -> Vec<String> {
        match (&self.value, index) {
            (SelectValue::Single(None), None) if self.empty_label.is_some() => {
                vec![EMPTY_ID.to_owned()]
            }
            (SelectValue::Multiple(_), Some(index)) => index
                .chosen(ids, self.propagation)
                .into_iter()
                .filter_map(|at| index.id_at(at))
                .collect(),
            _ => ids.to_vec(),
        }
    }

    /// Picks in a tree (RC-SELECT-FIELD-9.3, RC-SELECT-FIELD-9.6, RC-SELECT-FIELD-10.2): a
    /// branch row expands or collapses unless it is an expanded, choosable branch; a checkbox
    /// chooses.
    fn pick_in_tree(
        &mut self,
        ui: &Ui,
        run: &mut Run,
        index: &TreeIndex<'_>,
        (mut choose, mut toggle): (Option<String>, Option<String>),
        editable: bool,
    ) {
        let filtering = !run.memory.filter.trim().is_empty();
        if let Some(RowKey::Option(picked)) = run.activate.take() {
            let expanded = filtering || run.memory.expanded.contains(&picked);
            if index.is_branch(&picked) && (!self.selectable_branches || !expanded) {
                toggle = Some(picked);
            } else {
                choose = Some(picked);
            }
        }
        if let Some(branch) = toggle.filter(|_| !filtering) {
            toggle_id(&mut run.memory.expanded, &branch);
            run.memory.highlight = Some(RowKey::Option(branch));
            ui.ctx().request_repaint();
        }
        let Some(picked) = choose
            .filter(|picked| editable && index.node(picked).is_some_and(|node| !node.disabled))
        else {
            return;
        };
        match &mut self.value {
            SelectValue::Single(value) => {
                if index.is_branch(&picked) && !self.selectable_branches {
                    return;
                }
                run.choose(value, Some(picked));
            }
            SelectValue::Multiple(values) => {
                let new = index.toggle(values, &picked, self.propagation, self.selectable_branches);
                // A branch brings all its leaves or none (RC-SELECT-FIELD-8.2).
                if self.max_values.is_some_and(|max| new.len() > max) && new.len() > values.len() {
                    return;
                }
                run.changed |= new != **values;
                **values = new;
                run.memory.highlight = Some(RowKey::Option(picked));
            }
        }
    }

    /// Picks an option (RC-SELECT-FIELD-3.3, RC-SELECT-FIELD-3.4): it becomes the value and the
    /// list closes, or it joins or leaves the values unless the most are chosen.
    fn pick(&mut self, run: &mut Run, picked: String) {
        let full = self.is_full(&self.value.ids());
        match &mut self.value {
            SelectValue::Single(value) => {
                run.choose(value, (picked != EMPTY_ID).then_some(picked));
            }
            SelectValue::Multiple(values) if !full || values.contains(&picked) => {
                toggle_id(values, &picked);
                run.changed = true;
            }
            SelectValue::Multiple(_) => {}
        }
    }

    /// A chip's remove button takes its option out of the values; with propagation a tree chip
    /// takes its descendants and ancestors along (RC-SELECT-FIELD-10.3). Tells whether it did.
    fn remove_chip(&mut self, chip: &str, index: Option<&TreeIndex<'_>>) -> bool {
        let SelectValue::Multiple(values) = &mut self.value else {
            return false;
        };
        match index {
            Some(index) if self.propagation && index.find(chip).is_some() => {
                **values = index.toggle(values, chip, true, self.selectable_branches);
            }
            Some(_) | None => values.retain(|value| value != chip),
        }
        true
    }
}

/// A pass of the control: the memory it changes and what it found so far.
struct Run {
    memory: Memory,
    open_changed: Option<bool>,
    changed: bool,
    /// The trigger takes the focus back.
    focus_trigger: bool,
    /// The row to pick.
    activate: Option<RowKey>,
}

impl Run {
    /// Opens or closes the list; closing clears the filter and the highlight.
    fn set_open(&mut self, open: bool) {
        if self.memory.open != open {
            self.memory.open = open;
            self.open_changed = Some(open);
            if !open {
                self.memory.filter.clear();
                self.memory.highlight = None;
            }
        }
    }

    /// Makes `new` the single value, closes the list and gives the trigger the focus back.
    fn choose(&mut self, value: &mut Option<String>, new: Option<String>) {
        self.changed |= *value != new;
        *value = new;
        self.set_open(false);
        self.focus_trigger = true;
    }

    /// The keys on the trigger and in the list (RC-SELECT-FIELD-3.1, RC-SELECT-FIELD-3.6): arrows
    /// open the list or move its highlight, Enter and Space pick, and the page and tree keys move
    /// in it.
    fn list_keys(
        &mut self,
        ui: &Ui,
        navigable: &[Row<'_>],
        (filterable, row_height): (bool, f32),
        index: Option<&TreeIndex<'_>>,
    ) {
        let memory = &mut self.memory;
        let open = memory.open;
        let (down, up, pick) = ui.input_mut(|input| {
            let down = input.consume_key(Modifiers::NONE, Key::ArrowDown);
            let up = input.consume_key(Modifiers::NONE, Key::ArrowUp);
            let mut press = |key| crate::common::press::take(input, Modifiers::NONE, key);
            let enter = open && press(Key::Enter);
            let space = open && !filterable && press(Key::Space);
            (down, up, enter || space)
        });
        if down || up {
            let step = if down { 1 } else { -1 };
            memory.scroll = true;
            if open {
                memory.highlight = step_key(navigable, memory.highlight.as_ref(), step)
                    .or(memory.highlight.take());
            } else {
                self.set_open(true);
            }
        }
        if self.memory.open {
            page_keys(ui, &mut self.memory, navigable, row_height);
        }
        if pick {
            // The filter changed last pass: its first option takes the highlight below.
            let first = (!self.memory.filter.is_empty()).then(|| step_key(navigable, None, 1));
            self.activate = self.memory.highlight.clone().or(first.flatten());
        }
        if let Some(index) = index
            && self.memory.open
        {
            tree_keys(ui, &mut self.memory, index);
        }
    }

    /// A printable key on the closed trigger opens a filtering list with it in the filter, or
    /// picks the next enabled option of a `single` value that the letters of a second start.
    fn typed_on_trigger(
        &mut self,
        ui: &Ui,
        filterable: bool,
        single: Option<&[PickerEntry]>,
        chosen: Option<&String>,
    ) {
        if filterable {
            let typed = ui.input(|input| typed_text(&input.events));
            if !typed.is_empty() {
                self.set_open(true);
                self.memory.filter = typed;
            }
        } else if let Some(entries) = single {
            let options: Vec<&PickerOption> = picker_options(entries)
                .filter(|option| !option.disabled)
                .collect();
            let count = options.len();
            // Without a chosen option a search starts at the first, the one after the last.
            let from = chosen
                .and_then(|chosen| options.iter().position(|option| option.id == *chosen))
                .unwrap_or(count.saturating_sub(1));
            let label = |at: usize| options.get(at).map(|option| option.label.as_str());
            let typeahead = &mut self.memory.typeahead;
            let next = typeahead.step(ui, TYPEAHEAD_PAUSE, from, count, label);
            if let Some(next) = next.and_then(|at| options.get(at)) {
                self.activate = Some(RowKey::Option(next.id.clone()));
            }
        }
    }

    /// Opening highlights the chosen option, else the first (RC-SELECT-FIELD-3.1); a filtering
    /// list focuses its search box, which starts with a fresh caret, after any text typed on the
    /// trigger. Such text highlights its first match once it has filtered the list.
    fn highlight_on_open(
        &mut self,
        ui: &Ui,
        ids: &[String],
        navigable: &[Row<'_>],
        search: Option<Id>,
    ) {
        self.memory.highlight = ids
            .first()
            .map(|chosen| RowKey::Option(chosen.clone()))
            .filter(|key| navigable.iter().any(|row| row.is_at(key)))
            .or_else(|| step_key(navigable, None, 1))
            .filter(|_| self.memory.filter.is_empty());
        self.memory.scroll = true;
        self.memory.focus_search = search.is_some();
        if let Some(search_id) = search {
            TextEdit::store_state(ui.ctx(), search_id, TextEditState::default());
            ui.ctx().request_repaint();
        }
    }

    /// Shows the open `list`, with the `search` box as its header while it filters.
    fn show_list(&mut self, ui: &Ui, list: &list::List<'_, '_>, search: Option<Id>) -> list::Shown {
        let opening = self.open_changed.is_some();
        let Memory {
            filter,
            focus_search,
            highlight,
            scroll,
            ..
        } = &mut self.memory;
        let mut filter_changed = false;
        let changed = &mut filter_changed;
        let filter_label = strings::filter_label(list.label);
        let header = search.map(|search_id| {
            let header: list::Header<'_> = Box::new(move |ui: &mut Ui| {
                // The opening pass can be a disabled sizing pass. Focus before TextEdit handles
                // the next keystroke, without replaying a key that opened the list.
                if *focus_search && !opening && ui.is_enabled() {
                    ui.memory_mut(|m| m.request_focus(search_id));
                    *focus_search = false;
                }
                *changed = search_box(ui, search_id, filter, &filter_label);
            });
            header
        });
        let shown =
            list::List { header, ..*list }.show(ui.ctx(), highlight, std::mem::take(scroll));
        if filter_changed {
            *highlight = None;
        }
        shown
    }

    /// Closes the open list on a press outside the `frame` and the list, on the keyboard moving on
    /// and on the trigger scrolling away (RC-OVERLAY-1.7).
    fn close_on_leave(&mut self, trigger: &Response, frame: Rect, popup: Id, inside: bool) {
        if let Some(refocus) = left_popup(trigger, (inside, &[frame]), &[popup], &[trigger.id]) {
            self.set_open(false);
            self.focus_trigger |= refocus;
        }
    }

    /// Gives the trigger the focus back when asked; else, while the list is open, a press on it,
    /// which takes egui's focus away, keeps the keyboard where it was (RC-SELECT-FIELD-3.4).
    /// Whatever reads the focused widget first gives the focus up, a page that scrolls to it for
    /// one, so it is the last pass that tells.
    fn follow_keyboard(&mut self, ui: &Ui, search_id: Id, trigger_id: Id) {
        let open = self.memory.open;
        let kept = self.memory.keyboard.filter(|_| open);
        if self.focus_trigger {
            crate::common::focus_in_place(ui.ctx(), trigger_id);
        }
        ui.memory_mut(|m| {
            if !self.focus_trigger
                && let Some(kept) = kept
                && m.focused().is_none()
            {
                m.request_focus(kept);
            }
            self.memory.keyboard = [search_id, trigger_id]
                .into_iter()
                .find(|held| open && m.has_focus(*held));
        });
    }
}

/// The width a tree's popover takes to fit its deepest rows: indent, expand button, checkbox,
/// icon, label, the rows' 8 px padding and the list's 4 px padding on both sides.
fn tree_fit(
    ui: &Ui,
    index: &TreeIndex<'_>,
    (multiple, size): (bool, Size),
    font: &egui::FontId,
) -> f32 {
    let checkbox = if multiple { 24.0 } else { 0.0 };
    let icon = size.icon_size(Theme::of(ui).tokens) + 8.0;
    let rows = index.nodes.iter().map(|indexed| {
        let node = indexed.node;
        indexed.depth as f32 * 20.0
            + 20.0
            + checkbox
            + node.icon.map_or(0.0, |_| icon)
            + galley(ui, node.label.as_str(), font.clone()).size().x
            + 4.0
            + 8.0
            + 8.0
    });
    rows.fold(0.0, f32::max)
}

/// What the trigger shows (RC-SELECT-FIELD-2.1).
struct TriggerText {
    text: String,
    /// The chosen option's icon.
    icon: Option<Glyph>,
    /// The chosen option's color.
    swatch: Option<Color32>,
    placeholder: bool,
    /// The value names no option.
    missing: bool,
}

impl TriggerText {
    /// The chosen label, the count of `chips` while some are chosen, or the placeholder.
    fn of<'o>(
        value: &SelectValue<'_>,
        find: impl Fn(&str) -> Option<&'o PickerOption>,
        chips: usize,
        placeholder: &str,
    ) -> Self {
        let chosen = match value {
            SelectValue::Single(value) => value.as_deref(),
            SelectValue::Multiple(values) => (!values.is_empty()).then_some(""),
        };
        let option = chosen.and_then(find).filter(|_| !value.is_multiple());
        let text = match (chosen, option) {
            (None, _) => placeholder.to_owned(),
            (Some(_), Some(option)) => option.label.clone(),
            (Some(_), None) if value.is_multiple() => strings::selected_count(chips),
            (Some(chosen), None) => chosen.to_owned(),
        };
        Self {
            text,
            icon: option.and_then(|option| option.icon),
            swatch: option.and_then(|option| option.swatch),
            placeholder: chosen.is_none(),
            missing: chosen.is_some() && option.is_none() && !value.is_multiple(),
        }
    }

    /// Paints the chevron at the end of the `line` and, when `texts`, the text before it after
    /// the icon: muted for the placeholder and while disabled, in italics for a value no option
    /// names. Answers whether the text is cut short.
    fn paint(
        &self,
        ui: &Ui,
        line: Rect,
        font: egui::FontId,
        (disabled, texts): (bool, bool),
    ) -> bool {
        let theme = Theme::of(ui);
        let painter = ui.painter();
        let muted = theme.muted();
        let center = line.center().y;
        let chevron =
            Rect::from_center_size(pos2(line.right() - 8.0 - 8.0, center), Vec2::splat(16.0));
        Glyph::ChevronDown.paint(painter, chevron, muted);
        if !texts {
            return false;
        }
        let mut x = line.left() + 8.0;
        if let Some(glyph) = self.icon {
            let spot = Rect::from_min_size(pos2(x, center - 8.0), Vec2::splat(16.0));
            glyph.paint(painter, spot, muted);
            x += 16.0 + 6.0;
        }
        if let Some(color) = self.swatch {
            let spot = Rect::from_min_size(pos2(x, center - 8.0), Vec2::splat(16.0));
            picker::paint_swatch(painter, spot, color, &theme);
            x += 16.0 + 6.0;
        }
        let color = if self.placeholder {
            muted
        } else {
            crate::common::control_ink(&theme, !disabled)
        };
        // `.ui-select-field__value[data-missing] { font-style: italic }`.
        let text = crate::common::rich(&theme, self.text.as_str(), font.clone());
        let text = egui::WidgetText::from(if self.missing { text.italics() } else { text });
        let room = (chevron.left() - 6.0 - x).max(0.0);
        let text = text.into_galley(
            ui,
            Some(egui::TextWrapMode::Truncate),
            room,
            egui::FontSelection::FontId(font),
        );
        let cut = text.elided;
        painter.galley(pos2(x, center - text.size().y / 2.0), text, color);
        cut
    }
}

/// Paints the clear button: a round hover fill, the mark and its focus halo.
fn paint_clear(ui: &Ui, clear: &Response, size: Size) {
    let theme = Theme::of(ui);
    let diameter = clear.rect.height();
    if clear.hovered() {
        ui.painter()
            .circle_filled(clear.rect.center(), diameter / 2.0, theme.hover());
    }
    Glyph::XMark.paint(
        ui.painter(),
        Rect::from_center_size(
            clear.rect.center(),
            Vec2::splat(size.icon_size(theme.tokens)),
        ),
        theme.muted(),
    );
    if focus_visible(clear) {
        paint_focus_halo(
            ui.painter(),
            clear.rect,
            rusty_theme::radius(diameter / 2.0),
            &theme,
        );
    }
}

/// Locks the arrows to the focused trigger: without the lock egui moves focus to a neighbour on
/// an arrow key before the select reads it (RC-SELECT-FIELD-3.1). An open list keeps them too.
fn hold_arrows(ui: &Ui, trigger_id: Id, open: bool) {
    if open {
        crate::common::rove::keep_arrows(ui.ctx(), trigger_id);
    }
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
}

/// Right expands the highlighted branch or steps into it, Left collapses it or steps to its
/// parent, while the search box is empty (RC-SELECT-FIELD-9.6).
fn tree_keys(ui: &Ui, memory: &mut Memory, index: &TreeIndex<'_>) {
    if !memory.filter.is_empty() {
        return;
    }
    let Some(RowKey::Option(at_id)) = memory.highlight.clone() else {
        return;
    };
    let Some(at) = index.find(&at_id) else {
        return;
    };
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

/// Home, End, Page Up and Page Down move the open list's highlight, with the search box focused
/// too; a page is the rows of `row_height` the list shows.
fn page_keys(ui: &Ui, memory: &mut Memory, navigable: &[Row<'_>], row_height: f32) {
    if !ui.input(|input| input.modifiers.is_none()) {
        return;
    }
    let page = (list::MAX_HEIGHT / row_height).floor().max(1.0) as isize;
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
        .and_then(|(_, from, step)| step_key(navigable, from, step))
    });
    if target.is_some() {
        memory.highlight = target;
        memory.scroll = true;
    }
}

/// The printable text of `events`.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "egui's input events: only text is read here, and egui adds more"
)]
fn typed_text(events: &[egui::Event]) -> String {
    let texts = events.iter().filter_map(|event| match event {
        egui::Event::Text(text) if text.trim() == text.as_str() => Some(text.as_str()),
        _ => None,
    });
    texts.collect()
}

/// The trigger's width (RC-SELECT-FIELD-2.2): the widest label, the placeholder or, with several
/// values, the count, with the icon, the padding, the 6 px gap, the chevron and the border.
/// Measured again only when a label, the font or the count changes, as ui-components'
/// `useWidestTextWidth` memoizes it.
fn natural_width(
    ui: &Ui,
    memory: &mut Memory,
    (lookup, count): (&[PickerEntry], Option<usize>),
    placeholder: &str,
    font: &egui::FontId,
) -> f32 {
    let lead = |shows: fn(&PickerOption) -> bool| {
        let shown = picker_options(lookup).any(shows);
        if shown { 16.0 + 6.0 } else { 0.0 }
    };
    let around =
        8.0 + 32.0 + lead(|option| option.icon.is_some()) + lead(|option| option.swatch.is_some());
    let key = {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        for option in picker_options(lookup) {
            option.label.hash(&mut hasher);
        }
        placeholder.hash(&mut hasher);
        count.hash(&mut hasher);
        font.size.to_bits().hash(&mut hasher);
        font.family.hash(&mut hasher);
        ui.ctx().pixels_per_point().to_bits().hash(&mut hasher);
        hasher.finish()
    };
    if let Some((kept, width)) = memory.widest
        && kept == key
    {
        return width + around;
    }
    let width = picker_options(lookup)
        .map(|option| option.label.as_str())
        .chain([placeholder])
        .map(|label| galley(ui, label, font.clone()).size().x)
        .chain(count.map(|count| {
            galley(ui, strings::selected_count(count), font.clone())
                .size()
                .x
        }))
        .fold(0.0, f32::max);
    memory.widest = Some((key, width));
    width + around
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
    let mut child = ui.new_child(crate::common::row_in(rect.shrink2(vec2(8.0, 0.0))));
    let look = BareText {
        placeholder: Some(strings::SEARCH),
        min_size: vec2(width - 16.0, height),
        align: Some(egui::Align2::LEFT_CENTER),
        enabled: ui.is_enabled(),
        frame: Some(rect),
        ..BareText::new(id, &font, width - 16.0)
    };
    let response = look.show(&mut child, text).response.response;
    let label = label.to_owned();
    accesskit_node(ui.ctx(), id, &mut |node| {
        node.set_label(label.clone());
    });
    response.changed()
}
