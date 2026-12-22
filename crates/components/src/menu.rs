//! Menu items, dropdown menu, context menu, menubar and select (`specs/MENU.md`).

use crate::common::access::{accesskit_node, info_labeled, widget_info};
use egui::{
    Align2, Color32, Id, InnerResponse, Key, LayerId, Modifiers, Popup, PopupCloseBehavior, Rect,
    Response, Role, Sense, Ui, UiKind, UiStackInfo, Vec2, Widget, WidgetInfo, WidgetText,
    containers::menu::{MenuConfig, SubMenu},
    pos2,
    text::LayoutJob,
    vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::{
    Button, Glyph, Tone, Variant,
    common::{focus_visible, galley, overlay_frame, paint_focus_inset},
};

/// The width of the leading check or glyph column, with its gap.
const LEAD: f32 = 16.0 + 8.0;

/// One row of a menu: a command, a checkable option or a submenu trigger (RC-MENU-2).
#[must_use = "add it with `ui.add(item)` inside a menu"]
pub struct MenuItem {
    label: WidgetText,
    description: Option<String>,
    glyph: Option<Glyph>,
    shortcut: Option<String>,
    checked: Option<bool>,
    tone: Tone,
    submenu: bool,
    inset: bool,
    enabled: bool,
    size: Size,
    trailing: Option<String>,
    highlight: bool,
    chips: Vec<crate::Badge>,
    end_badge: Option<crate::Badge>,
    focusable_disabled: bool,
    check_at_end: bool,
}

impl MenuItem {
    /// A command row.
    pub fn new(label: impl Into<WidgetText>) -> Self {
        Self {
            label: label.into(),
            description: None,
            glyph: None,
            shortcut: None,
            checked: None,
            tone: Tone::Neutral,
            submenu: false,
            inset: false,
            enabled: true,
            size: Size::Md,
            trailing: None,
            highlight: false,
            chips: Vec::new(),
            end_badge: None,
            focusable_disabled: false,
            check_at_end: false,
        }
    }

    /// A small info badge after the label, such as "New" (RC-MENU-2.5).
    pub fn badge(mut self, badge: impl Into<String>) -> Self {
        self.chips.push(crate::Badge::new(badge).tone(Tone::Info));
        self
    }

    /// A chip after the label, drawn small: a badge of any tone, with its glyph, such as
    /// "Recommended" or a usage warning (RC-MENU-2.7). Chips follow one another.
    pub fn chip(mut self, chip: crate::Badge) -> Self {
        self.chips.push(chip.size(Size::Sm));
        self
    }

    /// Draws the check at the row's end instead of before the label, so a menu mixing checkable
    /// rows and plain ones starts every label at the same place (RC-MENU-2.8).
    pub fn check_at_end(mut self, at_end: bool) -> Self {
        self.check_at_end = at_end;
        self
    }

    /// Keeps a disabled row reachable by keyboard, so its description can be read
    /// (`focusableWhenDisabled`, RC-MENU-2.6); it still refuses presses.
    pub fn focusable_when_disabled(mut self, focusable: bool) -> Self {
        self.focusable_disabled = focusable;
        self
    }

    /// Draws the row highlighted whatever the pointer and focus, for a list whose focus stays
    /// elsewhere (a command palette's search field).
    pub(crate) fn highlighted(mut self, highlight: bool) -> Self {
        self.highlight = highlight;
        self
    }

    /// A muted second line under the label.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// A glyph before the label.
    pub fn glyph(mut self, glyph: Glyph) -> Self {
        self.glyph = Some(glyph);
        self
    }

    /// The keys that run the command, shown muted at the row's end, such as `"Ctrl+C"`.
    pub fn shortcut(mut self, shortcut: impl Into<String>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }

    /// Makes the row checkable: an accent check before the label while `checked`.
    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = Some(checked);
        self
    }

    /// Danger draws the row in the danger color, for destructive commands.
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// Starts the label where a glyph row's label starts, in a menu where other rows have one.
    pub fn inset(mut self, inset: bool) -> Self {
        self.inset = inset;
        self
    }

    /// Disables the row: dimmed, skipped by clicks.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// The row height: a control of `size`.
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// A badge at the row's end, such as a solid count (`trailing={<Badge …/>}`, RC-MENU-2.5).
    pub fn trailing_badge(mut self, badge: crate::Badge) -> Self {
        self.end_badge = Some(badge);
        self
    }

    /// Muted trailing text at the row's end, such as a count.
    pub fn trailing(mut self, trailing: impl Into<String>) -> Self {
        self.trailing = Some(trailing.into());
        self
    }

    fn submenu(mut self) -> Self {
        self.submenu = true;
        self
    }
}

