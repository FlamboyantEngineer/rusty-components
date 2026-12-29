//! Transfer list: an ordered subset of items chosen between two lists side by side, as
//! ui-components' `TransferList` (RC-TRANSFER-LIST).

use std::collections::{BTreeSet, HashMap, HashSet};

use egui::{Align, Id, Layout, Rect, Response, Sense, Ui, UiBuilder, Vec2, WidgetInfo, vec2};
use rusty_theme::{Size, Theme, Weight};

use crate::common::access::widget_info;
use crate::common::drop_spot::move_beside;
use crate::common::galley;
use crate::common::memory;
use crate::glyph::Glyph;
use crate::list_view::{
    DragTrigger, DropPosition, ListMove, ListView, ListViewEntry, ListViewItem,
};
use crate::list_view::{SelectionBehavior, SelectionMode};
use crate::overlay::announcer::{Announcer, Politeness};
use crate::search_field::SearchField;
use crate::text_match::text_filter;
use crate::{
    button::{Button, Variant},
    common::setters,
};

/// One item of a [`TransferList`] (`TransferListItem`).
#[must_use]
#[derive(Clone, Debug)]
pub struct TransferItem {
    /// The id the value holds.
    pub id: String,
    /// The row's title, which the filters search.
    pub label: String,
    /// Muted text after the title.
    pub description: Option<String>,
    /// A glyph before the title.
    pub glyph: Option<Glyph>,
}

impl TransferItem {
    /// An item `id` titled `label`.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            description: None,
            glyph: None,
        }
    }

    setters! {
        /// Muted text after the title.
        description(description: impl Into<String>) = Some(description.into());
        /// A glyph before the title.
        glyph(glyph: Glyph) = Some(glyph);
    }
}

/// One side of a transfer list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TransferSide {
    /// The items not chosen, in the items' order.
    Available,
    /// The chosen items, in the value's order.
    Chosen,
}

impl TransferSide {
    const fn index(self) -> usize {
        match self {
            Self::Available => 0,
            Self::Chosen => 1,
        }
    }

    /// This side's half of `pair`.
    const fn of<T>(self, pair: &[T; 2]) -> &T {
        match self {
            Self::Available => &pair[0],
            Self::Chosen => &pair[1],
        }
    }

    /// This side's half of `pair`, to change.
    const fn of_mut<T>(self, pair: &mut [T; 2]) -> &mut T {
        match self {
            Self::Available => &mut pair[0],
            Self::Chosen => &mut pair[1],
        }
    }

    const fn other(self) -> Self {
        match self {
            Self::Available => Self::Chosen,
            Self::Chosen => Self::Available,
        }
    }
}

/// What [`TransferList::show`] reports.
#[derive(Debug)]
pub struct TransferListResponse {
    /// The whole list.
    pub response: Response,
    /// The value changed this frame: a move across or a reorder (`onChange`).
    pub changed: bool,
    /// A move across: how many items moved and the side they left.
    pub transferred: Option<(usize, TransferSide)>,
}

/// `chosen` followed by the `added` keys it does not hold yet, in the order of `order`
/// (RC-TRANSFER-LIST-2.2).
pub fn add_chosen_keys(
    chosen: &[String],
    added: &BTreeSet<String>,
    order: &[String],
) -> Vec<String> {
    let held: HashSet<&String> = chosen.iter().collect();
    let new = order
        .iter()
        .filter(|key| added.contains(*key) && !held.contains(key));
    chosen.iter().chain(new).cloned().collect()
}

/// `chosen` with the dropped keys moved, together and in their order, beside the target
/// (RC-TRANSFER-LIST-2.4).
pub fn drop_chosen_keys(chosen: &[String], drop: &ListMove) -> Vec<String> {
    move_beside(
        chosen,
        |key| drop.keys.contains(key),
        |key| *key == drop.target,
        drop.position == DropPosition::After,
    )
    .unwrap_or_else(|| chosen.to_vec())
}

