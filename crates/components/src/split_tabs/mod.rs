//! Split tabs: tabs in views that sit side by side or stacked. Tabs drag between views, onto a
//! view's edge to split it, and reorder within a view; each tab's menu splits and moves it
//! (`specs/SPLIT-TABS.md`, after ui-components' Split Tabs).

mod layout;

use egui::{
    Align2, CornerRadius, Id, Order, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui,
    UiBuilder, WidgetText, pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

pub use layout::{SplitTabsDrop, SplitTabsGroup, SplitTabsMove, SplitTabsNode, SplitTabsSplit};

use crate::{
    DropPosition, Orientation, Pane, SplitView, StatusDot, Tabs,
    common::{
        access, focus_visible, galley,
        layer::{interact_pos, painter_over},
        memory, paint_focus_inset, setters,
    },
    layout::finite_area,
    menu::MenuItem,
    strings,
    tabs::{
        beside,
        salts::{self, Salt},
    },
};

/// What a pass of [`SplitTabs::show`] reports.
#[derive(Debug)]
pub struct SplitTabsResponse<T> {
    /// The surface's response; `changed()` when the layout changed.
    pub response: Response,
    /// The tab a drop or a menu entry moved, already applied to the layout.
    pub moved: Option<SplitTabsMove<T>>,
    /// The tabs closed this frame, already gone from the layout (RC-SPLIT-TABS-2.4).
    pub removed: Vec<T>,
}

/// What a tab's dot says, by key.
type StatusOf<'a, T> = dyn Fn(&T) -> Option<StatusDot> + 'a;

/// Tabs in views side by side or stacked, over a [`SplitTabsNode`] layout the caller keeps
/// (RC-SPLIT-TABS-1).
#[must_use = "call `show` to lay the views out"]
pub struct SplitTabs<'a, T> {
    id: Id,
    layout: &'a mut SplitTabsNode<T>,
    label: Option<String>,
    size: Size,
    closable: bool,
    empty: Option<WidgetText>,
    status: Option<Box<StatusOf<'a, T>>>,
}

/// What the views asked for this frame, applied once they are drawn.
enum Change<T> {
    Select(T),
    Move(SplitTabsMove<T>),
    Remove(Vec<T>),
    Resize(String, Vec<f32>),
}

/// What takes focus once the layout is drawn.
#[derive(Clone)]
enum Focus<T> {
    /// The tab that landed in another view.
    Tab(T),
    /// What stands beside a view that closed with the focus in it: a tab, or without one the body
    /// of the empty view that stays. It takes focus only once nothing has it, as a closing menu
    /// gives its own back first, and waits some passes for that.
    Lost { tab: Option<T>, passes: u8 },
}

/// The view that held focus in the last pass, among the views of then.
#[derive(Clone)]
struct Held<T> {
    view: String,
    layout: SplitTabsNode<T>,
}

/// How long a [`Focus::Lost`] waits: egui lets go of what went away after a pass without it, and a
/// closing menu hands focus on once more.
const LOST_PASSES: u8 = 4;

/// Where a view sits this frame, for drops from other views.
struct Placed<T> {
    id: String,
    strip: Option<Rect>,
    body: Rect,
    tabs: Vec<(T, Rect)>,
}

/// The part of a view's body a dragged tab is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Zone {
    Center,
    Left,
    Right,
    Top,
    Bottom,
}

/// .ui-split-tabs__drop-indicator: the share of a body from each edge that splits it.
const EDGE_SHARE: f32 = 0.25;

/// One frame's drawing of the views.
struct Pass<'p, T> {
    root: Id,
    size: Size,
    closable: bool,
    label: Option<&'p str>,
    empty: Option<&'p WidgetText>,
    status: Option<&'p StatusOf<'p, T>>,
    groups: Vec<String>,
    tab_label: &'p dyn Fn(&T) -> WidgetText,
    panel: &'p mut dyn FnMut(&mut Ui, &T),
    changes: Vec<Change<T>>,
    placed: Vec<Placed<T>>,
    dragging: Option<(String, T, bool)>,
    focus: Option<Focus<T>>,
    salts: Vec<(T, Salt)>,
}

