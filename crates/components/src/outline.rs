//! The outline of a document's headings and outline numbers (`specs/OUTLINE.md`).

use crate::common::{flag, set_flag};
use crate::fit::{Typeahead, TypeaheadFold};
use std::collections::HashMap;

use egui::{
    CornerRadius, FontSelection, Key, Response, Role, Sense, Stroke, StrokeKind, TextWrapMode, Ui,
    WidgetInfo, WidgetText, pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::{
    ExpandToggle,
    common::{focus_visible, paint_focus_inset},
    feedback::{EmptyState, EmptyVariant},
};

/// ui-components' outline pauses half a second (RC-OUTLINE-5.1).
const TYPEAHEAD_SECONDS: f64 = 0.5;

/// A heading in document order: what the outline links to and how deep it sits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutlineHeading {
    /// The heading's id, which the outline reports when it is followed or current.
    pub id: String,
    /// The heading's text.
    pub label: String,
    /// The heading's level: 1 for a top heading, 2 under it and on.
    pub level: u8,
}

impl OutlineHeading {
    /// A heading `label` of `level`, known by `id`.
    pub fn new(id: impl Into<String>, label: impl Into<String>, level: u8) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            level,
        }
    }
}

/// How one level of an outline number is written (RC-OUTLINE-NUMBER-1.2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NumberStyle {
    /// `1`, `2`, `3`.
    #[default]
    Decimal,
    /// `a`, `b`, … `z`, `aa`.
    LowerAlpha,
    /// `A`, `B`, … `Z`, `AA`.
    UpperAlpha,
    /// `i`, `ii`, `iii`, up to 3999.
    LowerRoman,
    /// `I`, `II`, `III`, up to 3999.
    UpperRoman,
}

/// The styles, start and separator of outline numbers (RC-OUTLINE-NUMBER-1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NumberOptions {
    /// The style of each level from the top; the last repeats for deeper levels.
    pub styles: Vec<NumberStyle>,
    /// The number of every level's first item: 1, or 0 for a zero-based outline.
    pub start: u32,
    /// The text between levels.
    pub separator: String,
}

impl Default for NumberOptions {
    fn default() -> Self {
        Self {
            styles: vec![NumberStyle::Decimal],
            start: 1,
            separator: ".".to_owned(),
        }
    }
}

fn alpha(mut number: u64) -> String {
    let mut letters = Vec::new();
    while number > 0 {
        number -= 1;
        letters.push(b'a' + u8::try_from(number % 26).unwrap_or(0));
        number /= 26;
    }
    letters
        .iter()
        .rev()
        .map(|letter| char::from(*letter))
        .collect()
}

fn roman(mut number: u64) -> String {
    const NUMERALS: [(u64, &str); 13] = [
        (1000, "m"),
        (900, "cm"),
        (500, "d"),
        (400, "cd"),
        (100, "c"),
        (90, "xc"),
        (50, "l"),
        (40, "xl"),
        (10, "x"),
        (9, "ix"),
        (5, "v"),
        (4, "iv"),
        (1, "i"),
    ];
    let mut out = String::new();
    for (value, numeral) in NUMERALS {
        while number >= value {
            out.push_str(numeral);
            number -= value;
        }
    }
    out
}

fn write_level(number: u64, style: NumberStyle) -> String {
    match style {
        NumberStyle::LowerAlpha if number >= 1 => alpha(number),
        NumberStyle::UpperAlpha if number >= 1 => alpha(number).to_uppercase(),
        NumberStyle::LowerRoman if (1..=3999).contains(&number) => roman(number),
        NumberStyle::UpperRoman if (1..=3999).contains(&number) => roman(number).to_uppercase(),
        NumberStyle::Decimal
        | NumberStyle::LowerAlpha
        | NumberStyle::UpperAlpha
        | NumberStyle::LowerRoman
        | NumberStyle::UpperRoman => number.to_string(),
    }
}