/// `chosen` with each selected key moved one place up (`forward` false) or down (`forward`
/// true), passing over the next unselected key; a selected key at the end it moves toward stays,
/// and the keys behind it stop there (RC-TRANSFER-LIST-2.4).
pub fn step_chosen_keys(
    chosen: &[String],
    selected: &BTreeSet<String>,
    forward: bool,
) -> Vec<String> {
    let mut result = chosen.to_vec();
    if forward {
        result.reverse();
    }
    for index in 1..result.len() {
        if let (Some(before), Some(at)) = (result.get(index - 1), result.get(index))
            && selected.contains(at)
            && !selected.contains(before)
        {
            result.swap(index, index - 1);
        }
    }
    if forward {
        result.reverse();
    }
    result
}

/// [`step_chosen_keys`] among the keys the side shows (`shown`): the keys a filter hides keep
/// their places.
pub fn step_shown_keys(
    chosen: &[String],
    shown: &[String],
    selected: &BTreeSet<String>,
    forward: bool,
) -> Vec<String> {
    let shown: HashSet<&String> = shown.iter().collect();
    let visible: Vec<String> = chosen
        .iter()
        .filter(|key| shown.contains(key))
        .cloned()
        .collect();
    let mut stepped = step_chosen_keys(&visible, selected, forward).into_iter();
    chosen
        .iter()
        .map(|key| {
            if shown.contains(&key) {
                stepped.next().unwrap_or_else(|| key.clone())
            } else {
                key.clone()
            }
        })
        .collect()
}

/// Whether stepping the selected keys would move any of them.
pub fn can_step_chosen_keys(chosen: &[String], selected: &BTreeSet<String>, forward: bool) -> bool {
    chosen.iter().enumerate().any(|(index, key)| {
        let neighbor = if forward {
            chosen.get(index + 1)
        } else {
            index.checked_sub(1).and_then(|before| chosen.get(before))
        };
        neighbor.is_some_and(|neighbor| selected.contains(key) && !selected.contains(neighbor))
    })
}

/// `itemCount` and `itemsAndSelected`: a side's count (RC-TRANSFER-LIST-1.3).
pub fn transfer_count_text(total: usize, selected: usize) -> String {
    let items = crate::strings::item_count(total);
    if selected > 0 {
        format!("{items}, {} selected", crate::strings::grouped(selected))
    } else {
        items
    }
}

/// `itemsMovedTo`: what a move across announces (RC-TRANSFER-LIST-2.6).
pub fn items_moved_text(count: usize, label: &str) -> String {
    format!("{} moved to {label}", crate::strings::item_count(count))
}

/// Each side's filter and selection, kept between frames.
#[derive(Clone, Debug, Default)]
struct TransferMemory {
    filters: [String; 2],
    selections: [BTreeSet<String>; 2],
    pane_height: f32,
}

/// One side's rows, as a frame draws them.
struct SideRows<'a> {
    all: Vec<&'a TransferItem>,
    shown: Vec<&'a TransferItem>,
}

/// The share of a line's height above its baseline, in the theme's font.
const BASELINE_SHARE: f32 = 0.8;
/// The list's height: `.ui-transfer-list__list { height: 220px }`.
const LIST_HEIGHT: f32 = 220.0;
/// `.ui-transfer-list { max-width: 640px }`.
const MAX_WIDTH: f32 = 640.0;
/// `.ui-transfer-list { gap: 8px }`.
const GAP: f32 = 8.0;
/// `.ui-transfer-list__pane { gap: 6px }` and `.ui-transfer-list__actions { gap: 6px }`.
const PANE_GAP: f32 = 6.0;
/// `.ui-transfer-list__move[data-target='chosen'][data-scope='all'] { margin-bottom: 12px }`.
const ACTIONS_BREAK: f32 = 12.0;

