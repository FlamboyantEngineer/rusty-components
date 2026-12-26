//! Navigation menu: site navigation of top-level links and items whose panels hold links and
//! other content (`specs/NAVIGATION-MENU.md`).

use egui::{
    Align, Area, CursorIcon, Id, LayerId, Layout, Order, Rect, Response, Role, Sense, Stroke, Ui,
    Vec2, WidgetInfo, pos2, vec2,
};
use rusty_theme::{Theme, Weight};

use crate::common::memory;
use crate::{
    Glyph,
    common::{
        focus_visible, galley,
        layer::{in_layer, on_screen},
        paint_focus_halo,
        press::pressed_on,
        setters,
    },
    overlay::{over, pressed_beyond, stack_touch, take_escape, within},
};

/// How long a mouse rests on an item before its panel opens, in seconds (`openDelay`).
const OPEN_DELAY: f64 = 0.2;
/// How long after the pointer leaves an item its panel closes, in seconds (`closeDelay`).
const CLOSE_DELAY: f64 = 0.3;

/// A link of a navigation menu, at the top level or in a panel (RC-NAVIGATION-MENU-1.3).
#[derive(Clone, Debug, PartialEq)]
#[must_use = "add it with `nav.link(link)` or `panel.link(link)`"]
pub struct NavigationLink {
    label: String,
    url: Option<String>,
    description: Option<String>,
    current: bool,
}

impl NavigationLink {
    /// A link reading `label`.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            url: None,
            description: None,
            current: false,
        }
    }

    setters! {
        /// The page it opens.
        url(url: impl Into<String>) = Some(url.into());
        /// A short muted description under the label, in a panel.
        description(description: impl Into<String>) = Some(description.into());
        /// Marks the current page's link (`aria-current="page"`).
        current(current: bool) = current;
    }
}

/// The menu's state between frames: which item is open and how the pointer opened it.
#[derive(Clone, Debug, Default)]
struct NavState {
    open: Option<String>,
    by_pointer: bool,
    pinned: bool,
    hover: Option<(String, f64)>,
    left_at: Option<f64>,
    panel_rect: Option<Rect>,
    focus_inside: bool,
}

/// What a navigation menu did this frame.
#[derive(Debug)]
pub struct NavigationMenuResponse {
    /// The landmark.
    pub response: Response,
    /// The id of the item whose panel is open.
    pub open: Option<String>,
    /// Whether the open item changed this frame (`onOpenKeyChange`).
    pub open_changed: bool,
    /// The label of the link followed this frame.
    pub followed: Option<String>,
}

/// Site navigation: a landmark of top-level links and items whose panels hold links and other
/// content (RC-NAVIGATION-MENU-1). At most one panel is open; a mouse resting on an item opens
/// it, and a press, Enter or Space opens and closes it (RC-NAVIGATION-MENU-2).
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// use rusty_components::{NavigationLink, NavigationMenu};
/// NavigationMenu::new("Main").show(ui, |nav| {
///     nav.link(NavigationLink::new("Home").current(true));
///     nav.item("guides", "Guides", |panel| {
///         panel.link(NavigationLink::new("Planting").description("Beds, rows and spacing"));
///     });
/// });
/// # });
/// ```
#[must_use = "show it with `.show(ui, |nav| …)`"]
pub struct NavigationMenu {
    label: String,
    open_on_hover: bool,
}