/// Writes the number of an item from its zero-based position among its siblings at each level,
/// from the top: `[0, 1, 2]` gives `1.2.3` (RC-OUTLINE-NUMBER-1).
pub fn format_outline_number(path: &[usize], options: &NumberOptions) -> String {
    path.iter()
        .enumerate()
        .map(|(depth, position)| {
            let style = options
                .styles
                .get(depth)
                .or(options.styles.last())
                .copied()
                .unwrap_or_default();
            let number = u64::try_from(*position)
                .unwrap_or(u64::MAX)
                .saturating_add(u64::from(options.start));
            write_level(number, style)
        })
        .collect::<Vec<_>>()
        .join(&options.separator)
}

/// Why a heading became current (RC-OUTLINE-2.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CurrentReason {
    /// Scroll tracking found a new heading.
    Scroll,
    /// The reader followed the heading's entry.
    Follow,
}

/// What happened in an outline this frame.
#[derive(Debug)]
pub struct OutlineResponse {
    /// The outline's area.
    pub response: Response,
    /// The heading whose entry the reader followed: scroll it into view (RC-OUTLINE-3.1).
    pub followed: Option<String>,
    /// A heading that became current, and why (RC-OUTLINE-2.1).
    pub current_change: Option<(String, CurrentReason)>,
    /// The ids of every expanded entry, after the reader toggled one (RC-OUTLINE-4.2).
    pub expanded_change: Option<Vec<String>>,
}

/// One heading placed in the tree.
struct Node {
    parent: Option<usize>,
    depth: usize,
    path: Vec<usize>,
    has_children: bool,
}

/// Nests the headings: each under the nearest heading before it with a lower level
/// (RC-OUTLINE-1.2).
fn nest(headings: &[OutlineHeading]) -> Vec<Node> {
    let mut nodes: Vec<Node> = Vec::with_capacity(headings.len());
    let mut stack: Vec<usize> = Vec::new();
    let mut top_count = 0;
    let mut child_counts: Vec<usize> = vec![0; headings.len()];
    for (index, heading) in headings.iter().enumerate() {
        while stack
            .last()
            .and_then(|top| headings.get(*top))
            .is_some_and(|top| top.level >= heading.level)
        {
            stack.pop();
        }
        let parent = stack.last().copied();
        let placed = parent.and_then(|at| Some((child_counts.get_mut(at)?, nodes.get_mut(at)?)));
        let (depth, path) = if let Some((count, node)) = placed {
            let position = *count;
            *count += 1;
            let mut path = node.path.clone();
            path.push(position);
            node.has_children = true;
            (node.depth + 1, path)
        } else {
            top_count += 1;
            (0, vec![top_count - 1])
        };
        nodes.push(Node {
            parent,
            depth,
            path,
            has_children: false,
        });
        stack.push(index);
    }
    nodes
}

/// What the outline keeps between frames.
#[derive(Clone, Debug, Default)]
struct OutlineState {
    current: Option<String>,
    started: bool,
    baseline: bool,
    last_tracked: Option<String>,
    hold_tracking: bool,
    toggled: HashMap<String, bool>,
    focus: Option<String>,
    typeahead: Typeahead,
}

/// A document's headings as nested links that mark the heading being read, follow a heading,
/// collapse sections and carry outline numbers (RC-OUTLINE).
#[must_use = "show it with `outline.show(ui)`"]
pub struct Outline<'a> {
    id_salt: egui::IdSalt,
    headings: &'a [OutlineHeading],
    label: String,
    current: Option<&'a mut Option<String>>,
    default_current: Option<String>,
    tracking: bool,
    tracked: Option<String>,
    numbers: Option<NumberOptions>,
    collapse_below_level: Option<u8>,
    loading: bool,
    empty: Option<String>,
}

impl<'a> Outline<'a> {
    /// An outline of `headings`, in document order, named "Outline".
    pub fn new(
        id_salt: impl std::hash::Hash + std::fmt::Debug,
        headings: &'a [OutlineHeading],
    ) -> Self {
        Self {
            id_salt: egui::IdSalt::new(id_salt),
            headings,
            label: "Outline".to_owned(),
            current: None,
            default_current: None,
            tracking: false,
            tracked: None,
            numbers: None,
            collapse_below_level: None,
            loading: false,
            empty: None,
        }
    }

