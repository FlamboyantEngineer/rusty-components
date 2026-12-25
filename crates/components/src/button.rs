//! Button, icon button, toggle button and button group (`specs/BUTTON.md`).

use crate::{
    common::setters,
    motion::{self, Ease},
};
use egui::{
    Align2, Color32, CornerRadius, Response, Role, Sense, Stroke, StrokeKind, Ui, Vec2, Widget,
    WidgetInfo, WidgetText, pos2, vec2,
};
use rusty_theme::{Flavor, Size, Theme, Weight};

use crate::{
    Glyph, Spinner,
    common::{focus_visible, galley, paint_focus_halo},
    tooltip::tooltip,
};

/// How a button draws (`data-variant` in ui-components).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Variant {
    /// A bordered surface: the default.
    #[default]
    Secondary,
    /// Filled with the accent: the one main action of a view.
    Primary,
    /// Filled with the success color: a confirming action.
    Accent,
    /// A border on a transparent fill.
    Outline,
    /// Accent text on a transparent fill.
    Tertiary,
    /// Danger text and border, filled with danger on hover.
    Destructive,
    /// No border or fill until hovered: toolbars and dense rows.
    Ghost,
    /// A rounded pill in the small type: filters and suggestions.
    Chip,
    /// Inline accent text with no frame.
    Link,
}

impl Variant {
    /// Every variant.
    pub const ALL: [Self; 9] = [
        Self::Secondary,
        Self::Primary,
        Self::Accent,
        Self::Outline,
        Self::Tertiary,
        Self::Destructive,
        Self::Ghost,
        Self::Chip,
        Self::Link,
    ];

    /// The variant's name, as labs print it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Secondary => "secondary",
            Self::Primary => "primary",
            Self::Accent => "accent",
            Self::Outline => "outline",
            Self::Tertiary => "tertiary",
            Self::Destructive => "destructive",
            Self::Ghost => "ghost",
            Self::Chip => "chip",
            Self::Link => "link",
        }
    }
}

/// Where a button sits in an attached group, which squares its inner corners.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum GroupPosition {
    #[default]
    Alone,
    First,
    Middle,
    Last,
}

/// A command. Labelled, icon-only ([`Button::icon`]) or both; `pending` shows a spinner in its
/// place and ignores clicks while keeping focus (RC-BUTTON-1).
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// use rusty_components::{Button, Glyph, Variant};
/// if ui.add(Button::new("Save").variant(Variant::Primary)).clicked() {}
/// ui.add(Button::icon(Glyph::Trash, "Delete"));
/// # });
/// ```
#[must_use = "add it with `ui.add(button)`"]
pub struct Button {
    label: WidgetText,
    variant: Variant,
    size: Size,
    start_glyph: Option<Glyph>,
    end_glyph: Option<Glyph>,
    icon_only: bool,
    pending: bool,
    selected: bool,
    full_width: bool,
    enabled: bool,
    focusable_when_disabled: bool,
    tab_stop: bool,
    tooltip: Option<String>,
    position: GroupPosition,
    glyph_color: Option<Color32>,
    content_color: Option<Color32>,
    glyph_size: Option<f32>,
    current: bool,
    min_width: f32,
    name: Option<String>,
    turned: Option<bool>,
    round: bool,
    height: Option<f32>,
}

impl Button {
    /// A labelled button.
    pub fn new(label: impl Into<WidgetText>) -> Self {
        Self {
            label: label.into(),
            variant: Variant::default(),
            size: Size::default(),
            start_glyph: None,
            end_glyph: None,
            icon_only: false,
            pending: false,
            selected: false,
            full_width: false,
            enabled: true,
            turned: None,
            round: false,
            focusable_when_disabled: false,
            tab_stop: true,
            tooltip: None,
            position: GroupPosition::Alone,
            glyph_color: None,
            content_color: None,
            glyph_size: None,
            current: false,
            min_width: 0.0,
            name: None,
            height: None,
        }
    }

