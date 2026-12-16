//! `DockPanel` after ui-components' dock panel (specs/DOCK-PANEL.md).

use std::f32::consts::FRAC_PI_2;

use egui::{
    Align, Align2, Area, Context, CornerRadius, CursorIcon, EventFilter, Id, Key, Layout, Order,
    Rect, Role, ScrollArea, Sense, Stroke, Ui, UiBuilder, Vec2, WidgetInfo, epaint::TextShape,
    pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight, radius};

use crate::button::{Button, Variant};
use crate::common::{focus_visible, galley, paint_focus_inset};
use crate::dock_user_menu::{DockUserMenu, FOOT, Placement, RAIL_FOOT};
use crate::glyph::Glyph;
use crate::text::{Badge, BadgeVariant};

/// The frame edge a [`DockPanel`] sits against.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DockPosition {
    /// The start (left) edge.
    Start,
    /// The end (right) edge.
    #[default]
    End,
    /// The bottom edge.
    Bottom,
}

impl DockPosition {
    /// Every position.
    pub const ALL: [Self; 3] = [Self::Start, Self::End, Self::Bottom];

    /// The position's name, as labs print it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::End => "end",
            Self::Bottom => "bottom",
        }
    }

    /// The axis the panel's size runs along: 0 (width) beside a side edge, 1 (height) at the
    /// bottom.
    fn axis(self) -> usize {
        match self {
            Self::Start | Self::End => 0,
            Self::Bottom => 1,
        }
    }

    /// Which way a pointer moving toward the main content grows the panel.
    fn growth(self) -> f32 {
        match self {
            Self::Start => 1.0,
            Self::End | Self::Bottom => -1.0,
        }
    }

    /// The toggle's chevron: toward the edge to collapse, away from it to expand.
    fn chevron(self, expanded: bool) -> Glyph {
        match (self, expanded) {
            (Self::Start, true) | (Self::End, false) => Glyph::ChevronDoubleLeft,
            (Self::Start, false) | (Self::End, true) => Glyph::ChevronDoubleRight,
            (Self::Bottom, true) => Glyph::ChevronDown,
            (Self::Bottom, false) => Glyph::ChevronUp,
        }
    }
}

/// One pane of a [`DockPanel`]: its tab's icon, label and count.
#[must_use = "add it with `DockPanel::pane`"]
#[derive(Clone, Debug)]
pub struct DockPane {
    id: String,
    label: String,
    glyph: Option<Glyph>,
    count: u32,
    disabled: bool,
}

impl DockPane {
    /// A pane `id` whose tab and launcher read `label`.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            glyph: None,
            count: 0,
            disabled: false,
        }
    }

    /// The icon on its tab and launcher.
    pub fn glyph(mut self, glyph: Glyph) -> Self {
        self.glyph = Some(glyph);
        self
    }

    /// A count on its tab (capped at `9+`) and, above zero, on its launcher.
    pub fn count(mut self, count: u32) -> Self {
        self.count = count;
        self
    }

    /// Refuses its tab and launcher.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The pane's id.
    pub fn id(&self) -> &str {
        &self.id
    }

    fn count_text(&self) -> Option<String> {
        match self.count {
            0 => None,
            1..=9 => Some(self.count.to_string()),
            _ => Some("9+".to_owned()),
        }
    }
}

/// The selection, expansion and size a [`DockPanel`] keeps: what it restores and what a host may
/// save.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub struct DockState {
    /// The selected pane's id.
    pub selected: Option<String>,
    /// Whether the docked panel shows its selected pane.
    pub expanded: bool,
    /// The docked panel's size along its axis, in pixels.
    pub size: f32,
    /// Whether the drawer is open (in a frame narrower than `overlay_below`).
    pub drawer_open: bool,
}

/// What a [`DockPanel`] did this frame.
#[derive(Clone, Debug)]
pub struct DockResponse {
    /// The state after this frame.
    pub state: DockState,
    /// A tab, launcher or command selected another pane.
    pub selection_changed: bool,
    /// The panel expanded or collapsed.
    pub expanded_changed: bool,
    /// A drag or key step changed the size this frame.
    pub size_changed: bool,
    /// A drag or key step on the separator ended: the moment to save the size.
    pub size_changed_end: bool,
    /// Whether the frame is narrow enough for the drawer.
    pub overlay: bool,
    /// Whether the frame is small enough to keep the panel collapsed.
    pub collapse_forced: bool,
    /// The panel's rect, rail or body.
    pub rect: Rect,
    /// The rest of the frame, for the main content.
    pub main_rect: Rect,
}

impl DockResponse {
    /// Lays out the main content in the rest of the frame, beside the panel.
    pub fn main<R>(&self, ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> R {
        let mut child = ui.new_child(
            UiBuilder::new()
                .id_salt("dock-main")
                .max_rect(self.main_rect)
                .layout(Layout::top_down(Align::Min)),
        );
        child.set_clip_rect(self.main_rect.intersect(ui.clip_rect()));
        content(&mut child)
    }
}

/// A command a host queues with [`DockPanel::open_pane`] and its siblings.
#[derive(Clone, Debug, PartialEq)]
enum Command {
    OpenPane(String),
    SelectPane(String),
    Open,
    Close,
    Toggle,
}

/// The rail's thickness when collapsed (`.ui-dock-panel:not([data-expanded])`).
const RAIL: f32 = 40.0;
/// The separator's thickness, straddling the inner edge.
const HANDLE: f32 = 6.0;
/// The tab strip's height (medium `Tabs`).
const STRIP: f32 = 36.0;

/// A panel against an edge of an application frame, beside its main content: tabs over the
/// selected pane while expanded, a rail of launchers while collapsed, a separator that resizes
/// it, and a drawer below a frame width (RC-DOCK-PANEL).
///
/// [`Self::show`] takes the whole available space: the panel at its edge and the rest for the
/// main content, which [`DockResponse::main`] lays out.
#[must_use = "call `show` to add the panel"]
pub struct DockPanel<'a> {
    id: Id,
    label: String,
    position: DockPosition,
    panes: Vec<DockPane>,
    default_size: f32,
    min_size: f32,
    max_size: f32,
    min_main_size: f32,
    collapse_below: f32,
    overlay_below: f32,
    default_expanded: bool,
    resizable_while_collapsed: bool,
    persist: bool,
    user_menu: Option<DockUserMenu<'a>>,
}

