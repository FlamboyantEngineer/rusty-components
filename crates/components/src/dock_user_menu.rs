//! The signed-in person's menu at the foot of a [`crate::DockPanel`], after ui-components'
//! `DockPanelUserMenu` and `DockPanelUserAppearance` (specs/DOCK-PANEL.md, RC-DOCK-PANEL-5).

use egui::{
    Align2, CornerRadius, Id, ImageSource, Popup, PopupCloseBehavior, Rect, RectAlign, Response,
    Role, Sense, Stroke, StrokeKind, Ui, Vec2, Widget, WidgetInfo,
    epaint::text::{LayoutJob, TextFormat, TextWrapping},
    pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::common::{focus_visible, galley, paint_focus_halo, paint_focus_inset};
use crate::glyph::Glyph;
use crate::menu::{
    Band, Menu, Trigger, note_item, show_menu_band, show_menu_band_leaving, show_menu_placed,
};
use crate::motion::{self, Ease};
use crate::people::{Avatar, AvatarVariant};
use crate::strings;
use crate::tooltip::tooltip;

/// The foot's height under its top border, expanded: 8 px above and below a 24 px button.
pub(crate) const FOOT: f32 = 40.0;
/// The foot's length in the collapsed rail: 4 px above a 32 px avatar.
pub(crate) const RAIL_FOOT: f32 = 36.0;

/// The id of the flag an appearance row sets to keep its menu open after a press.
fn keep_open_id() -> Id {
    Id::unique("rusty-dock-user-menu-keep-open")
}

/// An appearance a [`DockUserAppearance`] row picks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AppearanceMode {
    /// The light theme.
    Light,
    /// The dark theme.
    Dark,
    /// The system's theme. The default.
    #[default]
    System,
}

impl AppearanceMode {
    /// Every mode, in the row's order.
    pub const ALL: [Self; 3] = [Self::Light, Self::Dark, Self::System];

    /// The mode's name, as labs print it (`data-mode`).
    pub fn name(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
            Self::System => "system",
        }
    }

    /// The mode's button name (`appearanceMode`).
    pub fn label(self) -> &'static str {
        match self {
            Self::Light => "Light appearance",
            Self::Dark => "Dark appearance",
            Self::System => "System appearance",
        }
    }

    /// The mode's tooltip (`appearanceModeName`).
    pub fn title(self) -> &'static str {
        match self {
            Self::Light => "Light",
            Self::Dark => "Dark",
            Self::System => "System",
        }
    }

    /// `theme-light`, `theme-dark` and `theme-system`: sun, moon and desktop.
    fn glyph(self) -> Glyph {
        match self {
            Self::Light => Glyph::Sun,
            Self::Dark => Glyph::Moon,
            Self::System => Glyph::ComputerDesktop,
        }
    }
}

/// The signed-in person at the foot of a [`crate::DockPanel`]: their avatar, name and description
/// with a caret, opening their menu above the whole foot, as wide as the panel (RC-DOCK-PANEL-5).
/// Add it with [`crate::DockPanel::user_menu`].
#[must_use = "add it with `DockPanel::user_menu`"]
pub struct DockUserMenu<'a> {
    name: String,
    description: Option<String>,
    image: Option<ImageSource<'static>>,
    initials: Option<String>,
    color_key: Option<String>,
    badge: Option<String>,
    label: Option<String>,
    menu_label: Option<String>,
    content: Box<dyn FnOnce(&mut Menu<'_>) + 'a>,
}

