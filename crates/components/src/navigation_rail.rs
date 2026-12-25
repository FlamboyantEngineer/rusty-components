//! The collapsible side navigation of an application (`specs/NAVIGATION-RAIL.md`).

use egui::{
    CornerRadius, FontSelection, Id, Rect, Response, Role, Sense, Stroke, TextWrapMode, Ui,
    UiBuilder, WidgetInfo, WidgetText, pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::common::reveal::RevealingScroll as _;
use crate::common::rove::Group;
use crate::common::{memory, setters};
use crate::fit::Arrows;
use crate::layout::{bound, finite_area, length_or};
use crate::{
    Badge, Button, Glyph, Orientation, ResizeHandle, Variant,
    common::{focus_visible, galley, paint_focus_inset},
    people::initials,
    tooltip::tooltip,
};

/// The width of a collapsed rail (`.ui-navigation-rail[data-collapsed] { width: 56px }`).
pub const RAIL_COLLAPSED_WIDTH: f32 = 56.0;

/// The default width of an expanded rail (`--ui-navigation-rail-width: 240px`).
pub const RAIL_WIDTH: f32 = 240.0;

/// One link of the rail (RC-NAVIGATION-RAIL-2.2).
#[must_use = "add it with `rail.item(item)`"]
#[derive(Clone, Debug)]
pub struct RailItem {
    label: String,
    icon: Option<Glyph>,
    count: Option<i64>,
    current: bool,
}

impl RailItem {
    /// A link named `label`.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            icon: None,
            count: None,
            current: false,
        }
    }

    setters! {
        /// The decorative icon before the label; without one a collapsed rail shows the label's
        /// initials (RC-NAVIGATION-RAIL-2.4).
        icon(icon: Glyph) = Some(icon);
        /// A count after the label, capped as `99+`; zero and below show nothing
        /// (RC-NAVIGATION-RAIL-2.3).
        count(count: i64) = Some(count);
        /// Marks the link as the current page (RC-NAVIGATION-RAIL-3.1).
        current(current: bool) = current;
    }
}

/// The text of a count badge: `99+` past 99, nothing for zero and below
/// (RC-NAVIGATION-RAIL-2.3).
pub fn rail_count_text(count: i64) -> Option<String> {
    match count {
        ..=0 => None,
        1..=99 => Some(count.to_string()),
        _ => Some("99+".to_owned()),
    }
}

/// What the rail reports this frame.
#[derive(Debug, Default)]
pub struct NavigationRailResponse {
    /// The label of the link pressed this frame.
    pub pressed: Option<String>,
    /// Whether the rail collapsed or expanded this frame.
    pub collapsed_changed: bool,
    /// A group that opened (`true`) or closed (`false`) this frame.
    pub group_toggled: Option<(String, bool)>,
}

/// Builds the rail's body: sections, items and groups.
pub struct RailUi<'u> {
    /// The body's ui, for content of the caller's own.
    pub ui: &'u mut Ui,
    /// The rail's id, or the open group's inside it.
    parent: Id,
    collapsed: bool,
    order: Vec<Id>,
    response: NavigationRailResponse,
    expand_rail: bool,
    /// The counts of a collapsed rail, drawn over the icons after the last entry.
    badges: Vec<(Rect, Badge)>,
}