impl<'a> DockPanel<'a> {
    /// A panel named `label` against the end edge; `id_salt` names its kept state, globally.
    pub fn new(id_salt: impl std::hash::Hash + std::fmt::Debug, label: impl Into<String>) -> Self {
        Self {
            id: Self::id_of(id_salt),
            label: label.into(),
            position: DockPosition::End,
            panes: Vec::new(),
            default_size: 320.0,
            min_size: 200.0,
            max_size: 640.0,
            min_main_size: 0.0,
            collapse_below: 0.0,
            overlay_below: 0.0,
            default_expanded: true,
            resizable_while_collapsed: true,
            persist: false,
            user_menu: None,
        }
    }

    /// The id of the panel shown with `id_salt`, for the commands and [`Self::state`].
    pub fn id_of(id_salt: impl std::hash::Hash + std::fmt::Debug) -> Id {
        Id::unique(("rusty-dock-panel", id_salt))
    }

    /// The frame edge it sits against (`End` by default).
    pub fn position(mut self, position: DockPosition) -> Self {
        self.position = position;
        self
    }

    /// Adds a pane after the others.
    pub fn pane(mut self, pane: DockPane) -> Self {
        self.panes.push(pane);
        self
    }

    /// The size at first (320 by default).
    pub fn default_size(mut self, size: f32) -> Self {
        self.default_size = size;
        self
    }

    /// The smallest and largest size (200 and 640 by default).
    pub fn size_range(mut self, range: std::ops::RangeInclusive<f32>) -> Self {
        self.min_size = *range.start();
        self.max_size = *range.end();
        self
    }

    /// The room the panel leaves the main content beside it, never below the smallest size.
    pub fn min_main_size(mut self, size: f32) -> Self {
        self.min_main_size = size;
        self
    }

    /// Keeps the panel collapsed while the frame is smaller than this along its axis.
    pub fn collapse_below(mut self, size: f32) -> Self {
        self.collapse_below = size;
        self
    }

    /// Shows the selected pane in a drawer while the frame is narrower than this.
    pub fn overlay_below(mut self, width: f32) -> Self {
        self.overlay_below = width;
        self
    }

    /// Whether it starts expanded (true by default).
    pub fn default_expanded(mut self, expanded: bool) -> Self {
        self.default_expanded = expanded;
        self
    }

    /// Whether a drag on the collapsed separator expands it (true by default).
    pub fn resizable_while_collapsed(mut self, resizable: bool) -> Self {
        self.resizable_while_collapsed = resizable;
        self
    }

    /// The signed-in person's menu at the panel's foot, in both states (RC-DOCK-PANEL-5).
    pub fn user_menu(mut self, menu: DockUserMenu<'a>) -> Self {
        self.user_menu = Some(menu);
        self
    }

    /// Keeps the state across runs in egui's persisted memory (needs the `persistence` feature).
    pub fn persist(mut self, persist: bool) -> Self {
        self.persist = persist;
        self
    }

    /// The state the panel `id` keeps, if it has been shown.
    pub fn state(ctx: &Context, id: Id) -> Option<DockState> {
        ctx.data_mut(|data| load(data, id))
    }

    /// Selects and reveals `pane` the next time the panel `id` shows.
    pub fn open_pane(ctx: &Context, id: Id, pane: &str) {
        queue(ctx, id, Command::OpenPane(pane.to_owned()));
    }

    /// Selects `pane` without opening or closing the panel `id`.
    pub fn select_pane(ctx: &Context, id: Id, pane: &str) {
        queue(ctx, id, Command::SelectPane(pane.to_owned()));
    }

    /// Opens the panel `id` on its selected pane.
    pub fn open(ctx: &Context, id: Id) {
        queue(ctx, id, Command::Open);
    }

    /// Collapses the panel `id`, or closes its drawer.
    pub fn close(ctx: &Context, id: Id) {
        queue(ctx, id, Command::Close);
    }

    /// Opens or closes the panel `id`.
    pub fn toggle(ctx: &Context, id: Id) {
        queue(ctx, id, Command::Toggle);
    }