    /// The outline's accessible name (RC-OUTLINE-1.1).
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// Controls the current heading: the outline shows what `current` holds and writes the
    /// heading it makes current back to it (RC-OUTLINE-2.1).
    pub fn current(mut self, current: &'a mut Option<String>) -> Self {
        self.current = Some(current);
        self
    }

    /// The heading current at first, when the outline holds the current heading itself.
    pub fn default_current(mut self, id: impl Into<String>) -> Self {
        self.default_current = Some(id.into());
        self
    }

    /// The heading scroll tracking finds this frame, from [`crate::scroll_spy`] over the
    /// headings' tops; a change makes it current (RC-OUTLINE-2.2).
    pub fn tracked(mut self, id: Option<&str>) -> Self {
        self.tracking = true;
        self.tracked = id.map(str::to_owned);
        self
    }

    /// Starts each link with the entry's outline number (RC-OUTLINE-1.3).
    pub fn numbered(mut self, options: NumberOptions) -> Self {
        self.numbers = Some(options);
        self
    }

    /// Collapses entries whose heading is `level` or deeper at first (RC-OUTLINE-4.2).
    pub fn collapse_below_level(mut self, level: u8) -> Self {
        self.collapse_below_level = Some(level);
        self
    }

    /// Marks the outline busy, with a loading notice while it has no headings (RC-OUTLINE-1.4).
    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    /// The notice of an outline without headings (RC-OUTLINE-1.4).
    pub fn empty_text(mut self, text: impl Into<String>) -> Self {
        self.empty = Some(text.into());
        self
    }

    fn expanded(&self, state: &OutlineState, index: usize) -> bool {
        let Some(heading) = self.headings.get(index) else {
            return false;
        };
        state.toggled.get(&heading.id).copied().unwrap_or_else(|| {
            self.collapse_below_level
                .is_none_or(|level| heading.level < level)
        })
    }

    /// Shows the outline.
    pub fn show(mut self, ui: &mut Ui) -> OutlineResponse {
        let id = ui.make_persistent_id(self.id_salt);
        let mut state: OutlineState = ui.data(|data| data.get_temp(id)).unwrap_or_default();
        let headings = self.headings;
        // Forget toggles of headings that left (RC-OUTLINE-4.2).
        if !state.toggled.is_empty() {
            let present: std::collections::HashSet<&str> =
                headings.iter().map(|heading| heading.id.as_str()).collect();
            state
                .toggled
                .retain(|key, _| present.contains(key.as_str()));
        }
        if !state.started {
            state.started = true;
            state.current.clone_from(&self.default_current);
        }
        let mut current_change = None;
        if self.tracking && !state.baseline {
            // The first heading tracking finds is a baseline: shown only when nothing gave a
            // start, and reported to nobody (RC-OUTLINE-2.1).
            if let Some(tracked) = self.tracked.clone() {
                state.baseline = true;
                state.last_tracked = Some(tracked.clone());
                let given =
                    self.current.as_deref().is_some_and(Option::is_some) || state.current.is_some();
                if !given {
                    if let Some(target) = self.current.as_deref_mut() {
                        *target = Some(tracked.clone());
                    }
                    state.current = Some(tracked);
                }
            }
        } else if self.tracking {
            let tracked = self.tracked.clone();
            if state.hold_tracking && reader_scrolled(ui) {
                state.hold_tracking = false;
            }
            if tracked != state.last_tracked && !state.hold_tracking {
                state.last_tracked.clone_from(&tracked);
                if let Some(tracked) = tracked {
                    current_change = Some((tracked.clone(), CurrentReason::Scroll));
                    state.current = Some(tracked);
                }
            }
        }
        let current = match self.current.as_deref() {
            Some(current) => current.clone(),
            None => state.current.clone(),
        };
        let theme = Theme::of(ui);
        let outer = ui.available_rect_before_wrap();
        let drawn = crate::common::column(ui, outer.width(), |ui| {
            ui.spacing_mut().item_spacing.y = 2.0; // .ui-outline__list gap
            if headings.is_empty() {
                self.show_empty(ui);
                return (None, None);
            }
            self.show_entries(ui, id, &mut state, current.as_deref(), &theme)
        });
        let (followed, expanded_change) = drawn.inner;
        if let Some(followed) = &followed {
            state.current = Some(followed.clone());
            state.hold_tracking = true;
            current_change = Some((followed.clone(), CurrentReason::Follow));
        }
        if let (Some(target), Some((key, _))) = (self.current.as_deref_mut(), &current_change) {
            *target = Some(key.clone());
        }
        let used = drawn.response.rect;
        let rect = outer.with_min_y(used.min.y).with_max_y(used.max.y);
        let response = ui.interact(rect, id, Sense::hover());
        let busy = self.loading;
        let label = self.label.clone();
        crate::common::access::accesskit_node(ui.ctx(), id, &mut |node| {
            node.set_role(Role::Navigation);
            node.set_label(label.as_str());
            if busy {
                node.set_busy();
            }
        });
        ui.data_mut(|data| data.insert_temp(id, state));
        OutlineResponse {
            response,
            followed,
            current_change,
            expanded_change,
        }
    }