impl<'a> DockUserMenu<'a> {
    /// The menu of the person called `name`, whose rows `content` adds.
    pub fn new(name: impl Into<String>, content: impl FnOnce(&mut Menu<'_>) + 'a) -> Self {
        Self {
            name: name.into(),
            description: None,
            image: None,
            initials: None,
            color_key: None,
            badge: None,
            label: None,
            menu_label: None,
            content: Box::new(content),
        }
    }

    /// A short line after the name, such as the person's role, in small capitals.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// The avatar's picture; without one it draws the initials.
    pub fn image(mut self, image: impl Into<ImageSource<'static>>) -> Self {
        self.image = Some(image.into());
        self
    }

    /// Initials instead of the ones derived from the name.
    pub fn initials(mut self, initials: impl Into<String>) -> Self {
        self.initials = Some(initials.into());
        self
    }

    /// The key of the avatar's color slot instead of the name.
    pub fn color_key(mut self, key: impl Into<String>) -> Self {
        self.color_key = Some(key.into());
        self
    }

    /// A short text on the avatar's bottom end corner while expanded, such as a location mark.
    pub fn badge(mut self, badge: impl Into<String>) -> Self {
        self.badge = Some(badge.into());
        self
    }

    /// The button's accessible name; by default its name and description, and in the rail
    /// `Account menu for <name>`.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// The menu's accessible name ("Account actions" by default).
    pub fn menu_label(mut self, label: impl Into<String>) -> Self {
        self.menu_label = Some(label.into());
        self
    }

    /// Whether the menu of the panel `panel` is open.
    pub fn is_open(ctx: &egui::Context, panel: Id) -> bool {
        Popup::is_id_open(ctx, popup_id(panel))
    }

    /// Draws the foot's button in `root` (the menu's anchor, under the foot's border) and the
    /// menu while open. Returns whether a press opened the menu from a rail that may expand.
    pub(crate) fn show(self, ui: &Ui, panel: Id, root: egui::Rect, placement: Placement) -> bool {
        let theme = Theme::of(ui);
        let ctx = ui.ctx().clone();
        let popup_id = popup_id(panel);
        let open = Popup::is_id_open(&ctx, popup_id);
        let compact = placement.compact;
        let button_rect = if compact {
            egui::Rect::from_center_size(root.center(), Vec2::splat(32.0))
        } else {
            root.shrink2(vec2(12.0, 8.0))
        };
        let mut response = ui.interact(button_rect, popup_id.with("button"), Sense::click());
        let name = match (&self.label, compact, &self.description) {
            (Some(label), _, _) => label.clone(),
            (None, true, _) => strings::user_menu_for(&self.name),
            (None, false, Some(description)) => format!("{} {description}", self.name),
            (None, false, None) => self.name.clone(),
        };
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
        ctx.accesskit_node_builder(response.id, |node| {
            node.set_role(Role::Button);
            node.set_has_popup(egui::accesskit::HasPopup::Menu);
            node.set_expanded(open);
        });
        if compact && !open {
            response = tooltip(response, self.name.as_str());
        }
        self.paint_button(ui, button_rect, compact, open, &theme);
        if focus_visible(&response) {
            paint_focus_halo(
                ui.painter(),
                button_rect,
                rusty_theme::radius(theme.tokens.radius),
                &theme,
            );
        }
        let expand = response.clicked() && !open && compact && placement.can_expand;
        if expand {
            ctx.request_discard("dock user menu expands its panel");
        }
        let menu_label = self
            .menu_label
            .clone()
            .unwrap_or_else(|| strings::USER_ACTIONS.to_owned());
        ctx.data_mut(|data| data.remove::<bool>(keep_open_id()));
        if compact && !placement.can_expand {
            show_floating(ui, &response, popup_id, root, menu_label, self.content);
        } else {
            // Opened now, or closed now, when this pass's press toggles it.
            let opening = open != response.clicked();
            show_band(
                ui,
                &response,
                popup_id,
                (root, placement.panel),
                opening,
                menu_label,
                self.content,
            );
        }
        // An appearance press keeps the menu open, as a section title of the menu does.
        if ctx.data_mut(|data| data.remove_temp::<bool>(keep_open_id())) == Some(true) {
            Popup::open_id(&ctx, popup_id);
        }
        expand
    }

    /// The avatar, then, unless compact, the name, the description and the caret.
    fn paint_button(&self, ui: &Ui, rect: egui::Rect, compact: bool, open: bool, theme: &Theme) {
        let tokens = theme.tokens;
        let side = if compact { 32.0 } else { 24.0 };
        let avatar_rect = egui::Rect::from_min_size(
            pos2(rect.min.x, rect.center().y - side / 2.0),
            Vec2::splat(side),
        );
        let mut avatar = Avatar::new(self.name.clone())
            .size(if compact { Size::Md } else { Size::Sm })
            .variant(AvatarVariant::Outlined)
            .decorative(true);
        if let Some(initials) = &self.initials {
            avatar = avatar.initials(initials.clone());
        }
        if let Some(image) = &self.image {
            avatar = avatar.image(image.clone());
        }
        if let Some(key) = &self.color_key {
            avatar = avatar.color_key(key.clone());
        }
        avatar.paint(ui, avatar_rect);
        if compact {
            return;
        }
        let painter = ui.painter();
        if let Some(badge) = &self.badge {
            // `.ui-avatar__badge` on a small avatar: 12 px, 2 px past the corner, on the canvas.
            let badge_rect = egui::Rect::from_min_size(
                avatar_rect.max + Vec2::splat(2.0 - 12.0),
                Vec2::splat(12.0),
            );
            painter.circle_filled(badge_rect.center(), 6.0, theme.canvas());
            let text = galley(
                ui,
                badge.as_str(),
                theme.font(tokens.font_size_2xs, Weight::Regular),
            );
            painter.galley(
                Align2::CENTER_CENTER
                    .anchor_size(badge_rect.center(), text.size())
                    .min,
                text,
                theme.text(),
            );
        }
        // The caret points up while the menu is closed and down while it is open.
        let caret = egui::Rect::from_center_size(
            pos2(rect.max.x - 6.0, rect.center().y),
            Vec2::splat(12.0),
        );
        let glyph = if open {
            Glyph::ChevronDown
        } else {
            Glyph::ChevronUp
        };
        glyph.paint(painter, caret, theme.muted());
        let start = avatar_rect.max.x + 6.0;
        let end = caret.min.x - 6.0;
        let description = self.description.as_ref().map(|text| {
            let mut job = LayoutJob::default();
            job.append(
                &text.to_uppercase(),
                0.0,
                TextFormat {
                    font_id: theme.font(tokens.font_size_xs, Weight::Strong),
                    color: theme.muted(),
                    extra_letter_spacing: tokens.font_size_xs * 0.06,
                    ..TextFormat::default()
                },
            );
            ui.fonts_mut(|fonts| fonts.layout_job(job))
        });
        let description_width = description.as_ref().map_or(0.0, |text| text.size().x + 4.0);
        let name = elided(
            ui,
            &self.name,
            theme.font(tokens.font_size_md, Weight::Regular),
            (end - start - description_width).max(0.0),
        );
        painter.galley(
            Align2::LEFT_CENTER
                .anchor_size(pos2(start, rect.center().y), name.size())
                .min,
            name,
            theme.text(),
        );
        if let Some(text) = description {
            painter.galley(
                Align2::RIGHT_CENTER
                    .anchor_size(pos2(end, rect.center().y), text.size())
                    .min,
                text,
                theme.muted(),
            );
        }
    }
}

/// Where the foot draws its menu: in the rail (compact), and whether opening it there expands
/// the panel (docked and not forced collapsed).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Placement {
    pub(crate) compact: bool,
    pub(crate) can_expand: bool,
    /// The panel's rect, which the open menu stays inside.
    pub(crate) panel: Rect,
}