    /// Adds the panel at its edge of the available space, calling `content` for the selected
    /// pane; lay the main content out with [`DockResponse::main`].
    pub fn show(mut self, ui: &mut Ui, mut content: impl FnMut(DockPaneUi<'_>)) -> DockResponse {
        let theme = Theme::of(ui);
        let axis = self.position.axis();
        let frame = ui.available_rect_before_wrap();
        let parent_length = frame.size()[axis];
        let overlay = self.overlay_below > 0.0 && frame.width() < self.overlay_below;
        let collapse_forced =
            !overlay && self.collapse_below > 0.0 && parent_length < self.collapse_below;
        let max = self
            .max_size
            .min(parent_length - self.min_main_size)
            .max(self.min_size);
        let mut state = ui
            .data_mut(|data| load(data, self.id))
            .unwrap_or(DockState {
                selected: None,
                expanded: self.default_expanded,
                size: self.default_size,
                drawer_open: false,
            });
        let before = state.clone();
        self.fix_selection(&mut state);
        for command in ui
            .data_mut(|data| data.remove_temp::<Vec<Command>>(self.id.with("commands")))
            .unwrap_or_default()
        {
            self.apply(&mut state, &command, overlay, collapse_forced);
        }
        if !overlay {
            state.drawer_open = false;
        }
        let mut events = Events::default();
        let docked_expanded = state.expanded && !overlay && !collapse_forced;
        let thickness = if docked_expanded {
            state.size.clamp(self.min_size, max)
        } else {
            RAIL
        };
        let rect = edge_rect(frame, self.position, thickness);
        // The panel's surface, and a line along its inner edge where no separator draws one.
        ui.painter()
            .rect_filled(rect, CornerRadius::ZERO, theme.surface());
        let user_menu = self.user_menu.take();
        let (inner, foot) = match &user_menu {
            Some(_) => split_foot(rect, self.position, docked_expanded),
            None => (rect, None),
        };
        let mut panel_ui = ui.new_child(
            UiBuilder::new()
                .id_salt(self.id)
                .max_rect(inner)
                .layout(Layout::top_down(Align::Min)),
        );
        panel_ui.set_clip_rect(inner.intersect(ui.clip_rect()));
        if docked_expanded {
            self.expanded_ui(&mut panel_ui, &mut state, &mut events, &mut content);
        } else {
            self.rail_ui(
                &mut panel_ui,
                &mut state,
                &mut events,
                overlay,
                collapse_forced,
            );
        }
        if let (Some(menu), Some((foot, root))) = (user_menu, foot) {
            // `.ui-dock-panel__user`: a border between the expanded panel's content and its
            // foot; the collapsed rail keeps the space above the avatar without a line
            // (`[data-compact] { border-block-start: 0 }`).
            if docked_expanded {
                let line = Stroke::new(1.0, theme.border());
                ui.painter().hline(foot.x_range(), foot.min.y + 0.5, line);
            }
            let mut foot_ui =
                ui.new_child(UiBuilder::new().id_salt((self.id, "user")).max_rect(foot));
            let placement = Placement {
                compact: !docked_expanded,
                can_expand: !overlay && !collapse_forced,
            };
            if menu.show(&mut foot_ui, self.id, root, placement) {
                state.expanded = true;
            }
        }
        let handle = !overlay && !collapse_forced;
        if handle {
            self.handle_ui(ui, rect, &mut state, &mut events, max);
        } else {
            let edge = inner_edge(rect, self.position);
            let line = Stroke::new(1.0, theme.border());
            if axis == 0 {
                ui.painter().vline(edge, rect.y_range(), line);
            } else {
                ui.painter().hline(rect.x_range(), edge, line);
            }
        }
        // The panel takes the whole frame; the main content goes in the rest, through
        // `DockResponse::main`.
        ui.allocate_rect(frame, Sense::hover());
        let main_rect = match self.position {
            DockPosition::Start => Rect::from_min_max(pos2(rect.max.x, frame.min.y), frame.max),
            DockPosition::End => Rect::from_min_max(frame.min, pos2(rect.min.x, frame.max.y)),
            DockPosition::Bottom => Rect::from_min_max(frame.min, pos2(frame.max.x, rect.min.y)),
        };
        if overlay && state.drawer_open {
            self.drawer_ui(ui.ctx(), frame, &mut state, &mut content);
        }
        let ctx = ui.ctx().clone();
        ctx.data_mut(|data| store(data, self.id, state.clone(), self.persist));
        let _ = panel_ui;
        DockResponse {
            selection_changed: state.selected != before.selected,
            expanded_changed: state.expanded != before.expanded
                || state.drawer_open != before.drawer_open,
            size_changed: events.size_changed,
            size_changed_end: events.size_changed_end,
            state,
            overlay,
            collapse_forced,
            rect,
            main_rect,
        }
    }

    fn enabled(&self, id: &str) -> bool {
        self.panes
            .iter()
            .any(|pane| pane.id == id && !pane.disabled)
    }

    /// Keeps the selection on an enabled pane: the kept one, else the first enabled one.
    fn fix_selection(&self, state: &mut DockState) {
        if state.selected.as_deref().is_some_and(|id| self.enabled(id)) {
            return;
        }
        state.selected = self
            .panes
            .iter()
            .find(|pane| !pane.disabled)
            .map(|pane| pane.id.clone());
    }

    fn apply(&self, state: &mut DockState, command: &Command, overlay: bool, forced: bool) {
        if state.selected.is_none() || forced {
            return;
        }
        let reveal = |state: &mut DockState, open: bool| {
            if overlay {
                state.drawer_open = open;
            } else {
                state.expanded = open;
            }
        };
        match command {
            Command::OpenPane(id) if self.enabled(id) => {
                state.selected = Some(id.clone());
                reveal(state, true);
            }
            Command::SelectPane(id) if self.enabled(id) => state.selected = Some(id.clone()),
            Command::Open => reveal(state, true),
            Command::Close => reveal(state, false),
            Command::Toggle => {
                let open = if overlay {
                    state.drawer_open
                } else {
                    state.expanded
                };
                reveal(state, !open);
            }
            Command::OpenPane(_) | Command::SelectPane(_) => {}
        }
    }

    /// The expanded panel: the tab strip and the toggle over the selected pane.
    fn expanded_ui(
        &self,
        ui: &mut Ui,
        state: &mut DockState,
        events: &mut Events,
        content: &mut impl FnMut(DockPaneUi<'_>),
    ) {
        let theme = Theme::of(ui);
        let rect = ui.max_rect();
        let header = Rect::from_min_size(rect.min, vec2(rect.width(), STRIP));
        ui.painter().hline(
            header.x_range(),
            header.max.y - 0.5,
            Stroke::new(1.0, theme.border()),
        );
        // The toggle sits after the strip, outside it, so the strip scrolls without it.
        let toggle_size = 28.0;
        let toggle_rect = Rect::from_center_size(
            pos2(header.max.x - 4.0 - toggle_size / 2.0, header.center().y),
            Vec2::splat(toggle_size),
        );
        let strip = Rect::from_min_max(header.min, pos2(toggle_rect.min.x - 4.0, header.max.y));
        let mut strip_ui = ui.new_child(
            UiBuilder::new()
                .id_salt("strip")
                .max_rect(strip)
                .layout(Layout::left_to_right(Align::Center)),
        );
        strip_ui.set_clip_rect(strip.intersect(ui.clip_rect()));
        // The vertical wheel scrolls the strip sideways too (UIC-TABS-2.4).
        strip_ui.style_mut().always_scroll_the_only_direction = true;
        let scrolled = ScrollArea::horizontal()
            .id_salt("tabs")
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(&mut strip_ui, |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                self.tabs(ui, state);
            });
        // While the pointer is over a strip that scrolls, the wheel stays with it, even at its ends.
        crate::common::hold_strip_wheel(ui, &scrolled, 0);
        let mut toggle_ui = ui.new_child(UiBuilder::new().id_salt("toggle").max_rect(toggle_rect));
        let toggle = toggle_ui.add(
            Button::icon(
                self.position.chevron(true),
                format!("Collapse {}", self.label),
            )
            .variant(Variant::Ghost)
            .size(Size::Sm),
        );
        if toggle.clicked() {
            state.expanded = false;
        }
        let body = Rect::from_min_max(pos2(rect.min.x, header.max.y), rect.max);
        let Some(selected) = state.selected.clone() else {
            return;
        };
        let mut body_ui = ui.new_child(
            UiBuilder::new()
                .id_salt(("pane", &selected))
                .max_rect(body)
                .layout(Layout::top_down(Align::Min)),
        );
        let _ = events;
        let pane = DockPaneUi {
            ui: &mut body_ui,
            id: selected,
            remaining: body,
            drawer: false,
        };
        content(pane);
    }

    /// The expanded strip's tabs: icon, label and count; arrows move and select.
    fn tabs(&self, ui: &mut Ui, state: &mut DockState) {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let font_size = tokens.font_size_md;
        let enabled: Vec<usize> = (0..self.panes.len())
            .filter(|&i| !self.panes[i].disabled)
            .collect();
        let mut pick = None;
        let mut focus = None;
        for (index, pane) in self.panes.iter().enumerate() {
            let selected = state.selected.as_deref() == Some(pane.id.as_str());
            // Each tab reserves its strong width, so selecting one never moves the others.
            let label = galley(
                ui,
                pane.label.as_str(),
                theme.font(font_size, Weight::Strong),
            );
            let count = pane
                .count_text()
                .map(|text| Badge::new(text).size(Size::Sm));
            let icon = 16.0;
            let gap = 6.0;
            let mut width = 12.0 * 2.0 + label.size().x;
            if pane.glyph.is_some() {
                width += icon + gap;
            }
            if let Some(count) = &count {
                width += gap + count.desired_size(ui).x;
            }
            let id = ui.scope_id().with(("tab", &pane.id));
            let (rect, response) = ui.allocate_exact_size(
                vec2(width, STRIP),
                if pane.disabled {
                    Sense::hover()
                } else {
                    Sense::click()
                },
            );
            let response = response.with_new_rect(rect);
            let response = ui.interact(rect, id, response.sense);
            crate::common::access::widget_info(&response, &|| {
                WidgetInfo::selected(Role::Tab, !pane.disabled, selected, &pane.label)
            });
            if response.clicked() {
                pick = Some(index);
            }
            if response.has_focus()
                && let Some(position) = enabled.iter().position(|&i| i == index)
            {
                ui.memory_mut(|memory| {
                    memory.set_focus_lock_filter(
                        id,
                        EventFilter {
                            horizontal_arrows: true,
                            ..EventFilter::default()
                        },
                    );
                });
                let target = ui.input(|input| {
                    if input.key_pressed(Key::ArrowRight) {
                        enabled.get(position + 1).copied()
                    } else if input.key_pressed(Key::ArrowLeft) {
                        position
                            .checked_sub(1)
                            .and_then(|p| enabled.get(p).copied())
                    } else if input.key_pressed(Key::Home) {
                        enabled.first().copied()
                    } else if input.key_pressed(Key::End) {
                        enabled.last().copied()
                    } else {
                        None
                    }
                });
                if let Some(target) = target {
                    pick = Some(target);
                    focus = Some(ui.scope_id().with(("tab", &self.panes[target].id)));
                }
            }
            // Reveal the selected tab when the selection changes, and on the first pass
            // (RC-DOCK-PANEL-1.2).
            let revealed = ui.scope_id().with("revealed");
            if selected
                && ui.data(|data| data.get_temp::<String>(revealed)).as_ref() != Some(&pane.id)
            {
                ui.scroll_to_rect(rect, Some(Align::Center));
                ui.data_mut(|data| data.insert_temp(revealed, pane.id.clone()));
            }
            if !ui.is_rect_visible(rect) {
                continue;
            }
            let hovered = response.hovered() && !pane.disabled;
            let painter = ui.painter();
            if hovered {
                painter.rect_filled(rect, CornerRadius::ZERO, theme.hover());
            }
            let color = if selected || hovered {
                theme.text()
            } else {
                theme.muted()
            };
            let color = if pane.disabled {
                theme.disabled(color)
            } else {
                color
            };
            let mut x = rect.min.x + 12.0;
            if let Some(glyph) = pane.glyph {
                glyph.paint(
                    painter,
                    Rect::from_min_size(pos2(x, rect.center().y - icon / 2.0), Vec2::splat(icon)),
                    color,
                );
                x += icon + gap;
            }
            let text = if selected {
                label
            } else {
                galley(
                    ui,
                    pane.label.as_str(),
                    theme.font(font_size, Weight::Regular),
                )
            };
            let text_width = text.size().x;
            painter.galley(
                Align2::LEFT_CENTER
                    .anchor_size(pos2(x, rect.center().y), text.size())
                    .min,
                text,
                color,
            );
            x += text_width + gap;
            if let Some(count) = count {
                let size = count.desired_size(ui);
                count.paint(
                    ui,
                    Rect::from_min_size(pos2(x, rect.center().y - size.y / 2.0), size),
                );
            }
            if selected {
                let bar = Rect::from_min_max(pos2(rect.min.x, rect.max.y - 2.0), rect.max);
                ui.painter()
                    .rect_filled(bar, CornerRadius::ZERO, theme.accent());
            }
            if focus_visible(&response) {
                paint_focus_inset(ui.painter(), rect, CornerRadius::ZERO, &theme);
            }
        }
        if let Some(index) = pick {
            state.selected = Some(self.panes[index].id.clone());
        }
        if let Some(focus) = focus {
            ui.memory_mut(|memory| memory.request_focus(focus));
        }
    }

    /// The collapsed panel, or the rail of a panel in a narrow frame: the toggle, then the
    /// launchers.
    fn rail_ui(
        &self,
        ui: &mut Ui,
        state: &mut DockState,
        events: &mut Events,
        overlay: bool,
        forced: bool,
    ) {
        let rect = ui.max_rect();
        let vertical = self.position.axis() == 0;
        let has_enabled = self.panes.iter().any(|pane| !pane.disabled);
        let toggle_size = 28.0;
        let toggle_rect = if vertical {
            Rect::from_center_size(
                pos2(rect.center().x, rect.min.y + 4.0 + toggle_size / 2.0),
                Vec2::splat(toggle_size),
            )
        } else {
            Rect::from_center_size(
                pos2(rect.min.x + 4.0 + toggle_size / 2.0, rect.center().y),
                Vec2::splat(toggle_size),
            )
        };
        if !overlay {
            let mut toggle_ui =
                ui.new_child(UiBuilder::new().id_salt("toggle").max_rect(toggle_rect));
            toggle_ui.add_enabled_ui(has_enabled && !forced, |ui| {
                let toggle = ui.add(
                    Button::icon(
                        self.position.chevron(false),
                        format!("Expand {}", self.label),
                    )
                    .variant(Variant::Ghost)
                    .size(Size::Sm),
                );
                if toggle.clicked() {
                    state.expanded = true;
                }
            });
        }
        let start = if overlay {
            if vertical {
                rect.min.y + 4.0
            } else {
                rect.min.x + 4.0
            }
        } else if vertical {
            toggle_rect.max.y + 4.0
        } else {
            toggle_rect.max.x + 4.0
        };
        let strip = if vertical {
            Rect::from_min_max(pos2(rect.min.x, start), pos2(rect.max.x, rect.max.y - 4.0))
        } else {
            Rect::from_min_max(pos2(start, rect.min.y), pos2(rect.max.x - 4.0, rect.max.y))
        };
        let mut strip_ui = ui.new_child(
            UiBuilder::new()
                .id_salt("launchers")
                .max_rect(strip)
                .layout(if vertical {
                    Layout::top_down(Align::Center)
                } else {
                    Layout::left_to_right(Align::Center)
                }),
        );
        strip_ui.set_clip_rect(strip.intersect(ui.clip_rect()));
        crate::common::access::widget_info(&strip_ui.response(), &|| {
            WidgetInfo::labeled(Role::Toolbar, true, format!("{} panes", self.label))
        });
        let scroll = if vertical {
            ScrollArea::vertical()
        } else {
            ScrollArea::horizontal()
        };
        // A bottom rail takes the vertical wheel sideways, as a scroll strip (UIC-DOCK-PANEL).
        strip_ui.style_mut().always_scroll_the_only_direction = !vertical;
        let scrolled = scroll
            .id_salt("launchers")
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(&mut strip_ui, |ui| {
                if vertical {
                    ui.spacing_mut().item_spacing.y = 2.0;
                } else {
                    ui.spacing_mut().item_spacing.x = 2.0;
                }
                self.launchers(ui, state, events, overlay, forced, vertical);
            });
        if !vertical {
            crate::common::hold_strip_wheel(ui, &scrolled, 0);
        }
    }

    /// The launchers: icon, label and count; arrows move focus without activating; a press
    /// selects the pane and expands the panel, or opens the drawer.
    fn launchers(
        &self,
        ui: &mut Ui,
        state: &mut DockState,
        events: &mut Events,
        overlay: bool,
        forced: bool,
        vertical: bool,
    ) {
        let theme = Theme::of(ui);
        let font = theme.font(theme.tokens.font_size_sm, Weight::Regular);
        let enabled: Vec<usize> = (0..self.panes.len())
            .filter(|&i| !self.panes[i].disabled && !forced)
            .collect();
        let mut focus = None;
        let _ = events;
        for (index, pane) in self.panes.iter().enumerate() {
            let usable = !pane.disabled && !forced;
            let label = galley(ui, pane.label.as_str(), font.clone());
            let count = (pane.count > 0).then(|| {
                Badge::new(pane.count.to_string())
                    .variant(BadgeVariant::Solid)
                    .size(Size::Sm)
            });
            let icon = 16.0;
            let gap = 6.0;
            let mut length = 16.0 + label.size().x;
            if pane.glyph.is_some() {
                length += icon + gap;
            }
            let count_size = count.as_ref().map(|count| count.desired_size(ui));
            if let Some(size) = count_size {
                length += gap + size.x;
            }
            let size = if vertical {
                vec2(32.0, length)
            } else {
                vec2(length, 32.0)
            };
            let id = ui.scope_id().with(("launcher", &pane.id));
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            let response = ui.interact(
                rect,
                id,
                if usable {
                    Sense::click()
                } else {
                    Sense::hover()
                },
            );
            let selected = state.selected.as_deref() == Some(pane.id.as_str());
            crate::common::access::widget_info(&response, &|| {
                WidgetInfo::selected(Role::Button, usable, selected, &pane.label)
            });
            if response.clicked() {
                state.selected = Some(pane.id.clone());
                if overlay {
                    state.drawer_open = true;
                } else {
                    state.expanded = true;
                }
            }
            if response.has_focus()
                && let Some(position) = enabled.iter().position(|&i| i == index)
            {
                ui.memory_mut(|memory| {
                    memory.set_focus_lock_filter(
                        id,
                        EventFilter {
                            horizontal_arrows: !vertical,
                            vertical_arrows: vertical,
                            ..EventFilter::default()
                        },
                    );
                });
                let (back, forward) = if vertical {
                    (Key::ArrowUp, Key::ArrowDown)
                } else {
                    (Key::ArrowLeft, Key::ArrowRight)
                };
                let target = ui.input(|input| {
                    if input.key_pressed(forward) {
                        enabled.get(position + 1).copied()
                    } else if input.key_pressed(back) {
                        position
                            .checked_sub(1)
                            .and_then(|p| enabled.get(p).copied())
                    } else if input.key_pressed(Key::Home) {
                        enabled.first().copied()
                    } else if input.key_pressed(Key::End) {
                        enabled.last().copied()
                    } else {
                        None
                    }
                });
                if let Some(target) = target {
                    focus = Some(ui.scope_id().with(("launcher", &self.panes[target].id)));
                }
            }
            if !ui.is_rect_visible(rect) {
                continue;
            }
            let hovered = response.hovered() && usable;
            let painter = ui.painter();
            let corner = radius(theme.tokens.radius_sm);
            if hovered {
                painter.rect_filled(rect, corner, theme.hover());
            }
            let color = if hovered { theme.text() } else { theme.muted() };
            let color = if usable { color } else { theme.disabled(color) };
            // Beside a side edge the launcher reads bottom to top: icon at the bottom, then the
            // label turned a quarter, then the count, which stay upright.
            let mut along = 8.0;
            let place = |along: f32, extent: Vec2| -> Rect {
                if vertical {
                    Rect::from_center_size(
                        pos2(rect.center().x, rect.max.y - along - extent.y / 2.0),
                        extent,
                    )
                } else {
                    Rect::from_center_size(
                        pos2(rect.min.x + along + extent.x / 2.0, rect.center().y),
                        extent,
                    )
                }
            };
            if let Some(glyph) = pane.glyph {
                glyph.paint(painter, place(along, Vec2::splat(icon)), color);
                along += icon + gap;
            }
            let text_size = label.size();
            if vertical {
                let turned = vec2(text_size.y, text_size.x);
                let area = place(along, turned);
                // Turned a quarter counter-clockwise about its top-left corner, the text's
                // top-left lands at the area's bottom-left.
                let shape = TextShape::new(pos2(area.min.x, area.max.y), label, color)
                    .with_angle(-FRAC_PI_2);
                painter.add(shape);
                along += turned.y + gap;
            } else {
                let area = place(along, text_size);
                painter.galley(area.min, label, color);
                along += text_size.x + gap;
            }
            if let (Some(count), Some(size)) = (count, count_size) {
                let extent = if vertical { vec2(size.x, size.y) } else { size };
                let area = place(
                    along,
                    if vertical {
                        vec2(size.x, size.y)
                    } else {
                        extent
                    },
                );
                let area = if vertical {
                    // An upright badge wider than the rail is centred on it.
                    Rect::from_center_size(area.center(), size)
                } else {
                    area
                };
                count.paint(ui, area);
            }
            if selected && !overlay {
                // `data-selected`: the selected pane's launcher keeps its text color.
                let _ = selected;
            }
            if focus_visible(&response) {
                paint_focus_inset(ui.painter(), rect, corner, &theme);
            }
        }
        if let Some(focus) = focus {
            ui.memory_mut(|memory| memory.request_focus(focus));
        }
    }

    /// The separator on the inner edge: drags and key steps resize, and a drag on the collapsed
    /// separator expands the panel in the same gesture (RC-DOCK-PANEL-3).
    fn handle_ui(
        &self,
        ui: &mut Ui,
        rect: Rect,
        state: &mut DockState,
        events: &mut Events,
        max: f32,
    ) {
        let theme = Theme::of(ui);
        let axis = self.position.axis();
        let edge = inner_edge(rect, self.position);
        let handle = if axis == 0 {
            Rect::from_x_y_ranges(edge - HANDLE / 2.0..=edge + HANDLE / 2.0, rect.y_range())
        } else {
            Rect::from_x_y_ranges(rect.x_range(), edge - HANDLE / 2.0..=edge + HANDLE / 2.0)
        };
        let id = self.id.with("handle");
        let collapsed = !state.expanded;
        let draggable = !collapsed || self.resizable_while_collapsed;
        let response = ui.interact(
            handle,
            id,
            if draggable {
                Sense::click_and_drag()
            } else {
                Sense::hover()
            },
        );
        let start_id = id.with("start");
        if response.drag_started() {
            ui.data_mut(|data| data.insert_temp(start_id, (state.size, collapsed)));
        }
        if response.dragged() {
            let (start, was_collapsed): (f32, bool) = ui
                .data(|data| data.get_temp(start_id))
                .unwrap_or((state.size, collapsed));
            let travel = ui.input(|input| {
                input
                    .pointer
                    .press_origin()
                    .zip(input.pointer.latest_pos())
                    .map_or(0.0, |(origin, now)| (now - origin)[axis])
            });
            if travel.abs() > 0.0 {
                if was_collapsed {
                    state.expanded = true;
                }
                let next = (start + self.position.growth() * travel).clamp(self.min_size, max);
                if (next - state.size).abs() > f32::EPSILON {
                    state.size = next;
                    events.size_changed = true;
                }
            }
        }
        if response.drag_stopped() {
            events.size_changed_end = true;
        }
        // Expanded, the separator is in the tab order; arrows step 10 px, Shift+arrows 2.
        if response.has_focus() && !collapsed {
            ui.memory_mut(|memory| {
                memory.set_focus_lock_filter(
                    id,
                    EventFilter {
                        horizontal_arrows: axis == 0,
                        vertical_arrows: axis == 1,
                        ..EventFilter::default()
                    },
                );
            });
            let growth = self.position.growth();
            let next = ui.input(|input| {
                let step = if input.modifiers.shift { 2.0 } else { 10.0 };
                let (back, forward) = if axis == 0 {
                    (Key::ArrowLeft, Key::ArrowRight)
                } else {
                    (Key::ArrowUp, Key::ArrowDown)
                };
                if input.key_pressed(forward) {
                    Some(state.size + growth * step)
                } else if input.key_pressed(back) {
                    Some(state.size - growth * step)
                } else if input.key_pressed(Key::Home) {
                    Some(self.min_size)
                } else if input.key_pressed(Key::End) {
                    Some(max)
                } else {
                    None
                }
            });
            if let Some(next) = next {
                state.size = next.clamp(self.min_size, max);
                events.size_changed = true;
                events.size_changed_end = true;
            }
        } else if response.has_focus() {
            ui.memory_mut(|memory| memory.surrender_focus(id));
        }
        let value = f64::from(state.size);
        let label = format!("Resize {}", self.label);
        crate::common::access::widget_info(&response, &|| {
            let mut info = WidgetInfo::labeled(Role::Splitter, true, &label);
            info.value = Some(value);
            info
        });
        // An opaque fill distinct from the surfaces beside it, a line along each long edge and a
        // grip that turns accent while hovered, focused or dragged.
        let fill = Theme::mix(theme.surface(), theme.text(), 0.06);
        let painter = ui.painter();
        painter.rect_filled(handle, CornerRadius::ZERO, fill);
        let line = Stroke::new(1.0, theme.border());
        if axis == 0 {
            painter.vline(handle.min.x + 0.5, handle.y_range(), line);
            painter.vline(handle.max.x - 0.5, handle.y_range(), line);
        } else {
            painter.hline(handle.x_range(), handle.min.y + 0.5, line);
            painter.hline(handle.x_range(), handle.max.y - 0.5, line);
        }
        let active = response.hovered() || response.has_focus() || response.dragged();
        let grip = if axis == 0 {
            vec2(2.0, 40.0)
        } else {
            vec2(40.0, 2.0)
        };
        painter.rect_filled(
            Rect::from_center_size(handle.center(), grip),
            radius(theme.tokens.radius_xs),
            if active && draggable {
                theme.accent()
            } else {
                theme.border_strong()
            },
        );
        if focus_visible(&response) {
            paint_focus_inset(painter, handle, CornerRadius::ZERO, &theme);
        }
        if draggable && (response.hovered() || response.dragged()) {
            ui.ctx().set_cursor_icon(if axis == 0 {
                CursorIcon::ResizeColumn
            } else {
                CursorIcon::ResizeRow
            });
        }
    }

    /// The drawer over a narrow frame: the selected pane under its title and a close button,
    /// over a scrim; Escape or a press on the scrim closes it (RC-DOCK-PANEL-4).
    fn drawer_ui(
        &self,
        ctx: &Context,
        frame: Rect,
        state: &mut DockState,
        content: &mut impl FnMut(DockPaneUi<'_>),
    ) {
        let Some(selected) = state.selected.clone() else {
            return;
        };
        let Some(pane) = self.panes.iter().find(|pane| pane.id == selected) else {
            return;
        };
        let theme = Theme::of_ctx(ctx);
        let size = state.size.clamp(self.min_size, self.max_size);
        let drawer = match self.position {
            DockPosition::Start => Rect::from_min_size(
                frame.min,
                vec2(size.min(frame.width() * 0.9), frame.height()),
            ),
            DockPosition::End => {
                let width = size.min(frame.width() * 0.9);
                Rect::from_min_size(
                    pos2(frame.max.x - width, frame.min.y),
                    vec2(width, frame.height()),
                )
            }
            DockPosition::Bottom => {
                let height = size.min(frame.height() * 0.9);
                Rect::from_min_size(
                    pos2(frame.min.x, frame.max.y - height),
                    vec2(frame.width(), height),
                )
            }
        };
        let mut close = ctx.input(|input| input.key_pressed(Key::Escape));
        Area::new(self.id.with("drawer"))
            .order(Order::Foreground)
            .fixed_pos(frame.min)
            .show(ctx, |ui| {
                ui.set_clip_rect(frame);
                let scrim = ui.interact(frame, self.id.with("scrim"), Sense::click());
                ui.painter().rect_filled(
                    frame,
                    CornerRadius::ZERO,
                    theme.tokens.scrim_weak.color(),
                );
                if scrim.clicked()
                    && scrim
                        .interact_pointer_pos()
                        .is_some_and(|pos| !drawer.contains(pos))
                {
                    close = true;
                }
                ui.painter()
                    .add(rusty_theme::shadow(&theme).as_shape(drawer, CornerRadius::ZERO));
                ui.painter()
                    .rect_filled(drawer, CornerRadius::ZERO, theme.raised());
                let block = ui.interact(drawer, self.id.with("drawer-surface"), Sense::click());
                let _ = block;
                let mut drawer_ui = ui.new_child(
                    UiBuilder::new()
                        .id_salt(("drawer", &selected))
                        .max_rect(drawer.shrink(16.0))
                        .layout(Layout::top_down(Align::Min)),
                );
                let title_rect = Rect::from_min_size(
                    drawer_ui.cursor().min,
                    vec2(drawer_ui.available_width(), 28.0),
                );
                drawer_ui.scope_builder(
                    UiBuilder::new()
                        .max_rect(title_rect)
                        .layout(Layout::left_to_right(Align::Center)),
                    |ui| {
                        ui.label(
                            egui::RichText::new(&pane.label)
                                .font(theme.font(theme.tokens.font_size_lg, Weight::Strong))
                                .color(theme.text()),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add(
                                    Button::icon(Glyph::XMark, "Close")
                                        .variant(Variant::Ghost)
                                        .size(Size::Sm),
                                )
                                .clicked()
                            {
                                close = true;
                            }
                        });
                    },
                );
                drawer_ui.add_space(8.0);
                let remaining = drawer_ui.available_rect_before_wrap();
                let pane_ui = DockPaneUi {
                    ui: &mut drawer_ui,
                    id: selected.clone(),
                    remaining,
                    drawer: true,
                };
                content(pane_ui);
            });
        if close {
            state.drawer_open = false;
        }
    }
}

/// The selected pane being drawn: its optional actions row and footer, then its content.
pub struct DockPaneUi<'a> {
    ui: &'a mut Ui,
    id: String,
    remaining: Rect,
    drawer: bool,
}