/// Two lists side by side, available and chosen, with move buttons between them: each side
/// filters, counts and selects several rows, and the chosen side can be reordered
/// (RC-TRANSFER-LIST-1, RC-TRANSFER-LIST-2).
#[must_use = "show it with `list.show(ui, &mut value)`"]
pub struct TransferList<'a> {
    id_salt: egui::IdSalt,
    label: String,
    items: &'a [TransferItem],
    available_label: String,
    chosen_label: String,
    disabled_keys: BTreeSet<String>,
    reordering: bool,
    enabled: bool,
    read_only: bool,
    virtualized: Option<bool>,
    row_height: Option<f32>,
    announcer: Option<Announcer>,
}

impl<'a> TransferList<'a> {
    /// A transfer list of `items` named `label`, its state kept under `id_salt`.
    pub fn new(
        id_salt: impl std::hash::Hash + std::fmt::Debug,
        label: impl Into<String>,
        items: &'a [TransferItem],
    ) -> Self {
        Self {
            id_salt: egui::IdSalt::new(id_salt),
            label: label.into(),
            items,
            // `availableItems` and `chosenItems`
            available_label: "Available".to_owned(),
            chosen_label: "Chosen".to_owned(),
            disabled_keys: BTreeSet::new(),
            reordering: false,
            enabled: true,
            read_only: false,
            virtualized: None,
            row_height: None,
            announcer: None,
        }
    }

    setters! {
        /// The available side's title in place of "Available".
        available_label(label: impl Into<String>) = label.into();
        /// The chosen side's title in place of "Chosen".
        chosen_label(label: impl Into<String>) = label.into();
        /// Items that cannot be selected or moved (RC-TRANSFER-LIST-2.5).
        disabled_keys(keys: impl IntoIterator<Item = impl Into<String>>) =
            keys.into_iter().map(Into::into).collect();
        /// Lets the reader reorder the chosen side by drag and drop and with move up and move down
        /// buttons (`allowsReordering`, RC-TRANSFER-LIST-2.4).
        reordering(reordering: bool) = reordering;
        /// Locks every row, filter and button when false (`isDisabled`).
        enabled(enabled: bool) = enabled;
        /// Shows both sides, to read, scroll and filter, without letting the reader select, move or
        /// reorder a row (RC-TRANSFER-LIST-2.7).
        read_only(read_only: bool) = read_only;
        /// Draws only each side's rows in view; unset, a side of more than 100 shown items
        /// virtualizes by itself, and `Some(false)` draws every row (RC-TRANSFER-LIST-1.5).
        virtualized(virtualized: Option<bool>) = virtualized;
        /// The row height of virtualized sides; 48 by default.
        row_height(height: f32) = Some(height).filter(|height| height.is_finite() && *height > 0.0);
        /// The announcer that reads moves across (RC-TRANSFER-LIST-2.6); unset, the list keeps one
        /// of its own.
        announcer(announcer: Announcer) = Some(announcer);
    }

    fn side_label(&self, side: TransferSide) -> &str {
        match side {
            TransferSide::Available => &self.available_label,
            TransferSide::Chosen => &self.chosen_label,
        }
    }

    fn blocked(&self, key: &str) -> bool {
        !self.enabled || self.read_only || self.disabled_keys.contains(key)
    }