    fn show_empty(&self, ui: &mut Ui) {
        if self.loading {
            EmptyState::new("Loading")
                .variant(EmptyVariant::Loading)
                .size(Size::Sm)
                .show(ui, |_| {});
        } else if let Some(empty) = &self.empty {
            EmptyState::new(empty.as_str())
                .size(Size::Sm)
                .show(ui, |_| {});
        }
    }

    fn show_entries(
        &self,
        ui: &mut Ui,
        id: egui::Id,
        state: &mut OutlineState,
        current: Option<&str>,
        theme: &Theme,
    ) -> (Option<String>, Option<Vec<String>>) {
        let headings = self.headings;
        let nodes = nest(headings);
        let nested = nodes.iter().any(|node| node.has_children);
        let mut expanded: Vec<bool> = nodes
            .iter()
            .enumerate()
            .map(|(index, node)| node.has_children && self.expanded(state, index))
            .collect();
        // An entry shows when its parent shows and is expanded; parents come first, so one pass
        // fills the mask.
        let shown = |expanded: &[bool]| -> (Vec<usize>, Vec<bool>) {
            let mut mask: Vec<bool> = Vec::with_capacity(nodes.len());
            for node in &nodes {
                let open = node
                    .parent
                    .is_none_or(|at| flag(&mask, at) && flag(expanded, at));
                mask.push(open);
            }
            let list = (0..mask.len())
                .filter(|&index| flag(&mask, index))
                .collect();
            (list, mask)
        };
        let (visible, visible_mask) = shown(&expanded);
        let current_index = current.and_then(|key| headings.iter().position(|h| h.id == key));
        let within: Vec<bool> = {
            let mut within = vec![false; headings.len()];
            let parent_of = |at: usize| nodes.get(at).and_then(|node| node.parent);
            let mut parent = current_index.and_then(parent_of);
            while let Some(at) = parent {
                set_flag(&mut within, at, true);
                parent = parent_of(at);
            }
            within
        };
        let closest_shown = |index: usize| -> Option<usize> {
            let mut at = Some(index);
            while let Some(here) = at {
                if flag(&visible_mask, here) {
                    return Some(here);
                }
                at = nodes.get(here).and_then(|node| node.parent);
            }
            None
        };
        let link_id = |index: usize| match headings.get(index) {
            Some(heading) => id.with(("link", &heading.id)),
            None => id.with(("link", index)),
        };
        // The tab stop (RC-OUTLINE-5.1).
        let focus_index = state
            .focus
            .as_deref()
            .and_then(|key| headings.iter().position(|h| h.id == key));
        let mut stop = focus_index
            .and_then(|index| {
                if flag(&visible_mask, index) {
                    Some(index)
                } else {
                    // Focus hidden under a collapsed section moves to its shown ancestor (4.1).
                    let moved = closest_shown(index);
                    if let Some(moved) = moved
                        && ui.memory(|m| m.has_focus(link_id(index)))
                    {
                        ui.memory_mut(|m| m.request_focus(link_id(moved)));
                    }
                    moved
                }
            })
            .or_else(|| current_index.and_then(closest_shown))
            .or_else(|| visible.first().copied())
            .unwrap_or(0);
        let mut followed = None;
        let mut expanded_change = None;
        // Keys on the focused link.
        let focus_id = ui.memory(egui::Memory::focused);
        let focused = focus_id.and_then(|focus_id| {
            visible
                .iter()
                .copied()
                .find(|index| link_id(*index) == focus_id)
        });
        if let Some(focused) = focused {
            crate::fit::hold_arrows_of(ui, link_id(focused));
            state.typeahead.hold_space(ui, TYPEAHEAD_SECONDS);
            let place = visible
                .iter()
                .position(|index| *index == focused)
                .unwrap_or(0);
            let pressed = |key| ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, key));
            let has_children = nodes.get(focused).is_some_and(|node| node.has_children);
            let mut target = None;
            if pressed(Key::ArrowDown) {
                target = visible.get(place + 1).copied();
            } else if pressed(Key::ArrowUp) {
                target = place
                    .checked_sub(1)
                    .and_then(|place| visible.get(place))
                    .copied();
            } else if pressed(Key::Home) {
                target = visible.first().copied();
            } else if pressed(Key::End) {
                target = visible.last().copied();
            } else if pressed(Key::ArrowRight) {
                if has_children && !flag(&expanded, focused) {
                    set_flag(&mut expanded, focused, true);
                    if let Some(heading) = headings.get(focused) {
                        state.toggled.insert(heading.id.clone(), true);
                    }
                    expanded_change = Some(());
                } else if has_children {
                    target = Some(focused + 1);
                }
            } else if pressed(Key::ArrowLeft) {
                if has_children && flag(&expanded, focused) {
                    set_flag(&mut expanded, focused, false);
                    if let Some(heading) = headings.get(focused) {
                        state.toggled.insert(heading.id.clone(), false);
                    }
                    expanded_change = Some(());
                } else {
                    target = nodes.get(focused).and_then(|node| node.parent);
                }
            } else if pressed(Key::Enter) {
                followed = Some(focused);
            } else if let Some(found) = self.type_ahead(ui, state, &visible, place) {
                target = Some(found);
            }
            if let Some(target) = target {
                stop = target;
                ui.memory_mut(|m| m.request_focus(link_id(target)));
            }
        }
        let (visible, _) = shown(&expanded);
        let toggle_size = Size::Xs.control_height(theme.tokens);
        let font = theme.font(theme.tokens.font_size_md, Weight::Regular);
        // line-height: 1.4, padding-block: 3px
        let row_height = (theme.tokens.font_size_md * 1.4).round() + 6.0;
        // The whole row is as high as its toggle, and as any row of controls.
        let toggle_height = if nested { toggle_size } else { 0.0 };
        let room_height = row_height
            .max(toggle_height)
            .max(ui.spacing().interact_size.y);
        // Assistive technology reads every row; without it a row out of view that Tab does not
        // stop at only takes its room.
        let heard = ui
            .ctx()
            .accesskit_node_builder(ui.unique_id(), |_| ())
            .is_some();
        for index in visible.iter().copied() {
            let (Some(heading), Some(node)) = (headings.get(index), nodes.get(index)) else {
                continue;
            };
            if !heard && index != stop && !node.has_children {
                let room = vec2(ui.available_width(), room_height);
                if !ui.is_rect_visible(egui::Rect::from_min_size(ui.cursor().min, room)) {
                    ui.allocate_space(room);
                    continue;
                }
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0; // .ui-outline__row gap
                ui.add_space(node.depth as f32 * 14.0); // nested list padding-inline-start
                if nested {
                    let mut open = flag(&expanded, index);
                    ui.add(
                        ExpandToggle::new(&mut open)
                            .size(Size::Xs)
                            .label(format!("Sections in {}", heading.label))
                            .expandable(node.has_children),
                    );
                    if node.has_children && open != flag(&expanded, index) {
                        state.toggled.insert(heading.id.clone(), open);
                        expanded_change = Some(());
                    }
                }
                let width = ui.available_width().max(toggle_size);
                let (rect, _) = ui.allocate_exact_size(vec2(width, row_height), Sense::hover());
                let sense = if index == stop {
                    Sense::click()
                } else {
                    Sense::CLICK
                };
                let response = ui.interact(rect, link_id(index), sense);
                let number = self
                    .numbers
                    .as_ref()
                    .map(|options| format_outline_number(&node.path, options));
                let is_current = current_index == Some(index);
                crate::common::access::widget_info(&response, &|| {
                    let name = match &number {
                        Some(number) => format!("{number} {}", heading.label),
                        None => heading.label.clone(),
                    };
                    WidgetInfo::labeled(Role::Link, true, &name)
                });
                let has_children = node.has_children;
                let open = flag(&expanded, index);
                crate::common::access::accesskit_node(ui.ctx(), response.id, &mut |builder| {
                    if is_current {
                        builder.set_aria_current(egui::accesskit::AriaCurrent::Location);
                    }
                    if has_children {
                        builder.set_expanded(open);
                    }
                    builder.set_level(node.depth + 1);
                });
                if response.clicked() {
                    followed = Some(index);
                    ui.memory_mut(|m| m.request_focus(link_id(index)));
                }
                if response.has_focus() {
                    state.focus = Some(heading.id.clone());
                }
                if ui.is_rect_visible(rect) {
                    let painter = ui.painter();
                    let corner = CornerRadius::from(theme.tokens.radius);
                    let fill = if is_current {
                        Some(theme.selected())
                    } else if (flag(&within, index) && !open) || response.hovered() {
                        Some(theme.hover())
                    } else {
                        None
                    };
                    if let Some(fill) = fill {
                        painter.rect_filled(rect, corner, fill);
                    }
                    if is_current {
                        let accent = Theme::mix(
                            egui::Color32::TRANSPARENT,
                            theme.accent(),
                            theme.tokens.tint_border,
                        );
                        painter.rect_stroke(
                            rect,
                            corner,
                            Stroke::new(1.0, accent),
                            StrokeKind::Inside,
                        );
                    }
                    let mut x = rect.min.x + 8.0; // .ui-outline__link padding-inline
                    let right = rect.max.x - 8.0;
                    if let Some(number) = &number {
                        let galley =
                            painter.layout_no_wrap(number.clone(), font.clone(), theme.muted());
                        painter.galley(
                            pos2(x, rect.center().y - galley.size().y / 2.0),
                            galley.clone(),
                            theme.muted(),
                        );
                        x += galley.size().x + 6.0; // .ui-outline__link gap
                    }
                    let galley = WidgetText::from(heading.label.as_str()).into_galley(
                        ui,
                        Some(TextWrapMode::Truncate),
                        (right - x).max(0.0),
                        FontSelection::FontId(font.clone()),
                    );
                    painter.galley(
                        pos2(x, rect.center().y - galley.size().y / 2.0),
                        galley,
                        theme.text(),
                    );
                    if focus_visible(&response) {
                        paint_focus_inset(painter, rect, corner, theme);
                    }
                }
            });
        }
        let followed = followed
            .and_then(|index| headings.get(index))
            .map(|heading| heading.id.clone());
        let expanded_change = expanded_change.map(|()| {
            headings
                .iter()
                .zip(&nodes)
                .enumerate()
                .filter(|(index, (_, node))| node.has_children && self.expanded(state, *index))
                .map(|(_, (heading, _))| heading.id.clone())
                .collect()
        });
        (followed, expanded_change)
    }

    /// A typed letter moves to the next shown entry whose label starts with it; letters typed
    /// within half a second search for the whole text (RC-OUTLINE-5.1).
    fn type_ahead(
        &self,
        ui: &Ui,
        state: &mut OutlineState,
        visible: &[usize],
        place: usize,
    ) -> Option<usize> {
        state
            .typeahead
            .step(
                ui,
                TYPEAHEAD_SECONDS,
                TypeaheadFold::MatchText,
                place,
                visible.len(),
                |index| {
                    let at = visible.get(index)?;
                    self.headings.get(*at).map(|heading| heading.label.as_str())
                },
            )
            .and_then(|index| visible.get(index).copied())
    }
}

/// Whether the reader scrolled this frame: a wheel turn, a touch or a press (RC-OUTLINE-2.2).
fn reader_scrolled(ui: &Ui) -> bool {
    ui.input(|input| {
        input.events.iter().any(|event| {
            matches!(
                event,
                egui::Event::MouseWheel { .. } | egui::Event::Touch { .. }
            )
        }) || input.pointer.any_pressed()
    })
}