impl DockPaneUi<'_> {
    /// The pane's id.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Whether the pane shows in the drawer of a narrow frame.
    pub fn in_drawer(&self) -> bool {
        self.drawer
    }

    /// A row of the pane's actions at its top, over a line. Call it before [`Self::content`].
    pub fn actions(&mut self, actions: impl FnOnce(&mut Ui)) {
        let theme = Theme::of(self.ui);
        let pad = if self.drawer {
            vec2(0.0, 4.0)
        } else {
            vec2(8.0, 4.0)
        };
        let rect = self.remaining;
        // One row of small (28 px) controls.
        let row = Rect::from_min_size(rect.min + pad, vec2(rect.width() - pad.x * 2.0, 28.0));
        let mut child = self.ui.new_child(
            UiBuilder::new()
                .id_salt("actions")
                .max_rect(row)
                .layout(Layout::left_to_right(Align::Center)),
        );
        child.spacing_mut().item_spacing.x = 4.0;
        actions(&mut child);
        let bottom = child.min_rect().max.y.max(row.max.y) + pad.y;
        self.ui.painter().hline(
            rect.x_range(),
            bottom - 0.5,
            Stroke::new(1.0, theme.border()),
        );
        self.remaining.min.y = bottom;
    }

    /// The pane's footer at its bottom, under a line. Call it before [`Self::content`]; its height
    /// is measured as it is drawn.
    pub fn footer(&mut self, footer: impl FnOnce(&mut Ui)) {
        let theme = Theme::of(self.ui);
        let id = self.ui.scope_id().with("footer-height");
        let height: f32 = self.ui.data(|data| data.get_temp(id)).unwrap_or(32.0);
        let pad = if self.drawer {
            vec2(0.0, 8.0)
        } else {
            vec2(8.0, 8.0)
        };
        let rect = Rect::from_min_max(
            pos2(self.remaining.min.x, self.remaining.max.y - height),
            self.remaining.max,
        );
        let mut child = self.ui.new_child(
            UiBuilder::new()
                .id_salt("footer")
                .max_rect(rect.shrink2(pad))
                .layout(Layout::top_down(Align::Min)),
        );
        footer(&mut child);
        let used = child.min_rect().height() + pad.y * 2.0;
        if (used - height).abs() > 0.5 {
            self.ui.data_mut(|data| data.insert_temp(id, used));
            self.ui.ctx().request_discard("dock pane footer height");
        }
        self.ui.painter().hline(
            rect.x_range(),
            rect.min.y + 0.5,
            Stroke::new(1.0, theme.border()),
        );
        self.remaining.max.y = rect.min.y;
    }

    /// The pane's content in the space left, scrolling when it overflows.
    pub fn content(self, content: impl FnOnce(&mut Ui)) {
        let pad = if self.drawer {
            vec2(0.0, 8.0)
        } else {
            vec2(8.0, 8.0)
        };
        let mut child = self.ui.new_child(
            UiBuilder::new()
                .id_salt("content")
                .max_rect(self.remaining)
                .layout(Layout::top_down(Align::Min)),
        );
        child.set_clip_rect(self.remaining.intersect(self.ui.clip_rect()));
        ScrollArea::vertical()
            .id_salt("content")
            .auto_shrink(false)
            .show(&mut child, |ui| {
                egui::Frame::NONE
                    .inner_margin(egui::Margin::symmetric(pad.x as i8, pad.y as i8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        content(ui);
                    });
            });
    }
}

