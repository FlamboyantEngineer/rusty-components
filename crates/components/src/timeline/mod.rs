//! Timeline: a Gantt-style view of rows over time with bars, milestones, dependencies and a
//! today marker; items move and resize by pointer and keyboard, and the owner applies each change
//! (`specs/TIMELINE.md`).

mod geometry;
mod table;

use std::collections::{BTreeSet, HashMap, HashSet};

use egui::{
    Align2, Color32, CornerRadius, Key, Rect, Response, Role, Sense, Shape, Stroke, StrokeKind, Ui,
    UiBuilder, Vec2, WidgetInfo, pos2, vec2,
};
use rusty_theme::{Theme, Weight};

pub use geometry::TimelineScale;
use geometry::{
    Placement, Tier, chart_range, connector, days_in_view, place, scale_cells, scale_label, step,
    supports,
};

use crate::common::access::accesskit_node;
use crate::common::reveal::RevealingScroll as _;
use crate::common::{access::Describe as _, setters};
use crate::{
    Date, ExpandToggle, SelectionMode, Tone,
    common::{dashed_line, drag_dropped, paint_focus_halo},
    date::{PLANNING_DAYS, SpanPart as Edge, drag_span},
    fit::{Seat, hold_arrows},
    focus_visible, strings,
};

/// One row of a [`Timeline`]; a row with children is a group (RC-TIMELINE-1.4).
#[derive(Clone, Debug, PartialEq)]
pub struct TimelineRow {
    /// The row's key, which items name.
    pub id: String,
    /// The row's name.
    pub label: String,
    /// The rows of a group.
    pub children: Vec<TimelineRow>,
}

impl TimelineRow {
    /// A row keyed by `id`, named `label`.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            children: Vec::new(),
        }
    }

    /// Makes the row a group of `children`.
    #[must_use]
    pub fn children(mut self, children: Vec<TimelineRow>) -> Self {
        self.children = children;
        self
    }
}

/// Whether an item is a bar or a milestone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TimelineItemKind {
    /// A bar from its first to its last day: the default.
    #[default]
    Bar,
    /// One day, drawn as a diamond.
    Milestone,
}

/// One bar or milestone (RC-TIMELINE-1.5, 1.6).
#[derive(Clone, Debug, PartialEq)]
pub struct TimelineItem {
    /// The item's key.
    pub id: String,
    /// The key of the row it sits in.
    pub row_id: String,
    /// The item's name, drawn on it.
    pub label: String,
    /// Its first day.
    pub start: Date,
    /// A bar's last day, included; `None` (or a day before `start`) makes a one-day bar.
    pub end: Option<Date>,
    /// Bar or milestone.
    pub kind: TimelineItemKind,
    /// A bar's share done, 0 to 1.
    pub progress: Option<f32>,
    /// Its color.
    pub tone: Tone,
    /// Never moves or resizes.
    pub read_only: bool,
}

impl TimelineItem {
    /// A bar keyed by `id` in row `row_id`, from `start` to `end`.
    pub fn bar(
        id: impl Into<String>,
        row_id: impl Into<String>,
        label: impl Into<String>,
        start: Date,
        end: Date,
    ) -> Self {
        Self {
            id: id.into(),
            row_id: row_id.into(),
            label: label.into(),
            start,
            end: Some(end),
            kind: TimelineItemKind::Bar,
            progress: None,
            tone: Tone::Neutral,
            read_only: false,
        }
    }

    /// A milestone keyed by `id` in row `row_id`, on `day`.
    pub fn milestone(
        id: impl Into<String>,
        row_id: impl Into<String>,
        label: impl Into<String>,
        day: Date,
    ) -> Self {
        Self {
            kind: TimelineItemKind::Milestone,
            end: None,
            ..Self::bar(id, row_id, label, day, day)
        }
    }

    setters! {
        /// The share done, 0 to 1.
        #[must_use]
        progress(progress: f32) = Some(progress);
        /// The item's tone.
        #[must_use]
        tone(tone: Tone) = tone;
        /// Never moves or resizes.
        #[must_use]
        read_only(read_only: bool) = read_only;
    }

    /// The first and last days as drawn: a milestone's single day, a bar's end never before its
    /// start.
    pub fn days(&self) -> (Date, Date) {
        match self.kind {
            TimelineItemKind::Milestone => (self.start, self.start),
            TimelineItemKind::Bar => (self.start, self.end.unwrap_or(self.start).max(self.start)),
        }
    }

    /// The progress as the chart reads it: finite values clamped to 0 to 1, none on a milestone
    /// (RC-TIMELINE-1.5).
    pub fn shown_progress(&self) -> Option<f32> {
        match self.kind {
            TimelineItemKind::Milestone => None,
            TimelineItemKind::Bar => self
                .progress
                .filter(|progress| progress.is_finite())
                .map(|progress| progress.clamp(0.0, 1.0)),
        }
    }

    fn with_days(&self, start: Date, end: Date) -> Self {
        let mut next = self.clone();
        next.start = start;
        next.end = match self.kind {
            TimelineItemKind::Milestone => None,
            TimelineItemKind::Bar => Some(end),
        };
        next
    }
}

/// A finish-to-start dependency: `to` follows `from` (RC-TIMELINE-1.7).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimelineDependency {
    /// The item that comes first.
    pub from: String,
    /// The item that follows it.
    pub to: String,
}

impl TimelineDependency {
    /// `to` follows `from`.
    pub fn new(from: impl Into<String>, to: impl Into<String>) -> Self {
        Self {
            from: from.into(),
            to: to.into(),
        }
    }
}