impl RailUi<'_> {
    /// Whether the rail is collapsed to its icons.
    pub fn collapsed(&self) -> bool {
        self.collapsed
    }

    /// A section of links under an optional `title`, hidden while the rail is collapsed
    /// (RC-NAVIGATION-RAIL-2.1).
    pub fn section(&mut self, title: Option<&str>, add: impl FnOnce(&mut RailUi<'_>)) {
        let theme = Theme::of(self.ui);
        if let Some(title) = title
            && !self.collapsed
        {
            let font = theme.font(theme.tokens.font_size_xs, Weight::Strong);
            let text = galley(self.ui, title.to_uppercase(), font);
            let size = vec2(self.ui.available_width(), text.size().y + 8.0); // padding: 4px 8px
            let (rect, response) = self.ui.allocate_exact_size(size, Sense::hover());
            crate::common::access::widget_info(&response, &|| {
                WidgetInfo::labeled(Role::Label, true, title)
            });
            self.ui.painter().galley(
                pos2(rect.min.x + 8.0, rect.min.y + 4.0),
                text,
                theme.muted(),
            );
        }
        add(self);
        self.ui.add_space(12.0 - self.ui.spacing().item_spacing.y); // body gap
    }

    /// A link; its response reports presses (RC-NAVIGATION-RAIL-2.2).
    pub fn item(&mut self, item: RailItem) -> Response {
        let RailItem {
            label,
            icon,
            count,
            current,
        } = item;
        let id = self.place("item", &label);
        let response = self.entry(id, &label, icon, count, current, None);
        crate::common::access::accesskit_node(self.ui.ctx(), response.id, &mut |node| {
            if current {
                node.set_aria_current(egui::accesskit::AriaCurrent::Page);
            }
        });
        if response.clicked() {
            self.response.pressed = Some(label);
        }
        response
    }

    /// A group of links behind a button that opens and closes it; a collapsed rail keeps groups
    /// closed, and pressing one expands the rail and opens it (RC-NAVIGATION-RAIL-2.5, 2.6).
    pub fn group(
        &mut self,
        label: &str,
        icon: Option<Glyph>,
        add: impl FnOnce(&mut RailUi<'_>),
    ) -> Response {
        let id = self.place("group", label);
        let mut open: bool = memory::load(self.ui.ctx(), id).unwrap_or(false);
        let shown_open = open && !self.collapsed;
        let response = self.entry(id, label, icon, None, false, Some(shown_open));
        if response.clicked() {
            if self.collapsed {
                self.expand_rail = true;
                open = true;
            } else {
                open = !open;
            }
            self.response.group_toggled = Some((label.to_owned(), open));
            memory::store(self.ui.ctx(), id, open);
        }
        if shown_open {
            self.ui.horizontal(|ui| {
                ui.add_space(16.0); // .ui-navigation-rail__group-panel list padding-inline-start
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let mut nested = RailUi {
                        ui,
                        parent: id,
                        collapsed: self.collapsed,
                        order: std::mem::take(&mut self.order),
                        response: std::mem::take(&mut self.response),
                        expand_rail: self.expand_rail,
                        badges: std::mem::take(&mut self.badges),
                    };
                    add(&mut nested);
                    self.order = nested.order;
                    self.response = nested.response;
                    self.expand_rail = nested.expand_rail;
                    self.badges = nested.badges;
                });
            });
        }
        response
    }

    /// Draws the counts of a collapsed rail over its entries, inside `clip`.
    fn paint_badges(&mut self, clip: Rect) {
        if self.badges.is_empty() {
            return;
        }
        let theme = Theme::of(self.ui);
        let mut over = self.ui.new_child(UiBuilder::new());
        over.set_clip_rect(clip);
        for (rect, badge) in &self.badges {
            // `box-shadow: 0 0 0 2px var(--ref-canvas)`.
            let ring = rect.expand(2.0);
            let round = rusty_theme::radius(ring.height() / 2.0);
            over.painter().rect_filled(ring, round, theme.canvas());
            badge.paint(&over, *rect);
        }
    }

    /// The id of the entry `label` of the group or the rail being built: entries of one label are
    /// told apart by their order.
    fn place(&self, kind: &str, label: &str) -> Id {
        let mut nth = 0_usize;
        loop {
            let id = self.parent.with((kind, label, nth));
            if !self.order.contains(&id) {
                return id;
            }
            nth += 1;
        }
    }

    fn entry(
        &mut self,
        id: Id,
        label: &str,
        icon: Option<Glyph>,
        count: Option<i64>,
        current: bool,
        group_open: Option<bool>,
    ) -> Response {
        let theme = Theme::of(self.ui);
        let tokens = theme.tokens;
        let width = self.ui.available_width();
        let (rect, _) = self
            .ui
            .allocate_exact_size(vec2(width, 32.0), Sense::hover()); // min-height: 32px
        let response = crate::common::press::once(self.ui.interact(rect, id, Sense::click()));
        self.order.push(id);
        let count_text = count.and_then(rail_count_text);
        // `.ui-badge[data-count][data-size='sm']`, "99+" past 99 (RC-NAVIGATION-RAIL-2.3).
        let badge = count
            .and_then(|count| usize::try_from(count).ok())
            .filter(|count| *count > 0)
            .map(|count| Badge::count(count).max(99).size(Size::Sm));
        let name = match &count_text {
            Some(count) => format!("{label} {count}"),
            None => label.to_owned(),
        };
        let role = if group_open.is_some() {
            Role::Button
        } else {
            Role::Link
        };
        crate::common::access::widget_info(&response, &|| WidgetInfo::labeled(role, true, &name));
        if let Some(open) = group_open {
            crate::common::access::accesskit_node(self.ui.ctx(), response.id, &mut |node| {
                node.set_expanded(open);
            });
        }
        if self.ui.is_rect_visible(rect) {
            let painter = self.ui.painter();
            let corner = CornerRadius::from(tokens.radius);
            if current {
                painter.rect_filled(rect, corner, theme.selected());
            } else if response.hovered() {
                painter.rect_filled(rect, corner, theme.hover());
            }
            let icon_rect =
                |center: egui::Pos2| Rect::from_center_size(center, egui::Vec2::splat(18.0)); // .ui-navigation-rail__icon
            let lead_center = if self.collapsed {
                rect.center()
            } else {
                pos2(rect.min.x + 8.0 + 9.0, rect.center().y) // padding-inline 8px
            };
            if let Some(icon) = icon {
                icon.paint(painter, icon_rect(lead_center), theme.text());
            } else if self.collapsed {
                // The monogram stands in for a missing icon (RC-NAVIGATION-RAIL-2.4).
                painter.circle_filled(lead_center, 12.0, theme.border()); // 24px monogram
                let letters = galley(
                    self.ui,
                    initials(label),
                    theme.font(tokens.font_size_2xs, Weight::Strong),
                );
                painter.galley(lead_center - letters.size() / 2.0, letters, theme.text());
            }
            if self.collapsed {
                if let Some(badge) = badge {
                    let size = badge.desired_size(self.ui);
                    let badge_rect = Rect::from_min_size(
                        pos2(rect.max.x - 2.0 - size.x, rect.min.y), // inset-inline-end: 2px
                        size,
                    );
                    // `.ui-badge[data-placement='overlay'] { transform: translate(40%, -40%) }`:
                    // off the icon's corner, which stays readable.
                    let out = vec2(0.4 * size.x, -0.4 * size.y);
                    self.badges.push((badge_rect.translate(out), badge));
                }
            } else {
                let mut x = rect.min.x + 8.0;
                if icon.is_some() {
                    x += 18.0 + 8.0; // icon, then gap: 8px
                }
                let mut right = rect.max.x - 8.0;
                if group_open.is_some() {
                    let indicator = Rect::from_center_size(
                        pos2(right - 7.0, rect.center().y),
                        egui::Vec2::splat(14.0),
                    );
                    let glyph = if group_open == Some(true) {
                        Glyph::ChevronDown
                    } else {
                        Glyph::ChevronRight
                    };
                    glyph.paint(painter, indicator, theme.muted());
                    right -= 14.0 + 8.0;
                }
                if let Some(badge) = &badge {
                    let size = badge.desired_size(self.ui);
                    let badge_rect = Rect::from_min_size(
                        pos2(right - size.x, rect.center().y - size.y / 2.0),
                        size,
                    );
                    badge.paint(self.ui, badge_rect);
                    right -= size.x + 8.0;
                }
                let text = WidgetText::from(label).into_galley(
                    self.ui,
                    Some(TextWrapMode::Truncate),
                    (right - x).max(0.0),
                    FontSelection::FontId(theme.font(tokens.font_size_md, Weight::Medium)),
                );
                let color = if current && group_open.is_some() {
                    theme.accent_ink()
                } else {
                    theme.text()
                };
                self.ui.painter().galley(
                    pos2(x, rect.center().y - text.size().y / 2.0),
                    text,
                    color,
                );
            }
            if focus_visible(&response) {
                paint_focus_inset(self.ui.painter(), rect, corner, &theme);
            }
        }
        if self.collapsed {
            tooltip(response, label)
        } else {
            response
        }
    }
}