#[derive(Default)]
struct Events {
    size_changed: bool,
    size_changed_end: bool,
}

/// Splits the foot off a panel with a user menu: the rest of the panel, then the foot and, inside
/// it under its border or padding, the menu's anchor. Expanded, the foot is a full-width row at the bottom;
/// in a side rail, a square at the bottom; in a bottom rail, a square at the inline end.
fn split_foot(rect: Rect, position: DockPosition, expanded: bool) -> (Rect, Option<(Rect, Rect)>) {
    if expanded {
        let top = rect.max.y - FOOT - 1.0;
        let foot = Rect::from_min_max(pos2(rect.min.x, top), rect.max);
        let root = Rect::from_min_max(pos2(rect.min.x, top + 1.0), rect.max);
        (
            Rect::from_min_max(rect.min, pos2(rect.max.x, top)),
            Some((foot, root)),
        )
    } else if position.axis() == 0 {
        // `padding-block-start: 4px` over the 32 px avatar, without a border.
        let top = rect.max.y - RAIL_FOOT;
        let foot = Rect::from_min_max(pos2(rect.min.x, top), rect.max);
        let root = Rect::from_min_max(pos2(rect.min.x, top + 4.0), rect.max);
        (
            Rect::from_min_max(rect.min, pos2(rect.max.x, top)),
            Some((foot, root)),
        )
    } else {
        let start = rect.max.x - RAIL_FOOT;
        let foot = Rect::from_min_max(pos2(start, rect.min.y), rect.max);
        let root = Rect::from_min_max(pos2(start + 4.0, rect.min.y), rect.max);
        (
            Rect::from_min_max(rect.min, pos2(start, rect.max.y)),
            Some((foot, root)),
        )
    }
}