/// Over a rail that stays collapsed (a drawer layout), the menu keeps its own width and floats
/// as a menu, fading in (`.ui-dock-panel-user-menu__popover[data-compact]`).
fn show_floating(
    ui: &Ui,
    response: &Response,
    popup_id: Id,
    root: Rect,
    menu_label: String,
    content: Box<dyn FnOnce(&mut Menu<'_>) + '_>,
) {
    let ctx = &response.ctx;
    // Counted only on the passes the menu shows, so each opening fades in again.
    let opacity = if Popup::is_id_open(ctx, popup_id) || response.clicked() {
        crate::overlay::fade(ctx, popup_id)
    } else {
        1.0
    };
    let popup = Popup::menu(response)
        .id(popup_id)
        .anchor(root)
        .align(RectAlign::TOP_START)
        .align_alternatives(&[RectAlign::TOP_END, RectAlign::BOTTOM_START])
        .accessible_name(menu_label);
    show_menu_placed(
        ui,
        Trigger::new(response),
        popup,
        (Size::Md, FLOATING_WIDTH),
        PopupCloseBehavior::CloseOnClick,
        (0.0, opacity),
        |menu| {
            menu.ui().set_max_width(FLOATING_WIDTH);
            content(menu);
        },
    );
}

/// The menu as the foot grown upward inside the panel: as wide as the foot, never below it and
/// never above the panel, scrolling when the panel is short. It rises out of the foot while
/// fading in over `--ref-duration` (ease-out), and sinks back while fading out (ease-in); a clip
/// at the foot's edge keeps it off the identity row the whole way.
fn show_band(
    ui: &Ui,
    response: &Response,
    popup_id: Id,
    (root, panel): (Rect, Rect),
    opening: bool,
    menu_label: String,
    content: Box<dyn FnOnce(&mut Menu<'_>) + '_>,
) {
    let ctx = &response.ctx;
    let theme = Theme::of(ui);
    let ease = if opening { Ease::Out } else { Ease::In };
    let openness = motion::toggle(
        ctx,
        popup_id.with("band"),
        opening,
        theme.tokens.duration,
        ease,
    );
    let height_id = popup_id.with("band-height");
    let height: f32 = ctx.data(|data| data.get_temp(height_id)).unwrap_or(0.0);
    let band = Band {
        clip: Rect::from_x_y_ranges(panel.x_range(), panel.top()..=root.top()),
        // The rows' room: the panel above the foot less the band's line and padding.
        room: root.top() - panel.top() - BAND_CHROME,
        openness,
    };
    let sizes = (Size::Md, root.width() - 8.0);
    let mut content = Some(content);
    let ran = std::cell::Cell::new(false);
    let mut draw = |menu: &mut Menu<'_>| {
        if let Some(content) = content.take() {
            ran.set(true);
            content(menu);
        }
    };
    let sunk = height * (1.0 - openness);
    let mut shown = false;
    if Popup::is_id_open(ctx, popup_id) || response.clicked() {
        let popup = Popup::menu(response)
            .id(popup_id)
            .anchor(root)
            .align(RectAlign::TOP_START)
            .align_alternatives(&[])
            .gap(-sunk)
            .accessible_name(menu_label);
        if let Some(drawn) = show_menu_band(
            ui,
            Trigger::target(response),
            popup,
            sizes,
            &band,
            &mut draw,
        ) {
            shown = true;
            let drawn = drawn.rect.height();
            if (drawn - height).abs() > 0.5 {
                ctx.data_mut(|data| data.insert_temp(height_id, drawn));
            }
        }
    }
    // Closed, by now or by a key in this pass, it keeps drawing while it sinks and fades out; a
    // pass whose rows already ran (a chosen item) skips its one frame. It reuses the popup's area,
    // whose kept size spares it the hidden first pass a new area takes.
    if !shown && openness > 0.0 && height > 0.0 && !ran.get() {
        let top_left = pos2(root.left(), root.top() - height + sunk);
        show_menu_band_leaving(ctx, popup_id, top_left, sizes, &band, &mut draw);
    }
}

/// The band's top line and padding around its rows: 1 + 4 above, 4 below.
const BAND_CHROME: f32 = 9.0;
/// The menu's own width over a rail that stays collapsed.
const FLOATING_WIDTH: f32 = 220.0;

/// The id of the user menu popup of the panel `panel`.
fn popup_id(panel: Id) -> Id {
    panel.with("user-menu")
}

/// `text` on one line of at most `width`, ending in an ellipsis when it is cut.
fn elided(ui: &Ui, text: &str, font: egui::FontId, width: f32) -> std::sync::Arc<egui::Galley> {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), font, ui.visuals().text_color());
    job.wrap = TextWrapping {
        max_width: width,
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    ui.fonts_mut(|fonts| fonts.layout_job(job))
}