impl NavigationMenu {
    /// A menu landmark named `label`.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            open_on_hover: true,
        }
    }

    /// Whether a resting mouse opens an item; on by default (RC-NAVIGATION-MENU-2.3).
    pub fn open_on_hover(mut self, open_on_hover: bool) -> Self {
        self.open_on_hover = open_on_hover;
        self
    }

    /// Draws the menu, its open panel kept by the menu.
    pub fn show(
        self,
        ui: &mut Ui,
        content: impl FnOnce(&mut NavigationMenuUi<'_>),
    ) -> NavigationMenuResponse {
        let id = ui.make_persistent_id(("navigation-menu", &self.label));
        let mut open: Option<String> = memory::load(ui.ctx(), id.with("open"))
            .flatten()
            .filter(|_| !crate::overlay::left_open(ui.ctx(), id));
        let response = self.show_with(ui, &mut open, content);
        crate::overlay::note_open(ui.ctx(), id, open.is_some());
        memory::store(ui.ctx(), id.with("open"), open);
        response
    }

    /// Draws the menu with the open item's id held by the caller (`openKey`).
    pub fn show_with(
        self,
        ui: &mut Ui,
        open: &mut Option<String>,
        content: impl FnOnce(&mut NavigationMenuUi<'_>),
    ) -> NavigationMenuResponse {
        crate::common::upright(ui, |ui| self.show_with_upright(ui, open, content))
    }

    /// [`Self::show_with`] in a layout that runs down from the top left.
    fn show_with_upright(
        self,
        ui: &mut Ui,
        open: &mut Option<String>,
        content: impl FnOnce(&mut NavigationMenuUi<'_>),
    ) -> NavigationMenuResponse {
        let id = ui.make_persistent_id(("navigation-menu", &self.label));
        let mut state: NavState = memory::load(ui.ctx(), id).unwrap_or_default();
        state.open.clone_from(open);
        let before = state.open.clone();
        let now = ui.input(|input| input.time);
        let origin = ui.cursor().min;
        let width = ui.available_width();
        let inner = ui.horizontal_wrapped(|ui| {
            // .ui-navigation-menu__list { gap: 4px }
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            let mut nav = NavigationMenuUi {
                ui,
                id,
                state: &mut state,
                origin,
                width,
                now,
                open_on_hover: self.open_on_hover,
                followed: None,
                items: Vec::new(),
                trigger_ids: Vec::new(),
                panels: Vec::new(),
            };
            content(&mut nav);
            let NavigationMenuUi {
                followed,
                items,
                trigger_ids,
                panels,
                ..
            } = nav;
            // A later trigger opened its panel after this one's was drawn: draw the row again, as
            // at most one panel is open (RC-NAVIGATION-MENU-2.1).
            if panels.iter().any(|key| state.open.as_ref() != Some(key)) {
                ui.ctx().request_discard("another navigation panel opened");
            }
            (followed, items, trigger_ids)
        });
        let (followed, items, trigger_ids) = inner.inner;
        let list_rect = inner.response.rect;
        // An open key naming no item leaves every panel closed; the key stays the caller's.
        let shown = state.open.clone().filter(|key| items.contains(key));
        let panel = shown
            .as_ref()
            .map(|key| LayerId::new(Order::Foreground, panel_id(id, key)));
        if let Some(panel) = panel {
            // A menu or list opened from the panel counts as inside it (RC-NAVIGATION-MENU-2.4).
            let pressed_outside = pressed_beyond(ui.ctx(), panel)
                && pressed_on(ui.ctx(), ui.layer_id(), &[list_rect]) == Some(false);
            if pressed_outside || followed.is_some() {
                state.open = None;
            }
            // Escape in a trigger or the panel closes it and moves focus to its trigger.
            stack_touch(ui.ctx(), id);
            if state.focus_inside && take_escape(ui.ctx(), id) {
                if let Some(trigger) = shown
                    .as_ref()
                    .and_then(|key| trigger_ids.iter().find(|(k, _)| k == key))
                    .map(|(_, trigger)| *trigger)
                {
                    ui.memory_mut(|memory| memory.request_focus(trigger));
                }
                state.open = None;
            }
        }
        // Focus moving to an element outside the menu closes the open panel.
        let focused = ui.memory(egui::Memory::focused);
        let holder = focused.and_then(|focused| ui.ctx().read_response(focused));
        let in_panel = holder
            .as_ref()
            .zip(panel)
            .is_some_and(|(holder, panel)| within(ui.ctx(), holder.layer_id, panel));
        let in_list = holder.is_some_and(|holder| {
            holder.layer_id == ui.layer_id() && list_rect.contains_rect(holder.rect)
        });
        let focus_inside = in_panel || in_list;
        let focus_elsewhere = focused.is_some() && !focus_inside;
        if state.focus_inside && focus_elsewhere {
            state.open = None;
        }
        if in_panel {
            state.pinned = true;
        }
        state.focus_inside = focus_inside;
        if state.open.is_none() {
            state.panel_rect = None;
            state.pinned = false;
            state.by_pointer = false;
            state.left_at = None;
        }
        let open_changed = state.open != before;
        if open_changed {
            ui.ctx().request_repaint();
        }
        open.clone_from(&state.open);
        memory::store(ui.ctx(), id, state);
        let response = inner.response;
        let label = self.label.clone();
        crate::common::access::widget_info(&response, &|| {
            WidgetInfo::labeled(Role::Navigation, true, &label)
        });
        NavigationMenuResponse {
            response,
            open: open.clone(),
            open_changed,
            followed,
        }
    }
}

/// Adds the links and items of a [`NavigationMenu`].
pub struct NavigationMenuUi<'u> {
    ui: &'u mut Ui,
    id: Id,
    state: &'u mut NavState,
    origin: egui::Pos2,
    width: f32,
    now: f64,
    open_on_hover: bool,
    followed: Option<String>,
    items: Vec<String>,
    trigger_ids: Vec<(String, Id)>,
    /// The items whose panels were drawn this pass.
    panels: Vec<String>,
}

/// The area of the item `key`'s panel in the menu `id`.
fn panel_id(id: Id, key: &str) -> Id {
    id.with(("panel", key))
}

/// The padded, rounded box of a trigger or top-level link: min-height 32px, padding 4px 10px.
fn top_level_size(label: Vec2, extra: f32) -> Vec2 {
    vec2(label.x + extra + 20.0, (label.y + 8.0).max(32.0))
}

impl NavigationMenuUi<'_> {
    /// The list's ui.
    pub fn ui(&mut self) -> &mut Ui {
        self.ui
    }

    /// Adds a top-level link (RC-NAVIGATION-MENU-1.3).
    pub fn link(&mut self, link: NavigationLink) -> Response {
        let theme = Theme::of(self.ui);
        let tokens = theme.tokens;
        let font = theme.font(tokens.font_size_md, Weight::Medium);
        let text = galley(self.ui, link.label.as_str(), font);
        let (rect, response) = self
            .ui
            .allocate_exact_size(top_level_size(text.size(), 0.0), Sense::click());
        let response = crate::common::press::once(response);
        paint_top_level(self.ui, &response, rect, false, true, &theme);
        let color = if link.current {
            theme.accent_ink()
        } else {
            theme.text()
        };
        let pos = pos2(rect.min.x + 10.0, rect.center().y - text.size().y / 2.0);
        let text_width = text.size().x;
        self.ui.painter().galley(pos, text, color);
        if link.current {
            // text-underline-offset: 4px
            self.ui.painter().hline(
                pos.x..=pos.x + text_width,
                pos.y + tokens.font_size_md + 4.0,
                Stroke::new(1.0, color),
            );
        }
        describe_link(&response, &link);
        if response.clicked() {
            follow(self.ui, &link);
            self.followed = Some(link.label);
        }
        response.on_hover_cursor(CursorIcon::PointingHand)
    }

    /// Adds an item with `id` whose trigger reads `label` and whose panel `panel` fills while it
    /// is open (RC-NAVIGATION-MENU-1.2).
    pub fn item(
        &mut self,
        id: impl Into<String>,
        label: impl Into<String>,
        panel: impl FnOnce(&mut NavigationPanel<'_>),
    ) -> Response {
        self.item_enabled(id, label, true, panel)
    }

    /// [`NavigationMenuUi::item`], disabled while `enabled` is false: its trigger refuses
    /// presses and hover, and its panel stays closed.
    pub fn item_enabled(
        &mut self,
        id: impl Into<String>,
        label: impl Into<String>,
        enabled: bool,
        panel: impl FnOnce(&mut NavigationPanel<'_>),
    ) -> Response {
        let key: String = id.into();
        let label: String = label.into();
        let theme = Theme::of(self.ui);
        let tokens = theme.tokens;
        let font = theme.font(tokens.font_size_md, Weight::Medium);
        let text = galley(self.ui, label.as_str(), font);
        // .ui-navigation-menu__trigger { gap: 4px } and a small indicator.
        let indicator = tokens.icon_size_sm;
        let size = top_level_size(text.size(), 4.0 + indicator);
        let trigger_id = self.id.with(("trigger", &key));
        let (rect, _) = self.ui.allocate_exact_size(size, Sense::hover());
        let sense = crate::common::click_sense(enabled);
        let response = crate::common::press::once(self.ui.interact(rect, trigger_id, sense));
        self.items.push(key.clone());
        self.trigger_ids.push((key.clone(), trigger_id));
        if !enabled && self.state.open.as_deref() == Some(key.as_str()) {
            self.state.open = None;
        }
        let is_open = self.state.open.as_deref() == Some(key.as_str());
        if enabled {
            self.pointer_intent(&key, &response);
        }
        let state = &mut *self.state;
        if response.clicked() {
            // The pressed trigger takes focus, so the keys, Escape first, reach the open panel.
            if !response.has_focus() {
                response.request_focus();
            }
            let is_open = state.open.as_deref() == Some(key.as_str());
            if is_open && state.by_pointer && !state.pinned {
                // A press on a trigger whose panel the pointer opened pins it.
                state.pinned = true;
            } else if is_open {
                state.open = None;
            } else {
                state.open = Some(key.clone());
                state.by_pointer = false;
                state.pinned = true;
                state.hover = None;
            }
        }
        let is_open_now = self.state.open.as_deref() == Some(key.as_str());
        paint_top_level(
            self.ui,
            &response,
            rect,
            is_open || is_open_now,
            enabled,
            &theme,
        );
        let color = theme.faded(theme.text(), enabled);
        let pos = pos2(rect.min.x + 10.0, rect.center().y - text.size().y / 2.0);
        let text_width = text.size().x;
        self.ui.painter().galley(pos, text, color);
        // `.ui-navigation-menu__indicator { transition: rotate var(--ref-duration-fast) }`: the
        // chevron turns half a turn while the panel is open (RC-NAVIGATION-MENU-1.4).
        let turn = crate::motion::toggle(
            self.ui.ctx(),
            trigger_id.with("indicator"),
            is_open_now,
            tokens.duration_fast,
            crate::motion::Ease::Smooth,
        );
        Glyph::ChevronDown.paint_turned(
            self.ui.painter(),
            Rect::from_center_size(
                pos2(pos.x + text_width + 4.0 + indicator / 2.0, rect.center().y),
                Vec2::splat(indicator),
            ),
            color,
            turn / 2.0,
        );
        crate::common::access::info_labeled(&response, Role::Button, enabled, &label);
        crate::common::access::accesskit_node(self.ui.ctx(), response.id, &mut |node| {
            node.set_expanded(is_open_now);
        });
        if is_open_now {
            self.panel(&key, &label, rect, panel);
            self.panels.push(key);
        }
        if enabled {
            response.on_hover_cursor(CursorIcon::PointingHand)
        } else {
            response
        }
    }

    /// Opens an item a resting mouse points at, switches at once while the pointer has a panel
    /// open, and closes it after the pointer leaves (RC-NAVIGATION-MENU-2.3).
    fn pointer_intent(&mut self, key: &str, response: &Response) {
        if !self.open_on_hover {
            return;
        }
        let touch = self.ui.input(egui::InputState::any_touches);
        let state = &mut *self.state;
        let is_open = state.open.as_deref() == Some(key);
        if response.hovered() && !touch {
            if state.open.is_some() && state.by_pointer && !state.pinned && !is_open {
                state.open = Some(key.to_owned());
                state.hover = None;
            } else if state.open.is_none() {
                match &state.hover {
                    Some((target, since)) if target == key => {
                        if self.now - since >= OPEN_DELAY {
                            state.open = Some(key.to_owned());
                            state.by_pointer = true;
                            state.pinned = false;
                            state.hover = None;
                        } else {
                            self.ui.ctx().request_repaint_after_secs(
                                (OPEN_DELAY - (self.now - since)) as f32,
                            );
                        }
                    }
                    _ => {
                        state.hover = Some((key.to_owned(), self.now));
                        self.ui.ctx().request_repaint_after_secs(OPEN_DELAY as f32);
                    }
                }
            }
        } else if state
            .hover
            .as_ref()
            .is_some_and(|(target, _)| target == key)
        {
            state.hover = None;
        }
        if is_open && state.by_pointer && !state.pinned {
            let over = response.hovered()
                || self.ui.ctx().pointer_hover_pos().is_some_and(|pos| {
                    let at = in_layer(self.ui.ctx(), response.layer_id, pos);
                    state
                        .panel_rect
                        .is_some_and(|rect| rect.expand(8.0).contains(pos))
                        || response.rect.contains(at)
                        || self.ui.ctx().layer_id_at(pos).is_some_and(|at| {
                            let panel = LayerId::new(Order::Foreground, panel_id(self.id, key));
                            over(self.ui.ctx(), at, panel)
                        })
                });
            if over {
                state.left_at = None;
            } else {
                let left = *state.left_at.get_or_insert(self.now);
                if self.now - left >= CLOSE_DELAY {
                    state.open = None;
                    state.left_at = None;
                } else {
                    self.ui
                        .ctx()
                        .request_repaint_after_secs((CLOSE_DELAY - (self.now - left)) as f32);
                }
            }
        }
    }

    fn panel(
        &mut self,
        key: &str,
        label: &str,
        trigger: Rect,
        content: impl FnOnce(&mut NavigationPanel<'_>),
    ) {
        let theme = Theme::of(self.ui);
        let tokens = theme.tokens;
        // .ui-navigation-menu__panel { top: calc(100% + 8px); max-width: min(560px, 100%); padding: 16px }
        let across = Rect::from_x_y_ranges(
            self.origin.x..=self.origin.x + self.width,
            trigger.y_range(),
        );
        let across = on_screen(self.ui.ctx(), self.ui.layer_id(), across);
        let pos = pos2(across.min.x, across.max.y + 8.0);
        let max_width = across.width().min(560.0);
        let mut followed = None;
        // The panel box eases its width and height to the open panel's over `--ref-duration`
        // (`.ui-navigation-menu__viewport { transition: width, height }`, RC-NAVIGATION-MENU-1.5):
        // moving between items resizes one box rather than swapping two.
        let size_id = self.id.with(("panel-size", key));
        let measured: Option<Vec2> = memory::load(self.ui.ctx(), size_id);
        let ctx = self.ui.ctx().clone();
        let area = Area::new(panel_id(self.id, key))
            .order(Order::Foreground)
            .fixed_pos(pos)
            .show(&ctx, |ui| {
                // A panel not measured yet lays out once, unseen, before the box moves to it.
                let size = measured.map_or(Vec2::ZERO, |target| {
                    crate::motion::tween(
                        ui.ctx(),
                        self.id.with("panel-box"),
                        Rect::from_min_size(pos, target),
                        tokens.duration,
                        crate::motion::Ease::Smooth,
                    )
                    .size()
                });
                let corner = rusty_theme::radius(tokens.radius_lg);
                let frame_rect = Rect::from_min_size(pos, size);
                let background = ui.painter().add(egui::Shape::Noop);
                let mut inner = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(Rect::from_min_size(
                            pos + vec2(16.0, 16.0),
                            vec2(max_width - 32.0, f32::INFINITY),
                        ))
                        .layout(Layout::left_to_right(Align::Min).with_main_wrap(true)),
                );
                if measured.is_some() {
                    inner.shrink_clip_rect(frame_rect.shrink(1.0));
                }
                // flex-wrap: wrap; gap: 24px
                inner.spacing_mut().item_spacing = vec2(24.0, 24.0);
                let mut panel = NavigationPanel {
                    ui: &mut inner,
                    followed: None,
                };
                content(&mut panel);
                followed = panel.followed;
                let natural = inner.min_rect().size() + vec2(32.0, 32.0);
                if measured.is_none_or(|last| (last - natural).length() > 0.5) {
                    memory::store(ui.ctx(), size_id, natural);
                    if measured.is_none() {
                        ui.ctx().request_discard("navigation panel measured");
                    }
                    ui.ctx().request_repaint();
                }
                let frame_rect = if measured.is_some() {
                    frame_rect
                } else {
                    Rect::from_min_size(pos, natural)
                };
                ui.painter().set(
                    background,
                    egui::Shape::Vec(vec![
                        rusty_theme::shadow(&theme)
                            .as_shape(frame_rect, corner)
                            .into(),
                        egui::epaint::RectShape::new(
                            frame_rect,
                            corner,
                            theme.raised(),
                            Stroke::new(1.0, theme.border()),
                            egui::StrokeKind::Inside,
                        )
                        .into(),
                    ]),
                );
                ui.allocate_rect(frame_rect, egui::Sense::hover());
            });
        let rect = area.response.rect;
        crate::common::access::info_labeled(&area.response, Role::Group, true, label);
        self.state.panel_rect = Some(rect);
        if followed.is_some() {
            self.followed = followed;
        }
    }
}

/// The content of an open item's panel: links with descriptions, and anything else.
pub struct NavigationPanel<'u> {
    ui: &'u mut Ui,
    followed: Option<String>,
}

impl NavigationPanel<'_> {
    /// The panel's ui, laid out in a wrapping row 24 px apart.
    pub fn ui(&mut self) -> &mut Ui {
        self.ui
    }

    /// Adds a link with its description under it; following it closes the panel.
    pub fn link(&mut self, link: NavigationLink) -> Response {
        let theme = Theme::of(self.ui);
        let tokens = theme.tokens;
        let label = galley(
            self.ui,
            link.label.as_str(),
            theme.font(tokens.font_size_md, Weight::Medium),
        );
        let description = link.description.as_ref().map(|text| {
            let job = egui::text::LayoutJob::simple(
                text.clone(),
                theme.font(tokens.font_size_sm, Weight::Regular),
                theme.muted(),
                // .ui-navigation-menu__panel p { max-width: 24ch }
                tokens.font_size_sm * 0.6 * 24.0,
            );
            self.ui.fonts_mut(|fonts| fonts.layout_job(job))
        });
        let width = label
            .size()
            .x
            .max(description.as_ref().map_or(0.0, |d| d.size().x));
        // .ui-navigation-menu__panel .ui-navigation-menu__link { padding: 2px 0 }
        let height = label.size().y + 4.0 + description.as_ref().map_or(0.0, |d| d.size().y + 2.0);
        let (rect, response) = self
            .ui
            .allocate_exact_size(vec2(width, height), Sense::click());
        let response = crate::common::press::once(response);
        let color = if link.current || response.hovered() {
            theme.accent_ink()
        } else {
            theme.text()
        };
        let label_width = label.size().x;
        let label_height = label.size().y;
        let painter = self.ui.painter();
        painter.galley(pos2(rect.min.x, rect.min.y + 2.0), label, color);
        if link.current || response.hovered() {
            painter.hline(
                rect.min.x..=rect.min.x + label_width,
                rect.min.y + 2.0 + tokens.font_size_md + 4.0,
                Stroke::new(1.0, color),
            );
        }
        if let Some(description) = description {
            painter.galley(
                pos2(rect.min.x, rect.min.y + label_height + 4.0),
                description,
                theme.muted(),
            );
        }
        if focus_visible(&response) {
            paint_focus_halo(painter, rect, rusty_theme::radius(tokens.radius_sm), &theme);
        }
        describe_link(&response, &link);
        if response.clicked() {
            follow(self.ui, &link);
            self.followed = Some(link.label);
        }
        response.on_hover_cursor(CursorIcon::PointingHand)
    }
}

/// Names a link, and marks the page the reader is on (RC-NAVIGATION-MENU-1.6).
fn describe_link(response: &Response, link: &NavigationLink) {
    crate::common::access::info_labeled(response, Role::Link, true, &link.label);
    if link.current {
        crate::common::access::accesskit_node(&response.ctx, response.id, &mut |node| {
            node.set_aria_current(egui::accesskit::AriaCurrent::Page);
        });
    }
}

fn follow(ui: &Ui, link: &NavigationLink) {
    if let Some(url) = &link.url {
        crate::common::press::follow(ui, url);
    }
}

/// The hover, open and focus look of a trigger or top-level link.
fn paint_top_level(
    ui: &Ui,
    response: &Response,
    rect: Rect,
    open: bool,
    enabled: bool,
    theme: &Theme,
) {
    let corner = rusty_theme::radius(theme.tokens.radius);
    if enabled && (open || response.hovered()) {
        ui.painter().rect_filled(rect, corner, theme.hover());
    }
    if focus_visible(response) {
        paint_focus_halo(ui.painter(), rect, corner, theme);
    }
}
