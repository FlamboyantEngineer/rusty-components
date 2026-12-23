//! Find bar: a find box with the match count and stepping, matching options, a replacement with
//! Replace and Replace all, and a close button (`specs/FIND-BAR.md`, after ui-components'
//! `FindBar`).

use std::collections::BTreeSet;
use std::fmt;

use egui::{
    Align, Id, IdSalt, Key, Layout, Modifiers, Popup, Rect, Response, RichText, Sense, Shape,
    TextEdit, Ui, UiBuilder, Widget as _, WidgetInfo, accesskit, pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::common::access::{accesskit_node, widget_info};
use crate::{
    Button, DropdownMenu, Glyph, SearchField, Variant,
    common::{
        galley,
        keys::{CommitRule, commit_keys},
        live_region,
    },
    field::{FrameState, frame_shapes},
    input_group::{BareText, bare_edit},
    strings,
};

/// A way of matching the reader turns on or off, such as matching case (`FindBarOption`).
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use]
pub struct FindOption {
    id: String,
    label: String,
}

impl FindOption {
    /// An option keyed `id`, read as `label`.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
        }
    }

    /// The option's key.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// What the option reads.
    pub fn label(&self) -> &str {
        &self.label
    }
}

/// What the Previous and Next match buttons do while there is no match (`emptyNavigation`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum EmptyNavigation {
    /// They stay, disabled: the default.
    #[default]
    Disabled,
    /// They are left out.
    Hidden,
}

/// How the bar lays its parts out: on its own, or in a search pane's header.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum BarFit {
    #[default]
    Bar,
    Pane,
}

/// Focus a find bar takes this frame, as a host's Ctrl+F or Ctrl+H asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FindFocus {
    Query,
    Replacement,
}

/// A find row, as ui-components' `FindBar` (RC-FIND-BAR-1): the find box with the match count and
/// Previous and Next match, optional matching options, an optional replacement with Replace and
/// Replace all, and an optional Close button. The caller finds the matches and reports how many
/// there are and which one is current; the bar reports the presses.
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// # let (mut query, mut current) = (String::new(), 0usize);
/// use rusty_components::FindBar;
/// let matches = 3;
/// let bar = FindBar::new(&mut query)
///     .matches(Some(matches), Some(current))
///     .closable(true)
///     .show(ui);
/// if bar.next {
///     current = (current + 1) % matches;
/// }
/// # });
/// ```
#[must_use = "show it with `.show(ui)`"]
pub struct FindBar<'a> {
    query: &'a mut String,
    label: Option<String>,
    placeholder: Option<String>,
    match_count: Option<usize>,
    current: Option<usize>,
    pending: bool,
    empty_navigation: EmptyNavigation,
    options: Option<(&'a [FindOption], &'a mut BTreeSet<String>)>,
    replacement: Option<&'a mut String>,
    replace: bool,
    replace_all: bool,
    replace_disabled: bool,
    replace_all_disabled: bool,
    closable: bool,
    focus: Option<FindFocus>,
    fit: BarFit,
    landmark: bool,
    id_salt: Option<IdSalt>,
}

/// What [`FindBar::show`] reports.
pub struct FindBarResponse {
    /// The whole bar.
    pub response: Response,
    /// The query changed this frame (`onQueryChange`).
    pub query_changed: bool,
    /// Next match, or Enter in the find box (`onNext`).
    pub next: bool,
    /// Previous match, or Shift+Enter in the find box (`onPrevious`).
    pub previous: bool,
    /// An option was turned on or off (`onSelectedOptionsChange`).
    pub options_changed: bool,
    /// Replace, or Enter in the replacement box, with the replacement (`onReplace`).
    pub replace: Option<String>,
    /// Replace all, with the replacement (`onReplaceAll`).
    pub replace_all: Option<String>,
    /// Close, or Escape anywhere in the bar (`onClose`); returning focus is the caller's.
    pub close: bool,
    /// The find box, so a caller can move focus to it.
    pub query_id: Id,
    /// The replacement box, while it shows.
    pub replacement_id: Option<Id>,
}

