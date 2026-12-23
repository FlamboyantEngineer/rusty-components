//! Breadcrumb: a location trail from the outermost container to the current page
//! (`specs/BREADCRUMB.md`).

use egui::{
    Align, CursorIcon, Id, Layout, Rect, Response, Role, Sense, Stroke, Ui, Vec2, WidgetInfo, pos2,
    vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::{
    Button, DropdownMenu, Glyph, MenuEntry, Variant,
    common::{focus_visible, paint_focus_halo},
    fit::{TOLERANCE, hold_arrows, kept_items, one_line, step_pressed, step_target},
    menu_entries::show_entries,
    overflow_list::CollapseFrom,
    tooltip::tooltip,
};

/// One crumb of a trail.
#[derive(Clone, Debug, PartialEq)]
pub struct Crumb {
    id: Option<String>,
    label: String,
    url: Option<String>,
    places: Vec<MenuEntry>,
}

impl Crumb {
    /// A crumb reading `label`.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            id: None,
            label: label.into(),
            url: None,
            places: Vec::new(),
        }
    }

    /// What activating it reports; its position in the trail without one.
    #[must_use]
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }

    /// The link it opens (RC-BREADCRUMB-1.3).
    #[must_use]
    pub fn url(mut self, url: impl Into<String>) -> Self {
        self.url = Some(url.into());
        self
    }

    /// A menu of the places beside it, after its link (RC-BREADCRUMB-1.8).
    #[must_use]
    pub fn places(mut self, places: Vec<MenuEntry>) -> Self {
        self.places = places;
        self
    }

    fn key(&self, index: usize) -> String {
        self.id.clone().unwrap_or_else(|| index.to_string())
    }
}

/// What a trail does when it runs out of room (`data-overflow`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BreadcrumbOverflow {
    /// Every crumb shrinks and cuts its label with an ellipsis. The default.
    #[default]
    Truncate,
    /// The middle crumbs that do not fit go to a menu after the first crumb (RC-BREADCRUMB-1.7).
    Menu,
}

/// What a trail did this frame.
#[derive(Debug)]
pub struct BreadcrumbResponse {
    /// The trail.
    pub response: Response,
    /// The id of the crumb or place activated this frame (RC-BREADCRUMB-1.3).
    pub action: Option<String>,
    /// Whether an overflow menu holds every middle crumb (`data-collapsed`).
    pub collapsed: bool,
}

/// A location trail: crumbs from the outermost container to the current page, the last one
/// current (RC-BREADCRUMB-1).
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// use rusty_components::{Breadcrumb, Crumb};
/// let trail = Breadcrumb::new(vec![
///     Crumb::new("Home").id("home"),
///     Crumb::new("Recipes").id("recipes"),
///     Crumb::new("Plum cake"),
/// ])
/// .show(ui);
/// if let Some(id) = trail.action { let _ = id; }
/// # });
/// ```
#[must_use = "show it with `.show(ui)`"]
pub struct Breadcrumb {
    crumbs: Vec<Crumb>,
    size: Size,
    overflow: BreadcrumbOverflow,
    separator: Option<Glyph>,
    enabled: bool,
    label: String,
}

/// One part of the drawn trail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Crumb(usize),
    Overflow,
}

impl Breadcrumb {
    /// A trail of `crumbs`, the last one the current page.
    pub fn new(crumbs: Vec<Crumb>) -> Self {
        Self {
            crumbs,
            size: Size::Md,
            overflow: BreadcrumbOverflow::Truncate,
            separator: Some(Glyph::ChevronRight),
            enabled: true,
            label: "Breadcrumbs".to_owned(),
        }
    }

    /// The type size: 11, 12, 13 and 14 px on 16, 20, 24 and 28 px lines (RC-BREADCRUMB-1.5).
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// What the trail does when it runs out of room.
    pub fn overflow(mut self, overflow: BreadcrumbOverflow) -> Self {
        self.overflow = overflow;
        self
    }

    /// The separator glyph between crumbs, or none (RC-BREADCRUMB-1.4).
    pub fn separator(mut self, separator: Option<Glyph>) -> Self {
        self.separator = separator;
        self
    }

    /// Disables every crumb and menu (RC-BREADCRUMB-2.3).
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Names the landmark; "Breadcrumbs" by default (RC-BREADCRUMB-2.1).
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    fn metrics(&self, theme: &Theme) -> (f32, f32) {
        let tokens = theme.tokens;
        match self.size {
            Size::Xs => (tokens.font_size_xs, 16.0),
            Size::Sm => (tokens.font_size_sm, 20.0),
            Size::Md => (tokens.font_size_md, 24.0),
            Size::Lg => (tokens.font_size, 28.0),
        }
    }