impl<'a, T: PartialEq + Clone + Send + Sync + 'static> SplitTabs<'a, T> {
    /// Views of `layout`; `id_salt` names their split sizes and focus and is unique in the whole
    /// application: two at once that share a salt share one state, and `push_id` does not separate
    /// them.
    pub fn new(
        id_salt: impl std::hash::Hash + std::fmt::Debug,
        layout: &'a mut SplitTabsNode<T>,
    ) -> Self {
        Self {
            id: Id::unique(("rusty-split-tabs", id_salt)),
            layout,
            label: None,
            size: Size::Md,
            closable: false,
            empty: None,
            status: None,
        }
    }

    setters! {
        /// Names the views' tab lists; with several views each name adds the view's place
        /// (`aria-label`, RC-SPLIT-TABS-1.3).
        label(label: impl Into<String>) = Some(label.into());
        /// Every view's tab size (`size`, RC-SPLIT-TABS-2.5).
        size(size: Size) = size;
        /// Tabs close by their close mark, a middle click, Delete and their menu, reported in
        /// [`SplitTabsResponse::removed`] (`onRemove`, RC-SPLIT-TABS-2.4). Off by default.
        closable(closable: bool) = closable;
        /// Shown in a view without tabs (`emptyState`, RC-SPLIT-TABS-2.4).
        empty(text: impl Into<WidgetText>) = Some(text.into());
        /// The dot on each tab that `status` gives one, such as one for unsaved changes
        /// (RC-TABS-1.13).
        status(status: impl Fn(&T) -> Option<StatusDot> + 'a) = Some(Box::new(status));
    }

    /// Draws the views in the available space: each tab labelled by `tab_label`, the selected
    /// tab's panel drawn by `panel`. Moves, selections, resizes and closes apply to the layout.
    pub fn show(
        self,
        ui: &mut Ui,
        tab_label: impl Fn(&T) -> WidgetText,
        panel: impl FnMut(&mut Ui, &T),
    ) -> SplitTabsResponse<T> {
        crate::common::upright(ui, |ui| self.show_upright(ui, tab_label, panel))
    }

    /// [`Self::show`] in a layout that runs down from the top left.
    fn show_upright(
        self,
        ui: &mut Ui,
        tab_label: impl Fn(&T) -> WidgetText,
        mut panel: impl FnMut(&mut Ui, &T),
    ) -> SplitTabsResponse<T> {
        let Self {
            id,
            layout,
            label,
            size,
            closable,
            empty,
            status,
        } = self;
        let rect = finite_area(ui);
        let mut response = ui.allocate_rect(rect, Sense::hover());
        let drawn = layout.clone();
        let focus_id = id.with("focus");
        let mut pass = Pass {
            root: id,
            size,
            closable,
            label: label.as_deref(),
            empty: empty.as_ref(),
            status: status.as_deref(),
            groups: drawn
                .groups()
                .iter()
                .map(|group| group.id.clone())
                .collect(),
            tab_label: &tab_label,
            panel: &mut panel,
            changes: Vec::new(),
            placed: Vec::new(),
            dragging: None,
            salts: salts(ui, id, &drawn, &tab_label),
            focus: memory::load::<Focus<T>>(ui.ctx(), focus_id),
        };
        ui.data_mut(|data| data.remove::<Focus<T>>(focus_id));
        let held_id = id.with("held");
        if pass.focus.is_none()
            && let Some(held) = memory::load::<Held<T>>(ui.ctx(), held_id)
        {
            pass.focus = focus_after_layout(&held, &drawn);
        }
        let had_focus = ui.memory(|memory| memory.focused().is_some());
        let mut child = ui.new_child(UiBuilder::new().max_rect(rect).id_salt(id));
        pass.node(&mut child, &drawn);
        let dropped = pass.drop_target(ui, &drawn);
        let Pass {
            mut changes,
            dragging,
            focus,
            placed,
            ..
        } = pass;
        let held = placed.into_iter().find(|view| {
            let whole = view.strip.map_or(view.body, |strip| strip.union(view.body));
            crate::focus::inside(ui, Some(whole))
        });
        match held {
            Some(Placed { id: view, .. }) => {
                let layout = drawn.clone();
                memory::store(ui.ctx(), held_id, Held { view, layout });
            }
            None => ui.data_mut(|data| data.remove::<Held<T>>(held_id)),
        }
        if let Some(Focus::Lost { tab, passes }) = focus
            && passes > 0
        {
            let passes = passes - 1;
            memory::store(ui.ctx(), focus_id, Focus::Lost { tab, passes });
            ui.ctx().request_repaint();
        }
        if let Some((_, key, true)) = dragging
            && let Some(drop) = dropped
        {
            changes.push(Change::Move(SplitTabsMove { key, drop }));
        }
        let mut moved = None;
        let mut removed = Vec::new();
        for change in changes {
            let applied = match change {
                Change::Select(key) => layout.select(&key),
                Change::Move(tab_move) => {
                    let applied = layout.move_tab(&tab_move);
                    let changed_view = drawn.group_of(&tab_move.key).map(|group| &group.id)
                        != layout.group_of(&tab_move.key).map(|group| &group.id);
                    if applied && changed_view {
                        let landed = Focus::Tab(tab_move.key.clone());
                        memory::store(ui.ctx(), focus_id, landed);
                    }
                    if applied {
                        moved = Some(tab_move);
                    }
                    applied
                }
                Change::Remove(keys) => {
                    let applied = layout.remove_tabs(&keys);
                    if had_focus && let Some(lost) = focus_after_removal(&drawn, layout, &keys) {
                        memory::store(ui.ctx(), focus_id, lost);
                    }
                    removed.extend(keys);
                    applied
                }
                Change::Resize(split, sizes) => layout.resize(&split, sizes),
            };
            if applied {
                response.mark_changed();
            }
        }
        if response.changed() {
            ui.ctx().request_repaint();
        }
        SplitTabsResponse {
            response,
            moved,
            removed,
        }
    }
}