/// The least height of a footer's content: 48 px with its padding.
const FOOTER_HEIGHT: f32 = 32.0;

/// What the rail keeps between frames.
#[derive(Clone, Debug, Default)]
struct RailMemory {
    order: Vec<Id>,
    /// How high the footer's content was.
    footer: Option<f32>,
}

/// Content after the collapse button.
type HeaderFn<'a> = Box<dyn FnOnce(&mut Ui) + 'a>;

/// The footer, told whether the rail is collapsed.
type FooterFn<'a> = Box<dyn FnOnce(&mut Ui, bool) + 'a>;

/// An application's side navigation: a header with the collapse button, sections of links and
/// groups, a footer and an optional resize handle (RC-NAVIGATION-RAIL).
#[must_use = "show it with `rail.show(ui, ..)`"]
pub struct NavigationRail<'a> {
    id_salt: egui::IdSalt,
    label: String,
    collapsed: &'a mut bool,
    width: Option<&'a mut f32>,
    min_width: f32,
    max_width: f32,
    header: Option<HeaderFn<'a>>,
    footer: Option<FooterFn<'a>>,
}

impl<'a> NavigationRail<'a> {
    /// A rail named `label` (a navigation landmark), collapsed while `collapsed` holds `true`.
    pub fn new(
        id_salt: impl std::hash::Hash + std::fmt::Debug,
        label: impl Into<String>,
        collapsed: &'a mut bool,
    ) -> Self {
        Self {
            id_salt: egui::IdSalt::new(id_salt),
            label: label.into(),
            collapsed,
            width: None,
            min_width: 180.0,
            max_width: 400.0,
            header: None,
            footer: None,
        }
    }