    /// Draws the trail in the available width.
    pub fn show(self, ui: &mut Ui) -> BreadcrumbResponse {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let enabled = self.enabled && ui.is_enabled();
        let (font_size, line) = self.metrics(&theme);
        let font = theme.font(font_size, Weight::Regular);
        let id = ui.make_persistent_id(("breadcrumb", &self.label));
        let count = self.crumbs.len();
        let last = count.saturating_sub(1);
        let available = ui.available_width();
        // .ui-breadcrumb__separator { margin: 0 4px }, a small (12 px) icon.
        let separator = if self.separator.is_some() {
            tokens.icon_size_sm + 8.0
        } else {
            0.0
        };
        let menu_button = tokens.control_height_xs;
        // .ui-breadcrumb__menu { margin-inline-start: 2px }
        let places_width = |crumb: &Crumb| {
            if crumb.places.is_empty() {
                0.0
            } else {
                menu_button + 2.0
            }
        };
        let labels: Vec<f32> = self
            .crumbs
            .iter()
            .map(|crumb| {
                crate::common::galley(ui, crumb.label.as_str(), font.clone())
                    .size()
                    .x
            })
            .collect();
        let after = |index: usize| if index < last { separator } else { 0.0 };
        let label_of = |index: usize| labels.get(index).copied().unwrap_or_default();
        let places = |index: usize| self.crumbs.get(index).map_or(0.0, places_width);
        let sizes: Vec<f32> = (0..count)
            .map(|index| label_of(index) + places(index) + after(index))
            .collect();
        let menu_mode = self.overflow == BreadcrumbOverflow::Menu && count >= 3;
        let visible: Vec<usize> = if menu_mode {
            let mut priorities = vec![0; count];
            if let Some(first) = priorities.first_mut() {
                *first = 1;
            }
            if let Some(last) = priorities.last_mut() {
                *last = 1;
            }
            kept_items(
                &sizes,
                &priorities,
                available,
                0.0,
                menu_button + separator,
                CollapseFrom::Start,
                2,
            )
        } else {
            (0..count).collect()
        };
        let hidden: Vec<usize> = (0..count).filter(|i| !visible.contains(i)).collect();
        let collapsed = menu_mode && hidden.len() == count - 2;
        let mut parts: Vec<Part> = Vec::new();
        for &index in &visible {
            parts.push(Part::Crumb(index));
            if index == 0 && !hidden.is_empty() {
                parts.push(Part::Overflow);
            }
        }
        // Labels shrink by their width when the parts do not fit (flex-shrink: 1): every crumb
        // while truncating, the first and the current ones once collapsed.
        let shrinks = |_index: usize| !menu_mode || collapsed;
        let fixed: f32 = parts
            .iter()
            .map(|part| match part {
                Part::Crumb(index) => places(*index) + after(*index),
                Part::Overflow => menu_button + separator,
            })
            .sum();
        let natural: f32 = visible.iter().map(|&index| label_of(index)).sum();
        let shrinkable: f32 = visible
            .iter()
            .filter(|&&index| shrinks(index))
            .map(|&index| label_of(index))
            .sum();
        let deficit = (fixed + natural - available).max(0.0);
        let scale = if deficit > TOLERANCE && shrinkable > 0.0 {
            ((shrinkable - deficit) / shrinkable).max(0.0)
        } else {
            1.0
        };
        let label_width = |index: usize| {
            if shrinks(index) {
                label_of(index) * scale
            } else {
                label_of(index)
            }
        };

        let crumb_id = |index: usize| id.with(("crumb", index));
        let focusable = |index: usize| index < last && visible.contains(&index) && enabled;
        let mut action = None;
        let mut focus_to = None;
        let layout = Layout::left_to_right(Align::Center);
        let row = ui.allocate_ui_with_layout(vec2(available, line), layout, |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for part in &parts {
                match *part {
                    Part::Crumb(index) => {
                        let Some(crumb) = self.crumbs.get(index) else {
                            continue;
                        };
                        let current = index == last;
                        let response = self.crumb(
                            ui,
                            crumb,
                            crumb_id(index),
                            label_width(index),
                            line,
                            current,
                            enabled,
                        );
                        if !current && response.clicked() {
                            if let Some(url) = &crumb.url {
                                crate::common::press::follow(ui, url);
                            }
                            action = Some(crumb.key(index));
                        }
                        if response.has_focus() {
                            hold_arrows(ui, &response);
                            let rtl = false;
                            if let Some(step) = step_pressed(ui, false, rtl) {
                                focus_to = step_target(step, index, count, focusable);
                            }
                        }
                        if !crumb.places.is_empty() {
                            ui.add_space(2.0);
                            let name = format!("Places beside {}", crumb.label);
                            let trigger = Button::icon(Glyph::ChevronDown, name)
                                .variant(Variant::Ghost)
                                .size(Size::Xs)
                                .enabled(enabled);
                            let (_, chosen) = DropdownMenu::from_button(trigger)
                                .size(Size::Sm)
                                .show(ui, |menu| show_entries(menu, &crumb.places));
                            if let Some(Some(id)) = chosen {
                                action = Some(id);
                            }
                        }
                        if index < last {
                            self.paint_separator(ui, separator, line, &theme);
                        }
                    }
                    Part::Overflow => {
                        let name = if hidden.len() == 1 {
                            "1 more item".to_owned()
                        } else {
                            format!("{} more items", hidden.len())
                        };
                        let trigger = Button::icon(Glyph::EllipsisHorizontal, name)
                            .variant(Variant::Ghost)
                            .size(Size::Xs)
                            .enabled(enabled);
                        let (_, chosen) =
                            DropdownMenu::from_button(trigger)
                                .size(Size::Sm)
                                .show(ui, |menu| {
                                    let entries: Vec<MenuEntry> = hidden
                                        .iter()
                                        .filter_map(|&index| Some((index, self.crumbs.get(index)?)))
                                        .map(|(index, crumb)| {
                                            let mut item = MenuEntry::item(
                                                crumb.key(index),
                                                crumb.label.as_str(),
                                            );
                                            if let Some(url) = &crumb.url {
                                                item = item.url(url.as_str());
                                            }
                                            item.into()
                                        })
                                        .collect();
                                    show_entries(menu, &entries)
                                });
                        if let Some(Some(id)) = chosen {
                            action = Some(id);
                        }
                        self.paint_separator(ui, separator, line, &theme);
                    }
                }
            }
        });
        if let Some(target) = focus_to {
            ui.memory_mut(|memory| memory.request_focus(crumb_id(target)));
        }
        let response = row.response;
        let name = self.label.clone();
        crate::common::access::widget_info(&response, &|| {
            WidgetInfo::labeled(Role::Navigation, enabled, &name)
        });
        BreadcrumbResponse {
            response,
            action,
            collapsed,
        }
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "a drawing step of one pass, split out for length: its arguments are that pass's state, not an API"
    )]
    fn crumb(
        &self,
        ui: &mut Ui,
        crumb: &Crumb,
        id: Id,
        width: f32,
        line: f32,
        current: bool,
        enabled: bool,
    ) -> Response {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let (font_size, _) = self.metrics(&theme);
        let font = theme.font(font_size, Weight::Regular);
        let active = enabled && !current;
        let color = if current {
            theme.text()
        } else if !enabled {
            theme.muted()
        } else {
            theme.accent_ink()
        };
        let (label, cut) = one_line(ui, &crumb.label, font, color, width + TOLERANCE);
        let size = vec2(label.size().x, line);
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        let sense = if active {
            Sense::click()
        } else {
            Sense::hover()
        };
        let response = crate::common::press::once(ui.interact(rect, id, sense));
        let text = crumb.label.clone();
        crate::common::access::widget_info(&response, &|| {
            let mut info = WidgetInfo::labeled(Role::Link, active, &text);
            if current {
                info.selected = Some(true);
            }
            info
        });
        let painter = ui.painter();
        let text_pos = pos2(rect.min.x, rect.center().y - label.size().y / 2.0);
        let underline = active && response.hovered();
        let label_width = label.size().x;
        painter.galley(text_pos, label, color);
        if underline {
            let y = text_pos.y + font_size + 2.0;
            painter.hline(
                rect.min.x..=rect.min.x + label_width,
                y,
                Stroke::new(1.0, color),
            );
        }
        if focus_visible(&response) {
            paint_focus_halo(painter, rect, rusty_theme::radius(tokens.radius_sm), &theme);
        }
        let mut response = response;
        // The full label shows in a tooltip only while the label is cut (RC-BREADCRUMB-2.5).
        if cut {
            response = tooltip(response, text);
        }
        if active {
            response.on_hover_cursor(CursorIcon::PointingHand)
        } else {
            response
        }
    }

    fn paint_separator(&self, ui: &mut Ui, width: f32, line: f32, theme: &Theme) {
        let Some(glyph) = self.separator else {
            return;
        };
        let (rect, _) = ui.allocate_exact_size(vec2(width, line), Sense::hover());
        let icon = theme.tokens.icon_size_sm;
        glyph.paint(
            ui.painter(),
            Rect::from_center_size(rect.center(), Vec2::splat(icon)),
            theme.muted(),
        );
    }
}