impl Widget for MenuItem {
    fn ui(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let enabled = self.enabled && ui.is_enabled();
        let (padding_x, padding_y) = match self.size {
            Size::Xs | Size::Sm => (6.0, 1.0),
            Size::Md => (8.0, 2.0),
            Size::Lg => (10.0, 4.0),
        };
        let font = theme.control_font(self.size, Weight::Regular);
        let label = galley(ui, self.label.clone(), font);
        let description = self.description.as_ref().map(|text| {
            galley(
                ui,
                text.as_str(),
                theme.font(tokens.font_size_sm, Weight::Regular),
            )
        });
        let end_text = self
            .shortcut
            .as_ref()
            .or(self.trailing.as_ref())
            .map(|text| {
                galley(
                    ui,
                    text.as_str(),
                    theme.font(tokens.font_size_xs, Weight::Regular),
                )
            });
        // A checkable row with a glyph keeps both: the check, then the glyph (RC-MENU-2.4).
        let lead_check = self.checked.is_some() && !self.check_at_end;
        let both = self.glyph.is_some() && lead_check;
        let lead = if both {
            LEAD * 2.0
        } else if self.glyph.is_some() || lead_check || self.inset {
            LEAD
        } else {
            0.0
        };
        // `<Badge size="sm">` chips after the label, each after a space.
        let chip_sizes: Vec<Vec2> = self
            .chips
            .iter()
            .map(|chip| chip.desired_size(ui))
            .collect();
        let badge_width: f32 = chip_sizes.iter().map(|size| size.x + 6.0).sum();
        let arrow = if self.submenu { 14.0 + 8.0 } else { 0.0 };
        // `.ui-menu-item__check { order: 1 }`: a 16 px check and the row's 8 px gap.
        let end_check = if self.checked.is_some() && self.check_at_end {
            16.0 + 8.0
        } else {
            0.0
        };
        let end_badge_size = self.end_badge.as_ref().map(|badge| badge.desired_size(ui));
        let end_width = end_text.as_ref().map_or(0.0, |text| text.size().x + 24.0)
            + end_badge_size.map_or(0.0, |size| size.x + 24.0);
        let text_height = label.size().y
            + description
                .as_ref()
                .map_or(0.0, |description| description.size().y + 1.0);
        let height = self
            .size
            .control_height(tokens)
            .max(text_height + padding_y * 2.0);
        let content_width =
            lead + (label.size().x + badge_width).max(
                description
                    .as_ref()
                    .map_or(0.0, |description| description.size().x),
            ) + end_width
                + arrow
                + end_check;
        let width = content_width + padding_x * 2.0;
        let sense = if enabled {
            Sense::click()
        } else if self.focusable_disabled {
            Sense::FOCUSABLE | Sense::HOVER
        } else {
            Sense::hover()
        };
        // A justified menu layout stretches the row to the menu's width.
        let response = ui.allocate_response(vec2(width, height), sense);
        let rect = response.rect;
        widget_info(&response, &|| {
            let role = match self.checked {
                Some(_) => Role::MenuItemCheckBox,
                None => Role::MenuItem,
            };
            let mut info = WidgetInfo::labeled(role, enabled, self.label.text());
            info.selected = self.checked;
            info
        });
        if let Some(description) = &self.description {
            accesskit_node(ui.ctx(), response.id, &mut |node| {
                node.set_description(description.clone());
            });
        }
        // The row closes its menu itself: egui's own closing on a click knows the pointer only,
        // and closes on a press that chooses nothing as well (RC-MENU-3.2).
        if response.clicked()
            && !self.submenu
            && Level::of(ui).is_some_and(|level| level.close_on_select)
        {
            ui.close();
        }
        if !ui.is_rect_visible(rect) {
            return response;
        }
        let painter = ui.painter();
        let corner = rusty_theme::radius(tokens.radius_sm);
        let highlighted = enabled && (self.highlight || response.hovered() || response.has_focus());
        if response.is_pointer_button_down_on() && enabled {
            painter.rect_filled(rect, corner, theme.pressed());
        } else if highlighted {
            painter.rect_filled(rect, corner, theme.hover());
        }
        if focus_visible(&response) {
            paint_focus_inset(painter, rect, corner, &theme);
        }
        let base = if self.tone == Tone::Danger {
            tokens.danger.color()
        } else {
            theme.text()
        };
        let fade = |color: Color32| {
            if enabled {
                color
            } else {
                theme.disabled(color)
            }
        };
        let mut x = rect.min.x + padding_x;
        let top = rect.center().y - text_height / 2.0;
        let label_center_y = top + label.size().y / 2.0;
        let slot = |x: f32, side: f32| {
            Rect::from_center_size(pos2(x + 8.0, label_center_y), Vec2::splat(side))
        };
        if both {
            if self.checked == Some(true) {
                Glyph::Check.paint(painter, slot(x, 16.0), fade(theme.accent_ink()));
            }
            if let Some(glyph) = self.glyph {
                glyph.paint(painter, slot(x + LEAD, 16.0), fade(base));
            }
        } else if lead_check && self.checked == Some(true) {
            Glyph::Check.paint(painter, slot(x, 16.0), fade(theme.accent_ink()));
        } else if let Some(glyph) = self.glyph {
            glyph.paint(painter, slot(x, 16.0), fade(base));
        }
        x += lead;
        let label_width = label.size().x;
        painter.galley(pos2(x, top), label.clone(), fade(base));
        let mut chip_x = x + label_width + 6.0;
        for (chip, size) in self.chips.iter().zip(&chip_sizes) {
            let rect = Rect::from_min_size(pos2(chip_x, label_center_y - size.y / 2.0), *size);
            chip.paint(ui, rect);
            chip_x += size.x + 6.0;
        }
        if let Some(description) = description {
            let color = if highlighted { base } else { theme.muted() };
            painter.galley(
                pos2(x, top + label.size().y + 1.0),
                description,
                fade(color),
            );
        }
        let mut end = rect.max.x - padding_x;
        if end_check > 0.0 {
            if self.checked == Some(true) {
                let check =
                    Rect::from_center_size(pos2(end - 8.0, label_center_y), Vec2::splat(16.0));
                Glyph::Check.paint(painter, check, fade(theme.accent_ink()));
            }
            end -= end_check;
        }
        if self.submenu {
            let glyph_rect =
                Rect::from_center_size(pos2(end - 7.0, label_center_y), Vec2::splat(14.0));
            Glyph::ChevronRight.paint(painter, glyph_rect, fade(theme.muted()));
            end -= arrow;
        }
        if let (Some(badge), Some(size)) = (self.end_badge, end_badge_size) {
            let badge_rect =
                Rect::from_min_size(pos2(end - size.x, label_center_y - size.y / 2.0), size);
            badge.paint(ui, badge_rect);
            end -= size.x + 8.0;
        }
        if let Some(text) = end_text {
            let color = if highlighted { base } else { theme.muted() };
            let pos = Align2::RIGHT_CENTER
                .anchor_size(pos2(end, label_center_y), text.size())
                .min;
            painter.galley(pos, text, fade(color));
        }
        response
    }
}