/// What takes the focus a view loses as closing `keys` empties it (RC-SPLIT-TABS-2.4): the
/// selected tab of the view before it (after it, for the first), else the body of the empty view
/// that stays. `None` when the view keeps tabs, whose row then keeps focus itself.
fn focus_after_removal<T: PartialEq + Clone>(
    before: &SplitTabsNode<T>,
    after: &SplitTabsNode<T>,
    keys: &[T],
) -> Option<Focus<T>> {
    let groups = before.groups();
    let index = groups
        .iter()
        .position(|group| group.tabs.iter().any(|key| keys.contains(key)))?;
    if groups
        .get(index)?
        .tabs
        .iter()
        .any(|key| !keys.contains(key))
    {
        return None;
    }
    let left = after.groups();
    let mut left = left.iter().filter_map(|group| group.shown());
    Some(Focus::Lost {
        tab: left.nth(index.saturating_sub(1)).cloned(),
        passes: LOST_PASSES,
    })
}

/// What takes the focus of the view that `held` it when the caller's `layout` has it no more
/// (RC-SPLIT-TABS-2.4): the selected tab of the view that took its tabs, else of the view before it
/// (after it, for the first), or the body of an empty one. `None` while the view is there.
fn focus_after_layout<T: PartialEq + Clone>(
    held: &Held<T>,
    layout: &SplitTabsNode<T>,
) -> Option<Focus<T>> {
    let now = layout.groups();
    if now.iter().any(|group| group.id == held.view) {
        return None;
    }
    let before = held.layout.groups();
    let index = before.iter().position(|group| group.id == held.view)?;
    let taker = (before.get(index)?.shown()).and_then(|key| layout.group_of(key));
    let (earlier, later) = before.split_at_checked(index)?;
    let mut beside = earlier.iter().rev().chain(later);
    let beside = beside.find_map(|old| now.iter().find(|group| group.id == old.id));
    let view = taker.or(beside.copied()).or_else(|| now.first().copied())?;
    Some(Focus::Lost {
        tab: view.shown().cloned(),
        passes: LOST_PASSES,
    })
}

/// What tells the tabs of `layout` apart across frames, in whichever view they are.
fn salts<T: PartialEq + Clone + Send + Sync + 'static>(
    ui: &Ui,
    root: Id,
    layout: &SplitTabsNode<T>,
    label: &dyn Fn(&T) -> WidgetText,
) -> Vec<(T, Salt)> {
    let keys: Vec<(T, String)> = layout
        .groups()
        .iter()
        .flat_map(|group| &group.tabs)
        .map(|key| (key.clone(), label(key).text().to_owned()))
        .collect();
    let kept = root.with("tab-salts");
    let mut salts: Vec<(T, Salt)> = memory::load(ui.ctx(), kept).unwrap_or_default();
    salts::by_key(&mut salts, &keys);
    memory::store(ui.ctx(), kept, salts.clone());
    salts
}

impl<T: PartialEq + Clone + Send + Sync + 'static> Pass<'_, T> {
    fn node(&mut self, ui: &mut Ui, node: &SplitTabsNode<T>) {
        match node {
            SplitTabsNode::Group(group) => self.group(ui, group),
            SplitTabsNode::Split(split) => self.split(ui, split),
        }
    }