    /// Makes the expanded rail resizable, keeping its width in `width`, between 180 and 400
    /// pixels by default (RC-NAVIGATION-RAIL-1.3).
    pub fn resizable(mut self, width: &'a mut f32) -> Self {
        self.width = Some(width);
        self
    }

    /// The bounds of a resizable rail's width.
    pub fn width_range(mut self, range: std::ops::RangeInclusive<f32>) -> Self {
        self.min_width = length_or(*range.start(), self.min_width);
        self.max_width = bound(*range.end()).unwrap_or(self.max_width);
        self
    }

    setters! {
        /// Content after the collapse button, hidden while collapsed (RC-NAVIGATION-RAIL-1.1).
        header(header: impl FnOnce(&mut Ui) + 'a) = Some(Box::new(header));
        /// The footer below the body; it is told whether the rail is collapsed.
        footer(footer: impl FnOnce(&mut Ui, bool) + 'a) = Some(Box::new(footer));
    }

    /// Shows the rail at the start of `ui`, taking its full height, and returns what happened.
    pub fn show(self, ui: &mut Ui, body: impl FnOnce(&mut RailUi<'_>)) -> NavigationRailResponse {
        let id = ui.make_persistent_id(self.id_salt);
        let theme = Theme::of(ui);
        let collapsed = *self.collapsed;
        let mut width = self.width.as_deref().copied().unwrap_or(RAIL_WIDTH);
        width = length_or(width, RAIL_WIDTH);
        width = width.clamp(self.min_width, self.max_width.max(self.min_width));
        let shown_width = if collapsed {
            RAIL_COLLAPSED_WIDTH
        } else {
            width
        };
        let available = finite_area(ui);
        let rect = Rect::from_min_size(available.min, vec2(shown_width, available.height()));
        ui.painter().rect_filled(rect, 0.0, theme.surface());
        let memory: RailMemory = memory::load(ui.ctx(), id).unwrap_or_default();
        arrow_keys(ui, &memory.order);
        let mut toggled = false;
        let members = crate::common::access::Members::of(ui);
        let mut rail = ui
            .scope_builder(
                UiBuilder::new()
                    .max_rect(rect)
                    .id_salt("rail")
                    .layout(egui::Layout::top_down(egui::Align::Min)),
                |ui| {
                    ui.set_min_size(rect.size());
                    // Header: the toggle stays 16 pixels from the start in both states.
                    ui.allocate_ui_with_layout(
                        vec2(rect.width(), 44.0), // min-height: 44px
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.add_space(16.0); // padding-inline-start: 16px
                            let (glyph, label) = if collapsed {
                                (Glyph::ChevronDoubleRight, "Expand navigation")
                            } else {
                                (Glyph::ChevronDoubleLeft, "Collapse navigation")
                            };
                            let toggle = ui.add(
                                Button::icon(glyph, label)
                                    .variant(Variant::Ghost)
                                    .size(Size::Sm),
                            );
                            let expanded = !collapsed;
                            crate::common::access::accesskit_node(
                                ui.ctx(),
                                toggle.id,
                                &mut |node| {
                                    node.set_expanded(expanded);
                                },
                            );
                            if toggle.clicked() {
                                toggled = true;
                            }
                            if !collapsed && let Some(header) = self.header {
                                ui.add_space(8.0 - ui.spacing().item_spacing.x); // gap: 8px
                                header(ui);
                            }
                        },
                    );
                    let mut footer_held = memory.footer.unwrap_or(FOOTER_HEIGHT);
                    // `padding: 8px` above and below what the footer held last frame.
                    let footer_height = self.footer.as_ref().map_or(0.0, |_| footer_held + 16.0);
                    let body_rect = Rect::from_min_max(
                        pos2(rect.min.x + 8.0, ui.cursor().min.y + 4.0), // padding: 4px 8px 12px
                        pos2(rect.max.x - 8.0, rect.max.y - footer_height - 12.0),
                    );
                    let mut response = NavigationRailResponse::default();
                    let mut order = Vec::new();
                    let mut expand_rail = false;
                    ui.scope_builder(
                        UiBuilder::new()
                            .max_rect(body_rect)
                            .layout(egui::Layout::top_down(egui::Align::Min)),
                        |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt(id.with("body"))
                                .auto_shrink([false, false])
                                .show_revealing(ui, |ui| {
                                    ui.spacing_mut().item_spacing.y = 2.0; // list gap: 2px
                                    let mut rail_ui = RailUi {
                                        ui,
                                        parent: id,
                                        collapsed,
                                        order: Vec::new(),
                                        response: NavigationRailResponse::default(),
                                        expand_rail: false,
                                        badges: Vec::new(),
                                    };
                                    body(&mut rail_ui);
                                    // The body's padding, where a badge hangs over its entry.
                                    let clip = body_rect.expand2(vec2(8.0, 4.0));
                                    rail_ui.paint_badges(clip.intersect(rect));
                                    order = rail_ui.order;
                                    response = rail_ui.response;
                                    expand_rail = rail_ui.expand_rail;
                                });
                        },
                    );
                    if let Some(footer) = self.footer {
                        let footer_rect = Rect::from_min_max(
                            pos2(rect.min.x, rect.max.y - footer_height),
                            rect.max,
                        );
                        ui.painter().hline(
                            footer_rect.x_range(),
                            footer_rect.min.y + 0.5,
                            Stroke::new(1.0, theme.border()),
                        );
                        let mut inner = if collapsed {
                            footer_rect.shrink2(vec2(4.0, 8.0)) // padding-inline: 4px
                        } else {
                            footer_rect.shrink2(vec2(12.0, 8.0)) // padding: 8px 12px
                        };
                        inner.set_height(FOOTER_HEIGHT);
                        inner = inner.translate(vec2(0.0, footer_rect.min.y + 8.0 - inner.min.y));
                        let held = ui.scope_builder(
                            UiBuilder::new().max_rect(inner).layout(if collapsed {
                                egui::Layout::left_to_right(egui::Align::Center)
                                    .with_main_align(egui::Align::Center)
                            } else {
                                egui::Layout::left_to_right(egui::Align::Center)
                            }),
                            |ui| footer(ui, collapsed),
                        );
                        let height = held.response.rect.height().max(FOOTER_HEIGHT);
                        if (height - footer_held).abs() > 0.5 {
                            ui.ctx().request_discard("navigation rail footer measured");
                        }
                        footer_held = height;
                    }
                    (response, order, expand_rail, footer_held)
                },
            )
            .inner;
        // Resize handle on the end edge of an expanded rail.
        if !collapsed && let Some(width_ref) = self.width {
            let handle_rect = Rect::from_min_size(
                pos2(rect.max.x - 5.0, rect.min.y), // inset-inline-end: -5px
                vec2(10.0, rect.height()),
            );
            let mut value = width;
            ui.scope_builder(UiBuilder::new().max_rect(handle_rect), |ui| {
                ui.add(
                    ResizeHandle::new(&mut value, Orientation::Horizontal)
                        .range(self.min_width..=self.max_width)
                        .extent(self.max_width)
                        .label("Resize navigation"),
                );
            });
            *width_ref = value;
        }
        if toggled || rail.2 {
            *self.collapsed = !collapsed;
            rail.0.collapsed_changed = true;
        }
        ui.data_mut(|data| {
            data.insert_temp(
                id,
                RailMemory {
                    order: rail.1.clone(),
                    footer: Some(rail.3),
                },
            )
        });
        let label = self.label;
        let landmark = ui.interact(rect, id, Sense::hover());
        members.join(&landmark);
        crate::common::access::accesskit_node(ui.ctx(), landmark.id, &mut |node| {
            node.set_role(Role::Navigation);
            node.set_label(label.as_str());
        });
        ui.advance_cursor_after_rect(rect);
        std::mem::take(&mut rail.0)
    }
}

/// Down and Up move to the next and previous link or group button, Home and End to the first
/// and last (RC-NAVIGATION-RAIL-1.5).
fn arrow_keys(ui: &Ui, order: &[Id]) {
    let Some((place, &focused)) = order
        .iter()
        .enumerate()
        .find(|(_, id)| ui.memory(|m| m.has_focus(**id)))
    else {
        return;
    };
    let keys = Group::line(Arrows::Vertical);
    let target = keys.target(ui, focused, place, order.len(), |_| true);
    if let Some(&target) = target.and_then(|target| order.get(target)) {
        ui.memory_mut(|m| m.request_focus(target));
    }
}