/// What an open menu or submenu knows of itself while its rows are drawn, kept under its layer: a
/// row learns here that it is in a menu, and what choosing it does.
#[derive(Clone, Copy, Debug)]
struct Level {
    /// Choosing a row closes the menu, with every menu it opened from (RC-MENU-3.2).
    close_on_select: bool,
}

impl Level {
    fn new(close: PopupCloseBehavior) -> Self {
        Self {
            close_on_select: close == PopupCloseBehavior::CloseOnClick,
        }
    }

    fn id(layer: LayerId) -> Id {
        layer.id.with("rusty-components/menu-level")
    }

    /// The menu whose rows `ui` draws, if any.
    fn of(ui: &Ui) -> Option<Self> {
        ui.data(|data| data.get_temp(Self::id(ui.layer_id())))
    }

    /// Draws the rows of a menu's popup.
    fn show(self, ui: &mut Ui, size: Size, content: &mut dyn FnMut(&mut Menu<'_>)) {
        let id = Self::id(ui.layer_id());
        ui.data_mut(|data| data.insert_temp(id, self));
        content(&mut Menu::new(ui, size));
        ui.data_mut(|data| data.remove::<Self>(id));
    }
}

/// What a menu's content draws into: rows, separators, section headers and submenus. Every
/// method adds to the menu's [`Ui`], which [`Menu::ui`] gives for anything else.
pub struct Menu<'u> {
    ui: &'u mut Ui,
    size: Size,
}

impl<'u> Menu<'u> {
    fn new(ui: &'u mut Ui, size: Size) -> Self {
        ui.spacing_mut().item_spacing = vec2(0.0, 1.0);
        Self { ui, size }
    }

