//! List view: rows to select, act on, reorder, search by typing and scroll through at length
//! (`specs/LIST-ROW.md`, RC-LIST-ROW-3).

use crate::common::reveal::RevealingScroll as _;
use crate::common::{forward_setters, memory, setters};
use crate::fit::{Typeahead, page_target};
use std::{
    borrow::Cow,
    collections::{BTreeSet, HashMap, HashSet},
    sync::Arc,
};

use egui::{
    CursorIcon, Id, IdSalt, Key, Modifiers, Rect, Response, Role, ScrollArea, Sense, Stroke,
    TextureId, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::{
    DragHandle, EmptyState, EmptyVariant, Glyph, Tone,
    choice::{CheckMark, row_check},
    common::{
        auto_scroll::{auto_scroll, auto_scroll_around},
        drag_abandoned,
        drop_spot::{drop_at, next_spot, spot_allowed},
        focus_is_free, focus_visible, paint_focus_inset,
        selection::{Range, Select, Selecting, between, clear},
        take_escape_key, touch,
    },
    fit::{
        Arrows, Step, hold_arrows, hold_row_keys, nearest_remaining_by, one_line,
        step_pressed_with_modifiers,
    },
    list_row::{Leading, LeadingVariant, ListLoading, ListRowContent},
};

/// Rows a list view draws when it virtualizes by itself: more than this many (RC-LIST-ROW-3.6).
pub const AUTO_VIRTUALIZE_ROWS: usize = 100;

/// How many rows the reader may select (`selectionMode`, RC-LIST-ROW-3.3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SelectionMode {
    /// No selection. The default.
    #[default]
    None,
    /// One row at most.
    Single,
    /// Any number of rows.
    Multiple,
}

impl SelectionMode {
    /// Whether `key` is selected: with `Single` only the first key of a selection that holds more,
    /// as one kept from `Multiple` does (RC-LIST-ROW-3.3).
    pub(crate) fn holds(self, selection: &BTreeSet<String>, key: &str) -> bool {
        match self {
            Self::Single => selection.first().is_some_and(|first| first == key),
            Self::None | Self::Multiple => selection.contains(key),
        }
    }

    /// Selects or deselects `key`; whether the selection changed.
    pub(crate) fn toggle(self, selection: &mut BTreeSet<String>, key: &str) -> bool {
        match self {
            Self::None => return false,
            Self::Single => {
                let was = self.holds(selection, key);
                selection.clear();
                if !was {
                    selection.insert(key.to_owned());
                }
            }
            Self::Multiple => {
                if !selection.remove(key) {
                    selection.insert(key.to_owned());
                }
            }
        }
        true
    }
}

/// How presses select (`selectionBehavior`, RC-LIST-ROW-3.3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SelectionBehavior {
    /// Each row draws a checkbox, and a press toggles the row. The default.
    #[default]
    Toggle,
    /// A press replaces the selection; Ctrl adds a row and Shift a range.
    Replace,
}

/// What starts a row's pointer drag while the list reorders (`reorder.dragTrigger`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DragTrigger {
    /// Anywhere on the row. The default.
    #[default]
    Row,
    /// Only its drag handle.
    Handle,
}

/// Where moved rows land beside the target row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DropPosition {
    /// Before the target.
    Before,
    /// After the target.
    After,
}

/// A drop of dragged rows (`reorder.onMove`, RC-LIST-ROW-3.5). The list never reorders its rows
/// itself: the owner applies the move and passes the new order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListMove {
    /// The keys of the rows moved, in list order.
    pub keys: Vec<String>,
    /// The row they land beside.
    pub target: String,
    /// Before or after it.
    pub position: DropPosition,
}

/// One row of a [`ListView`] (`ListViewItem`).
#[must_use]
#[derive(Clone, Debug)]
pub struct ListViewItem<'a> {
    key: Cow<'a, str>,
    content: ListRowContent<'a>,
    text_value: Option<Cow<'a, str>>,
    url: Option<Cow<'a, str>>,
}

impl<'a> ListViewItem<'a> {
    /// A row keyed by `key` (unique in its list), titled `title`; both may be borrowed, so a
    /// caller can build its rows each frame without copying their text.
    pub fn new(key: impl Into<Cow<'a, str>>, title: impl Into<Cow<'a, str>>) -> Self {
        Self {
            key: key.into(),
            content: ListRowContent::new(title),
            text_value: None,
            url: None,
        }
    }

    forward_setters! {
        content:
        /// The muted line under the title.
        meta(meta: impl Into<Cow<'a, str>>);
        /// What assistive technology reads for the meta line in place of its drawn text.
        spoken_meta(spoken: impl Into<Cow<'a, str>>);
        /// A glyph beside the title and meta.
        glyph(glyph: Glyph);
        /// Decorative media before the text.
        leading(leading: Leading);
        /// How the leading media is framed.
        leading_variant(variant: LeadingVariant);
        /// `Danger` draws the meta line in the danger color.
        tone(tone: Tone);
    }

    /// An image thumbnail before the text.
    pub fn image(self, texture: TextureId) -> Self {
        self.leading(Leading::Image(texture))
            .leading_variant(LeadingVariant::Image)
    }

    setters! {
        /// The text typeahead matches; the title by default (RC-LIST-ROW-3.2).
        text_value(text: impl Into<Cow<'a, str>>) = Some(text.into());
        /// Follows `url` on Enter or a press, as the row's action.
        url(url: impl Into<Cow<'a, str>>) = Some(url.into());
    }

    /// The row's key.
    pub fn key(&self) -> &str {
        &self.key
    }

    fn text(&self) -> &str {
        self.text_value
            .as_deref()
            .unwrap_or_else(|| self.content.title())
    }
}

/// A titled group of rows (`ListViewSection`, RC-LIST-ROW-3.4).
#[derive(Clone, Debug)]
pub struct ListViewSection<'a> {
    #[expect(
        dead_code,
        reason = "the section's key in ui-components' API; nothing here reads it yet"
    )]
    key: String,
    title: Cow<'a, str>,
    items: Vec<ListViewItem<'a>>,
}

impl<'a> ListViewSection<'a> {
    /// A section keyed by `key`, headed `title`, holding `items`.
    pub fn new(
        key: impl Into<String>,
        title: impl Into<Cow<'a, str>>,
        items: Vec<ListViewItem<'a>>,
    ) -> Self {
        Self {
            key: key.into(),
            title: title.into(),
            items,
        }
    }
}

/// A row or a section of a [`ListView`].
#[derive(Clone, Debug)]
pub enum ListViewEntry<'a> {
    /// A row.
    Item(ListViewItem<'a>),
    /// A section of rows under a header.
    Section(ListViewSection<'a>),
}

impl<'a> From<ListViewItem<'a>> for ListViewEntry<'a> {
    fn from(item: ListViewItem<'a>) -> Self {
        Self::Item(item)
    }
}

impl<'a> From<ListViewSection<'a>> for ListViewEntry<'a> {
    fn from(section: ListViewSection<'a>) -> Self {
        Self::Section(section)
    }
}