    fn split(&mut self, ui: &mut Ui, split: &SplitTabsSplit<T>) {
        let shares = split.shares();
        let mut view = SplitView::new((self.root, &split.id)).orientation(split.orientation);
        // Never more than half an equal share, so many views still resize.
        let least = (50.0 / split.children.len().max(1) as f32).min(10.0);
        for child in &split.children {
            view = view.pane(Pane::percent(child.id()).min(least));
        }
        let view = view.sizes(shares);
        let out = view.show(ui, |ui, pane| {
            if let Some(child) = split.children.iter().find(|child| child.id() == pane) {
                self.node(ui, child);
            }
        });
        if out.changed_end {
            self.changes
                .push(Change::Resize(split.id.clone(), out.state.sizes));
        }
    }

    fn salt(&self, key: &T) -> Salt {
        let known = self.salts.iter().find(|(known, _)| known == key);
        known.map(|(_, salt)| salt.clone()).unwrap_or_default()
    }

    fn list_label(&self, group: &str) -> Option<String> {
        let label = self.label?;
        let count = self.groups.len();
        let index = self.groups.iter().position(|id| id == group)? + 1;
        Some(if count > 1 {
            strings::view_of_views(label, index, count)
        } else {
            label.to_owned()
        })
    }

    fn group(&mut self, ui: &mut Ui, group: &SplitTabsGroup<T>) {
        let rect = ui.available_rect_before_wrap();
        let mut view = ui.new_child(crate::common::column_in(rect).id_salt(("group", &group.id)));
        let mut strip = None;
        let mut tabs = Vec::new();
        if let Some(shown) = group.shown() {
            let mut current = shown.clone();
            let items: Vec<(T, WidgetText)> = group
                .tabs
                .iter()
                .map(|key| (key.clone(), (self.tab_label)(key)))
                .collect();
            let moves = self.menu_moves(group);
            let mut asked = None;
            let statuses = self
                .status
                .map(|status| group.tabs.iter().map(status).collect())
                .unwrap_or_default();
            let out = Tabs::new(&mut current, items)
                .statuses(statuses)
                .size(self.size)
                .reorder(true)
                .closable(self.closable)
                .salts(group.tabs.iter().map(|key| self.salt(key)).collect())
                .menu(|menu, key| {
                    menu.separator();
                    for (label, drop) in &moves {
                        let tab_move = drop.clone().map(|drop| SplitTabsMove {
                            key: key.clone(),
                            drop,
                        });
                        let enabled = tab_move.is_some();
                        if menu.add(MenuItem::new(*label).enabled(enabled)).clicked() {
                            asked = tab_move;
                        }
                    }
                })
                .show(&mut view);
            if let Some(name) = self.list_label(&group.id) {
                access::info_labeled(&out.response, egui::Role::TabList, true, &name);
            }
            if out.response.changed() && Some(&current) != group.shown() {
                self.changes.push(Change::Select(current.clone()));
            }
            if let Some(tab_move) = out.moved {
                self.changes.push(Change::Move(SplitTabsMove {
                    key: tab_move.key,
                    drop: SplitTabsDrop::Tab {
                        target: tab_move.target,
                        position: tab_move.position,
                    },
                }));
            }
            if let Some(removal) = out.removal {
                self.changes.push(Change::Remove(removal.keys));
            }
            if let Some(tab_move) = asked {
                self.changes.push(Change::Move(tab_move));
            }
            if let Some(drag) = out.dragging {
                self.dragging = Some((group.id.clone(), drag.key, drag.released));
            }
            if let Some(key) = self.focus_key(&view)
                && let Some(index) = group.tabs.iter().position(|tab| *tab == key)
                && let Some(&id) = out.tab_ids.get(index)
            {
                view.memory_mut(|memory| memory.request_focus(id));
                self.focus = None;
            }
            strip = Some(out.response.rect);
            tabs = group.tabs.iter().cloned().zip(out.tab_rects).collect();
        }
        let body = Rect::from_min_max(view.cursor().min, rect.max);
        self.body(&mut view, group, body);
        self.placed.push(Placed {
            id: group.id.clone(),
            strip,
            body,
            tabs,
        });
    }

    /// The tab that takes focus in this pass.
    fn focus_key(&self, ui: &Ui) -> Option<T> {
        match self.focus.as_ref()? {
            Focus::Tab(key) => Some(key.clone()),
            Focus::Lost { tab, .. } => tab.clone().filter(|_| nothing_focused(ui)),
        }
    }