/// The user menu's appearance row, a section of the menu: its label at the start and three
/// checkable items (light, dark, system) at the end, joined in one border, the picked one ringed
/// (RC-DOCK-PANEL-5.3). Choosing one keeps the menu open.
#[must_use = "add it with `menu.ui().add(row)`"]
pub struct DockUserAppearance<'m> {
    mode: &'m mut AppearanceMode,
    label: String,
    enabled: bool,
}

impl<'m> DockUserAppearance<'m> {
    /// A row picking into `mode`, labelled "Theme".
    pub fn new(mode: &'m mut AppearanceMode) -> Self {
        Self {
            mode,
            label: strings::APPEARANCE.to_owned(),
            enabled: true,
        }
    }

    /// The row's label instead of "Theme"; it names the three items' group.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// Refuses every mode when false.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

impl Widget for DockUserAppearance<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        // `.ui-dock-panel-user-appearance { padding: 6px 8px }`.
        let height = CELL + 12.0;
        let (outer, mut response) =
            ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        let row = outer.shrink2(vec2(8.0, 6.0));
        let label = galley(
            ui,
            self.label.as_str(),
            theme.font(tokens.font_size_sm, Weight::Regular),
        );
        ui.painter().galley(
            Align2::LEFT_CENTER
                .anchor_size(pos2(row.min.x, row.center().y), label.size())
                .min,
            label,
            theme.muted(),
        );
        let group = Rect::from_min_max(pos2(row.max.x - 3.0 * CELL, row.min.y), row.max);
        let name = if self.label.is_empty() {
            strings::APPEARANCE_MODES
        } else {
            self.label.as_str()
        };
        ui.interact(group, response.id.with("modes"), Sense::hover())
            .widget_info(|| WidgetInfo::labeled(Role::Group, true, name));
        for (index, mode) in AppearanceMode::ALL.into_iter().enumerate() {
            let cell = Rect::from_min_size(
                group.min + vec2(index as f32 * CELL, 0.0),
                Vec2::splat(CELL),
            );
            let checked = *self.mode == mode;
            let item = mode_item(
                ui,
                &theme,
                (cell, response.id.with(mode.name())),
                mode,
                (checked, self.enabled),
            );
            if item.clicked() {
                ui.ctx()
                    .data_mut(|data| data.insert_temp(keep_open_id(), true));
                if !checked {
                    *self.mode = mode;
                    response.mark_changed();
                }
            }
        }
        let mut border = theme.border();
        if !self.enabled {
            border = theme.disabled(border);
        }
        ui.painter().rect_stroke(
            group,
            rusty_theme::radius(tokens.radius),
            Stroke::new(1.0, border),
            StrokeKind::Inside,
        );
        response
    }
}