    /// The rows of `side`, filtered by `filter`.
    fn rows(&self, side: TransferSide, chosen: &[String], filter: &str) -> SideRows<'a> {
        let items = self.items;
        // Looked up by id once per side rather than once per item and chosen key.
        let all: Vec<&TransferItem> = match side {
            TransferSide::Available => {
                let chosen: HashSet<&str> = chosen.iter().map(String::as_str).collect();
                items
                    .iter()
                    .filter(|item| !chosen.contains(item.id.as_str()))
                    .collect()
            }
            TransferSide::Chosen => {
                let mut by_id: HashMap<&str, &TransferItem> = HashMap::with_capacity(items.len());
                for item in items {
                    // The first item of an id, as a search from the start finds.
                    by_id.entry(item.id.as_str()).or_insert(item);
                }
                chosen
                    .iter()
                    .filter_map(|key| by_id.get(key.as_str()).copied())
                    .collect()
            }
        };
        let shown: Vec<&TransferItem> = match text_filter(filter) {
            None => all.clone(),
            Some(holds) => all
                .iter()
                .copied()
                .filter(|item| holds(&item.label))
                .collect(),
        };
        SideRows { all, shown }
    }

    /// The ids of the rows of `side` that can move, in its order.
    fn movable<'s>(&self, side: &'s SideRows<'_>) -> impl Iterator<Item = &'s String> {
        let ids = side.shown.iter().map(|item| &item.id);
        ids.filter(|key| !self.blocked(key))
    }

    /// Shows the list; `value` holds the chosen ids, in the chosen side's order
    /// (RC-TRANSFER-LIST-1.2).
    pub fn show(self, ui: &mut Ui, value: &mut Vec<String>) -> TransferListResponse {
        crate::common::upright(ui, |ui| self.show_upright(ui, value))
    }

    /// [`Self::show`] in a layout that runs down from the top left.
    fn show_upright(mut self, ui: &mut Ui, value: &mut Vec<String>) -> TransferListResponse {
        self.read_only |= crate::form::read_only(ui);
        let id = ui.make_persistent_id(self.id_salt);
        let mut memory: TransferMemory = memory::load(ui.ctx(), id).unwrap_or_default();
        // Each key once, at its first place; the next change reports the value without repeats.
        let mut seen: HashSet<&String> = HashSet::with_capacity(value.len());
        let mut chosen: Vec<String> = value
            .iter()
            .filter(|key| seen.insert(*key))
            .cloned()
            .collect();
        let theme = Theme::of(ui);
        let width = ui.available_width().min(MAX_WIDTH);
        let actions_width = Size::Sm.control_height(theme.tokens);
        let pane_width = ((width - actions_width - 2.0 * GAP) / 2.0).max(120.0);
        let origin = ui.cursor().min;
        let mut out = Outcome::default();

        let rows = [
            self.rows(TransferSide::Available, &chosen, &memory.filters[0]),
            self.rows(TransferSide::Chosen, &chosen, &memory.filters[1]),
        ];
        // A side's selection only holds rows it shows and can move (RC-TRANSFER-LIST-2.1).
        for (selection, side) in memory.selections.iter_mut().zip(&rows) {
            if !selection.is_empty() {
                let movable: HashSet<&String> = self.movable(side).collect();
                selection.retain(|key| movable.contains(key));
            }
        }

        let members = crate::common::access::Members::of(ui);
        let available_rect = Rect::from_min_size(origin, vec2(pane_width, memory.pane_height));
        let available_height = self.pane(
            ui,
            available_rect,
            id,
            TransferSide::Available,
            &rows[0],
            &mut memory,
            &mut out,
        );

        let pane_height = memory.pane_height.max(available_height);
        let actions_rect = Rect::from_min_size(
            origin + vec2(pane_width + GAP, 0.0),
            vec2(actions_width, pane_height),
        );
        self.actions(ui, actions_rect, &rows, &memory, &mut out);

        let chosen_rect = Rect::from_min_size(
            origin + vec2(pane_width + GAP + actions_width + GAP, 0.0),
            vec2(pane_width, memory.pane_height),
        );
        let chosen_height = self.pane(
            ui,
            chosen_rect,
            id,
            TransferSide::Chosen,
            &rows[1],
            &mut memory,
            &mut out,
        );
        let height = available_height.max(chosen_height);
        if (height - memory.pane_height).abs() > 0.5 {
            let first = memory.pane_height <= 0.0;
            crate::common::lay_out_again(ui.ctx(), first, "a transfer list's height");
        }
        memory.pane_height = height;

        let rect = Rect::from_min_size(
            origin,
            vec2(pane_width * 2.0 + actions_width + 2.0 * GAP, height),
        );
        let response = ui.allocate_rect(rect, Sense::hover());
        let label = self.label.clone();
        widget_info(&response, &|| {
            WidgetInfo::labeled(egui::Role::Group, self.enabled, &label)
        });
        members.join(&response);

        let changed = self.apply(&rows, &mut chosen, &mut memory, &out);
        let transferred = out.transfer.as_ref().and_then(|(from, keys)| {
            let moved = keys.iter().filter(|key| !self.blocked(key)).count();
            (moved > 0).then_some((moved, *from))
        });
        if let Some((count, from)) = transferred {
            let announcer = self
                .announcer
                .unwrap_or_else(|| Announcer::new(id.with("moves")));
            announcer.announce(
                ui.ctx(),
                items_moved_text(count, self.side_label(from.other())),
                Politeness::Polite,
            );
        }
        if self.announcer.is_none() {
            Announcer::new(id.with("moves")).show(ui);
        }
        if changed {
            *value = chosen;
        }
        memory::store(ui.ctx(), id, memory);
        TransferListResponse {
            response: crate::common::marked(response, changed),
            changed,
            transferred,
        }
    }

    /// Applies this frame's move across, drop or step to `chosen`; returns whether it changed.
    fn apply(
        &self,
        rows: &[SideRows<'_>; 2],
        chosen: &mut Vec<String>,
        memory: &mut TransferMemory,
        out: &Outcome,
    ) -> bool {
        let before = chosen.clone();
        if let Some((from, keys)) = &out.transfer {
            let moved: BTreeSet<String> = keys
                .iter()
                .filter(|key| !self.blocked(key))
                .cloned()
                .collect();
            if !moved.is_empty() {
                let order: Vec<String> = self.items.iter().map(|item| item.id.clone()).collect();
                *chosen = match from {
                    TransferSide::Available => add_chosen_keys(chosen, &moved, &order),
                    TransferSide::Chosen => chosen
                        .iter()
                        .filter(|key| !moved.contains(*key))
                        .cloned()
                        .collect(),
                };
                // The moved items become the selection of the side they land on.
                from.of_mut(&mut memory.selections).clear();
                *from.other().of_mut(&mut memory.selections) = moved;
            }
        }
        if let Some(drop) = &out.drop {
            let keys: Vec<String> = drop
                .keys
                .iter()
                .filter(|key| !self.blocked(key))
                .cloned()
                .collect();
            if !keys.is_empty() {
                *chosen = drop_chosen_keys(
                    chosen,
                    &ListMove {
                        keys,
                        ..drop.clone()
                    },
                );
            }
        }
        if let Some(forward) = out.step {
            let shown: Vec<String> = rows[1].shown.iter().map(|item| item.id.clone()).collect();
            *chosen = step_shown_keys(chosen, &shown, &memory.selections[1], forward);
        }
        *chosen != before
    }

    /// One side: header, reorder buttons, filter and list. Returns its height.
    #[expect(
        clippy::too_many_arguments,
        reason = "The pane draws one side of the shared frame state"
    )]
    fn pane(
        &self,
        ui: &mut Ui,
        rect: Rect,
        id: Id,
        side: TransferSide,
        rows: &SideRows<'_>,
        memory: &mut TransferMemory,
        out: &mut Outcome,
    ) -> f32 {
        let index = side.index();
        let theme = Theme::of(ui);
        let label = self.side_label(side).to_owned();
        let mut child = ui.new_child(crate::common::column_in(Rect::from_min_size(
            rect.min,
            vec2(rect.width(), f32::INFINITY),
        )));
        child.set_width(rect.width());
        child.spacing_mut().item_spacing.y = PANE_GAP;
        let selection = side.of_mut(&mut memory.selections);
        // Header: title and count, on one baseline.
        let title = galley(
            &child,
            label.as_str(),
            theme.font(theme.tokens.font_size_md, Weight::Strong),
        );
        let count = galley(
            &child,
            transfer_count_text(rows.all.len(), selection.len()),
            theme.font(theme.tokens.font_size_sm, Weight::Regular),
        );
        let (header, _) =
            child.allocate_exact_size(vec2(rect.width(), title.size().y), Sense::hover());
        // `align-items: baseline`: both lines share their font's ascent-to-height ratio, so
        // aligning the baselines puts the smaller line that share of the height difference down.
        let count_top = header.min.y + (title.size().y - count.size().y) * BASELINE_SHARE;
        let count_text = count.text().to_owned();
        let count_rect = Rect::from_min_size(
            egui::pos2(header.max.x - count.size().x, count_top),
            count.size(),
        );
        let count_response = child.interact(count_rect, id.with(("count", index)), Sense::hover());
        widget_info(&count_response, &|| {
            WidgetInfo::labeled(egui::Role::Label, true, &count_text)
        });
        child.painter().galley(header.min, title, theme.text());
        child.painter().galley(
            egui::pos2(header.max.x - count.size().x, count_top),
            count,
            theme.muted(),
        );
        if side == TransferSide::Chosen && self.reordering {
            let shown: Vec<String> = rows.shown.iter().map(|item| item.id.clone()).collect();
            child.horizontal(|ui| {
                // `.ui-transfer-list__reorder { gap: 4px }`
                ui.spacing_mut().item_spacing.x = 4.0;
                for (forward, glyph, name) in [
                    (false, Glyph::ArrowUp, "Move up"),
                    (true, Glyph::ArrowDown, "Move down"),
                ] {
                    let can = self.enabled && can_step_chosen_keys(&shown, selection, forward);
                    let pressed = ui
                        .add(
                            Button::icon(glyph, name)
                                .size(Size::Sm)
                                .variant(Variant::Ghost)
                                .tooltip(name)
                                .enabled(can)
                                .focusable_when_disabled(self.enabled && !self.read_only),
                        )
                        .clicked();
                    if pressed && can {
                        out.step = Some(forward);
                    }
                }
            });
        }
        let filter_label = format!("Filter {label}");
        let _ = SearchField::new(filter_label.as_str(), side.of_mut(&mut memory.filters))
            .placeholder(filter_label.as_str())
            .size(Size::Sm)
            .width(rect.width())
            .enabled(self.enabled)
            .id_salt(id.with(("filter", index)))
            .show(&mut child);
        let entries: Vec<ListViewEntry> = rows
            .shown
            .iter()
            .map(|item| {
                let mut row = ListViewItem::new(item.id.as_str(), item.label.as_str());
                if let Some(meta) = &item.description {
                    row = row.meta(meta.as_str());
                }
                if let Some(glyph) = item.glyph {
                    row = row.glyph(glyph);
                }
                ListViewEntry::from(row)
            })
            .collect();
        let filtering = !side.of(&memory.filters).trim().is_empty();
        let blocked: Vec<String> = rows
            .shown
            .iter()
            .filter(|item| !self.enabled || self.disabled_keys.contains(&item.id))
            .map(|item| item.id.clone())
            .collect();
        let mut view = ListView::new(id.with(("list", index)))
            .label(label.as_str())
            .selection_mode(if self.read_only {
                SelectionMode::None
            } else {
                SelectionMode::Multiple
            })
            .selection_behavior(SelectionBehavior::Replace)
            .actions(!self.read_only)
            .disabled_keys(blocked)
            .virtualized(self.virtualized)
            .max_height(LIST_HEIGHT - 2.0)
            // .ui-transfer-list__list .ui-list-view-item { min-height: 32px; padding: 2px 8px }
            .row_measure(32.0, 2.0)
            .empty_state(if filtering { "No results" } else { "No items" });
        if let Some(height) = self.row_height {
            view = view
                .row_height(height)
                .virtualized(Some(self.virtualized.unwrap_or(true)));
        }
        if side == TransferSide::Chosen && self.reordering && self.enabled && !self.read_only {
            view = view.reorder(Some(DragTrigger::Row));
        }
        let selection = side.of_mut(&mut memory.selections);
        let frame = egui::Frame::new()
            .fill(theme.canvas())
            .stroke(egui::Stroke::new(1.0, theme.border()))
            .corner_radius(theme.tokens.radius);
        let shown = frame.show(&mut child, |ui| {
            ui.set_width(rect.width() - 2.0);
            ui.set_min_height(LIST_HEIGHT - 2.0);
            view.show(ui, &entries, selection, |_, _| ())
        });
        let list = shown.inner;
        // The list itself moves focus on from a row that left; once it is empty, the side's
        // nearest control takes it (RC-FOCUS-1.5).
        let focus_key = id.with(("list-focus", index));
        if entries.is_empty() {
            crate::focus::recover(&child, focus_key, child.min_rect(), None);
        } else {
            crate::focus::watch_area(&child, shown.response.rect, focus_key);
        }
        if let Some(key) = list.action {
            // Moves the actioned row, or the whole selection when it holds the row.
            let keys = if selection.contains(&key) {
                selection.clone()
            } else {
                BTreeSet::from([key])
            };
            out.transfer = Some((side, keys));
        }
        if let Some(drop) = list.moved {
            out.drop = Some(drop);
        }
        child.min_rect().height()
    }

    /// The move buttons between the sides (RC-TRANSFER-LIST-2.2).
    fn actions(
        &self,
        ui: &mut Ui,
        rect: Rect,
        rows: &[SideRows<'_>; 2],
        memory: &TransferMemory,
        out: &mut Outcome,
    ) {
        let theme = Theme::of(ui);
        let button = Size::Sm.control_height(theme.tokens);
        let height = 4.0 * button + 3.0 * PANE_GAP + ACTIONS_BREAK;
        let top = rect.min.y + ((rect.height() - height) / 2.0).max(0.0);
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(Rect::from_min_size(
                    egui::pos2(rect.min.x, top),
                    Vec2::new(rect.width(), height),
                ))
                .layout(Layout::top_down(Align::Center)),
        );
        child.spacing_mut().item_spacing.y = PANE_GAP;
        for side in [TransferSide::Available, TransferSide::Chosen] {
            let forward = side == TransferSide::Available;
            let to = self.side_label(side.other());
            let selected = side.of(&memory.selections);
            let movable = || self.movable(side.of(rows));
            let (one, all) = if forward {
                (Glyph::ChevronRight, Glyph::ChevronDoubleRight)
            } else {
                (Glyph::ChevronLeft, Glyph::ChevronDoubleLeft)
            };
            for (glyph, name, every, any) in [
                (
                    one,
                    format!("Move selected to {to}"),
                    false,
                    !selected.is_empty(),
                ),
                (
                    all,
                    format!("Move all to {to}"),
                    true,
                    movable().next().is_some(),
                ),
            ] {
                let pressed = child
                    .add(
                        Button::icon(glyph, name.as_str())
                            .size(Size::Sm)
                            .variant(Variant::Secondary)
                            .tooltip(name.as_str())
                            .enabled(self.enabled && any)
                            .focusable_when_disabled(self.enabled && !self.read_only),
                    )
                    .clicked();
                if pressed && self.enabled && any {
                    let keys = if every {
                        movable().cloned().collect()
                    } else {
                        selected.clone()
                    };
                    out.transfer = Some((side, keys));
                }
            }
            if forward {
                child.add_space(ACTIONS_BREAK);
            }
        }
    }
}

/// What the panes and buttons asked for this frame.
#[derive(Default)]
struct Outcome {
    transfer: Option<(TransferSide, BTreeSet<String>)>,
    drop: Option<ListMove>,
    step: Option<bool>,
}