    /// The body of a view without tabs, which has no tab to hold focus and takes it itself; it is
    /// no Tab stop (`tabindex="-1"`, RC-SPLIT-TABS-2.4).
    fn empty_body(&mut self, view: &Ui, group: &SplitTabsGroup<T>, body: Rect) {
        let id = self.root.with(("body", &group.id));
        if matches!(self.focus, Some(Focus::Lost { tab: None, .. })) && nothing_focused(view) {
            view.memory_mut(|memory| memory.request_focus(id));
            self.focus = None;
        }
        // egui keeps focus only on a widget that Tab may reach, so it is one while it has focus.
        let sense = crate::common::stop_sense(view.memory(|memory| memory.has_focus(id)));
        let response = view.interact(body, id, sense);
        let name = self.empty.map(|empty| empty.text().to_owned());
        let name = name.or_else(|| self.list_label(&group.id));
        access::info_labeled(
            &response,
            egui::Role::Group,
            view.is_enabled(),
            &name.unwrap_or_default(),
        );
        if focus_visible(&response) {
            // .ui-split-tabs__body:focus-visible { box-shadow: focus-inset }
            let theme = Theme::of(view);
            paint_focus_inset(view.painter(), body, CornerRadius::ZERO, &theme);
        }
    }

    fn body(&mut self, view: &mut Ui, group: &SplitTabsGroup<T>, body: Rect) {
        // .ui-split-tabs__body > .ui-tabs__panel { padding: 12px; overflow: auto }
        let inner = body.shrink(12.0);
        // The panel is its tab's: another tab shown in its place has state of its own.
        let salt = group.shown().map(|key| self.salt(key));
        let mut panel = view.new_child(crate::common::column_in(inner).id_salt(("panel", salt)));
        panel.set_clip_rect(body.intersect(view.clip_rect()));
        if let Some(key) = group.shown() {
            (self.panel)(&mut panel, key);
            return;
        }
        self.empty_body(view, group, body);
        if let Some(empty) = self.empty {
            // .ui-split-tabs__empty { place-items: center; color: muted; font-size: sm }
            let theme = Theme::of(view);
            let text = galley(
                view,
                empty.clone(),
                theme.font(theme.tokens.font_size_sm, Weight::Regular),
            );
            let at = Align2::CENTER_CENTER.anchor_size(body.center(), text.size());
            view.painter().galley(at.min, text, theme.muted());
        }
    }

    /// The menu entries that move a tab of `group`: Split right, Split down, and with several
    /// views Move to previous and next view (RC-SPLIT-TABS-2.3).
    fn menu_moves(
        &self,
        group: &SplitTabsGroup<T>,
    ) -> Vec<(&'static str, Option<SplitTabsDrop<T>>)> {
        let lone = group.tabs.len() < 2;
        let split = |orientation| {
            (!lone).then(|| SplitTabsDrop::Split {
                group: group.id.clone(),
                orientation,
                position: DropPosition::After,
            })
        };
        let mut entries = vec![
            (strings::SPLIT_RIGHT, split(Orientation::Horizontal)),
            (strings::SPLIT_DOWN, split(Orientation::Vertical)),
        ];
        if self.groups.len() > 1 {
            let at = self.groups.iter().position(|id| *id == group.id);
            let neighbour = |step: isize| {
                at.and_then(|at| at.checked_add_signed(step))
                    .and_then(|at| self.groups.get(at))
                    .map(|id| SplitTabsDrop::Group { group: id.clone() })
            };
            entries.push((strings::MOVE_TO_PREVIOUS_VIEW, neighbour(-1)));
            entries.push((strings::MOVE_TO_NEXT_VIEW, neighbour(1)));
        }
        entries
    }

    /// Where the dragged tab would land outside its own row, drawn over the views
    /// (RC-SPLIT-TABS-2.1, RC-SPLIT-TABS-2.2).
    fn drop_target(&self, ui: &Ui, layout: &SplitTabsNode<T>) -> Option<SplitTabsDrop<T>> {
        let (source, key, _) = self.dragging.as_ref()?;
        // Also where a finger lifted, in the frame that ends the pointer.
        let pointer = interact_pos(ui)?;
        let theme = Theme::of(ui);
        let layer = painter_over(ui, Order::Foreground, self.root.with("drop"));
        paint_ghost(ui, &layer, pointer, (self.tab_label)(key));
        let (drop, mark) = self.placed.iter().find_map(|view| {
            if let Some(strip) = view.strip
                && strip.contains(pointer)
            {
                // The dragged tab's own row reorders it itself.
                return (view.id != *source).then(|| strip_drop(view, strip, pointer));
            }
            view.body.contains(pointer).then(|| {
                let zone = zone_at(view.body, pointer);
                (body_drop(&view.id, zone), zone_rect(view.body, zone))
            })
        })?;
        let tab_move = SplitTabsMove {
            key: key.clone(),
            drop,
        };
        if !layout.can_move(&tab_move) {
            return None;
        }
        // .ui-split-tabs__drop-indicator { border: 2px solid accent; background: accent 14% }
        layer.rect(
            mark,
            rusty_theme::radius(theme.tokens.radius_sm),
            theme.accent().gamma_multiply(0.14),
            Stroke::new(2.0, theme.accent()),
            StrokeKind::Inside,
        );
        Some(tab_move.drop)
    }
}