/// A change the timeline may make to an item, asked of `can_change` (RC-TIMELINE-2.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TimelineChangeKind {
    /// Moving both days.
    Move,
    /// Moving one end of a bar.
    Resize,
}

/// An item's new days, for the owner to apply to its items (`onItemChange`).
#[derive(Clone, Debug, PartialEq)]
pub struct TimelineChange {
    /// The item with its new days.
    pub next: TimelineItem,
    /// The item as it was.
    pub previous: TimelineItem,
}

/// What [`Timeline::show`] reports.
#[derive(Debug)]
pub struct TimelineResponse {
    /// The whole timeline.
    pub response: Response,
    /// An item moved or resized this pass.
    pub change: Option<TimelineChange>,
    /// The selection changed this pass.
    pub selection_changed: bool,
}

type ChangeCheck<'a> = Box<dyn Fn(&TimelineItem, TimelineChangeKind) -> bool + 'a>;

#[derive(Clone, Debug)]
struct Drag {
    item: String,
    edge: Edge,
    /// The days and kind the drag started from, its pixels per day and the explicit range: a
    /// change to any of them gives it up.
    source: (Date, Date),
    kind: TimelineItemKind,
    pixels: f32,
    range: Option<(Date, Date)>,
    draft: (Date, Date),
    moved: bool,
}

#[derive(Clone, Debug, Default)]
struct Memory {
    collapsed: BTreeSet<String>,
    drag: Option<Drag>,
    offset: Vec2,
    /// Where the focus stood, to hand it on (RC-FOCUS-1.5).
    seat: Seat,
}

/// One visible row: its depth from 1, whether it is a group, and its place.
struct VisibleRow<'r> {
    row: &'r TimelineRow,
    depth: usize,
    group: bool,
}

/// The rows shown, top to bottom, without the descendants of collapsed groups; walked with a
/// stack, not recursion (RC-TIMELINE-1.4).
fn visible_rows<'r>(rows: &'r [TimelineRow], collapsed: &BTreeSet<String>) -> Vec<VisibleRow<'r>> {
    let mut shown = Vec::new();
    let mut stack: Vec<(&'r TimelineRow, usize)> = rows.iter().rev().map(|row| (row, 1)).collect();
    while let Some((row, depth)) = stack.pop() {
        let group = !row.children.is_empty();
        shown.push(VisibleRow { row, depth, group });
        if group && !collapsed.contains(&row.id) {
            stack.extend(row.children.iter().rev().map(|child| (child, depth + 1)));
        }
    }
    shown
}

/// What a [`Timeline`] shows (`view`, RC-TIMELINE-3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TimelineView {
    /// The chart of rows over time: the default.
    #[default]
    Chart,
    /// The same items as a table.
    Table,
}

/// A Gantt-style view of rows over time (`Timeline`, RC-TIMELINE-1 to 4).
///
/// The owner keeps the items: a move or resize comes back as [`TimelineResponse::change`] for it
/// to apply. egui has no clock that knows the reader's time zone, so the owner passes `today`.
#[must_use = "show it with `.show(ui)`"]
pub struct Timeline<'a> {
    label: String,
    rows: &'a [TimelineRow],
    items: &'a [TimelineItem],
    dependencies: &'a [TimelineDependency],
    scale: TimelineScale,
    range: Option<(Date, Date)>,
    first_day_of_week: u32,
    today: Option<Date>,
    row_height: f32,
    max_height: f32,
    selection_mode: SelectionMode,
    selection: Option<&'a mut BTreeSet<String>>,
    editable: bool,
    can_change: Option<ChangeCheck<'a>>,
    view: TimelineView,
}

impl<'a> Timeline<'a> {
    /// A timeline named `label` of `items` in `rows`.
    pub fn new(
        label: impl Into<String>,
        rows: &'a [TimelineRow],
        items: &'a [TimelineItem],
    ) -> Self {
        Self {
            label: label.into(),
            rows,
            items,
            dependencies: &[],
            scale: TimelineScale::Week,
            range: None,
            first_day_of_week: 0,
            today: None,
            row_height: 36.0,
            // `.ui-timeline__viewport { max-height: 24rem }`.
            max_height: 384.0,
            selection_mode: SelectionMode::None,
            selection: None,
            editable: false,
            can_change: None,
            view: TimelineView::Chart,
        }
    }