impl fmt::Debug for FindBarResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FindBarResponse")
            .field("query_changed", &self.query_changed)
            .field("next", &self.next)
            .field("previous", &self.previous)
            .field("options_changed", &self.options_changed)
            .field("replace", &self.replace)
            .field("replace_all", &self.replace_all)
            .field("close", &self.close)
            .finish_non_exhaustive()
    }
}

/// The parts of the bar, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Query,
    Navigation,
    Options,
    Replace,
    Close,
}

/// One flex item: its base, smallest and largest widths, whether it grows and shrinks, and
/// whether it takes a line of its own (`flex-basis: 100%`).
#[derive(Clone, Copy, Debug)]
struct Item {
    part: Part,
    basis: f32,
    min: f32,
    max: f32,
    flexible: bool,
    own_line: bool,
}

impl Item {
    fn fixed(part: Part, width: f32) -> Self {
        Self {
            part,
            basis: width,
            min: width,
            max: width,
            flexible: false,
            own_line: false,
        }
    }
}

/// `.ui-find-bar { gap: 4px }`.
const GAP: f32 = 4.0;

/// Lays the items out as a wrapping flex row (`flex-wrap: wrap`) `width` wide: each line takes
/// the items whose bases fit, flexible items grow to their largest and shrink to their smallest
/// widths, and the space left on a line goes before Close (`margin-inline-start: auto`).
fn flow(items: &[Item], width: f32, height: f32) -> Vec<(Part, Rect)> {
    let mut lines: Vec<Vec<Item>> = Vec::new();
    let mut used = 0.0;
    for item in items {
        let basis = if item.own_line { width } else { item.basis };
        let starts_line = match lines.last() {
            None => true,
            Some(line) => {
                item.own_line
                    || line.last().is_some_and(|last| last.own_line)
                    || used + GAP + basis > width
            }
        };
        if starts_line {
            lines.push(Vec::new());
            used = basis;
        } else {
            used += GAP + basis;
        }
        let mut item = *item;
        if item.own_line {
            item.basis = width;
            item.min = item.min.min(width);
            item.max = f32::INFINITY;
        }
        if let Some(line) = lines.last_mut() {
            line.push(item);
        }
    }
    let mut placed = Vec::new();
    for (row, line) in lines.iter().enumerate() {
        let mut widths: Vec<f32> = line.iter().map(|item| item.basis).collect();
        let gaps = GAP * line.len().saturating_sub(1) as f32;
        // Grow or shrink the flexible items in turns, as each reaches its limit.
        for _ in 0..line.len() {
            let free = width - gaps - widths.iter().sum::<f32>();
            let open = |item: &Item, width: f32| {
                item.flexible
                    && if free > 0.0 {
                        width < item.max
                    } else {
                        width > item.min
                    }
            };
            let count = line
                .iter()
                .zip(&widths)
                .filter(|&(item, &width)| open(item, width))
                .count();
            if free.abs() < 0.5 || count == 0 {
                break;
            }
            let share = free / count as f32;
            for (item, width) in line.iter().zip(widths.iter_mut()) {
                if open(item, *width) {
                    *width = (*width + share).clamp(item.min, item.max);
                }
            }
        }
        let free = (width - gaps - widths.iter().sum::<f32>()).max(0.0);
        let mut x = 0.0;
        for (item, item_width) in line.iter().zip(widths) {
            if item.part == Part::Close {
                x += free;
            }
            placed.push((
                item.part,
                Rect::from_min_size(
                    pos2(x, row as f32 * (height + GAP)),
                    vec2(item_width, height),
                ),
            ));
            x += item_width + GAP;
        }
    }
    placed
}

/// What the status reads: searching, the current match of the total, the total, no results or
/// nothing (RC-FIND-BAR-1.2).
fn describe_status(count: Option<usize>, current: Option<usize>, pending: bool) -> String {
    if pending {
        return strings::SEARCHING.to_owned();
    }
    match (count, current) {
        (None, _) => String::new(),
        (Some(0), _) => strings::NO_RESULTS.to_owned(),
        (Some(total), Some(current)) if current < total => {
            strings::step_of_total(current + 1, total)
        }
        (Some(total), _) => strings::match_total(total),
    }
}