fn nothing_focused(ui: &Ui) -> bool {
    ui.memory(|memory| memory.focused().is_none())
}

/// A drop on another view's row: beside the tab under the pointer, else at the row's end.
fn strip_drop<T: Clone>(view: &Placed<T>, strip: Rect, pointer: Pos2) -> (SplitTabsDrop<T>, Rect) {
    let hit = beside(view.tabs.iter().map(|(_, rect)| *rect), pointer.x)
        .and_then(|(index, position, bar)| Some((view.tabs.get(index)?, position, bar)));
    match hit {
        Some(((target, _), position, bar)) => (
            SplitTabsDrop::Tab {
                target: target.clone(),
                position,
            },
            bar,
        ),
        None => (
            SplitTabsDrop::Group {
                group: view.id.clone(),
            },
            strip,
        ),
    }
}

/// The zone of `body` under `pointer`: the nearest edge band, else the middle.
fn zone_at(body: Rect, pointer: Pos2) -> Zone {
    let width = body.width().max(1.0);
    let height = body.height().max(1.0);
    let edges = [
        (Zone::Left, (pointer.x - body.min.x) / width),
        (Zone::Right, (body.max.x - pointer.x) / width),
        (Zone::Top, (pointer.y - body.min.y) / height),
        (Zone::Bottom, (body.max.y - pointer.y) / height),
    ];
    let (zone, distance) =
        edges
            .into_iter()
            .fold((Zone::Center, f32::INFINITY), |nearest, edge| {
                if edge.1 < nearest.1 { edge } else { nearest }
            });
    if distance < EDGE_SHARE {
        zone
    } else {
        Zone::Center
    }
}

fn body_drop<T>(group: &str, zone: Zone) -> SplitTabsDrop<T> {
    let split = |orientation, position| SplitTabsDrop::Split {
        group: group.to_owned(),
        orientation,
        position,
    };
    match zone {
        Zone::Center => SplitTabsDrop::Group {
            group: group.to_owned(),
        },
        Zone::Left => split(Orientation::Horizontal, DropPosition::Before),
        Zone::Right => split(Orientation::Horizontal, DropPosition::After),
        Zone::Top => split(Orientation::Vertical, DropPosition::Before),
        Zone::Bottom => split(Orientation::Vertical, DropPosition::After),
    }
}

/// The half of `body` a new view would take, or all of it for the middle.
fn zone_rect(body: Rect, zone: Zone) -> Rect {
    let center = body.center();
    match zone {
        Zone::Center => body,
        Zone::Left => Rect::from_min_max(body.min, pos2(center.x, body.max.y)),
        Zone::Right => Rect::from_min_max(pos2(center.x, body.min.y), body.max),
        Zone::Top => Rect::from_min_max(body.min, pos2(body.max.x, center.y)),
        Zone::Bottom => Rect::from_min_max(pos2(body.min.x, center.y), body.max),
    }
}

/// The dragged tab's label beside the pointer, as a browser shows a dragged element.
fn paint_ghost(ui: &Ui, layer: &egui::Painter, pointer: Pos2, label: WidgetText) {
    let theme = Theme::of(ui);
    let text = galley(
        ui,
        label,
        theme.font(theme.tokens.font_size_sm, Weight::Medium),
    );
    // A chip 8 px by 4 px around the label, 12 px below and right of the pointer.
    let rect = Rect::from_min_size(pointer + vec2(12.0, 12.0), text.size() + vec2(16.0, 8.0));
    layer.rect(
        rect,
        rusty_theme::radius(theme.tokens.radius_sm),
        theme.raised(),
        Stroke::new(1.0, theme.border()),
        StrokeKind::Inside,
    );
    layer.galley(rect.min + vec2(8.0, 4.0), text, theme.text());
}