    setters! {
        /// The dependencies between items.
        dependencies(dependencies: &'a [TimelineDependency]) = dependencies;
        /// The zoom level; weeks by default.
        scale(scale: TimelineScale) = scale;
    }

    /// The days shown, both included; the items' days widened by default.
    pub fn range(mut self, first: Date, last: Date) -> Self {
        self.range = Some((first, last));
        self
    }

    /// The first day of the week, 0 for Sunday (the default) to 6.
    pub fn first_day_of_week(mut self, day: u32) -> Self {
        self.first_day_of_week = day % 7;
        self
    }

    /// Today, marked when it falls in the range (RC-TIMELINE-1.8).
    pub fn today(mut self, today: Date) -> Self {
        self.today = Some(today);
        self
    }

    /// Each row's height; 36 by default.
    pub fn row_height(mut self, height: f32) -> Self {
        self.row_height = crate::layout::size_or(height, self.row_height).max(24.0);
        self
    }

    /// The tallest the chart grows before it scrolls; 384 by default.
    pub fn max_height(mut self, height: f32) -> Self {
        self.max_height = crate::layout::bound(height).unwrap_or(self.max_height);
        self
    }

    /// Whether pressing items selects them, and the selected item keys (RC-TIMELINE-2.4).
    pub fn selection(mut self, mode: SelectionMode, selection: &'a mut BTreeSet<String>) -> Self {
        self.selection_mode = mode;
        self.selection = Some(selection);
        self
    }

    setters! {
        /// Items move and resize by pointer and keyboard (`onItemChange`, RC-TIMELINE-2.1).
        editable(editable: bool) = editable;
        /// Decides which items may move and which bars may resize (RC-TIMELINE-2.3).
        can_change(check: impl Fn(&TimelineItem, TimelineChangeKind) -> bool + 'a)
            = Some(Box::new(check));
        /// Shows the chart (the default) or the items as a table (`view`, RC-TIMELINE-3.1).
        view(view: TimelineView) = view;
    }

    /// The days an arrow key moves a focused item to, a unit each, or with Shift its end
    /// (RC-TIMELINE-2.2), while they stay within the chart's days.
    fn key_days(
        &self,
        ui: &Ui,
        item: &TimelineItem,
        (movable, resizable): (bool, bool),
    ) -> Option<(Date, Date)> {
        let (direction, shift) = ui.input(|input| {
            let plain = !input.modifiers.alt && !input.modifiers.command && !input.modifiers.ctrl;
            let direction = i64::from(input.key_pressed(Key::ArrowRight))
                - i64::from(input.key_pressed(Key::ArrowLeft));
            (plain && direction != 0).then_some((direction, input.modifiers.shift))
        })?;
        let (start, end) = item.days();
        let next = if shift {
            resizable.then(|| (start, step(end, self.scale, direction).max(start)))
        } else if movable {
            let length = end.days() - start.days();
            let moved = step(start, self.scale, direction);
            Some((moved, moved.add_days(length)))
        } else {
            None
        };
        let inside = |days: (Date, Date)| {
            supports(days)
                && self
                    .range
                    .is_none_or(|(low, high)| days.1 >= low && days.0 <= high)
        };
        next.filter(|next| *next != (start, end) && inside(*next))
    }

    fn may(&self, item: &TimelineItem, change: TimelineChangeKind) -> bool {
        self.editable
            && !item.read_only
            && (change == TimelineChangeKind::Move || item.kind == TimelineItemKind::Bar)
            && self
                .can_change
                .as_ref()
                .is_none_or(|check| check(item, change))
    }

    /// Draws the timeline.
    pub fn show(mut self, ui: &mut Ui) -> TimelineResponse {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let id = crate::common::memory::own_id(ui, ("timeline", &self.label));
        if self.view == TimelineView::Table {
            // The table view builds none of the chart's range, rows or placements
            // (RC-TIMELINE-3.2).
            return table::show(self, ui, id);
        }
        // A range that ends before it starts, or one out of the supported days, counts for nothing
        // (RC-TIMELINE-1.2).
        self.range = self
            .range
            .filter(|range| range.0 <= range.1 && supports(*range));
        let mut memory: Memory = crate::common::memory::take_state(ui.ctx(), id);
        let shown = visible_rows(self.rows, &memory.collapsed);
        let row_index: HashMap<&str, usize> = shown
            .iter()
            .enumerate()
            .map(|(index, row)| (row.row.id.as_str(), index))
            .collect();
        let fallback = self
            .today
            .filter(|today| supports((*today, *today)))
            .unwrap_or_else(|| Date::from_days(0));
        let (first, last) = chart_range(
            self.range,
            self.items
                .iter()
                .map(TimelineItem::days)
                .filter(|days| supports(*days)),
            fallback,
            self.scale,
            self.first_day_of_week,
        );
        let pixels = self.scale.pixels_per_day();
        // A drag belongs to the days, scale and range it started with, and ends with the button,
        // also when that was let go while no chart drew (RC-TIMELINE-2.1).
        let held = !crate::common::drag::over(ui);
        if let Some(drag) = &memory.drag {
            let current = self.items.iter().find(|item| item.id == drag.item);
            let keep = held
                && self.editable
                && drag.range == self.range
                && (drag.pixels - pixels).abs() < f32::EPSILON
                && current.is_some_and(|item| {
                    item.days() == drag.source
                        && item.kind == drag.kind
                        && !item.read_only
                        && row_index.contains_key(item.row_id.as_str())
                });
            if !keep {
                memory.drag = None;
            }
        }
        let chart_width = geometry::offset(first, last.add_days(1), self.scale);
        let row_height = self.row_height;
        // `.ui-timeline__scale-row { height: 24px }`, two of them.
        let header_height = 48.0;
        // `.ui-timeline__corner, .ui-timeline__list { width: 11rem }`.
        let list_width = 176.0;
        let body_height = shown.len() as f32 * row_height;
        let width = ui.available_width();
        let height = (header_height + body_height + 1.0).min(self.max_height);
        let (frame, response) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        let radius = rusty_theme::radius(tokens.radius);
        ui.painter().rect_filled(frame, radius, theme.canvas());
        let corner = Rect::from_min_size(frame.min, vec2(list_width, header_height));
        let header = Rect::from_min_max(
            pos2(corner.max.x, frame.min.y),
            pos2(frame.max.x, corner.max.y),
        );
        let names = Rect::from_min_max(
            pos2(frame.min.x, corner.max.y),
            pos2(corner.max.x, frame.max.y),
        );
        let body = Rect::from_min_max(corner.max, frame.max);
        let scroll_id = id.with("scroll");
        // The body's scroll offset of the last pass places the pinned names and header.
        let offset = memory.offset;
        let border = theme.border();
        let soft = Theme::mix(Color32::TRANSPARENT, border, tokens.tint_border);

        let members = crate::common::access::Members::of(ui);
        // The row names, pinned to the start (RC-TIMELINE-1.1, 1.4).
        ui.painter()
            .rect_filled(names, CornerRadius::ZERO, theme.surface());
        let mut list_ui = ui.new_child(UiBuilder::new().id_salt(id.with("names")).max_rect(names));
        list_ui.set_clip_rect(names.intersect(ui.clip_rect()));
        for (index, row) in shown.iter().enumerate() {
            let top = names.min.y + index as f32 * row_height - offset.y;
            let rect = Rect::from_min_size(pos2(names.min.x, top), vec2(list_width, row_height));
            if !rect.intersects(names) {
                continue;
            }
            list_ui
                .painter()
                .hline(rect.x_range(), rect.max.y - 0.5, Stroke::new(1.0, border));
            // `padding-inline: calc(4px + (level - 1) * 16px) 8px; gap: 4px`.
            let indent = 4.0 + (row.depth - 1) as f32 * 16.0;
            let toggle_size = 20.0;
            let toggle_rect = Rect::from_min_size(
                pos2(rect.min.x + indent, rect.center().y - toggle_size / 2.0),
                Vec2::splat(toggle_size),
            );
            let mut expanded = !memory.collapsed.contains(&row.row.id);
            let toggle = list_ui.put(
                toggle_rect,
                ExpandToggle::new(&mut expanded)
                    .label(row.row.label.clone())
                    .expandable(row.group),
            );
            if toggle.changed() || toggle.clicked() {
                if expanded {
                    memory.collapsed.remove(&row.row.id);
                } else {
                    memory.collapsed.insert(row.row.id.clone());
                }
            }
            let weight = if row.group {
                Weight::Strong
            } else {
                Weight::Regular
            };
            let name_left = toggle_rect.max.x + 4.0;
            let name = crate::fit::one_line(
                &list_ui,
                &row.row.label,
                theme.font(tokens.font_size_md, weight),
                theme.text(),
                rect.max.x - 8.0 - name_left,
            )
            .0;
            list_ui.painter().galley(
                pos2(name_left, rect.center().y - name.size().y / 2.0),
                name,
                theme.text(),
            );
        }

        // The header, pinned to the top; decorative (RC-TIMELINE-1.3, 4.3).
        let painter = ui.painter();
        painter.rect_filled(corner, CornerRadius::ZERO, theme.surface());
        painter.rect_filled(header, CornerRadius::ZERO, theme.surface());
        let header_painter = ui.painter_at(header);
        let axis = (first, last);
        let (scale, week) = (self.scale, self.first_day_of_week);
        let cells_in = move |tier, offset: f32, width: f32| {
            let view = days_in_view(axis, scale, offset, width);
            scale_cells(axis, view, scale, week, tier)
        };
        for (tier, top) in [
            (Tier::Major, header.min.y),
            (Tier::Minor, header.min.y + 24.0),
        ] {
            for cell in cells_in(tier, offset.x, header.width()) {
                let left = header.min.x + cell.x - offset.x;
                let rect = Rect::from_min_size(pos2(left, top), vec2(cell.width, 24.0));
                if !rect.intersects(header) {
                    continue;
                }
                header_painter.vline(left + 0.5, rect.y_range(), Stroke::new(1.0, border));
                let (weight, color) = match tier {
                    Tier::Major => (Weight::Strong, theme.text()),
                    Tier::Minor => (Weight::Regular, theme.muted()),
                };
                // `.ui-timeline__scale-cell { padding: 3px 6px; text-overflow: clip }`.
                let label = scale_label(cell.start, self.scale, tier);
                let galley =
                    crate::common::galley(ui, &label, theme.font(tokens.font_size_sm, weight));
                let clip = rect.shrink2(vec2(6.0, 0.0)).intersect(header);
                ui.painter_at(clip).galley(
                    pos2(left + 6.0, rect.center().y - galley.size().y / 2.0),
                    galley,
                    color,
                );
            }
        }
        header_painter.hline(
            header.x_range(),
            header.min.y + 24.5,
            Stroke::new(1.0, border),
        );

        // The body: rows, gridlines, connectors, items and today, scrolling under the header and
        // beside the names.
        let mut change = None;
        let mut selection_changed = false;
        let mut body_ui = ui.new_child(
            UiBuilder::new()
                .id_salt(id.with("body"))
                .max_rect(body)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        let scroll = egui::ScrollArea::both()
            .id_salt(scroll_id)
            .auto_shrink([false, false])
            .max_width(body.width())
            .max_height(body.height())
            .show_revealing(&mut body_ui, |ui| {
                let (canvas, _) =
                    ui.allocate_exact_size(vec2(chart_width, body_height), Sense::hover());
                let origin = canvas.min;
                let painter = ui.painter().clone();
                // Gridlines at each minor unit, stronger where a major one starts.
                let view = ui.clip_rect();
                let from = view.min.x - origin.x;
                let [major_cells, minor_cells] =
                    [Tier::Major, Tier::Minor].map(|tier| cells_in(tier, from, view.width()));
                let major_starts: BTreeSet<i64> =
                    major_cells.iter().map(|cell| cell.start.days()).collect();
                let grid = minor_cells.iter().map(|cell| {
                    let strong = major_starts.contains(&cell.start.days()) || cell.start < first;
                    (origin.x + cell.x + 0.5, if strong { border } else { soft })
                });
                paint_grid(&painter, canvas, grid, (shown.len(), row_height), soft);
                // Where each drawn item sits, with drafts applied.
                let mut placed: HashMap<&str, (Rect, (Date, Date))> = HashMap::new();
                for item in self.items {
                    let Some(&row) = row_index.get(item.row_id.as_str()) else {
                        continue;
                    };
                    let days = match &memory.drag {
                        Some(drag) if drag.item == item.id => drag.draft,
                        _ => item.days(),
                    };
                    let source = item.days();
                    if source.1 < first || source.0 > last || !supports(source) {
                        continue;
                    }
                    let top = origin.y + row as f32 * row_height;
                    let rect = item_rect(item, days, first, self.scale, origin.x, top, row_height);
                    placed.insert(item.id.as_str(), (rect, days));
                }
                let drawn = |index| {
                    let item: Option<&TimelineItem> = self.items.get(index);
                    item.is_some_and(|item| placed.contains_key(item.id.as_str()))
                };
                let heir = memory.seat.heir(ui, self.items, |item| &item.id, drawn);
                let heir = heir
                    .and_then(|index| self.items.get(index))
                    .map(|item| item.id.as_str());
                let mut held: Option<(&str, egui::Id)> = None;
                // Connectors behind the items (RC-TIMELINE-1.7).
                let conflicts = paint_connectors(
                    &painter,
                    &theme,
                    (self.items, self.dependencies),
                    &placed,
                    (origin.y, row_height),
                );
                // What each item follows, by label: built once, for a screen reader's descriptions.
                let before = std::cell::OnceCell::new();
                // Items.
                let selecting = self.selection_mode != SelectionMode::None;
                for item in self.items {
                    let Some(&(rect, days)) = placed.get(item.id.as_str()) else {
                        continue;
                    };
                    let item_id = id.with(("item", &item.id));
                    let movable = self.may(item, TimelineChangeKind::Move);
                    let resizable = self.may(item, TimelineChangeKind::Resize);
                    let sense = if movable {
                        Sense::click() | Sense::DRAG
                    } else {
                        Sense::click()
                    };
                    let response = crate::common::drag::primary(crate::common::press::once(
                        ui.interact(rect, item_id, sense),
                    ));
                    if heir == Some(item.id.as_str()) {
                        response.request_focus();
                        ui.ctx().request_repaint();
                    }
                    if response.has_focus() {
                        held = Some((&item.id, item_id));
                    }
                    let selected = self
                        .selection
                        .as_ref()
                        .is_some_and(|selection| selection.contains(&item.id));
                    let conflict = conflicts.contains(item.id.as_str());
                    let label = &item.label;
                    response.describe(&|| {
                        if selecting {
                            WidgetInfo::selected(Role::Button, true, selected, label)
                        } else {
                            WidgetInfo::labeled(Role::Button, true, label)
                        }
                    });
                    // The description is built only for a screen reader (RC-TIMELINE-4).
                    accesskit_node(ui.ctx(), item_id, &mut |node| {
                        let before =
                            before.get_or_init(|| predecessors(self.items, self.dependencies));
                        node.set_description(describe(
                            item,
                            days,
                            before.get(item.id.as_str()).map_or(&[], Vec::as_slice),
                            conflict,
                            movable,
                            resizable,
                        ));
                    });
                    // An item out of view keeps its place for Tab and a screen reader but draws
                    // nothing, unless it is being dragged. A milestone's label goes on beside it.
                    let drawn = match item.kind {
                        TimelineItemKind::Bar => rect.expand(2.0),
                        TimelineItemKind::Milestone => rect.expand(2.0).with_max_x(f32::INFINITY),
                    };
                    let seen = drawn.intersects(view)
                        || memory
                            .drag
                            .as_ref()
                            .is_some_and(|drag| drag.item == item.id);
                    // Handles over the bar's ends.
                    let edge_drag = (seen && resizable && item.kind == TimelineItemKind::Bar)
                        .then(|| {
                            let fill = Theme::mix(
                                Color32::TRANSPARENT,
                                item.tone.fill(&theme),
                                tokens.tint_border,
                            );
                            edge_handles(ui, &painter, item_id, &response, fill)
                        })
                        .flatten();
                    let (edge, drag_response) = match edge_drag {
                        Some((edge, handle)) => (edge, handle),
                        None => (Edge::Body, response.clone()),
                    };
                    // Only a new press starts a drag: one given up under a held button stays so.
                    if (movable || edge != Edge::Body) && drag_response.drag_started() {
                        memory.drag = Some(Drag {
                            item: item.id.clone(),
                            edge,
                            source: item.days(),
                            kind: item.kind,
                            pixels,
                            range: self.range,
                            draft: item.days(),
                            moved: false,
                        });
                    }
                    if (movable || edge != Edge::Body)
                        && drag_response.dragged()
                        && let Some(drag) = &mut memory.drag
                        && drag.item == item.id
                    {
                        follow_drag(ui, drag, &drag_response, (pixels, self.range));
                    }
                    // The release of a drag is not a press, and Escape abandons it.
                    let mut just_dragged = false;
                    if drag_response.drag_stopped()
                        && let Some(drag) = memory.drag.take()
                        && drag.item == item.id
                        && drag.moved
                    {
                        just_dragged = true;
                        if drag.draft != drag.source
                            && drag_response.enabled()
                            && drag_dropped(&drag_response)
                        {
                            change = Some(TimelineChange {
                                next: item.with_days(drag.draft.0, drag.draft.1),
                                previous: item.clone(),
                            });
                        }
                    }
                    let dragging = memory
                        .drag
                        .as_ref()
                        .is_some_and(|drag| drag.item == item.id && drag.moved);
                    // Keys (RC-TIMELINE-2.2).
                    if response.has_focus() && (movable || resizable) {
                        hold_arrows(ui, &response);
                        if let Some(next) = self.key_days(ui, item, (movable, resizable)) {
                            change = Some(TimelineChange {
                                next: item.with_days(next.0, next.1),
                                previous: item.clone(),
                            });
                        }
                    }
                    // Presses focus the item, so its keys work at once, and select it
                    // (RC-TIMELINE-2.4).
                    if response.clicked() && !just_dragged {
                        response.request_focus();
                    }
                    if response.clicked()
                        && !just_dragged
                        && let Some(selection) = self.selection.as_deref_mut()
                    {
                        selection_changed |= self.selection_mode.toggle(selection, &item.id);
                    }
                    let selected = self
                        .selection
                        .as_ref()
                        .is_some_and(|selection| selection.contains(&item.id));
                    if seen {
                        paint_item(ui, &theme, item, rect, selected, conflict, dragging);
                    }
                    if focus_visible(&response) {
                        paint_focus_halo(
                            ui.painter(),
                            rect,
                            rusty_theme::radius(tokens.radius_sm),
                            &theme,
                        );
                    }
                    if seen && movable {
                        let cursor = if dragging {
                            egui::CursorIcon::Grabbing
                        } else {
                            egui::CursorIcon::Grab
                        };
                        let _ = response.on_hover_cursor(cursor);
                    }
                }
                memory.seat.note(self.items, |item| &item.id, held);
                // Today, over the rows (RC-TIMELINE-1.8).
                if let Some(today) = self.today
                    && today >= first
                    && today <= last
                {
                    let x = origin.x + geometry::offset(first, today, self.scale) + pixels / 2.0;
                    painter.vline(x, canvas.y_range(), Stroke::new(2.0, tokens.danger.color()));
                }
                canvas.min
            });
        let scrolled = scroll.inner_rect.min - scroll.inner;
        if scrolled != offset {
            memory.offset = scrolled;
            ui.ctx().request_repaint();
        }
        let painter = ui.painter();
        painter.vline(
            corner.max.x - 0.5,
            frame.y_range(),
            Stroke::new(1.0, border),
        );
        painter.hline(
            frame.x_range(),
            corner.max.y - 0.5,
            Stroke::new(1.0, border),
        );
        painter.rect_stroke(frame, radius, Stroke::new(1.0, border), StrokeKind::Inside);
        let label = self.label.clone();
        response.describe(&|| WidgetInfo::labeled(Role::Group, true, &label));
        members.join(&response);
        crate::common::memory::put_state(ui.ctx(), id, memory);
        TimelineResponse {
            response,
            change,
            selection_changed,
        }
    }
}

/// Draws the connectors behind the items (RC-TIMELINE-1.7), from a bar's end or a milestone's
/// centre to the next item's start, dashed in the danger color where that item starts before its
/// dependency ends. Gives the items that do.
fn paint_connectors<'i>(
    painter: &egui::Painter,
    theme: &Theme,
    (items, dependencies): (&[TimelineItem], &'i [TimelineDependency]),
    placed: &HashMap<&str, (Rect, (Date, Date))>,
    (top, row_height): (f32, f32),
) -> BTreeSet<&'i str> {
    let mut conflicts = BTreeSet::new();
    let milestones: HashSet<&str> = items
        .iter()
        .filter(|item| item.kind == TimelineItemKind::Milestone)
        .map(|item| item.id.as_str())
        .collect();
    for dependency in dependencies {
        let (Some((from_rect, from_days)), Some((to_rect, to_days))) = (
            placed.get(dependency.from.as_str()),
            placed.get(dependency.to.as_str()),
        ) else {
            continue;
        };
        let conflict = to_days.0 < from_days.1;
        if conflict {
            conflicts.insert(dependency.to.as_str());
        }
        let from_x = if milestones.contains(dependency.from.as_str()) {
            from_rect.center().x
        } else {
            from_rect.max.x
        };
        let to_x = if milestones.contains(dependency.to.as_str()) {
            to_rect.center().x
        } else {
            to_rect.min.x
        };
        let to_row_top = top + ((to_rect.center().y - top) / row_height).floor() * row_height;
        let path = connector(
            pos2(from_x, from_rect.center().y),
            pos2(to_x, to_rect.center().y),
            to_row_top,
        );
        // The arrow head and the stroke reach at most 6 points from the path.
        if !Rect::from_points(&path)
            .expand(6.0)
            .intersects(painter.clip_rect())
        {
            continue;
        }
        let color = if conflict {
            theme.tokens.danger.color()
        } else {
            theme.border_strong()
        };
        let stroke = Stroke::new(1.5, color);
        if conflict {
            painter.extend(dashed_line(painter.clip_rect(), &path, stroke, 4.0, 3.0));
        } else {
            painter.add(Shape::line(path, stroke));
        }
        let y = to_rect.center().y;
        painter.add(Shape::convex_polygon(
            vec![
                pos2(to_x, y),
                pos2(to_x - 5.0, y - 3.5),
                pos2(to_x - 5.0, y + 3.5),
            ],
            color,
            Stroke::NONE,
        ));
    }
    conflicts
}

/// The resize handles over a bar's ends, filled with `fill` while the bar or a handle is hovered
/// (`.ui-timeline__handle { width: 6px }`). Gives the edge a handle drags.
fn edge_handles(
    ui: &Ui,
    painter: &egui::Painter,
    item_id: egui::Id,
    body: &Response,
    fill: Color32,
) -> Option<(Edge, Response)> {
    let rect = body.rect;
    let mut edge_drag = None;
    for (edge, handle) in [
        (
            Edge::Start,
            Rect::from_min_size(rect.min, vec2(6.0, rect.height())),
        ),
        (
            Edge::End,
            Rect::from_min_size(pos2(rect.max.x - 6.0, rect.min.y), vec2(6.0, rect.height())),
        ),
    ] {
        let handle_response = ui.interact(handle, item_id.with(edge as u8), Sense::DRAG);
        let handle_response = crate::common::drag::primary(handle_response)
            .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
        if body.hovered() || handle_response.hovered() {
            painter.rect_filled(handle, CornerRadius::ZERO, fill);
        }
        if handle_response.drag_started()
            || handle_response.dragged()
            || handle_response.drag_stopped()
        {
            edge_drag = Some((edge, handle_response));
        }
    }
    edge_drag
}

/// Follows a held drag: past 3 pixels of travel it moves, by whole days on screen.
fn follow_drag(
    ui: &Ui,
    drag: &mut Drag,
    response: &Response,
    (pixels, range): (f32, Option<(Date, Date)>),
) {
    let press = crate::common::drag::origin(response);
    let now = crate::common::layer::interact_pos(ui);
    let (Some(press), Some(now)) = (press, now) else {
        return;
    };
    let travel = now.x - press.x;
    if travel.abs() >= 3.0 {
        drag.moved = true;
    }
    if drag.moved {
        let delta = (travel / pixels).round() as i64;
        drag.draft = dragged_days(drag.source, drag.edge, delta, range);
    }
}

/// An item's box in its row: a bar from its first to its last day, 22 high and 7 from the row's
/// top; a milestone a 14 pixel square centred on its day (`.ui-timeline__item`).
fn item_rect(
    item: &TimelineItem,
    days: (Date, Date),
    first: Date,
    scale: TimelineScale,
    left: f32,
    top: f32,
    row_height: f32,
) -> Rect {
    let end = match item.kind {
        TimelineItemKind::Bar => Some(days.1),
        TimelineItemKind::Milestone => None,
    };
    match place(first, days.0, end, scale) {
        Placement::Bar { left: x, width } => Rect::from_min_size(
            pos2(left + x, top + (row_height - 22.0) / 2.0),
            vec2(width.max(2.0), 22.0),
        ),
        Placement::Milestone { center } => Rect::from_center_size(
            pos2(left + center, top + row_height / 2.0),
            Vec2::splat(14.0),
        ),
    }
}

/// The days after a drag of `delta` days on `edge`, never past the other end or the supported
/// days and, with an explicit range, never wholly out of it (RC-TIMELINE-2.1).
fn dragged_days(
    source: (Date, Date),
    edge: Edge,
    delta: i64,
    range: Option<(Date, Date)>,
) -> (Date, Date) {
    let (start, end) = source;
    // No end leaves the supported days (RC-TIMELINE-1.2).
    let (earliest, latest) = PLANNING_DAYS;
    let (back, on) = (earliest.days() - start.days(), latest.days() - end.days());
    let mut delta = match edge {
        Edge::Body => delta.clamp(back, on),
        Edge::Start => delta.max(back),
        Edge::End => delta.min(on),
    };
    if let Some((low, high)) = range {
        match edge {
            Edge::Body => {
                delta = delta.clamp(low.days() - end.days(), high.days() - start.days());
            }
            Edge::Start => delta = delta.min(high.days() - start.days()),
            Edge::End => delta = delta.max(low.days() - end.days()),
        }
    }
    drag_span(source, edge, delta)
}

/// The labels of the items each item follows, by its id.
fn predecessors<'i>(
    items: &'i [TimelineItem],
    dependencies: &'i [TimelineDependency],
) -> HashMap<&'i str, Vec<&'i str>> {
    let mut labels: HashMap<&str, &str> = HashMap::new();
    for item in items {
        labels.entry(&item.id).or_insert(&item.label);
    }
    let mut before: HashMap<&str, Vec<&str>> = HashMap::new();
    for dependency in dependencies {
        if let Some(label) = labels.get(dependency.from.as_str()) {
            before.entry(&dependency.to).or_default().push(label);
        }
    }
    before
}

/// The hidden description of an item: its days, progress, predecessors, conflict and keys
/// (RC-TIMELINE-4.2).
fn describe(
    item: &TimelineItem,
    days: (Date, Date),
    before: &[&str],
    conflict: bool,
    movable: bool,
    resizable: bool,
) -> String {
    let mut parts = Vec::new();
    parts.push(match item.kind {
        TimelineItemKind::Milestone => strings::timeline_milestone(&days.0.medium()),
        TimelineItemKind::Bar => strings::timeline_dates(&days.0.medium(), &days.1.medium()),
    });
    if let Some(progress) = item.shown_progress() {
        parts.push(strings::timeline_progress(&format!(
            "{:.0}%",
            progress * 100.0
        )));
    }
    if !before.is_empty() {
        parts.push(strings::timeline_depends_on(&before.join(", ")));
    }
    if conflict {
        parts.push(strings::TIMELINE_CONFLICT.to_owned());
    }
    if movable || resizable {
        parts.push(
            strings::timeline_keyboard_hint(item.kind == TimelineItemKind::Bar && resizable)
                .to_owned(),
        );
    }
    parts.join(". ")
}

/// Draws a bar or a milestone (`.ui-timeline__item`).
fn paint_item(
    ui: &Ui,
    theme: &Theme,
    item: &TimelineItem,
    rect: Rect,
    selected: bool,
    conflict: bool,
    dragging: bool,
) {
    let tokens = theme.tokens;
    let painter = ui.painter();
    let fill = item.tone.fill(theme);
    let canvas = theme.canvas();
    let font = theme.font(tokens.font_size_sm, Weight::Regular);
    match item.kind {
        TimelineItemKind::Bar => {
            let radius = rusty_theme::radius(tokens.radius_sm);
            if dragging {
                painter.add(rusty_theme::shadow(theme).as_shape(rect, radius));
            }
            // Selection deepens the item's own tone (`[data-selected]`), a milestone's too, and
            // the part that is done with it, so progress still reads.
            let (ground, done) = if selected {
                (tokens.tint_strong, tokens.tint_solid)
            } else {
                (tokens.tint_subtle, tokens.tint_strong)
            };
            let done_fill = Theme::mix(canvas, fill, done);
            painter.rect_filled(rect, radius, Theme::mix(canvas, fill, ground));
            let done = item.shown_progress().map(|progress| {
                Rect::from_min_size(rect.min, vec2(rect.width() * progress, rect.height()))
            });
            if let Some(done) = done {
                // The bar's corners, and a straight edge where the rest of the bar goes on.
                let mut corner = radius;
                if done.max.x < rect.max.x {
                    (corner.ne, corner.se) = (0, 0);
                }
                painter.rect_filled(done, corner, done_fill);
            }
            let border = if conflict {
                tokens.danger.color()
            } else {
                Theme::mix(canvas, fill, tokens.tint_border)
            };
            painter.rect_stroke(rect, radius, Stroke::new(1.0, border), StrokeKind::Inside);
            // `padding: 0 8px`, the label cut at the bar's end.
            let galley =
                crate::fit::one_line(ui, &item.label, font, theme.text(), rect.width() - 16.0).0;
            let at = pos2(rect.min.x + 8.0, rect.center().y - galley.size().y / 2.0);
            let ink = crate::common::better_ink(done_fill, theme.text(), canvas);
            match done {
                // A deep part takes the ink that reads on it, the rest of the label its own.
                Some(done) if ink != theme.text() => {
                    let ahead = Rect::from_min_max(done.right_top(), rect.max);
                    let on_done = ui.painter_at(done);
                    on_done.galley_with_override_text_color(at, galley.clone(), ink);
                    ui.painter_at(ahead).galley(at, galley, theme.text());
                }
                Some(_) | None => {
                    ui.painter_at(rect).galley(at, galley, theme.text());
                }
            }
        }
        TimelineItemKind::Milestone => {
            let center = rect.center();
            // `inset: 1px; transform: rotate(45deg)`: a diamond reaching 6√2 from the centre.
            let reach = 6.0 * std::f32::consts::SQRT_2;
            let points = vec![
                pos2(center.x, center.y - reach),
                pos2(center.x + reach, center.y),
                pos2(center.x, center.y + reach),
                pos2(center.x - reach, center.y),
            ];
            let border = if conflict {
                tokens.danger.color()
            } else {
                Theme::mix(canvas, fill, tokens.tint_solid)
            };
            let ground = if selected {
                tokens.tint_solid
            } else {
                tokens.tint_border
            };
            painter.add(Shape::convex_polygon(
                points,
                Theme::mix(canvas, fill, ground),
                Stroke::new(1.0, border),
            ));
            // The label beside the diamond, 20 from its start.
            let galley = crate::common::galley(ui, &item.label, font);
            painter.galley(
                Align2::LEFT_CENTER
                    .anchor_size(pos2(rect.min.x + 20.0, center.y), galley.size())
                    .min,
                galley,
                theme.text(),
            );
        }
    }
}

/// The chart's gridlines: a vertical one at each place in its color, and one under each row.
fn paint_grid(
    painter: &egui::Painter,
    canvas: Rect,
    columns: impl Iterator<Item = (f32, Color32)>,
    (rows, row_height): (usize, f32),
    color: Color32,
) {
    for (x, color) in columns {
        painter.vline(x, canvas.y_range(), Stroke::new(1.0, color));
    }
    for row in 1..=rows {
        let bottom = canvas.top() + row as f32 * row_height - 0.5;
        painter.hline(canvas.x_range(), bottom, Stroke::new(1.0, color));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> Date {
        Date::parse(text).expect("a date")
    }

    #[test]
    fn collapsed_groups_hide_their_descendants() {
        // RC-TIMELINE-1.4
        let rows = vec![
            TimelineRow::new("g", "Group").children(vec![
                TimelineRow::new("a", "A"),
                TimelineRow::new("h", "Inner").children(vec![TimelineRow::new("b", "B")]),
            ]),
            TimelineRow::new("c", "C"),
        ];
        let open: Vec<(String, usize)> = visible_rows(&rows, &BTreeSet::new())
            .iter()
            .map(|row| (row.row.id.clone(), row.depth))
            .collect();
        assert_eq!(
            open,
            vec![
                ("g".to_owned(), 1),
                ("a".to_owned(), 2),
                ("h".to_owned(), 2),
                ("b".to_owned(), 3),
                ("c".to_owned(), 1)
            ]
        );
        let collapsed = BTreeSet::from(["h".to_owned()]);
        assert_eq!(visible_rows(&rows, &collapsed).len(), 4);
    }

    #[test]
    fn drags_hold_the_other_end_and_the_range() {
        // RC-TIMELINE-2.1
        let source = (day("2026-03-05"), day("2026-03-08"));
        assert_eq!(
            dragged_days(source, Edge::Start, 10, None),
            (day("2026-03-08"), day("2026-03-08"))
        );
        assert_eq!(
            dragged_days(source, Edge::End, -10, None),
            (day("2026-03-05"), day("2026-03-05"))
        );
        let range = Some((day("2026-03-01"), day("2026-03-31")));
        assert_eq!(
            dragged_days(source, Edge::Body, 60, range),
            (day("2026-03-31"), day("2026-04-03"))
        );
        let late = (day("9998-12-20"), day("9998-12-30"));
        assert_eq!(
            dragged_days(late, Edge::Body, 5, None),
            (day("9998-12-21"), day("9998-12-31"))
        );
        assert_eq!(
            dragged_days(late, Edge::Start, 5, None),
            (day("9998-12-25"), day("9998-12-30"))
        );
    }
}