/// `.ui-dock-panel-user-appearance__mode { width: 28px; min-height: 28px }`.
const CELL: f32 = 28.0;

/// One mode of the appearance row: an item of the menu like its rows, drawn as an icon in `cell`.
fn mode_item(
    ui: &Ui,
    theme: &Theme,
    (cell, id): (Rect, Id),
    mode: AppearanceMode,
    (checked, enabled): (bool, bool),
) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let item = crate::common::press::once(ui.interact(cell, id, sense));
    item.widget_info(|| WidgetInfo::selected(Role::MenuItemRadio, enabled, checked, mode.label()));
    if enabled {
        note_item(ui, &item, mode.title(), checked);
    }
    let radius = rusty_theme::radius(theme.tokens.radius);
    let square = CornerRadius::ZERO;
    let corner = match mode {
        AppearanceMode::Light => CornerRadius {
            nw: radius.nw,
            sw: radius.sw,
            ..square
        },
        AppearanceMode::Dark => square,
        AppearanceMode::System => CornerRadius {
            ne: radius.ne,
            se: radius.se,
            ..square
        },
    };
    let painter = ui.painter();
    if enabled && item.is_pointer_button_down_on() {
        painter.rect_filled(cell, corner, theme.pressed());
    } else if enabled && (item.hovered() || item.has_focus()) {
        painter.rect_filled(cell, corner, theme.hover());
    }
    let mut ink = theme.text();
    if !enabled {
        ink = theme.disabled(ink);
    }
    let icon = Rect::from_center_size(cell.center(), Vec2::splat(14.0));
    if checked {
        // `span { padding: 3px } … box-shadow: inset 0 0 0 1px currentColor`.
        painter.rect_stroke(
            icon.expand(3.0),
            rusty_theme::radius(theme.tokens.radius_sm),
            Stroke::new(1.0, ink),
            StrokeKind::Inside,
        );
    }
    mode.glyph().paint(painter, icon, ink);
    if focus_visible(&item) {
        paint_focus_inset(painter, cell, corner, theme);
    }
    tooltip(item, mode.title())
}