    /// An icon-only button, square, whose `label` names it to assistive technology and shows as
    /// its tooltip. It is ghost unless [`Button::variant`] says otherwise, as ui-components'
    /// `buttonDefaults.iconVariant` (RC-BUTTON-1.4).
    pub fn icon(glyph: Glyph, label: impl Into<WidgetText>) -> Self {
        Self {
            start_glyph: Some(glyph),
            icon_only: true,
            variant: Variant::Ghost,
            ..Self::new(label)
        }
    }

    /// Draws the glyphs in `color` instead of the text color, as a copy button's check does.
    pub(crate) fn glyph_color(mut self, color: Option<Color32>) -> Self {
        self.glyph_color = color;
        self
    }

    /// Draws the glyphs at `side` instead of the size's own.
    pub(crate) fn glyph_size(mut self, side: f32) -> Self {
        self.glyph_size = Some(side);
        self
    }

    /// The download command of a file named `name`: the accent-colored 16 px arrow of a link, on a
    /// small ghost button (`.ui-attachment__download`, `.ui-file-field__download`).
    pub(crate) fn download(theme: &Theme, name: &str) -> Self {
        Self::icon(Glyph::ArrowDownTray, crate::strings::download_file(name))
            .size(Size::Sm)
            .glyph_color(Some(theme.accent_ink()))
            .glyph_size(theme.tokens.icon_size_lg)
    }

    setters! {
        /// How the button draws.
        variant(variant: Variant) = variant;
        /// The control size.
        size(size: Size) = size;
        /// A glyph before the label.
        start_glyph(glyph: Glyph) = Some(glyph);
        /// A glyph after the label.
        end_glyph(glyph: Glyph) = Some(glyph);
        /// Shows a spinner over the content, which keeps its place, and ignores clicks (RC-BUTTON-1.5).
        pending(pending: bool) = pending;
        /// Draws the button as selected: a toggle that is on, or the open trigger of a menu.
        selected(selected: bool) = selected;
    }

    /// Fully rounded, as a chat composer's buttons are (`border-radius: var(--ref-radius-full)`).
    #[cfg(feature = "conversation")]
    pub(crate) fn round(mut self, round: bool) -> Self {
        self.round = round;
        self
    }

    /// Takes the full available width.
    pub fn full_width(mut self, full_width: bool) -> Self {
        self.full_width = full_width;
        self
    }

    /// Whether [`Button::enabled`] leaves it enabled.
    pub(crate) fn is_enabled(&self) -> bool {
        self.enabled
    }

    setters! {
        /// Disables the button: dimmed and not clickable. `ui.add_enabled` does the same.
        enabled(enabled: bool) = enabled;
        /// Keeps a disabled button focusable, so focus is not lost when it turns disabled and a
        /// tooltip explaining it can be read (`aria-disabled`, RC-BUTTON-1.8).
        focusable_when_disabled(focusable: bool) = focusable;
        /// Shows `text` in a tooltip on hover and keyboard focus, in place of an icon button's label;
        /// the label still names the button.
        tooltip(text: impl Into<String>) = Some(text.into());
    }

    /// Leaves the button out of the tab sequence, for a group that moves focus between its
    /// buttons with the arrow keys; it still takes clicks and focus.
    pub(crate) fn tab_stop(mut self, tab_stop: bool) -> Self {
        self.tab_stop = tab_stop;
        self
    }

    /// Draws the button as the current entry of a set, such as a pagination's page: the
    /// selection fill (labs/reference/pagination.css `[data-current]`).
    pub(crate) fn current(mut self, current: bool) -> Self {
        self.current = current;
        self
    }

    /// Draws the label and glyphs in `color` instead of the variant's ink, as an "Add" button's
    /// accent or a jump button's info color.
    pub(crate) fn content_color(mut self, color: Color32) -> Self {
        self.content_color = Some(color);
        self
    }

    /// Turns the last glyph half a turn while `turned`, over `--ref-duration-fast` (a dropdown's
    /// caret while its menu is open, a card's chevron while expanded; RC-BUTTON-1.11).
    pub(crate) fn turned(mut self, turned: bool) -> Self {
        self.turned = Some(turned);
        self
    }