/// Focuses the text box `id` and selects its `text`.
pub(crate) fn select_text(ui: &Ui, id: Id, text: &str) {
    ui.memory_mut(|memory| memory.request_focus(id));
    let mut state = egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::two(
            egui::text::CCursor::new(0),
            egui::text::CCursor::new(text.chars().count()),
        )));
    state.store(ui.ctx(), id);
}

/// What the bar remembers between frames.
#[derive(Clone, Copy, Debug, Default)]
struct BarMemory {
    /// Focus was in the bar at the end of the last frame.
    focus_within: bool,
    /// The step or replace button that had focus at the end of the last frame.
    focused_button: Option<Id>,
    /// The replacement box had focus at the end of the last frame.
    replacement_focused: bool,
    /// An input method is composing in the replacement box.
    composing: bool,
}

impl<'a> FindBar<'a> {
    /// A find bar editing `query`.
    pub fn new(query: &'a mut String) -> Self {
        Self {
            query,
            label: None,
            placeholder: None,
            match_count: None,
            current: None,
            pending: false,
            empty_navigation: EmptyNavigation::default(),
            options: None,
            replacement: None,
            replace: true,
            replace_all: true,
            replace_disabled: false,
            replace_all_disabled: false,
            closable: false,
            focus: None,
            fit: BarFit::default(),
            landmark: true,
            id_salt: None,
        }
    }

    /// Names the find box; "Find" by default.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// A hint shown in the empty find box.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// How many matches the caller found (`None` while nothing is searched) and the current one,
    /// zero-based (`matchCount`, `currentIndex`).
    pub fn matches(mut self, count: Option<usize>, current: Option<usize>) -> Self {
        self.match_count = count;
        self.current = current;
        self
    }

    /// The matches are being looked for (`isPending`).
    pub fn pending(mut self, pending: bool) -> Self {
        self.pending = pending;
        self
    }

    /// What Previous and Next match do while there is no match.
    pub fn empty_navigation(mut self, empty_navigation: EmptyNavigation) -> Self {
        self.empty_navigation = empty_navigation;
        self
    }

    /// Offers `options` in a menu the reader turns them on and off in, `selected` holding the
    /// keys of those on (RC-FIND-BAR-2.1).
    pub fn options(
        mut self,
        options: &'a [FindOption],
        selected: &'a mut BTreeSet<String>,
    ) -> Self {
        self.options = Some((options, selected));
        self
    }

    /// Adds the replacement box editing `replacement`, with Replace and Replace all
    /// (RC-FIND-BAR-3.1).
    pub fn replacement(mut self, replacement: &'a mut String) -> Self {
        self.replacement = Some(replacement);
        self
    }

    /// Which of Replace and Replace all the replacement box has; both by default.
    pub fn replace_actions(mut self, replace: bool, replace_all: bool) -> Self {
        self.replace = replace;
        self.replace_all = replace_all;
        self
    }

    /// Disables Replace, and Enter in the replacement box, even while there are matches.
    pub fn replace_disabled(mut self, disabled: bool) -> Self {
        self.replace_disabled = disabled;
        self
    }

    /// Disables Replace all even while there are matches.
    pub fn replace_all_disabled(mut self, disabled: bool) -> Self {
        self.replace_all_disabled = disabled;
        self
    }

    /// Adds a Close button, which Escape anywhere in the bar also presses (`onClose`).
    pub fn closable(mut self, closable: bool) -> Self {
        self.closable = closable;
        self
    }

    /// Focuses the find box and selects its text this frame, as a host's Ctrl+F does.
    pub fn focus_query(mut self, focus: bool) -> Self {
        if focus {
            self.focus = Some(FindFocus::Query);
        }
        self
    }