/// What a list view reported this frame.
#[derive(Debug)]
pub struct ListViewResponse {
    /// The scrolling list.
    pub response: Response,
    /// The selection changed (`onSelectionChange`).
    pub selection_changed: bool,
    /// The key of the row acted on, by Enter or a press (`onAction`).
    pub action: Option<String>,
    /// Rows dropped somewhere else (`reorder.onMove`).
    pub moved: Option<ListMove>,
    /// The end of the rows scrolled into view while nothing loads (`onLoadMore`).
    pub load_more: bool,
    /// The key of the row holding focus, its drag handle included.
    pub focused: Option<String>,
}

/// A keyboard drag in progress: the rows moved and the drop spot, `0..=rows` (before row `n`,
/// or after the last row).
#[derive(Clone, Debug)]
struct KeyDrag {
    /// The handle that started it, which ends it by losing focus.
    handle: Id,
    keys: Vec<String>,
    spot: usize,
}

/// What the view remembers between frames.
#[derive(Clone, Debug, Default)]
struct ViewMemory {
    stop: Option<String>,
    focused: Option<String>,
    /// The focused row or its handle.
    focused_id: Option<Id>,
    /// The rows of the last pass, in order.
    order: Arc<Vec<String>>,
    /// The number of rows the list last asked for more at.
    load_asked: Option<usize>,
    pending_focus: Option<String>,
    range: Range,
    typeahead: Typeahead,
    handle_focus: Option<String>,
    key_drag: Option<KeyDrag>,
    pointer_drag: Option<Vec<String>>,
    /// What is left to scroll the views around the list by, for a row held at their edge.
    owed: f32,
}

/// One drawn line of the list: a section header or a row.
enum Line<'a> {
    Header(&'a ListViewSection<'a>),
    Item(&'a ListViewItem<'a>),
}

/// A list of rows on a grid: selection, actions, sections, typeahead, reordering and long or
/// incrementally loaded lists (`ListView`, RC-LIST-ROW-3).
#[must_use = "show it with `view.show(ui, ..)`"]
pub struct ListView {
    id_salt: IdSalt,
    label: String,
    selection_mode: SelectionMode,
    selection_behavior: SelectionBehavior,
    disallow_empty: bool,
    disabled_keys: HashSet<String>,
    divided: bool,
    sticky_headers: bool,
    reorder: Option<DragTrigger>,
    virtualized: Option<bool>,
    row_height: f32,
    loading: Option<ListLoading>,
    empty: String,
    actions: bool,
    loads_more: bool,
    max_height: Option<f32>,
    focus_row: Option<String>,
    /// The least height of a row and the room above and below its content.
    row_measure: (f32, f32),
}