    /// As tall as `height` instead of its size's control, as a button in a field's frame is.
    pub(crate) fn height(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }

    /// The narrowest the button gets.
    pub(crate) fn min_width(mut self, min_width: f32) -> Self {
        self.min_width = min_width;
        self
    }

    /// Names the button to assistive technology in place of its visible label.
    pub(crate) fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    pub(crate) fn is_icon_only(&self) -> bool {
        self.icon_only
    }

    fn colors(&self, theme: &Theme, hovered: bool, pressed: bool) -> (Color32, Color32, Color32) {
        let tokens = theme.tokens;
        let transparent = Color32::TRANSPARENT;
        let active = hovered || pressed;
        let surface_hover = Theme::mix(theme.surface(), theme.text(), tokens.tint_subtle);
        let (mut fill, mut border, mut text) = match self.variant {
            Variant::Primary | Variant::Accent => {
                let base = if self.variant == Variant::Primary {
                    theme.accent()
                } else {
                    tokens.success_fill.color()
                };
                // CSS brightness(1.08) on hover.
                let fill = if hovered { brighten(base, 1.08) } else { base };
                (fill, fill, theme.on_fill())
            }
            Variant::Outline => (
                if active { theme.hover() } else { transparent },
                theme.border(),
                theme.text(),
            ),
            // `.ui-button[data-variant='tertiary'] { background: transparent }` comes after the
            // hover and press washes, so it stays clear through both.
            Variant::Tertiary => (transparent, theme.border(), theme.accent_ink()),
            Variant::Destructive => {
                if hovered {
                    let fill = tokens.danger_fill.color();
                    (fill, tokens.danger.color(), theme.on_fill())
                } else {
                    let fill = if pressed {
                        surface_hover
                    } else {
                        theme.surface()
                    };
                    (fill, tokens.danger.color(), tokens.danger.color())
                }
            }
            Variant::Ghost => (
                if active || self.selected {
                    theme.hover()
                } else {
                    transparent
                },
                if self.position != GroupPosition::Alone && self.icon_only {
                    // `[data-attached] > [data-content='icon'][data-variant='ghost'] { border: 1px
                    // solid var(--ref-border) }` (RC-BUTTON-3.1).
                    theme.border()
                } else {
                    transparent
                },
                theme.text(),
            ),
            Variant::Secondary | Variant::Chip => (
                if active {
                    surface_hover
                } else {
                    theme.surface()
                },
                theme.border(),
                theme.text(),
            ),
            Variant::Link => (transparent, transparent, theme.accent_ink()),
        };
        if self.selected {
            self.select(theme, &mut fill, &mut border);
        }
        if let Some(color) = self.content_color {
            text = color;
        }
        if self.current {
            fill = theme.selected();
            text = theme.text();
        }
        if !self.enabled || self.pending {
            // Text on a fill of the button's own fades with it (RC-THEME-2.6).
            let filled = matches!(self.variant, Variant::Primary | Variant::Accent);
            text = if filled && !self.current {
                theme.disabled_on(text)
            } else {
                theme.disabled(text)
            };
            fill = theme.disabled(fill);
            border = theme.disabled(border);
        }
        (fill, border, text)
    }

    /// What the button senses: `self.enabled` counts the `Ui`'s state too.
    fn sense(&self) -> Sense {
        if !self.enabled && !self.focusable_when_disabled {
            Sense::hover()
        } else if !self.enabled || self.pending {
            Sense::focusable_noninteractive()
        } else if self.tab_stop {
            Sense::click()
        } else {
            Sense::CLICK
        }
    }

    /// Tells assistive technology the button's name and state.
    fn describe(&self, ui: &Ui, response: &Response) {
        crate::common::access::widget_info(response, &|| {
            let name = self.name.as_deref().unwrap_or_else(|| self.label.text());
            let mut info = WidgetInfo::labeled(Role::Button, self.enabled && !self.pending, name);
            if self.selected {
                info.selected = Some(true);
            }
            info
        });
        if self.pending {
            // `aria-disabled` and a busy spinner (RC-BUTTON-1.5).
            crate::common::access::accesskit_node(
                ui.ctx(),
                response.id,
                &mut egui::accesskit::Node::set_busy,
            );
        }
    }