    /// Draws a menu in place, in its overlay frame, rather than in a popup: for menus that are
    /// always open, such as a lab or a pinned palette.
    pub fn show_inline<R>(ui: &mut Ui, size: Size, content: impl FnOnce(&mut Menu<'_>) -> R) -> R {
        let theme = Theme::of(ui);
        overlay_frame(&theme)
            .show(ui, |ui| {
                ui.set_width(220.0);
                ui.with_layout(egui::Layout::top_down_justified(egui::Align::Min), |ui| {
                    content(&mut Menu::new(ui, size))
                })
                .inner
            })
            .inner
    }

    /// A menu's rows drawn in place without its frame, filling the width of `ui`.
    pub(crate) fn rows<R>(ui: &mut Ui, size: Size, content: impl FnOnce(&mut Menu<'_>) -> R) -> R {
        ui.with_layout(egui::Layout::top_down_justified(egui::Align::Min), |ui| {
            content(&mut Menu::new(ui, size))
        })
        .inner
    }

    /// The menu's ui.
    pub fn ui(&mut self) -> &mut Ui {
        self.ui
    }

    /// Adds a row; returns its response, which reports the click that also closes the menu.
    pub fn add(&mut self, item: MenuItem) -> Response {
        self.ui.add(item.size(self.size))
    }

    /// Adds a command row.
    pub fn item(&mut self, label: impl Into<WidgetText>) -> Response {
        self.add(MenuItem::new(label))
    }

    /// Adds a checkable row bound to `checked`, which flips on click.
    pub fn checkbox(&mut self, checked: &mut bool, label: impl Into<WidgetText>) -> Response {
        let mut response = self.add(MenuItem::new(label).checked(*checked));
        if response.clicked() {
            *checked = !*checked;
            response.mark_changed();
        }
        response
    }

    /// Adds a row that picks `value` into `current`, checked while it is the current value.
    pub fn radio<T: PartialEq>(
        &mut self,
        current: &mut T,
        value: T,
        label: impl Into<WidgetText>,
    ) -> Response {
        let mut response = self.add(MenuItem::new(label).checked(*current == value));
        if response.clicked() && *current != value {
            *current = value;
            response.mark_changed();
        }
        response
    }

    /// A one-pixel border line between groups of rows.
    pub fn separator(&mut self) {
        let theme = Theme::of(self.ui);
        let rect = self
            .ui
            .allocate_response(vec2(0.0, 9.0), Sense::hover())
            .rect;
        self.ui.painter().hline(
            rect.x_range(),
            rect.center().y,
            egui::Stroke::new(1.0, theme.border()),
        );
    }

    /// A muted, strong header over a section of rows.
    pub fn section(&mut self, title: impl Into<String>) {
        let theme = Theme::of(self.ui);
        let text = galley(
            self.ui,
            title.into(),
            theme.font(theme.tokens.font_size_xs, Weight::Strong),
        );
        let response = self.ui.allocate_response(
            vec2(text.size().x + 16.0, text.size().y + 6.0),
            Sense::hover(),
        );
        let rect = response.rect;
        info_labeled(&response, Role::Heading, true, text.text());
        self.ui.painter().galley(
            pos2(rect.min.x + 8.0, rect.min.y + 4.0),
            text,
            theme.muted(),
        );
    }

    /// Info text at the head of a section, after its title or alone, such as what the section's
    /// choices trade: muted, wrapping at a reading width instead of widening the menu, and read
    /// as a label (`MenuSection` `description`, RC-MENU-2.9).
    pub fn description(&mut self, text: impl Into<String>) {
        let theme = Theme::of(self.ui);
        // `.ui-menu-section__description { max-width: 34ch }` at the xs size.
        let wrap = (self.ui.available_width() - 16.0).clamp(120.0, 240.0);
        let job = LayoutJob::simple(
            text.into(),
            theme.font(theme.tokens.font_size_xs, Weight::Regular),
            theme.muted(),
            wrap,
        );
        let text = self.ui.fonts_mut(|fonts| fonts.layout_job(job));
        // `.ui-menu-section__header { padding: 4px 8px 2px }`, 6px above a leading description.
        let response = self.ui.allocate_response(
            vec2(text.size().x + 16.0, text.size().y + 8.0),
            Sense::hover(),
        );
        let rect = response.rect;
        info_labeled(&response, Role::Label, true, text.text());
        self.ui.painter().galley(
            pos2(rect.min.x + 8.0, rect.min.y + 5.0),
            text,
            theme.muted(),
        );
    }

    /// A row that opens a submenu to its side while hovered or chosen.
    pub fn submenu<R>(
        &mut self,
        item: MenuItem,
        content: impl FnOnce(&mut Menu<'_>) -> R,
    ) -> (Response, Option<R>) {
        let mut content = Some(content);
        let mut inner = None;
        let response = self.submenu_dyn(item, &mut |menu| {
            inner = content.take().map(|content| content(menu));
        });
        (response, inner)
    }

    /// [`Menu::submenu`]'s body, compiled once.
    fn submenu_dyn(&mut self, item: MenuItem, content: &mut dyn FnMut(&mut Menu<'_>)) -> Response {
        let size = self.size;
        let enabled = item.enabled;
        let response = self.ui.add(item.size(size).submenu());
        // egui asks the response, which knows the ui's state but not the row's own.
        if !enabled {
            return response;
        }
        let theme = Theme::of(self.ui);
        let level = Level::of(self.ui).unwrap_or(Level {
            close_on_select: true,
        });
        SubMenu::new()
            .config(menu_config(theme))
            .show(self.ui, &response, |ui| {
                // A submenu aligns either its first or its last row with the trigger.
                // Fit the larger of those spans so the popup can flip to either side
                // without falling back over the parent. As for .ui-menu-popover, keep
                // 8 px clear of the window edge. Only the far side's 4 px padding and
                // border add to the rows: the near side's sits beside the trigger row.
                let window = ui.ctx().content_rect();
                let span = (window.bottom() - response.rect.top())
                    .max(response.rect.bottom() - window.top());
                let room = (span - 8.0 - 5.0).max(ui.spacing().interact_size.y);
                // The popup's first pass is capped at egui's default area height (400).
                ui.set_max_height(room);
                egui::ScrollArea::vertical()
                    .max_height(room)
                    .show(ui, |ui| level.show(ui, size, content));
            });
        response
    }
}

/// The style menus open with: egui's popup frame drawn as an overlay frame.
fn menu_style(theme: Theme) -> impl Fn(&mut egui::Style) + Send + Sync + 'static {
    move |style: &mut egui::Style| {
        egui::containers::menu::menu_style(style);
        style.spacing.menu_margin = egui::Margin::same(4);
        style.visuals.window_fill = theme.raised();
        style.visuals.window_stroke = egui::Stroke::new(1.0, theme.border());
        style.visuals.menu_corner_radius = rusty_theme::radius(theme.tokens.radius);
        style.visuals.popup_shadow = rusty_theme::shadow(&theme);
    }
}

/// Shows a menu popup under `anchor` if it is open; `toggle` is a click that opens or closes it.
fn show_menu<R>(
    ui: &Ui,
    popup: Popup<'_>,
    size: Size,
    min_width: f32,
    content: impl FnOnce(&mut Menu<'_>) -> R,
) -> Option<InnerResponse<R>> {
    show_menu_closing(
        ui,
        popup,
        (size, min_width),
        PopupCloseBehavior::CloseOnClick,
        content,
    )
}

/// [`show_menu`] with what closes it: choosing a row as well as a click outside
/// ([`PopupCloseBehavior::CloseOnClick`]), or a click outside alone.
pub(crate) fn show_menu_closing<R>(
    ui: &Ui,
    popup: Popup<'_>,
    sizes: (Size, f32),
    close: PopupCloseBehavior,
    content: impl FnOnce(&mut Menu<'_>) -> R,
) -> Option<InnerResponse<R>> {
    show_menu_placed(ui, popup, sizes, close, (4.0, 1.0), content)
}

/// [`show_menu_closing`] `gap` pixels from its anchor, its frame and rows at `opacity`.
pub(crate) fn show_menu_placed<R>(
    ui: &Ui,
    popup: Popup<'_>,
    sizes: (Size, f32),
    close: PopupCloseBehavior,
    look: (f32, f32),
    content: impl FnOnce(&mut Menu<'_>) -> R,
) -> Option<InnerResponse<R>> {
    let mut content = Some(content);
    let mut inner = None;
    let response = show_menu_placed_dyn(ui, popup, sizes, close, look, &mut |menu| {
        inner = content.take().map(|content| content(menu));
    })?;
    inner.map(|inner| InnerResponse::new(inner, response))
}

/// [`show_menu_placed`]'s body, compiled once: egui's generic popup and scroll area are not
/// copied per menu.
fn show_menu_placed_dyn(
    ui: &Ui,
    popup: Popup<'_>,
    (size, min_width): (Size, f32),
    close: PopupCloseBehavior,
    (gap, opacity): (f32, f32),
    content: &mut dyn FnMut(&mut Menu<'_>),
) -> Option<Response> {
    if closed_by_escape(&popup) {
        return None;
    }
    let theme = Theme::of(ui);
    // The popover scrolls a menu taller than the room on the side it opens
    // (`.ui-menu-popover { overflow: auto }`): the side of its anchor with more room, 8 px clear of
    // the window's edge, less the frame's 4 px padding and border. Measured from the anchor, not
    // from where the menu stands, which depends on its height in turn (RC-MENU-1.2).
    let window = ui.ctx().content_rect();
    let side = popup.get_anchor_rect().map_or(window.height(), |anchor| {
        (window.bottom() - anchor.bottom()).max(anchor.top() - window.top()) - gap
    });
    let room = (side - 8.0 - 10.0).max(ui.spacing().interact_size.y * 3.0);
    menu_popup(
        popup,
        overlay_frame(&theme).multiply_with_opacity(opacity),
        theme,
    )
    .close_behavior(outside(close))
    .gap(gap)
    .show(|ui| {
        ui.multiply_opacity(opacity);
        ui.set_min_width(min_width);
        // The popup's first pass is capped at egui's default area height (400).
        ui.set_max_height(room);
        egui::ScrollArea::vertical()
            .max_height(room)
            .auto_shrink([true, true])
            .show(ui, |ui| {
                ui.set_min_width(min_width);
                Level::new(close).show(ui, size, content);
            });
    })
    .map(|inner| inner.response)
}

/// Where a menu that grows its anchor's band draws: ui-components' dock user menu over a panel
/// that holds it (`.ui-dock-panel-user-menu__popover:not([data-compact])`).
pub(crate) struct Band {
    /// What it may draw in: the panel above the anchor, so it never covers the anchor.
    pub(crate) clip: Rect,
    /// Its rows' height at most before they scroll: the room left in the panel.
    pub(crate) room: f32,
    /// How far it is open, from 0 to 1; it fades with it.
    pub(crate) openness: f32,
}

/// A menu popup drawn as the band above its anchor grown upward: the panel's surface, a top
/// line and no corners or shadow, clipped to `band.clip` and faded to `band.openness`. The
/// caller places it (`gap`) to make it rise.
pub(crate) fn show_menu_band(
    ui: &Ui,
    popup: Popup<'_>,
    (size, min_width): (Size, f32),
    band: &Band,
    content: &mut dyn FnMut(&mut Menu<'_>),
) -> Option<Response> {
    if closed_by_escape(&popup) {
        return None;
    }
    let theme = Theme::of(ui);
    menu_popup(popup, egui::Frame::NONE, theme)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| band_body(ui, theme, (size, min_width), band, content))
        .map(|inner| inner.response)
}

/// A band menu leaving: drawn at `top_left` without taking input, as the popover still draws
/// while `[data-exiting]` plays.
pub(crate) fn show_menu_band_leaving(
    ctx: &egui::Context,
    id: Id,
    top_left: egui::Pos2,
    (size, min_width): (Size, f32),
    band: &Band,
    content: &mut dyn FnMut(&mut Menu<'_>),
) {
    let theme = Theme::of_ctx(ctx);
    egui::Area::new(id)
        .order(egui::Order::Foreground)
        .fixed_pos(top_left)
        .interactable(false)
        .sizing_pass(false)
        .fade_in(false)
        .show(ctx, |ui| {
            menu_style(theme)(ui.style_mut());
            band_body(ui, theme, (size, min_width), band, content);
        });
}

/// The band's surface, rows and top line.
fn band_body(
    ui: &mut Ui,
    theme: Theme,
    (size, min_width): (Size, f32),
    band: &Band,
    content: &mut dyn FnMut(&mut Menu<'_>),
) {
    ui.shrink_clip_rect(band.clip);
    ui.multiply_opacity(band.openness);
    // `border-block-start: 1px` over the menu's 4 px padding.
    let margin = egui::Margin {
        left: 4,
        right: 4,
        top: 5,
        bottom: 4,
    };
    let rect = egui::Frame::new()
        .fill(theme.surface())
        .inner_margin(margin)
        .show(ui, |ui| {
            ui.set_min_width(min_width);
            ui.set_max_width(min_width);
            egui::ScrollArea::vertical()
                .max_height(band.room.max(ui.spacing().interact_size.y))
                .auto_shrink([true, true])
                .show(ui, |ui| {
                    ui.set_min_width(min_width);
                    Level::new(PopupCloseBehavior::CloseOnClick).show(ui, size, content);
                });
        })
        .response
        .rect;
    ui.painter().hline(
        rect.x_range(),
        rect.top() + 0.5,
        egui::Stroke::new(1.0, theme.border()),
    );
}

/// A menu popup's frame, style and the menu tag egui's menus read.
fn menu_popup(popup: Popup<'_>, frame: egui::Frame, theme: Theme) -> Popup<'_> {
    popup.frame(frame).style(menu_style(theme)).info(
        UiStackInfo::new(UiKind::Menu)
            .with_tag_value(MenuConfig::MENU_CONFIG_TAG, menu_config(theme)),
    )
}

/// Closes an open menu on Escape before it draws, and takes the key: egui's popup would leave it
/// for the dialog around the menu, which then closed as well (RC-OVERLAY-2.1).
fn closed_by_escape(popup: &Popup<'_>) -> bool {
    let ctx = popup.ctx();
    let escape =
        popup.is_open() && ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));
    if escape {
        Popup::close_id(ctx, popup.get_id());
        ctx.request_repaint();
    }
    escape
}

/// The style of our menus, closed by egui on a click outside only: a chosen row closes its menu.
fn menu_config(theme: Theme) -> MenuConfig {
    MenuConfig::new()
        .style(menu_style(theme))
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
}

/// The clicks egui closes a menu on: never one on the menu itself, whose rows decide.
fn outside(close: PopupCloseBehavior) -> PopupCloseBehavior {
    match close {
        PopupCloseBehavior::CloseOnClick => PopupCloseBehavior::CloseOnClickOutside,
        other => other,
    }
}

/// A context menu popup (by pointer or keys), at least 180 px wide, compiled once.
fn show_context_dyn(
    popup: Popup<'_>,
    ctx: &egui::Context,
    content: &mut dyn FnMut(&mut Menu<'_>),
) -> Option<Response> {
    if closed_by_escape(&popup) {
        return None;
    }
    let theme = Theme::of_ctx(ctx);
    menu_popup(popup, overlay_frame(&theme), theme)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_min_width(180.0);
            Level::new(PopupCloseBehavior::CloseOnClick).show(ui, Size::Md, content);
        })
        .map(|inner| inner.response)
}

/// A button that opens a menu under it (RC-MENU-3). The trigger shows as selected while the
/// menu is open.
#[must_use = "show it with `.show(ui, |menu| ...)`"]
pub struct DropdownMenu {
    trigger: Button,
    size: Size,
    chevron: bool,
    close_on_select: bool,
}

impl DropdownMenu {
    /// A menu opened by a secondary button labelled `label`, with a chevron.
    pub fn new(label: impl Into<WidgetText>) -> Self {
        Self::from_button(Button::new(label))
    }

    /// A menu opened by `trigger`, drawn as given; an icon button makes a "more" menu.
    pub fn from_button(trigger: Button) -> Self {
        Self {
            trigger,
            size: Size::Md,
            chevron: true,
            close_on_select: true,
        }
    }

    /// The size of the menu's rows.
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// Whether a labelled trigger ends in a chevron; on by default.
    pub fn chevron(mut self, chevron: bool) -> Self {
        self.chevron = chevron;
        self
    }

    /// Whether choosing a row closes the menu (`shouldCloseOnSelect`); on by default. Turn it
    /// off for a menu of options the reader turns on and off one after another (RC-MENU-3.4).
    pub fn close_on_select(mut self, close_on_select: bool) -> Self {
        self.close_on_select = close_on_select;
        self
    }

    /// Shows the trigger, and the menu while open. Returns the trigger's response and, while the
    /// menu is open, what `content` returned.
    pub fn show<R>(
        self,
        ui: &mut Ui,
        content: impl FnOnce(&mut Menu<'_>) -> R,
    ) -> (Response, Option<R>) {
        let popup_id = ui.next_auto_id().with("popup");
        let open = Popup::is_id_open(ui.ctx(), popup_id);
        let mut trigger = self.trigger.selected(open);
        if self.chevron && !trigger.is_icon_only() {
            // `.ui-dropdown-menu__caret` turns half a turn while open (RC-MENU-3.5).
            trigger = trigger.end_glyph(Glyph::ChevronDown).turned(open);
        }
        let response = ui.add(trigger);
        let close = if self.close_on_select {
            PopupCloseBehavior::CloseOnClick
        } else {
            PopupCloseBehavior::CloseOnClickOutside
        };
        let inner = show_menu_closing(
            ui,
            Popup::menu(&response),
            (self.size, 180.0),
            close,
            content,
        );
        (response, inner.map(|inner| inner.inner))
    }
}

/// Opens a menu at the pointer when `response` is right-clicked (RC-MENU-4).
pub fn context_menu<R>(response: &Response, content: impl FnOnce(&mut Menu<'_>) -> R) -> Option<R> {
    let mut content = Some(content);
    let mut inner = None;
    show_context_dyn(Popup::context_menu(response), &response.ctx, &mut |menu| {
        inner = content.take().map(|content| content(menu));
    })?;
    inner
}

/// Consumes either keyboard shortcut for the focused item's context menu.
pub(crate) fn context_menu_shortcut(response: &Response, focused: bool) -> bool {
    focused
        && response.ctx.input_mut(|input| {
            input.consume_key(Modifiers::SHIFT, Key::F10)
                || input.consume_key(Modifiers::NONE, Key::Menu)
        })
}

pub(crate) fn keyed_context_menu_id(response: &Response) -> egui::Id {
    response.id.with("keyed-menu")
}

/// The context menu of `response` opened from the keyboard (Shift+F10): below it rather than at
/// the pointer; `open` opens it this pass (RC-MENU-4).
pub(crate) fn keyed_context_menu<R>(
    response: &Response,
    open: bool,
    content: impl FnOnce(&mut Menu<'_>) -> R,
) -> Option<R> {
    let mut content = Some(content);
    let mut inner = None;
    let popup = Popup::menu(response)
        .id(keyed_context_menu_id(response))
        .open_memory(open.then_some(egui::containers::SetOpenCommand::Bool(true)));
    show_context_dyn(popup, &response.ctx, &mut |menu| {
        inner = content.take().map(|content| content(menu));
    })?;
    inner
}

/// The context menu of `response`, opened by the pointer (a secondary click, at the pointer) or,
/// while `focused`, by Shift+F10 or the Context Menu key (below it), which it consumes
/// (RC-MENU-4). While neither menu is open and nothing opens one it returns at once, so `content`
/// (and the entries it builds) runs only while a menu is shown. Returns what `content` returned
/// while a menu is open.
#[cfg(feature = "data-views")]
pub(crate) fn context_menu_keyed<R>(
    response: &Response,
    focused: bool,
    mut content: impl FnMut(&mut Menu<'_>) -> R,
) -> Option<R> {
    let ctx = &response.ctx;
    let keyed_id = keyed_context_menu_id(response);
    let open_keys = context_menu_shortcut(response, focused);
    let pointer_open = Popup::is_id_open(ctx, Popup::default_response_id(response));
    let keyed_open = Popup::is_id_open(ctx, keyed_id);
    if !(response.secondary_clicked() || open_keys || pointer_open || keyed_open) {
        return None;
    }
    let by_pointer = context_menu(response, &mut content);
    let by_keys = keyed_context_menu(response, open_keys, &mut content);
    match (by_pointer, by_keys) {
        (Some(chosen), _) | (None, Some(chosen)) => Some(chosen),
        (None, None) => None,
    }
}

/// A row of menus, as at the top of a window: hovering another title while one menu is open
/// switches to it (RC-MENU-5).
#[derive(Default)]
#[must_use = "show it with `.show(ui, |bar| ...)`"]
pub struct Menubar {}

impl Menubar {
    /// An empty bar.
    pub fn new() -> Self {
        Self::default()
    }

    /// Shows the bar; `content` adds its menus with [`MenubarUi::menu`].
    pub fn show<R>(
        self,
        ui: &mut Ui,
        content: impl FnOnce(&mut MenubarUi<'_>) -> R,
    ) -> InnerResponse<R> {
        let bar_id = ui.next_auto_id().with("menubar");
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            content(&mut MenubarUi { ui, bar_id })
        })
    }
}

/// What a [`Menubar`]'s content adds its menus to.
pub struct MenubarUi<'u> {
    ui: &'u mut Ui,
    bar_id: Id,
}

impl MenubarUi<'_> {
    /// A menu titled `title`.
    pub fn menu<R>(
        &mut self,
        title: impl Into<WidgetText>,
        content: impl FnOnce(&mut Menu<'_>) -> R,
    ) -> Option<R> {
        let ui = &mut *self.ui;
        let popup_id = ui.next_auto_id().with("popup");
        let open = Popup::is_id_open(ui.ctx(), popup_id);
        let response = ui.add(
            Button::new(title)
                .variant(Variant::Ghost)
                .size(Size::Sm)
                .selected(open),
        );
        let mut popup = Popup::menu(&response);
        let open_in_bar: Option<Id> = ui.data(|data| data.get_temp(self.bar_id));
        if response.hovered()
            && !response.clicked()
            && let Some(other) = open_in_bar
            && other != popup_id
            && Popup::is_id_open(ui.ctx(), other)
        {
            Popup::close_id(ui.ctx(), other);
            popup = popup.open_memory(Some(egui::SetOpenCommand::Bool(true)));
        }
        let inner = show_menu(ui, popup, Size::Md, 180.0, content);
        if inner.is_some() {
            ui.data_mut(|data| data.insert_temp(self.bar_id, popup_id));
        }
        inner.map(|inner| inner.inner)
    }
}

/// A dropdown that picks one of `options` into `current`: a button showing the current option's
/// label, and a list of the options with a check on the current one (RC-SELECT-1).
#[must_use = "add it with `ui.add(select)`"]
pub struct Select<'a, T: PartialEq + Clone> {
    current: &'a mut T,
    options: Vec<(T, String)>,
    size: Size,
    width: Option<f32>,
    placeholder: String,
}

impl<'a, T: PartialEq + Clone> Select<'a, T> {
    /// A dropdown over `options`, picking into `current`.
    pub fn new<L: Into<String>>(
        current: &'a mut T,
        options: impl IntoIterator<Item = (T, L)>,
    ) -> Self {
        Self {
            current,
            options: options
                .into_iter()
                .map(|(value, label)| (value, label.into()))
                .collect(),
            size: Size::Md,
            width: None,
            placeholder: "Select…".to_owned(),
        }
    }

    /// The control size.
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// The button's width; the widest option's by default, so picking never resizes it.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// What the button shows when `current` is none of the options.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = placeholder.into();
        self
    }
}

impl<T: PartialEq + Clone> Widget for Select<'_, T> {
    fn ui(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let popup_id = ui.next_auto_id().with("popup");
        let open = Popup::is_id_open(ui.ctx(), popup_id);
        let selected = self.options.iter().find(|(value, _)| value == self.current);
        let shown = selected.map_or(self.placeholder.as_str(), |(_, label)| label.as_str());
        let font = theme.control_font(self.size, Weight::Regular);
        let widest = self
            .options
            .iter()
            .map(|(_, label)| label.as_str())
            .chain([self.placeholder.as_str()])
            .map(|label| galley(ui, label, font.clone()).size().x)
            .fold(0.0, f32::max);
        let icon = self.size.icon_size(tokens);
        let padding = 10.0;
        let width = self.width.unwrap_or(widest + 6.0 + icon + padding * 2.0);
        let height = self.size.control_height(tokens);
        let (rect, mut response) = ui.allocate_exact_size(
            vec2(width, height),
            if ui.is_enabled() {
                Sense::click()
            } else {
                Sense::hover()
            },
        );
        widget_info(&response, &|| {
            let mut info = WidgetInfo::labeled(Role::ComboBox, ui.is_enabled(), shown);
            info.current_text_value = Some(shown.to_owned());
            info
        });
        if ui.is_rect_visible(rect) {
            let painter = ui.painter();
            let corner = rusty_theme::radius(tokens.radius);
            let enabled = ui.is_enabled();
            let fill = if open || response.hovered() {
                Theme::mix(theme.surface(), theme.text(), tokens.tint_subtle)
            } else {
                theme.surface()
            };
            let fade = |color: Color32| {
                if enabled {
                    color
                } else {
                    theme.disabled(color)
                }
            };
            painter.rect(
                rect,
                corner,
                fade(fill),
                egui::Stroke::new(1.0, fade(if open { theme.focus() } else { theme.border() })),
                egui::StrokeKind::Inside,
            );
            let text = galley(ui, shown, font);
            let color = if selected.is_some() {
                theme.text()
            } else {
                theme.muted()
            };
            let pos = Align2::LEFT_CENTER
                .anchor_size(pos2(rect.min.x + padding, rect.center().y), text.size())
                .min;
            painter
                .with_clip_rect(rect.shrink2(vec2(padding, 0.0)))
                .galley(pos, text, fade(color));
            let glyph_rect = Rect::from_center_size(
                pos2(rect.max.x - padding - icon / 2.0, rect.center().y),
                Vec2::splat(icon),
            );
            Glyph::ChevronDown.paint(painter, glyph_rect, fade(theme.muted()));
            if focus_visible(&response) {
                crate::common::paint_focus_halo(painter, rect, corner, &theme);
            }
        }
        let size = self.size;
        let picked = show_menu(ui, Popup::menu(&response), size, rect.width(), |menu| {
            let mut picked = None;
            for (value, label) in &self.options {
                let row = menu.add(MenuItem::new(label.as_str()).checked(value == self.current));
                if row.clicked() {
                    picked = Some(value.clone());
                }
            }
            picked
        })
        .and_then(|inner| inner.inner);
        if let Some(value) = picked
            && *self.current != value
        {
            *self.current = value;
            response.mark_changed();
        }
        response
    }
}

#[cfg(all(test, feature = "data-views"))]
mod tests {
    use std::cell::Cell;

    use egui::Key;
    use egui_kittest::{Harness, kittest::Queryable as _};

    use super::*;

    // RC-MENU-4: Shift+F10 on the focused widget opens its menu; while no menu is open the
    // entries are never built.
    #[test]
    fn keyed_context_menu_builds_entries_only_while_open() {
        let built = Cell::new(0);
        let mut harness = Harness::new_ui(|ui| {
            let target = ui.button("Target");
            context_menu_keyed(&target, target.has_focus(), |menu| {
                built.set(built.get() + 1);
                menu.item("Rename");
            });
        });
        harness.run();
        assert_eq!(built.get(), 0, "a closed menu builds nothing");
        harness.get_by_label("Target").focus();
        harness.run();
        assert_eq!(built.get(), 0);
        harness.key_press_modifiers(egui::Modifiers::SHIFT, Key::F10);
        harness.run();
        assert!(built.get() > 0);
        assert!(harness.query_by_label("Rename").is_some());
    }
}