/// The meta line of a row and what assistive technology reads for it, asked for as the row is drawn.
type DrawnMeta<'m> = &'m mut dyn FnMut(&ListViewItem<'_>) -> (String, String);

/// One frame's work, shared by the rows as they draw.
struct Pass<'s> {
    id: Id,
    memory: ViewMemory,
    selection: &'s mut BTreeSet<String>,
    selection_changed: bool,
    action: Option<String>,
    moved: Option<ListMove>,
    meta: Option<DrawnMeta<'s>>,
    step: Option<(usize, Step)>,
    /// Page Down (true) or Page Up, and how many rows it moves by.
    page: Option<(bool, usize)>,
    /// Whether the focused row was drawn this pass, so typed text searches from it.
    typed: bool,
    focused: Option<String>,
    focused_id: Option<Id>,
    order: Vec<&'s str>,
    row_rects: Vec<(&'s str, Rect)>,
    drop_line: Option<(f32, f32, f32)>,
}

impl ListView {
    /// A list view keyed by `id_salt`, unique among its siblings.
    pub fn new(id_salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        Self {
            id_salt: IdSalt::new(id_salt),
            label: String::new(),
            selection_mode: SelectionMode::None,
            selection_behavior: SelectionBehavior::Toggle,
            disallow_empty: false,
            disabled_keys: HashSet::new(),
            divided: false,
            sticky_headers: false,
            reorder: None,
            virtualized: None,
            // rowHeight: 48 by default
            row_height: 48.0,
            loading: None,
            empty: String::new(),
            actions: false,
            loads_more: false,
            max_height: None,
            focus_row: None,
            // .ui-list-view-item { min-height: 40px; padding: 4px 8px }
            row_measure: (40.0, 4.0),
        }
    }

    /// Rows at least `min_height` tall with `pad_y` above and below their content, for a widget
    /// whose list is denser than the list view's own.
    #[cfg(feature = "data-views")]
    pub(crate) fn row_measure(mut self, min_height: f32, pad_y: f32) -> Self {
        self.row_measure = (min_height, pad_y);
        self
    }

    setters! {
        /// The list's accessible name.
        label(label: impl Into<String>) = label.into();
        /// How many rows the reader may select (RC-LIST-ROW-3.3).
        selection_mode(mode: SelectionMode) = mode;
        /// Whether presses toggle rows (with checkboxes) or replace the selection.
        selection_behavior(behavior: SelectionBehavior) = behavior;
        /// Keeps at least one row selected (`disallowEmptySelection`).
        disallow_empty_selection(disallow: bool) => disallow_empty = disallow;
        /// Rows that cannot be focused, selected, acted on or moved (`disabledKeys`).
        disabled_keys(keys: impl IntoIterator<Item = impl Into<String>>) =
            keys.into_iter().map(Into::into).collect();
        /// Draws dividers between rows.
        divided(divided: bool) = divided;
        /// Keeps the header of the section in view at the top while its rows scroll
        /// (RC-LIST-ROW-3.4).
        sticky_headers(sticky: bool) = sticky;
        /// Lets the reader reorder rows by drag and drop, started by `trigger`; `None` turns it off
        /// (RC-LIST-ROW-3.5). Read drops from [`ListViewResponse::moved`].
        reorder(trigger: Option<DragTrigger>) = trigger;
        /// `Some(true)` draws only the rows in view, `Some(false)` every row; unset, the list
        /// virtualizes by itself past 100 rows without sticky headers
        /// (RC-LIST-ROW-3.6).
        virtualized(virtualized: Option<bool>) = virtualized;
    }

    /// Draws only the rows near the view however few there are, each as high as a row of a title
    /// and a meta line is without a window.
    #[cfg(feature = "data-views")]
    pub(crate) fn windowed_two_lines(mut self, ui: &Ui) -> Self {
        let content = ListRowContent::new("x").meta("0");
        let text = content.layout(ui, f32::INFINITY, egui::Color32::PLACEHOLDER);
        let (min_height, pad_y) = self.row_measure;
        self.virtualized = Some(true);
        self.row_height((text.size.y + 2.0 * pad_y).max(min_height))
    }

    setters! {
        /// The height of each row while virtualized; 48 by default. A height not above 0 or not
        /// finite means 48, and one below 4 means 4.
        row_height(height: f32) = if height > 0.0 && height.is_finite() {
            height.max(4.0)
        } else {
            48.0
        };
        /// Shows the loading row while rows load (RC-LIST-ROW-3.6).
        loading(loading: Option<ListLoading>) = loading;
        /// What the empty list shows while nothing loads.
        empty_state(text: impl Into<String>) => empty = text.into();
        /// Reports Enter and presses as actions (`onAction`); with toggled selection, presses then
        /// act and the checkbox selects.
        actions(actions: bool) = actions;
        /// Reports [`ListViewResponse::load_more`] when the end of the rows comes into view
        /// (`onLoadMore`).
        loads_more(loads_more: bool) = loads_more;
        /// Caps the list's height; it scrolls beyond it.
        max_height(height: f32) = crate::layout::bound(height);
        /// Moves focus to the row `key` when the list draws, making it the tab stop (RC-LIST-ROW-3.1).
        focus_row(key: impl Into<String>) = Some(key.into());
    }

    /// Whether the list draws only the rows in view, given how many rows it has.
    pub fn virtualizes(&self, rows: usize) -> bool {
        self.virtualized
            .unwrap_or(rows > AUTO_VIRTUALIZE_ROWS && !self.sticky_headers)
    }

    /// Shows the list of `entries`, selecting into `selection`; `trailing` draws a row's trailing
    /// controls after its text.
    pub fn show(
        self,
        ui: &mut Ui,
        entries: &[ListViewEntry<'_>],
        selection: &mut BTreeSet<String>,
        mut trailing: impl FnMut(&mut Ui, &ListViewItem<'_>),
    ) -> ListViewResponse {
        self.show_dyn(ui, entries, selection, &mut trailing, None)
    }

    /// [`ListView::show`] without trailing controls, asking `meta` for the meta line of the rows it
    /// draws, and of no others.
    #[cfg(feature = "data-views")]
    pub(crate) fn show_with_meta(
        self,
        ui: &mut Ui,
        entries: &[ListViewEntry<'_>],
        selection: &mut BTreeSet<String>,
        meta: DrawnMeta<'_>,
    ) -> ListViewResponse {
        self.show_dyn(ui, entries, selection, &mut |_, _| (), Some(meta))
    }

    /// [`ListView::show`]'s body, compiled once for every caller's `trailing`.
    fn show_dyn(
        self,
        ui: &mut Ui,
        entries: &[ListViewEntry<'_>],
        selection: &mut BTreeSet<String>,
        trailing: &mut dyn FnMut(&mut Ui, &ListViewItem<'_>),
        meta: Option<DrawnMeta<'_>>,
    ) -> ListViewResponse {
        crate::common::upright(ui, |ui| {
            self.show_dyn_upright(ui, entries, selection, trailing, meta)
        })
    }

    /// [`Self::show_dyn`] in a layout that runs down from the top left.
    fn show_dyn_upright(
        self,
        ui: &mut Ui,
        entries: &[ListViewEntry<'_>],
        selection: &mut BTreeSet<String>,
        trailing: &mut dyn FnMut(&mut Ui, &ListViewItem<'_>),
        meta: Option<DrawnMeta<'_>>,
    ) -> ListViewResponse {
        let id = ui.make_persistent_id(self.id_salt);
        let lines = flatten(entries);
        let items: Vec<&ListViewItem<'_>> = lines
            .iter()
            .filter_map(|line| match line {
                Line::Item(item) => Some(*item),
                Line::Header(_) => None,
            })
            .collect();
        let mut memory: ViewMemory = memory::load(ui.ctx(), id).unwrap_or_default();
        if memory.focused.is_some() {
            memory.typeahead.hold_space(ui, crate::fit::TYPEAHEAD_PAUSE);
        }
        if memory.stop.is_none() {
            memory.stop = items
                .iter()
                .find(|item| !self.is_disabled(&item.key))
                .map(|item| item.key.to_string());
        }
        if let Some(key) = &self.focus_row
            && items
                .iter()
                .any(|item| &item.key == key && !self.is_disabled(key))
        {
            memory.stop = Some(key.clone());
            memory.pending_focus = Some(key.clone());
        }
        let virtualized = self.virtualizes(items.len());
        let mut pass = Pass {
            id,
            memory,
            selection,
            selection_changed: false,
            action: None,
            moved: None,
            meta: match meta {
                Some(meta) => Some(&mut *meta),
                None => None,
            },
            step: None,
            page: None,
            typed: false,
            focused: None,
            focused_id: None,
            order: items.iter().map(|&item| &*item.key).collect(),
            row_rects: Vec::new(),
            drop_line: None,
        };
        let area = ScrollArea::vertical()
            .id_salt(id.with("scroll"))
            .auto_shrink([false, true]);
        let most = self.max_height.unwrap_or(f32::INFINITY);
        let mut area = crate::common::sized_in_page(ui, area, most);
        if let Some(height) = self.max_height.filter(|height| height.is_finite()) {
            area = area.max_height(height);
        } else if ui.available_height().is_finite() {
            area = crate::scroll_region::grow_in_row(ui, area);
        } else if virtualized {
            // A container without a bounded height (a grid cell, an open disclosure) would have
            // the scroll area draw endless rows: the list takes at most what shows at once.
            let visible = ui.clip_rect().height();
            area = area.max_height(if visible.is_finite() {
                visible
            } else {
                ui.ctx().content_rect().height()
            });
        }
        // A focus move to a row outside a virtualized window scrolls it in first.
        if virtualized
            && let Some(pending) = &pass.memory.pending_focus
            && let Some(index) = lines
                .iter()
                .position(|line| matches!(line, Line::Item(item) if &item.key == pending))
        {
            let offset_key = id.with("offset");
            let (top, height): (f32, f32) =
                memory::load(ui.ctx(), offset_key).unwrap_or((0.0, 0.0));
            let row_top = index as f32 * self.row_height;
            if row_top < top || row_top + self.row_height > top + height {
                crate::scroll_region::land_jump(ui);
                area = area.vertical_scroll_offset((row_top - height / 2.0).max(0.0));
            }
        }
        let theme = Theme::of(ui);
        let mut load_more = false;
        let spacing = ui.spacing().item_spacing.y;
        ui.spacing_mut().item_spacing.y = 0.0;
        let start = ui.cursor().min;
        let members = crate::common::access::Members::of(ui);
        let output = if lines.is_empty() {
            area.show_revealing(ui, |ui| {
                // The end of no rows is where they would start.
                load_more =
                    ui.is_rect_visible(Rect::from_min_size(ui.cursor().min, vec2(1.0, 1.0)));
                self.empty_or_loading(ui, &theme);
            })
        } else if virtualized {
            area.show_rows_revealing(
                ui,
                self.row_height,
                lines.len() + usize::from(self.loading.is_some()),
                |ui, range| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let above = if range.start > 0 {
                        self.row_height
                    } else {
                        0.0
                    };
                    let window = ui.max_rect();
                    let first = range.start;
                    let held = pass.memory.focused.as_ref().and_then(|focused| {
                        lines.iter().position(
                            |line| matches!(line, Line::Item(item) if &item.key == focused),
                        )
                    });
                    let held = held.filter(|at| !range.contains(at));
                    for index in range {
                        if let Some(line) = lines.get(index) {
                            self.draw_line(
                                ui,
                                &mut pass,
                                &lines,
                                index,
                                line,
                                Some(self.row_height),
                                trailing,
                                &theme,
                            );
                        } else {
                            Self::loader(ui);
                        }
                        if index + 1 >= lines.len() {
                            load_more = true;
                        }
                    }
                    // The focused row always draws, in its own place, so focus never leaves the
                    // list while it scrolls out of view (RC-LIST-ROW-3.6).
                    if let Some(at) = held
                        && let Some(line) = lines.get(at)
                    {
                        let rows = at as f32 - first as f32;
                        let top = window.top() + rows * self.row_height;
                        let rect = Rect::from_min_size(
                            pos2(window.left(), top),
                            vec2(window.width(), self.row_height),
                        );
                        let mut row = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(rect)
                                .id_salt(id.with("held-row")),
                        );
                        self.draw_line(
                            &mut row,
                            &mut pass,
                            &lines,
                            at,
                            line,
                            Some(self.row_height),
                            trailing,
                            &theme,
                        );
                    }
                    pass.scroll_at_edges(ui, above);
                },
            )
        } else {
            area.show_revealing(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let mut headers = Vec::new();
                for (index, line) in lines.iter().enumerate() {
                    let rect =
                        self.draw_line(ui, &mut pass, &lines, index, line, None, trailing, &theme);
                    if let Line::Header(section) = line {
                        headers.push((section, rect));
                    }
                }
                if self.loading.is_some() {
                    Self::loader(ui);
                }
                if ui.is_rect_visible(Rect::from_min_size(
                    ui.cursor().min - vec2(0.0, 1.0),
                    vec2(1.0, 1.0),
                )) {
                    load_more = true;
                }
                if self.sticky_headers {
                    paint_sticky_header(ui, &headers, &theme);
                }
                pass.scroll_at_edges(ui, 0.0);
            })
        };
        ui.spacing_mut().item_spacing.y = spacing;
        let viewport = output.inner_rect;
        if pass.memory.pointer_drag.is_some() {
            let drawn = Rect::from_min_max(start, viewport.max);
            auto_scroll_around(ui, drawn, &mut pass.memory.owed);
        }
        ui.data_mut(|data| {
            data.insert_temp(
                id.with("offset"),
                (output.state.clamped_offset().y, viewport.height()),
            )
        });
        let response = ui.interact(viewport, id.with("list"), Sense::hover());
        members.join(&response);
        let load_more = self.asks_for_more(&mut pass.memory, load_more, items.len());
        self.finish(ui, &mut pass, &items);
        if let Some((y, left, right)) = pass.drop_line {
            // .ui-list-view__drop-indicator::before { inset-inline: 8px; height: 2px }
            let line = Rect::from_min_max(pos2(left + 8.0, y - 1.0), pos2(right - 8.0, y + 1.0))
                .intersect(viewport.expand(1.0));
            ui.painter().rect_filled(
                line,
                rusty_theme::radius(theme.tokens.radius_full),
                theme.accent(),
            );
        }
        let label = self.label.clone();
        let multiple = self.selection_mode == SelectionMode::Multiple;
        let busy = self.loading.is_some();
        crate::common::access::set_size(ui.ctx(), response.id, items.len());
        crate::common::access::accesskit_node(ui.ctx(), response.id, &mut |node| {
            node.set_role(Role::Grid);
            if !label.is_empty() {
                node.set_label(label.as_str());
            }
            if multiple {
                node.set_multiselectable();
            }
            if busy {
                node.set_busy();
            }
        });
        let Pass {
            memory,
            selection_changed,
            action,
            moved,
            focused,
            ..
        } = pass;
        memory::store(ui.ctx(), id, memory);
        ListViewResponse {
            response,
            selection_changed,
            action,
            moved,
            load_more,
            focused,
        }
    }

    /// Whether to report that more rows are wanted: once for each number of rows, while their end
    /// shows and nothing loads (RC-LIST-ROW-3.6).
    fn asks_for_more(&self, memory: &mut ViewMemory, end_shows: bool, rows: usize) -> bool {
        if !self.loads_more || !end_shows {
            memory.load_asked = None;
            return false;
        }
        if self.loading.is_some() || memory.load_asked == Some(rows) {
            return false;
        }
        memory.load_asked = Some(rows);
        true
    }

    fn is_disabled(&self, key: &str) -> bool {
        self.disabled_keys.contains(key)
    }

    fn checkboxes(&self) -> bool {
        self.selection_mode != SelectionMode::None
            && self.selection_behavior == SelectionBehavior::Toggle
    }

    /// The empty state, or the loading row alone while rows load and none are drawn yet.
    fn empty_or_loading(&self, ui: &mut Ui, theme: &Theme) {
        if self.loading.is_some() {
            Self::loader(ui);
        } else if !self.empty.is_empty() {
            // .ui-list-view[data-empty] { padding: 12px 8px; color: muted; font-style: italic }
            egui::Frame::NONE
                .inner_margin(egui::Margin::symmetric(8, 12))
                .show(ui, |ui| {
                    ui.label(
                        crate::common::rich(
                            theme,
                            &self.empty,
                            theme.font(theme.tokens.font_size_md, Weight::Regular),
                        )
                        .italics()
                        .color(theme.muted()),
                    );
                });
        }
    }

    /// The loading row: a small loading empty state (RC-LIST-ROW-3.6).
    fn loader(ui: &mut Ui) {
        // .ui-list-view__loader { padding: 8px 12px }
        egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| {
                EmptyState::new("")
                    .description("Loading")
                    .variant(EmptyVariant::Loading)
                    .size(Size::Sm)
                    .show(ui, |_| ());
            });
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "One line of the list, with the frame's shared state"
    )]
    fn draw_line<'s>(
        &self,
        ui: &mut Ui,
        pass: &mut Pass<'s>,
        lines: &[Line<'s>],
        index: usize,
        line: &Line<'s>,
        fixed: Option<f32>,
        trailing: &mut dyn FnMut(&mut Ui, &ListViewItem<'_>),
        theme: &Theme,
    ) -> Rect {
        match line {
            Line::Header(section) => header(ui, section, fixed, theme),
            Line::Item(item) => {
                // The headers before it are no rows of the set.
                let headers = if lines.len() == pass.order.len() {
                    0
                } else {
                    (lines.iter().take(index))
                        .filter(|line| matches!(line, Line::Header(_)))
                        .count()
                };
                let row_id = pass.id.with(("row", &item.key));
                let previous_item = index
                    .checked_sub(1)
                    .is_some_and(|before| matches!(lines.get(before), Some(Line::Item(_))));
                let members = crate::common::access::Members::of(ui);
                let rect =
                    self.draw_item(ui, pass, index, item, previous_item, fixed, trailing, theme);
                members.join_id(ui.ctx(), row_id);
                crate::common::access::place_in_set(ui.ctx(), row_id, index - headers);
                rect
            }
        }
    }

    #[expect(clippy::too_many_arguments, reason = "A row's parts in order")]
    fn draw_item<'s>(
        &self,
        ui: &mut Ui,
        pass: &mut Pass<'s>,
        index: usize,
        item: &'s ListViewItem,
        divided: bool,
        fixed: Option<f32>,
        trailing: &mut dyn FnMut(&mut Ui, &ListViewItem<'_>),
        theme: &Theme,
    ) -> Rect {
        let tokens = theme.tokens;
        let row_id = pass.id.with(("row", &item.key));
        let disabled = self.is_disabled(&item.key);
        let selected = self.selection_mode.holds(pass.selection, &item.key);
        let is_stop = !disabled && pass.memory.stop.as_deref() == Some(&*item.key);
        let dragging = pass
            .memory
            .pointer_drag
            .as_ref()
            .or(pass.memory.key_drag.as_ref().map(|drag| &drag.keys))
            .is_some_and(|keys| keys.iter().any(|key| *key == *item.key));
        if self.divided && divided {
            let y = ui.cursor().min.y;
            ui.painter().hline(
                ui.available_rect_before_wrap().x_range(),
                y + 0.5,
                Stroke::new(1.0, theme.border()),
            );
            ui.add_space(1.0);
        }
        let width = ui.available_width();
        let left = ui.cursor().min.x;
        let top = ui.cursor().min.y;
        // .ui-list-view-item { gap: 8px; min-height: 40px; padding: 4px 8px }
        let mut x = left + 8.0;
        let handle_x = self.reorder.map(|_| {
            let at = x;
            x += 20.0 + 8.0;
            at
        });
        let check_x = self.checkboxes().then(|| {
            let at = x;
            x += Size::Sm.mark_size(tokens) + 8.0;
            at
        });
        let trail_key = row_id.with("trail");
        let trail_width: f32 = memory::load(ui.ctx(), trail_key).unwrap_or(0.0);
        let text_right = left + width - 8.0 - gapped(trail_width);
        let color = text_color(theme, disabled);
        let content = pass.content(item);
        let layout = content.layout(ui, (text_right - x).max(0.0), color);
        let (min_height, pad_y) = self.row_measure;
        let height = fixed.unwrap_or((layout.size.y + 2.0 * pad_y).max(min_height));
        let rect = Rect::from_min_size(pos2(left, top), vec2(width, height));
        let drag_by_row = self.reorder == Some(DragTrigger::Row) && !disabled;
        let sense = row_sense(ui, disabled, is_stop, drag_by_row);
        let response = crate::common::press::once(ui.interact(rect, row_id, sense));
        let response = crate::common::drag::primary(response);
        let selectable = self.selection_mode != SelectionMode::None;
        crate::common::access::widget_info(&response, &|| {
            WidgetInfo::labeled(Role::Row, !disabled, content.name())
        });
        if selectable {
            crate::common::access::accesskit_node(ui.ctx(), row_id, &mut |node| {
                node.set_selected(selected);
            });
        }
        pass.row_rects.push((&*item.key, rect));
        if !disabled {
            pass.focus_row(ui, &item.key, is_stop, &response);
        }
        // Leading controls: the drag handle, then the selection checkbox (RC-LIST-ROW-4.1).
        let mut handle_response = None;
        if let Some(hx) = handle_x {
            let handle_rect =
                Rect::from_center_size(pos2(hx + 10.0, rect.center().y), Vec2::splat(20.0));
            let focus_handle = pass.memory.handle_focus.as_deref() == Some(&*item.key);
            let handle = ui.put(
                handle_rect,
                DragHandle::new(format!("Drag {}", item.content.title()))
                    .enabled(!disabled)
                    .tab_stop(focus_handle),
            );
            handle_response = Some(handle);
        }
        if let Some(cx) = check_x {
            let side = Size::Sm.mark_size(tokens);
            let mark =
                Rect::from_center_size(pos2(cx + side / 2.0, rect.center().y), Vec2::splat(side));
            let state = CheckMark {
                checked: selected,
                enabled: !disabled,
                ..CheckMark::default()
            };
            let title = item.content.title();
            if row_check(ui, row_id.with("check"), mark, state, title, theme).clicked() {
                self.select(pass, |selection| selection.toggle(&item.key));
            }
        }
        // Trailing controls.
        let trail_rect = Rect::from_min_max(
            pos2(text_right + 8.0, top),
            pos2(left + width - 8.0, top + height),
        );
        let mut trail_ui = ui.new_child(
            crate::common::keyed(ui, trail_key)
                .max_rect(trail_rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        // .ui-list-view-item__trailing { gap: 4px }
        trail_ui.spacing_mut().item_spacing.x = 4.0;
        trailing(&mut trail_ui, item);
        let used = trail_ui.min_rect();
        let measured = drawn_width(used.width());
        let reason = "a list view row's trailing width";
        crate::common::keep_size(ui, trail_key, trail_width, measured, reason);
        ui.allocate_rect(rect, Sense::hover());
        if ui.is_rect_visible(rect) {
            let look = RowLook {
                dragging,
                selected,
                disabled,
                color,
                text_x: x,
            };
            look.paint(ui, theme, &response, &layout);
        }
        if disabled {
            return rect;
        }
        if self.reorder.is_some() {
            response.clone().on_hover_cursor(if drag_by_row {
                CursorIcon::Grab
            } else {
                CursorIcon::Default
            });
        }
        // Presses by pointer (or assistive technology); Enter and Space are keys below, though
        // egui reports them as clicks on a focused widget.
        let keyed = response.has_focus()
            && ui.input(|input| input.key_pressed(Key::Enter) || input.key_pressed(Key::Space));
        if keyed {
        } else if response.double_clicked()
            && self.actions
            && self.selection_behavior == SelectionBehavior::Replace
        {
            self.act(ui, pass, item);
        } else if response.clicked() {
            self.press(ui, pass, item);
        }
        // Keys on the focused row.
        if response.has_focus() {
            pass.focused = Some(item.key.to_string());
            pass.focused_id = Some(row_id);
            self.hold_keys(ui, pass, row_id);
            if let Some(step) = step_pressed_with_modifiers(ui, Arrows::Vertical, false) {
                pass.step = Some((index, step));
            }
            let (enter, space, right, [down, up]) = ui.input(|input| {
                (
                    crate::common::press::down(input, Key::Enter),
                    crate::common::press::down(input, Key::Space),
                    input.key_pressed(Key::ArrowRight),
                    [Key::PageDown, Key::PageUp]
                        .map(|key| !input.modifiers.alt && input.key_pressed(key)),
                )
            });
            if down || up {
                let rows = (ui.clip_rect().height() / rect.height()).floor().max(1.0);
                pass.page = Some((down, rows as usize));
            }
            if enter && (self.actions || item.url.is_some()) {
                self.act(ui, pass, item);
            } else if enter {
                self.press(ui, pass, item);
            }
            if space && selectable {
                self.select(pass, |selection| selection.toggle(&item.key));
            }
            let select_all = ui.input(|input| input.modifiers.command && input.key_pressed(Key::A));
            if select_all && self.selection_mode == SelectionMode::Multiple {
                // Every enabled row, drawn or not.
                let all = pass.order.iter().filter(|key| !self.is_disabled(key));
                let all: Vec<String> = all.map(|key| (*key).to_owned()).collect();
                self.select(pass, |selection| selection.select_all(all));
            }
            if right && self.reorder.is_some() {
                pass.memory.handle_focus = Some(item.key.to_string());
                ui.memory_mut(|memory| {
                    memory
                        .request_focus(handle_response.as_ref().map_or(row_id, |handle| handle.id));
                });
            }
            pass.typed = true;
        }
        if let Some(handle) = &handle_response {
            self.handle_keys(ui, pass, handle, item, row_id);
            if handle.drag_started() {
                pass.memory.pointer_drag = Some(self.drag_keys(pass, &item.key));
            }
        }
        if drag_by_row && touch::drag_started(ui, &response) {
            pass.memory.pointer_drag = Some(self.drag_keys(pass, &item.key));
        }
        rect
    }

    /// Keys on a focused drag handle: Arrow Left back to the row, Enter to start, move and drop
    /// a keyboard drag, Escape to cancel it.
    fn handle_keys(
        &self,
        ui: &Ui,
        pass: &mut Pass<'_>,
        handle: &Response,
        item: &ListViewItem<'_>,
        row_id: Id,
    ) {
        if !handle.has_focus() {
            if pass.memory.handle_focus.as_deref() == Some(&*item.key)
                && ui
                    .ctx()
                    .memory(|memory| memory.focused() != Some(handle.id))
                && pass.memory.key_drag.is_none()
            {
                pass.memory.handle_focus = None;
            }
            return;
        }
        pass.focused = Some(item.key.to_string());
        pass.focused_id = Some(handle.id);
        hold_arrows(ui, handle);
        let (left, up, down) = ui.input(|input| {
            (
                input.key_pressed(Key::ArrowLeft),
                input.key_pressed(Key::ArrowUp),
                input.key_pressed(Key::ArrowDown),
            )
        });
        if pass.memory.key_drag.is_some() {
            if DragHandle::keyboard_drag_requested(handle) {
                if let Some(drag) = pass.memory.key_drag.take() {
                    pass.moved = self.finish_drop(pass, &drag.keys, drag.spot);
                }
            } else if up || down {
                let keys = pass
                    .memory
                    .key_drag
                    .as_ref()
                    .map(|drag| drag.keys.clone())
                    .unwrap_or_default();
                let from = pass.memory.key_drag.as_ref().map_or(0, |drag| drag.spot);
                let spot = next_spot(pass.memory_items(), &keys, from, down);
                if let Some(drag) = &mut pass.memory.key_drag {
                    drag.spot = spot;
                }
            }
            return;
        }
        if left {
            pass.memory.handle_focus = None;
            ui.memory_mut(|memory| memory.request_focus(row_id));
        } else if DragHandle::keyboard_drag_requested(handle) {
            let keys = self.drag_keys(pass, &item.key);
            let order = pass.memory_items();
            let start = order.iter().position(|key| key == &item.key).unwrap_or(0);
            let spot = next_spot(order, &keys, start, true);
            pass.memory.key_drag = Some(KeyDrag {
                handle: handle.id,
                keys,
                spot,
            });
        }
    }

    /// The rows a drag of `key` moves: the selection when the row is in it, else the row.
    fn drag_keys(&self, pass: &Pass<'_>, key: &str) -> Vec<String> {
        let mode = self.selection_mode;
        if mode.holds(pass.selection, key) {
            pass.selection
                .iter()
                .filter(|other| mode.holds(pass.selection, other) && !self.is_disabled(other))
                .cloned()
                .collect()
        } else {
            vec![key.to_owned()]
        }
    }

    /// Ends a keyboard drag, dropping nothing, once its handle lost focus or the list no longer
    /// reorders. On Escape egui has taken the focus already: the handle takes it back.
    fn settle_key_drag(&self, ui: &Ui, pass: &mut Pass<'_>) {
        let Some(handle) = pass.memory.key_drag.as_ref().map(|drag| drag.handle) else {
            return;
        };
        if pass.focused_id == Some(handle) && self.reorder.is_some() {
            return;
        }
        pass.memory.key_drag = None;
        if focus_is_free(ui, handle) && take_escape_key(ui) {
            ui.memory_mut(|memory| memory.request_focus(handle));
        }
    }

    /// Ends a pointer drag on Escape, dropping nothing, or once the primary button is up, over the
    /// spot under the pointer when the button was let go in this pass. It reads the pointer, not the
    /// dragged row, which may have scrolled out of view or left the list, and runs once every row
    /// has its place.
    fn settle_pointer_drag(&self, ui: &Ui, pass: &mut Pass<'_>) {
        let Some(keys) = &mut pass.memory.pointer_drag else {
            return;
        };
        keys.retain(|key| pass.order.contains(&key.as_str()));
        let pointer = crate::common::layer::interact_pos(ui);
        let (down, released) = ui.input(|input| {
            (
                input.pointer.primary_down(),
                input.pointer.primary_released(),
            )
        });
        let abandoned = !ui.is_enabled() || drag_abandoned(ui.ctx());
        if down && !abandoned && !keys.is_empty() && self.reorder.is_some() {
            return;
        }
        let keys = std::mem::take(keys);
        pass.memory.pointer_drag = None;
        if !down
            && !abandoned
            && released
            && self.reorder.is_some()
            && let Some(spot) = pointer.and_then(|pointer| pointer_spot(pass, pointer.y))
        {
            pass.moved = self.finish_drop(pass, &keys, spot);
        }
    }

    /// The move a drop of `keys` at `spot` reports: refused where nothing would move, and
    /// without the rows disabled by now.
    fn finish_drop(&self, pass: &Pass<'_>, keys: &[String], spot: usize) -> Option<ListMove> {
        let movable = |key: &str| !self.is_disabled(key);
        let (keys, target, position) = drop_at(pass.memory_items(), keys, spot, movable)?;
        Some(ListMove {
            keys,
            target,
            position,
        })
    }

    /// A press on a row: an action, or a selection change.
    fn press(&self, ui: &Ui, pass: &mut Pass<'_>, item: &ListViewItem<'_>) {
        let selectable = self.selection_mode != SelectionMode::None;
        match self.selection_behavior {
            SelectionBehavior::Toggle if self.actions || item.url.is_some() => {
                self.act(ui, pass, item);
            }
            SelectionBehavior::Toggle | SelectionBehavior::Replace if selectable => {
                let modifiers = ui.input(|input| input.modifiers);
                self.select(pass, |selection| selection.press(modifiers, &item.key));
            }
            SelectionBehavior::Toggle | SelectionBehavior::Replace => self.act(ui, pass, item),
        }
        pass.memory.stop = Some(item.key.to_string());
        pass.memory.pending_focus = Some(item.key.to_string());
    }

    /// Runs a row's action: follows its URL or reports it.
    fn act(&self, ui: &Ui, pass: &mut Pass<'_>, item: &ListViewItem<'_>) {
        if let Some(url) = &item.url {
            crate::common::press::follow(ui, url);
            pass.action = Some(item.key.to_string());
        } else if self.actions {
            pass.action = Some(item.key.to_string());
        }
    }

    /// Reports what `change` did to the selection.
    fn select(&self, pass: &mut Pass<'_>, change: impl FnOnce(&mut Selecting<'_>) -> bool) {
        let order = &pass.order;
        pass.selection_changed |= change(&mut Selecting {
            mode: self.selection_mode,
            behavior: self.selection_behavior,
            disallow_empty: self.disallow_empty,
            range: &mut pass.memory.range,
            selected: &mut *pass.selection,
            between: &|from, to| between(order, from, to),
            enabled: &|key| !self.is_disabled(key),
        });
    }

    /// Keeps the arrow keys on the focused row. Escape clears the selection when there is one and no
    /// drag to leave.
    fn hold_keys(&self, ui: &Ui, pass: &mut Pass<'_>, row_id: Id) {
        let clears = self.selection_mode != SelectionMode::None
            && !self.disallow_empty
            && !pass.selection.is_empty()
            && pass.memory.key_drag.is_none()
            && pass.memory.pointer_drag.is_none();
        hold_row_keys(ui, row_id, clears);
        if clears && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape)) {
            self.select(pass, clear);
        }
    }

    /// After every row drew: arrow moves, typeahead, the pointer drag's landing spot and the
    /// tab stop.
    fn finish(&self, ui: &Ui, pass: &mut Pass<'_>, items: &[&ListViewItem<'_>]) {
        let keys: Vec<&str> = items.iter().map(|item| &*item.key).collect();
        let usable = |index: usize| keys.get(index).is_some_and(|key| !self.is_disabled(key));
        let (mut target, mut found) = (None, None);
        if let Some(focused) = &pass.focused {
            let from = keys.iter().position(|key| key == focused);
            if let (Some(from), Some((_, step))) = (from, pass.step) {
                target = crate::fit::step_target(step, from, keys.len(), usable);
            }
            if let (Some(from), Some((down, page))) = (from, pass.page) {
                target = page_target(down, from, page, keys.len(), usable);
            }
            if let (Some(from), true) = (from, pass.typed) {
                // Typeahead wins over a step pressed in the same pass.
                found = pass.memory.typeahead.step(
                    ui,
                    crate::fit::TYPEAHEAD_PAUSE,
                    from,
                    keys.len(),
                    |index| {
                        items
                            .get(index)
                            .filter(|_| usable(index))
                            .map(|item| item.text())
                    },
                );
                target = found.or(target);
            }
        }
        if let Some(target) = target
            && let Some(&key) = keys.get(target)
        {
            let key = key.to_owned();
            // Typing never extends: Shift is part of a capital letter.
            let select = if found.is_some() {
                Select::Follow
            } else {
                Select::with(ui.input(|input| input.modifiers))
            };
            self.select(pass, |selection| selection.moved(select, &key));
            pass.memory.stop = Some(key.clone());
            pass.memory.pending_focus = Some(key);
            ui.ctx().request_repaint();
        } else if let Some(focused) = &pass.focused {
            pass.memory.stop = Some(focused.clone());
        }
        // The stop moves off a disabled or removed row to the nearest one left, with focus when
        // the row had it (RC-LIST-ROW-3.1).
        let stop_usable = pass.memory.stop.as_ref().is_some_and(|stop| {
            keys.iter()
                .enumerate()
                .any(|(index, key)| key == stop && usable(index))
        });
        if !stop_usable {
            let places: HashMap<&str, usize> = keys
                .iter()
                .enumerate()
                .map(|(index, key)| (*key, index))
                .collect();
            let lost = pass.memory.stop.take().unwrap_or_default();
            let nearest = nearest_remaining_by(
                &pass.memory.order,
                &lost,
                keys.len(),
                |key| places.get(key.as_str()).copied(),
                usable,
            )
            .and_then(|index| keys.get(index))
            .map(|key| (*key).to_owned());
            let had_focus = pass.focused.is_none()
                && pass.memory.focused.as_ref() == Some(&lost)
                && pass
                    .memory
                    .focused_id
                    .is_some_and(|id| focus_is_free(ui, id));
            if had_focus {
                pass.memory.pending_focus.clone_from(&nearest);
                ui.ctx().request_repaint();
            }
            pass.memory.stop = nearest;
        }
        pass.memory.focused.clone_from(&pass.focused);
        pass.memory.focused_id = pass.focused_id;
        if !pass.memory.order.iter().eq(keys.iter()) {
            pass.memory.order = Arc::new(keys.iter().map(|key| (*key).to_owned()).collect());
        }
        self.settle_key_drag(ui, pass);
        self.settle_pointer_drag(ui, pass);
        // Where a pointer drag would land, or the keyboard drag's spot.
        let spot = if pass.memory.pointer_drag.is_some() {
            crate::common::layer::interact_pos(ui).and_then(|pointer| pointer_spot(pass, pointer.y))
        } else {
            pass.memory.key_drag.as_ref().map(|drag| drag.spot)
        };
        let dragged = pass
            .memory
            .pointer_drag
            .clone()
            .or_else(|| pass.memory.key_drag.as_ref().map(|drag| drag.keys.clone()));
        if let (Some(spot), Some(dragged)) = (spot, dragged)
            && spot_allowed(&keys, &dragged, spot)
        {
            pass.drop_line = spot_line(pass, &keys, spot);
        }
    }
}

impl<'s> Pass<'s> {
    /// What a row shows, with its meta line asked for here if the view gives it by row.
    fn content<'i>(&mut self, item: &'i ListViewItem<'i>) -> Cow<'i, ListRowContent<'i>> {
        let Some(of) = self.meta.as_mut() else {
            return Cow::Borrowed(&item.content);
        };
        let (meta, spoken) = of(item);
        Cow::Owned(item.content.clone().meta(meta).spoken_meta(spoken))
    }

    /// Moves the focus to the row of `key` if the keys or assistive technology asked for it.
    fn focus_row(&mut self, ui: &Ui, key: &str, is_stop: bool, row: &Response) {
        let asked = crate::common::access::asked_focus(ui, row.id);
        if asked && !is_stop {
            self.memory.stop = Some(key.to_owned());
            self.memory.pending_focus = Some(key.to_owned());
            ui.ctx().request_repaint();
        }
        if self.memory.pending_focus.as_deref() == Some(key) {
            row.request_focus();
            row.scroll_to_me(None);
            self.memory.pending_focus = None;
        }
    }

    /// Scrolls the rows under a dragged one held at the edge of the list, with `above` points of
    /// rows before the drawn ones.
    fn scroll_at_edges(&self, ui: &Ui, above: f32) {
        if self.memory.pointer_drag.is_some() {
            let mut content = ui.min_rect();
            content.min.y -= above;
            // A list as high as its rows leaves the scrolling to the views around it.
            let (_, height): (f32, f32) =
                memory::load(ui.ctx(), self.id.with("offset")).unwrap_or_default();
            if content.height() <= height + 0.5 {
                return;
            }
            auto_scroll(ui, ui.clip_rect(), content, egui::Vec2b::new(false, true));
        }
    }

    /// The keys of this frame's rows, in order.
    fn memory_items(&self) -> &[&'s str] {
        self.order.as_slice()
    }
}

/// The rows and section headers of `entries`, in drawing order.
fn flatten<'a>(entries: &'a [ListViewEntry<'a>]) -> Vec<Line<'a>> {
    let mut lines = Vec::new();
    for entry in entries {
        match entry {
            ListViewEntry::Item(item) => lines.push(Line::Item(item)),
            ListViewEntry::Section(section) => {
                lines.push(Line::Header(section));
                lines.extend(section.items.iter().map(Line::Item));
            }
        }
    }
    lines
}

/// The drop spot under the pointer at `y`: before the first drawn row whose middle is below it.
fn pointer_spot(pass: &Pass<'_>, y: f32) -> Option<usize> {
    let mut last = None;
    for (key, rect) in &pass.row_rects {
        let index = pass.order.iter().position(|k| k == key)?;
        if y < rect.center().y {
            return Some(index);
        }
        last = Some(index + 1);
    }
    last
}

/// The drop line of `spot`: its height and horizontal extent, from the drawn rows.
fn spot_line(pass: &Pass<'_>, keys: &[&str], spot: usize) -> Option<(f32, f32, f32)> {
    let rect_of = |key: &str| {
        pass.row_rects
            .iter()
            .find(|(drawn, _)| *drawn == key)
            .map(|(_, rect)| *rect)
    };
    if let Some(key) = keys.get(spot) {
        let rect = rect_of(key)?;
        Some((rect.top(), rect.left(), rect.right()))
    } else {
        // .ui-list-view__drop-indicator:last-child::before { top: -2px }
        let rect = rect_of(keys.last()?)?;
        Some((rect.bottom() - 1.0, rect.left(), rect.right()))
    }
}

/// A section's header row (RC-LIST-ROW-3.4).
fn header(ui: &mut Ui, section: &ListViewSection<'_>, fixed: Option<f32>, theme: &Theme) -> Rect {
    let tokens = theme.tokens;
    let width = ui.available_width();
    // .ui-list-view-section__header { padding: 6px 8px 2px; uppercase; strong; sm; muted }
    let (galley, _) = one_line(
        ui,
        &section.title.to_uppercase(),
        theme.font(tokens.font_size_sm, Weight::Strong),
        theme.muted(),
        width - 16.0,
    );
    let height = fixed.unwrap_or(galley.size().y + 8.0);
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    crate::common::access::widget_info(&response, &|| {
        WidgetInfo::labeled(Role::RowHeader, true, &section.title)
    });
    if ui.is_rect_visible(rect) {
        paint_header(ui.painter(), rect, &galley, fixed.is_some(), theme);
    }
    rect
}

fn paint_header(
    painter: &egui::Painter,
    rect: Rect,
    galley: &std::sync::Arc<egui::Galley>,
    centred: bool,
    theme: &Theme,
) {
    painter.rect_filled(rect, 0.0, theme.canvas());
    let y = if centred {
        rect.center().y - galley.size().y / 2.0
    } else {
        rect.top() + 6.0
    };
    painter.galley(pos2(rect.left() + 8.0, y), galley.clone(), theme.muted());
}

/// Keeps the header of the section scrolled past in view at the top (`data-sticky-headers`).
fn paint_sticky_header(ui: &Ui, headers: &[(&&ListViewSection<'_>, Rect)], theme: &Theme) {
    let top = ui.clip_rect().top();
    let Some(current) = headers.iter().rposition(|(_, rect)| rect.top() < top) else {
        return;
    };
    let Some(&(section, rect)) = headers.get(current) else {
        return;
    };
    let mut y = top;
    if let Some((_, next)) = headers.get(current + 1) {
        y = y.min(next.top() - rect.height());
    }
    let tokens = theme.tokens;
    let (galley, _) = one_line(
        ui,
        &section.title.to_uppercase(),
        theme.font(tokens.font_size_sm, Weight::Strong),
        theme.muted(),
        rect.width() - 16.0,
    );
    let sticky = Rect::from_min_size(pos2(rect.left(), y), rect.size());
    paint_header(ui.painter(), sticky, &galley, false, theme);
}

/// A row's text color: muted while it is disabled.
fn text_color(theme: &Theme, disabled: bool) -> egui::Color32 {
    if disabled {
        theme.muted()
    } else {
        theme.text()
    }
}

/// A trailing part's width, none under half a pixel.
fn drawn_width(width: f32) -> f32 {
    if width > 0.5 { width } else { 0.0 }
}

/// Room for a trailing part `width` wide, with the 8 px gap before it when there is one.
fn gapped(width: f32) -> f32 {
    if width > 0.0 { width + 8.0 } else { 0.0 }
}

/// How a row takes the pointer: a disabled row only shows it; the tab stop takes focus, and a row
/// that drags by itself takes drags.
fn row_sense(ui: &Ui, disabled: bool, is_stop: bool, drag_by_row: bool) -> Sense {
    match (disabled, is_stop, drag_by_row) {
        (true, _, _) => Sense::hover(),
        (false, true, true) => Sense::click() | touch::drag_sense(ui),
        (false, true, false) => Sense::click(),
        (false, false, true) => Sense::CLICK | touch::drag_sense(ui),
        (false, false, false) => Sense::CLICK,
    }
}

/// How a row draws this pass.
struct RowLook {
    dragging: bool,
    selected: bool,
    disabled: bool,
    color: egui::Color32,
    /// Where the content starts.
    text_x: f32,
}

impl RowLook {
    /// Paints the row `response` covers: its fill, content and focus ring.
    fn paint(
        &self,
        ui: &Ui,
        theme: &Theme,
        response: &Response,
        layout: &crate::list_row::ContentLayout,
    ) {
        let tokens = theme.tokens;
        let rect = response.rect;
        let mut painter = ui.painter().clone();
        if self.dragging {
            painter.multiply_opacity(tokens.dragging_opacity);
        }
        let corner = rusty_theme::radius(tokens.radius);
        let fill = if self.selected {
            Some(theme.selected())
        } else if !self.disabled && (response.hovered() || response.is_pointer_button_down_on()) {
            Some(theme.hover())
        } else {
            None
        };
        if let Some(fill) = fill {
            painter.rect_filled(rect, corner, fill);
        }
        let y = rect.center().y;
        ListRowContent::paint(layout, &painter, self.text_x, y, self.color, theme);
        if focus_visible(response) {
            paint_focus_inset(&painter, rect, corner, theme);
        }
    }
}