fn edge_rect(frame: Rect, position: DockPosition, thickness: f32) -> Rect {
    match position {
        DockPosition::Start => Rect::from_min_size(frame.min, vec2(thickness, frame.height())),
        DockPosition::End => {
            Rect::from_min_max(pos2(frame.max.x - thickness, frame.min.y), frame.max)
        }
        DockPosition::Bottom => {
            Rect::from_min_max(pos2(frame.min.x, frame.max.y - thickness), frame.max)
        }
    }
}

/// The coordinate of the panel's inner edge, toward the main content.
fn inner_edge(rect: Rect, position: DockPosition) -> f32 {
    match position {
        DockPosition::Start => rect.max.x,
        DockPosition::End => rect.min.x,
        DockPosition::Bottom => rect.min.y,
    }
}

fn queue(ctx: &Context, id: Id, command: Command) {
    ctx.data_mut(|data| {
        data.get_temp_mut_or_default::<Vec<Command>>(id.with("commands"))
            .push(command);
    });
}

fn load(data: &mut egui::util::IdTypeMap, id: Id) -> Option<DockState> {
    #[cfg(feature = "persistence")]
    {
        data.get_persisted(id).or_else(|| data.get_temp(id))
    }
    #[cfg(not(feature = "persistence"))]
    {
        data.get_temp(id)
    }
}

fn store(data: &mut egui::util::IdTypeMap, id: Id, state: DockState, persist: bool) {
    #[cfg(feature = "persistence")]
    if persist {
        data.insert_persisted(id, state);
        return;
    }
    let _ = persist;
    data.insert_temp(id, state);
}