    /// The fill and border of a selected button (RC-BUTTON-1.7).
    fn select(&self, theme: &Theme, fill: &mut Color32, border: &mut Color32) {
        // As in the stylesheet, selection fills only the variants without a fill of their own.
        let plain = matches!(
            self.variant,
            Variant::Secondary | Variant::Destructive | Variant::Chip
        );
        match theme.flavor {
            Flavor::Reference if plain => *fill = theme.selected(),
            Flavor::Reference => {}
            Flavor::Shadcn => {
                // `[data-selected] { border-color: transparent; background: color-mix(in oklch,
                // var(--secondary), var(--foreground) 10%) }` for these four. The chip and the
                // destructive button keep their borders: the see-through selected color would put
                // them behind the unselected ones.
                let edgeless = matches!(
                    self.variant,
                    Variant::Secondary | Variant::Tertiary | Variant::Outline | Variant::Ghost
                );
                if plain || edgeless {
                    *fill = Theme::mix(theme.surface(), theme.text(), 0.10);
                }
                if edgeless {
                    *border = Color32::TRANSPARENT;
                }
            }
        }
    }

    fn corner(&self, theme: &Theme) -> CornerRadius {
        let tokens = theme.tokens;
        let radius = if self.variant == Variant::Chip || self.round {
            tokens.radius_full.min(127.0)
        } else {
            tokens.radius
        };
        let corner = rusty_theme::radius(radius);
        match self.position {
            GroupPosition::Alone => corner,
            GroupPosition::First => CornerRadius {
                ne: 0,
                se: 0,
                ..corner
            },
            GroupPosition::Middle => CornerRadius::ZERO,
            GroupPosition::Last => CornerRadius {
                nw: 0,
                sw: 0,
                ..corner
            },
        }
    }
}

fn brighten(color: Color32, factor: f32) -> Color32 {
    let [r, g, b, a] = color.to_srgba_unmultiplied();
    let up = |channel: u8| (f32::from(channel) * factor).round().min(255.0) as u8;
    Color32::from_rgba_unmultiplied(up(r), up(g), up(b), a)
}

/// A button laid out: its label, its glyphs' side, the gap between its parts, how wide they are
/// together and the size of the whole.
struct ButtonLayout {
    label: Option<std::sync::Arc<egui::Galley>>,
    icon: f32,
    gap: f32,
    content_width: f32,
    size: Vec2,
}

impl Button {
    /// How wide the button draws in `ui`.
    #[cfg(feature = "conversation")]
    pub(crate) fn natural_width(&self, ui: &Ui) -> f32 {
        self.lay_out(ui, &Theme::of(ui)).size.x
    }

    fn lay_out(&self, ui: &Ui, theme: &Theme) -> ButtonLayout {
        let tokens = theme.tokens;
        let size = self.size;
        let is_link = self.variant == Variant::Link;
        let height = self.height.unwrap_or(size.control_height(tokens));
        let icon = self.glyph_size.unwrap_or_else(|| size.icon_size(tokens));
        let font_size = if self.variant == Variant::Chip {
            Size::Sm.font_size(tokens).min(size.font_size(tokens))
        } else {
            size.font_size(tokens)
        };
        let weight = if matches!(self.variant, Variant::Chip | Variant::Link) {
            Weight::Regular
        } else {
            Weight::Medium
        };
        let padding = match (self.variant, size) {
            (Variant::Link, _) => 0.0,
            (Variant::Chip, _) | (_, Size::Sm) => 8.0,
            (_, Size::Xs) => 6.0,
            (_, Size::Md) => 10.0,
            (_, Size::Lg) => 12.0,
        };
        let gap = if size == Size::Xs { 4.0 } else { 6.0 };
        let label = (!self.icon_only)
            .then(|| galley(ui, self.label.clone(), theme.font(font_size, weight)));
        let glyphs =
            usize::from(self.start_glyph.is_some()) + usize::from(self.end_glyph.is_some());
        let mut content_width = label.as_ref().map_or(0.0, |galley| galley.size().x);
        content_width += glyphs as f32 * icon;
        let parts = glyphs + usize::from(label.is_some());
        content_width += parts.saturating_sub(1) as f32 * gap;
        let desired = if self.icon_only {
            Vec2::splat(height)
        } else if is_link {
            vec2(
                content_width,
                label.as_ref().map_or(height, |galley| galley.size().y),
            )
        } else {
            let width = (content_width + padding * 2.0).max(self.min_width);
            vec2(
                if self.full_width {
                    ui.available_width().max(width)
                } else {
                    width
                },
                height,
            )
        };
        ButtonLayout {
            label,
            icon,
            gap,
            content_width,
            size: desired,
        }
    }
}