    /// Focuses the replacement box and selects its text this frame, as a host's Ctrl+H does.
    pub fn focus_replacement(mut self, focus: bool) -> Self {
        if focus {
            self.focus = Some(FindFocus::Replacement);
        }
        self
    }

    /// Names the bar's kept state; the label by default.
    pub fn id_salt(mut self, id_salt: impl std::hash::Hash + fmt::Debug) -> Self {
        self.id_salt = Some(IdSalt::new(id_salt));
        self
    }

    pub(crate) fn fit(mut self, fit: BarFit) -> Self {
        self.fit = fit;
        self
    }

    pub(crate) fn landmark(mut self, landmark: bool) -> Self {
        self.landmark = landmark;
        self
    }

    pub(crate) fn focus(mut self, focus: Option<FindFocus>) -> Self {
        self.focus = focus.or(self.focus);
        self
    }

    /// Draws the bar.
    pub fn show(self, ui: &mut Ui) -> FindBarResponse {
        crate::common::upright(ui, |ui| self.show_upright(ui))
    }

    /// [`Self::show`] in a layout that runs down from the top left.
    fn show_upright(self, ui: &mut Ui) -> FindBarResponse {
        let label = self
            .label
            .clone()
            .unwrap_or_else(|| strings::FIND.to_owned());
        let salt = self
            .id_salt
            .unwrap_or_else(|| IdSalt::new(("find-bar", &label)));
        let width = ui.available_width();
        let top_left = ui.cursor().min;
        ui.scope_builder(
            UiBuilder::new()
                .id_salt(salt)
                .max_rect(Rect::from_min_size(top_left, vec2(width, 10_000.0)))
                .layout(Layout::top_down(Align::Min)),
            |ui| self.show_inside(ui, &label, width),
        )
        .inner
    }

    /// The width the replace buttons take after the replacement.
    fn replace_buttons(&self, ui: &Ui, theme: &Theme) -> f32 {
        let button_font = theme.font(theme.tokens.font_size_sm, Weight::Medium);
        let text_button = |text: &str| galley(ui, text, button_font.clone()).size().x + 16.0;
        let mut buttons = 0.0;
        if self.replace {
            buttons += GAP + text_button(strings::REPLACE);
        }
        if self.replace_all {
            buttons += GAP + text_button(strings::REPLACE_ALL);
        }
        buttons
    }

    /// The bar's parts as flexible items, in their order, for a bar `width` wide.
    fn items(&self, ui: &Ui, theme: &Theme, width: f32, navigation_width: f32) -> Vec<Item> {
        let height = Size::Sm.control_height(theme.tokens);
        let has_replace = self.replacement.is_some() && (self.replace || self.replace_all);
        let pane = self.fit == BarFit::Pane;
        let mut items = Vec::new();
        // `.ui-find-bar__query { flex: 1 1 140px; min-width: 100px; max-width: 260px }`; in a
        // pane `flex: 1 1 8rem; min-width: 6rem; max-width: none`, alone on its line in a pane
        // 18.75rem or narrower.
        items.push(if pane {
            Item {
                part: Part::Query,
                basis: 128.0,
                min: 96.0,
                max: f32::INFINITY,
                flexible: true,
                own_line: width <= 300.0,
            }
        } else {
            Item {
                part: Part::Query,
                basis: 140.0,
                min: 100.0,
                max: 260.0,
                flexible: true,
                own_line: false,
            }
        });
        items.push(Item::fixed(Part::Navigation, navigation_width));
        if self
            .options
            .as_ref()
            .is_some_and(|(options, _)| !options.is_empty())
        {
            items.push(Item::fixed(Part::Options, height));
        }
        // `.ui-find-bar__replace-group { flex: 1 1 260px }` around a replacement of `flex: 1 1
        // 140px; min-width: 100px; max-width: 260px`; in a pane the group takes the line below
        // (`flex: 1 1 100%; order: 1`) and the replacement `min-width: 4rem; max-width: none`.
        let buttons = if has_replace {
            self.replace_buttons(ui, theme)
        } else {
            0.0
        };
        let replace_item = Item {
            part: Part::Replace,
            basis: 260.0,
            min: if pane { 64.0 } else { 100.0 } + buttons,
            max: if pane { f32::INFINITY } else { 260.0 } + buttons,
            flexible: true,
            own_line: pane,
        };
        if has_replace && !pane {
            items.push(replace_item);
        }
        if self.closable {
            items.push(Item::fixed(Part::Close, height));
        }
        if has_replace && pane {
            items.push(replace_item);
        }
        items
    }