impl Widget for Button {
    fn ui(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let enabled = self.enabled && ui.is_enabled();
        let this = Self { enabled, ..self };
        let ButtonLayout {
            label,
            icon,
            gap,
            content_width,
            size: desired,
        } = this.lay_out(ui, &theme);
        let is_link = this.variant == Variant::Link;
        let (rect, response) = ui.allocate_exact_size(desired, this.sense());
        let response = crate::common::press::once(response);
        this.describe(ui, &response);

        if ui.is_rect_visible(rect) {
            let hovered = response.hovered() && enabled && !this.pending;
            let pressed = response.is_pointer_button_down_on() && enabled && !this.pending;
            let (fill, border, text) = this.colors(&theme, hovered, pressed);
            // `.ui-button { transition: background-color, border-color var(--ref-duration-fast) }`
            // (RC-BUTTON-1.10).
            let fast = theme.tokens.duration_fast;
            let fill = motion::tween(ui.ctx(), response.id.with("fill"), fill, fast, Ease::Smooth);
            let border = motion::tween(
                ui.ctx(),
                response.id.with("border"),
                border,
                fast,
                Ease::Smooth,
            );
            let corner = this.corner(&theme);
            let painter = ui.painter();
            if !is_link {
                painter.rect(
                    rect,
                    corner,
                    fill,
                    Stroke::new(1.0, border),
                    StrokeKind::Inside,
                );
            }
            if focus_visible(&response) {
                paint_focus_halo(painter, rect, corner, &theme);
            }
            let on_fill = matches!(this.variant, Variant::Primary | Variant::Accent);
            let marks = crate::common::mark_painter(ui);
            let painter = if on_fill { &marks } else { painter };
            // The content keeps its place under the spinner, so pending never resizes the button.
            let content_color = if this.pending {
                Color32::TRANSPARENT
            } else {
                text
            };
            let mut x = rect.center().x - content_width / 2.0;
            let turns = this.turned.map_or(0.0, |turned| {
                motion::toggle(
                    ui.ctx(),
                    response.id.with("turn"),
                    turned,
                    fast,
                    Ease::Smooth,
                ) / 2.0
            });
            let glyph_at = |glyph: Glyph, x: &mut f32, turns: f32| {
                let glyph_rect = egui::Rect::from_min_size(
                    pos2(*x, rect.center().y - icon / 2.0),
                    Vec2::splat(icon),
                );
                let color = match this.glyph_color {
                    Some(color) if !this.pending && enabled => color,
                    _ => content_color,
                };
                glyph.paint_turned(painter, glyph_rect, color, turns);
                *x += icon + gap;
            };
            if let Some(glyph) = this.start_glyph {
                let turns = if this.end_glyph.is_none() { turns } else { 0.0 };
                glyph_at(glyph, &mut x, turns);
            }
            if let Some(galley) = &label {
                let pos = Align2::LEFT_CENTER
                    .anchor_size(pos2(x, rect.center().y), galley.size())
                    .min;
                let underline = is_link && hovered;
                painter.galley(pos, galley.clone(), content_color);
                if underline {
                    let y = pos.y + galley.size().y - 1.0;
                    painter.hline(x..=x + galley.size().x, y, Stroke::new(1.0, text));
                }
                x += galley.size().x + gap;
            }
            if let Some(glyph) = this.end_glyph {
                glyph_at(glyph, &mut x, turns);
            }
            if this.pending {
                Spinner::new().size(icon).color(text).paint(
                    ui,
                    egui::Rect::from_center_size(rect.center(), Vec2::splat(icon)),
                );
            }
        }
        let response = match (this.tooltip, this.icon_only) {
            (Some(text), _) => tooltip(response, text),
            (None, true) => tooltip(response, this.label.text().to_owned()),
            (None, false) => response,
        };
        if this.pending || !enabled {
            response.on_hover_cursor(egui::CursorIcon::NotAllowed)
        } else {
            response.on_hover_cursor(egui::CursorIcon::PointingHand)
        }
    }
}

/// A button that stays pressed: flips `on` when clicked and shows it as selected (RC-BUTTON-2).
#[must_use = "add it with `ui.add(toggle)`"]
pub struct ToggleButton<'a> {
    on: &'a mut bool,
    button: Button,
}

impl<'a> ToggleButton<'a> {
    /// A labelled toggle.
    pub fn new(on: &'a mut bool, label: impl Into<WidgetText>) -> Self {
        Self {
            on,
            button: Button::new(label),
        }
    }

    /// An icon-only toggle.
    pub fn icon(on: &'a mut bool, glyph: Glyph, label: impl Into<WidgetText>) -> Self {
        Self {
            on,
            button: Button::icon(glyph, label),
        }
    }

    #[cfg(feature = "conversation")]
    /// A toggle drawn as `button`.
    pub(crate) fn from_button(on: &'a mut bool, button: Button) -> Self {
        Self { on, button }
    }

    /// Changes the button it draws: variant, size, glyphs.
    pub fn button(mut self, change: impl FnOnce(Button) -> Button) -> Self {
        self.button = change(self.button);
        self
    }
}

impl Widget for ToggleButton<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let label = self.button.label.text().to_owned();
        let usable = ui.is_enabled() && self.button.enabled && !self.button.pending;
        let mut response = ui.add(self.button.selected(*self.on));
        if response.clicked() {
            *self.on = !*self.on;
            response.mark_changed();
        }
        crate::common::access::widget_info(&response, &|| {
            WidgetInfo::selected(Role::Button, usable, *self.on, &label)
        });
        response
    }
}

/// A row of buttons: spaced apart, or attached into one segmented strip (RC-BUTTON-3).
#[derive(Default)]
#[must_use = "show it with `.show(ui)`"]
pub struct ButtonGroup {
    buttons: Vec<Button>,
    attached: bool,
}

impl ButtonGroup {
    /// An empty group.
    pub fn new() -> Self {
        Self::default()
    }

    /// Joins the buttons edge to edge, squaring their inner corners.
    pub fn attached(mut self, attached: bool) -> Self {
        self.attached = attached;
        self
    }

    /// Adds a button.
    pub fn button(mut self, button: Button) -> Self {
        self.buttons.push(button);
        self
    }

    /// Shows the buttons and returns their responses, in order.
    pub fn show(self, ui: &mut Ui) -> Vec<Response> {
        crate::common::upright(ui, |ui| self.show_upright(ui))
    }

    /// [`Self::show`] in a layout that runs down from the top left.
    fn show_upright(self, ui: &mut Ui) -> Vec<Response> {
        let attached = self.attached;
        let count = self.buttons.len();
        let tokens = Theme::of(ui).tokens;
        let heights = self.buttons.iter();
        let height = heights
            .map(|button| button.size.control_height(tokens))
            .fold(0.0, f32::max);
        crate::common::line_row(ui, height, |ui| {
            ui.spacing_mut().item_spacing.x = if attached { -1.0 } else { 8.0 };
            self.buttons
                .into_iter()
                .enumerate()
                .map(|(index, mut button)| {
                    if attached && count > 1 {
                        button.position = match index {
                            0 => GroupPosition::First,
                            last if last + 1 == count => GroupPosition::Last,
                            _ => GroupPosition::Middle,
                        };
                    }
                    ui.add(button)
                })
                .collect()
        })
        .inner
    }
}