    fn show_inside(mut self, ui: &mut Ui, label: &str, width: f32) -> FindBarResponse {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let id = ui.scope_id();
        if self.landmark {
            let name = label.to_owned();
            accesskit_node(ui.ctx(), ui.unique_id(), &mut |node| {
                node.set_role(accesskit::Role::Search);
                node.set_label(name.as_str());
            });
        }
        let memory_id = id.with("memory");
        let mut memory: BarMemory = ui.data(|data| data.get_temp(memory_id)).unwrap_or_default();
        let mut close = false;
        // Escape closes the bar before the find box would empty; an open menu's Escape is the
        // menu's own (RC-FIND-BAR-4.1).
        if self.closable
            && memory.focus_within
            && !Popup::is_any_open(ui.ctx())
            && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape))
        {
            close = true;
        }

        let height = Size::Sm.control_height(tokens);
        let font = theme.font(tokens.font_size_sm, Weight::Regular);
        let has_matches = self.match_count.unwrap_or(0) > 0;
        let shows_steps = has_matches || self.empty_navigation == EmptyNavigation::Disabled;
        let status = describe_status(self.match_count, self.current, self.pending);
        let mut status_text = RichText::new(&status)
            .font(font.clone())
            .color(theme.muted());
        if self.pending {
            status_text = status_text.italics();
        }
        let status_galley = galley(ui, status_text, font.clone());
        // `.ui-find-bar__status { min-width: 7ch }`, and `margin-inline-end: 4px` while it reads.
        let digit = galley(ui, "0", font.clone()).size().x;
        let status_width = if status.is_empty() {
            0.0
        } else {
            status_galley.size().x.max(7.0 * digit) + 4.0
        };
        // `.ui-find-bar__next { margin-inline-start: 4px }`.
        let navigation_width = status_width + if shows_steps { height * 2.0 + 4.0 } else { 0.0 };
        let items = self.items(ui, &theme, width, navigation_width);
        let placed = flow(&items, width, height);
        let origin = ui.cursor().min.to_vec2();
        let rect_of = |part: Part| {
            placed
                .iter()
                .find(|(placed, _)| *placed == part)
                .map(|(_, rect)| rect.translate(origin))
        };
        let child = |ui: &mut Ui, rect: Rect, salt: &str| {
            ui.new_child(
                UiBuilder::new()
                    .id_salt(salt)
                    .max_rect(rect)
                    .layout(Layout::left_to_right(Align::Center)),
            )
        };

        // The find box.
        let query_rect = rect_of(Part::Query).unwrap_or(Rect::NOTHING);
        let mut query_ui = child(ui, query_rect, "query");
        let mut field = SearchField::new(label, &mut *self.query)
            .size(Size::Sm)
            .width(query_rect.width())
            .pending(self.pending)
            .id_salt("find");
        if let Some(placeholder) = &self.placeholder {
            field = field.placeholder(placeholder.clone());
        }
        let shift = ui.input(|input| input.modifiers.shift);
        let search = field.show(&mut query_ui);
        let query_id = search.response.id;
        let mut next = false;
        let mut previous = false;
        // Enter and Shift+Enter in the find box step, but not while composing
        // (RC-FIND-BAR-1.3).
        if search.submitted.is_some() && has_matches {
            if shift {
                previous = true;
            } else {
                next = true;
            }
        }

        // The status and the steps.
        let mut buttons: Vec<(Id, bool)> = Vec::new();
        let navigation_rect = rect_of(Part::Navigation).unwrap_or(Rect::NOTHING);
        let status_rect = Rect::from_min_size(
            navigation_rect.min,
            vec2(status_width, navigation_rect.height()),
        );
        let status_id = id.with("status");
        let status_response = ui.interact(status_rect, status_id, Sense::hover());
        widget_info(&status_response, &|| {
            WidgetInfo::labeled(egui::Role::Label, true, status_galley.text())
        });
        live_region(
            ui,
            status_id,
            accesskit::Role::Status,
            accesskit::Live::Polite,
        );
        let read = status;
        accesskit_node(ui.ctx(), status_id, &mut |node| {
            node.set_label(read.as_str());
        });
        ui.painter().galley(
            pos2(
                status_rect.min.x,
                status_rect.center().y - status_galley.size().y / 2.0,
            ),
            status_galley,
            theme.muted(),
        );
        if shows_steps {
            let mut step_ui = child(
                ui,
                Rect::from_min_max(
                    pos2(navigation_rect.min.x + status_width, navigation_rect.min.y),
                    navigation_rect.max,
                ),
                "steps",
            );
            step_ui.spacing_mut().item_spacing.x = 4.0;
            let previous_button = step_ui.add(
                Button::icon(Glyph::ArrowUp, strings::PREVIOUS_MATCH)
                    .size(Size::Sm)
                    .enabled(has_matches),
            );
            let next_button = step_ui.add(
                Button::icon(Glyph::ArrowDown, strings::NEXT_MATCH)
                    .size(Size::Sm)
                    .enabled(has_matches),
            );
            previous |= previous_button.clicked();
            next |= next_button.clicked();
            buttons.push((previous_button.id, has_matches));
            buttons.push((next_button.id, has_matches));
        }

        // The options menu.
        let mut options_changed = false;
        let mut other_ids = vec![query_id];
        if let (Some(rect), Some((options, selected))) =
            (rect_of(Part::Options), self.options.as_mut())
        {
            let mut options_ui = child(ui, rect, "options");
            let (trigger, _) = DropdownMenu::from_button(
                Button::icon(Glyph::ChevronDown, strings::FIND_OPTIONS).size(Size::Sm),
            )
            .size(Size::Sm)
            .close_on_select(false)
            .show(&mut options_ui, |menu| {
                for option in *options {
                    let mut on = selected.contains(option.id());
                    if menu.checkbox(&mut on, option.label()).changed() {
                        if on {
                            selected.insert(option.id().to_owned());
                        } else {
                            selected.remove(option.id());
                        }
                        options_changed = true;
                    }
                }
            });
            other_ids.push(trigger.id);
        }

        // The replacement and its buttons.
        let mut replace = None;
        let mut replace_all = None;
        let mut replacement_id = None;
        let can_replace = has_matches && !self.replace_disabled;
        let replace_buttons = self.replace_buttons(ui, &theme);
        if let (Some(rect), Some(replacement)) = (rect_of(Part::Replace), self.replacement) {
            let box_width = (rect.width() - replace_buttons).max(0.0);
            let box_width = if self.fit == BarFit::Pane {
                box_width
            } else {
                box_width.min(260.0)
            };
            let box_rect = Rect::from_min_size(rect.min, vec2(box_width, height));
            let edit_id = id.with("replacement");
            replacement_id = Some(edit_id);
            let first_enter = CommitRule {
                first_enter: true,
                ..CommitRule::default()
            };
            let enter = commit_keys(
                ui,
                memory.replacement_focused,
                &mut memory.composing,
                first_enter,
            )
            .enter;
            let frame = ui.painter().add(Shape::Noop);
            // `.ui-find-bar__replacement { padding: 0 8px }`.
            let line = crate::common::edit_line(ui, &font);
            let text_rect = Rect::from_min_max(
                pos2(box_rect.min.x + 8.0, box_rect.center().y - line / 2.0),
                pos2(box_rect.max.x - 8.0, box_rect.center().y + line / 2.0),
            );
            let mut edit_ui = child(ui, text_rect, "replacement");
            let look = BareText {
                id: edit_id,
                font: &font,
                color: theme.text(),
                width: text_rect.width().max(0.0),
                hint: None,
                enabled: ui.is_enabled(),
            };
            crate::common::typing::before_edit(ui, edit_id, replacement);
            let edit = bare_edit(TextEdit::singleline(replacement), &look)
                .return_key(None)
                .ui(&mut edit_ui);
            let hit = ui.interact(box_rect, id.with("replacement-frame"), Sense::CLICK);
            if hit.clicked() {
                ui.memory_mut(|memory| memory.request_focus(edit_id));
            }
            accesskit_node(ui.ctx(), edit_id, &mut |node| {
                node.set_label(strings::REPLACE_WITH);
            });
            crate::common::reveal_focus_at(&edit, box_rect);
            let focused = edit.has_focus();
            ui.painter().set(
                frame,
                Shape::Vec(frame_shapes(
                    box_rect,
                    rusty_theme::radius(tokens.radius_full),
                    &theme,
                    FrameState {
                        focused,
                        ..FrameState::default()
                    },
                )),
            );
            memory.replacement_focused = focused;
            if self.focus == Some(FindFocus::Replacement) {
                select_text(ui, edit_id, replacement);
            }
            if enter && can_replace && self.replace {
                replace = Some(replacement.clone());
            }
            let mut button_ui = child(
                ui,
                Rect::from_min_max(pos2(box_rect.max.x + GAP, rect.min.y), rect.max),
                "replace-buttons",
            );
            button_ui.spacing_mut().item_spacing.x = GAP;
            if self.replace {
                let button = button_ui.add(
                    Button::new(strings::REPLACE)
                        .size(Size::Sm)
                        .variant(Variant::Ghost)
                        .enabled(can_replace),
                );
                if button.clicked() {
                    replace = Some(replacement.clone());
                }
                buttons.push((button.id, can_replace));
            }
            if self.replace_all {
                let enabled = has_matches && !self.replace_all_disabled;
                let button = button_ui.add(
                    Button::new(strings::REPLACE_ALL)
                        .size(Size::Sm)
                        .variant(Variant::Ghost)
                        .enabled(enabled),
                );
                if button.clicked() {
                    replace_all = Some(replacement.clone());
                }
                buttons.push((button.id, enabled));
            }
        }

        // Close.
        if let Some(rect) = rect_of(Part::Close) {
            let mut close_ui = child(ui, rect, "close");
            let button = close_ui.add(Button::icon(Glyph::XMark, strings::CLOSE).size(Size::Sm));
            close |= button.clicked();
            other_ids.push(button.id);
        }

        // A button that disabled itself as it was pressed hands focus to the find box
        // (RC-FIND-BAR-4.2).
        if let Some(was) = memory.focused_button
            && buttons
                .iter()
                .any(|(button, enabled)| *button == was && !enabled)
        {
            ui.memory_mut(|memory| memory.request_focus(query_id));
        }
        if self.focus == Some(FindFocus::Query) {
            select_text(ui, query_id, self.query);
        }

        let focused = ui.memory(egui::Memory::focused);
        memory.focused_button = buttons
            .iter()
            .map(|(button, _)| *button)
            .find(|button| Some(*button) == focused);
        memory.focus_within = memory.focused_button.is_some()
            || memory.replacement_focused
            || focused.is_some_and(|focused| {
                other_ids.contains(&focused) || buttons.iter().any(|(id, _)| *id == focused)
            });
        ui.data_mut(|data| data.insert_temp(memory_id, memory));

        let bottom = placed
            .iter()
            .map(|(_, rect)| rect.max.y)
            .fold(height, f32::max);
        let bar_rect = Rect::from_min_size(origin.to_pos2(), vec2(width, bottom));
        let response = ui.allocate_rect(bar_rect, Sense::hover());
        FindBarResponse {
            response,
            query_changed: search.changed,
            next,
            previous,
            options_changed,
            replace,
            replace_all,
            close,
            query_id,
            replacement_id,
        }
    }
}
