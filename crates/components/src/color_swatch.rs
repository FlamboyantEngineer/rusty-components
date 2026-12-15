//! Color swatches: a color shown on its own, a list to pick one from and an icon button over a bar
//! of the color it applies (`specs/COLOR-SWATCH.md`, after ui-components' `ColorSwatch`,
//! `ColorSwatchPicker` and `ColorSwatchButton`).

use egui::{
    Color32, CornerRadius, EventFilter, Key, Painter, Rect, Response, Role, Sense, Stroke,
    StrokeKind, Ui, Widget, WidgetInfo, accesskit, pos2, vec2,
};
use rusty_theme::{Size, Theme};

use crate::{Button, Glyph, Variant, common::focus_visible, strings, swatch_color::SwatchColor};

/// A swatch's box size (`data-size`): 12, 16, 20, 24 or 32 pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SwatchSize {
    /// 12 pixels.
    Xs,
    /// 16 pixels.
    Sm,
    /// 20 pixels: the default.
    #[default]
    Md,
    /// 24 pixels.
    Lg,
    /// 32 pixels.
    Xl,
}

impl SwatchSize {
    /// The side and corner (`labs/reference/color-swatch.css`).
    fn side_and_corner(self, theme: &Theme) -> (f32, f32) {
        let tokens = theme.tokens;
        match self {
            Self::Xs => (12.0, tokens.radius_xs),
            Self::Sm => (16.0, tokens.radius_sm),
            Self::Md => (20.0, tokens.radius_sm),
            Self::Lg => (24.0, tokens.radius_sm),
            Self::Xl => (32.0, tokens.radius),
        }
    }

    /// The checkerboard's tile: 8 pixels, 6 at `xs`.
    fn tile(self) -> f32 {
        if self == Self::Xs { 6.0 } else { 8.0 }
    }
}

/// The name a swatch of `color` gets: `color_name` when given, else the color's English name, or
/// `No color` when there is nothing to draw (RC-COLOR-SWATCH-1.1, 1.2).
pub fn swatch_name(color: Option<&str>, color_name: Option<&str>) -> String {
    match color.and_then(SwatchColor::parse) {
        Some(color) => color_name.map_or_else(|| color.name(), str::to_owned),
        None => strings::NO_COLOR.to_owned(),
    }
}

/// Whether a swatch can draw `color`: a hex, `rgb()`, `hsl()` or `hsb()` string (`isSwatchColor`).
pub fn is_swatch_color(color: &str) -> bool {
    SwatchColor::parse(color).is_some()
}

/// The ui's painter, at the disabled opacity when `disabled`.
fn faded(ui: &Ui, disabled: bool, theme: &Theme) -> Painter {
    let mut painter = ui.painter().clone();
    if disabled {
        painter.multiply_opacity(theme.tokens.disabled_opacity);
    }
    painter
}

/// Paints a checkerboard of `tile` squares in `rect` (`repeating-conic-gradient(border 0 25%,
/// canvas 0 50%)`): the top right and bottom left quarter of each tile in the border color, the
/// rest in the canvas color, rounded with the box at its corners.
pub(crate) fn paint_checkerboard(
    painter: &Painter,
    rect: Rect,
    corner: f32,
    tile: f32,
    theme: &Theme,
) {
    let rounding = CornerRadius::same(corner.round() as u8);
    painter.rect_filled(rect, rounding, theme.canvas());
    let half = tile / 2.0;
    let columns = (rect.width() / half).ceil() as usize;
    let rows = (rect.height() / half).ceil() as usize;
    let round = corner.min(half).round() as u8;
    for row in 0..rows {
        for column in 0..columns {
            // Within a tile: column odd and row even is the top right quarter, column even and
            // row odd the bottom left.
            if (row + column) % 2 == 0 {
                continue;
            }
            let min = pos2(
                rect.min.x + column as f32 * half,
                rect.min.y + row as f32 * half,
            );
            let square = Rect::from_min_max(min, (min + vec2(half, half)).min(rect.max));
            let first_row = row == 0;
            let last_row = row + 1 == rows;
            let first_column = column == 0;
            let last_column = column + 1 == columns;
            let corners = CornerRadius {
                nw: if first_row && first_column { round } else { 0 },
                ne: if first_row && last_column { round } else { 0 },
                sw: if last_row && first_column { round } else { 0 },
                se: if last_row && last_column { round } else { 0 },
            };
            painter.rect_filled(square, corners, theme.border());
        }
    }
}

/// Paints a swatch of `color` (none: empty) in `rect`: the color over a checkerboard, and an inset
/// strong border (`box-shadow: inset 0 0 0 1px var(--ref-border-strong)`).
pub(crate) fn paint_swatch(
    painter: &Painter,
    rect: Rect,
    color: Option<Color32>,
    (corner, tile): (f32, f32),
    theme: &Theme,
    border: bool,
) {
    paint_checkerboard(painter, rect, corner, tile, theme);
    let rounding = CornerRadius::same(corner.round() as u8);
    if let Some(color) = color {
        painter.rect_filled(rect, rounding, color);
    }
    if border {
        painter.rect_stroke(
            rect,
            rounding,
            Stroke::new(1.0, theme.border_strong()),
            StrokeKind::Inside,
        );
    }
}

/// A color shown on its own, named by its color so assistive technology can read it, as
/// ui-components' `ColorSwatch` (RC-COLOR-SWATCH-1): an image filled with a hex, `rgb()`, `hsl()`
/// or `hsb()` color over a checkerboard; any other text draws an empty swatch named `No color`.
#[must_use = "add it with `ui.add(…)`"]
pub struct ColorSwatch {
    color: Option<String>,
    color_name: Option<String>,
    size: SwatchSize,
}

impl ColorSwatch {
    /// A swatch of `color`; nothing or text it cannot read draws an empty swatch.
    pub fn new(color: Option<&str>) -> Self {
        Self {
            color: color.map(str::to_owned),
            color_name: None,
            size: SwatchSize::Md,
        }
    }

    /// Names the color instead of its English name.
    pub fn color_name(mut self, name: impl Into<String>) -> Self {
        self.color_name = Some(name.into());
        self
    }

    /// The box size; `md` by default.
    pub fn size(mut self, size: SwatchSize) -> Self {
        self.size = size;
        self
    }

    /// The name assistive technology reads.
    pub fn name(&self) -> String {
        swatch_name(self.color.as_deref(), self.color_name.as_deref())
    }
}

impl Widget for ColorSwatch {
    fn ui(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let (side, corner) = self.size.side_and_corner(&theme);
        let (rect, response) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
        let fill = self
            .color
            .as_deref()
            .and_then(SwatchColor::parse)
            .map(SwatchColor::color32);
        if ui.is_rect_visible(rect) {
            paint_swatch(
                ui.painter(),
                rect,
                fill,
                (corner, self.size.tile()),
                &theme,
                true,
            );
        }
        let name = self.name();
        response.widget_info(|| WidgetInfo::labeled(Role::Image, true, &name));
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_role_description("color swatch");
        });
        response
    }
}

/// How a swatch picker lays its swatches out (`layout`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SwatchLayout {
    /// A wrapping row: the arrow keys move in two dimensions. The default.
    #[default]
    Grid,
    /// A column: the up and down arrows move.
    Stack,
}

/// One choice of a [`ColorSwatchPicker`] (`ColorSwatchPickerItem`).
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use]
pub struct SwatchItem {
    color: String,
    color_name: Option<String>,
    disabled: bool,
}

impl SwatchItem {
    /// A swatch of `color`, which is also what the picker picks; an item whose color the swatch
    /// cannot read is left out.
    pub fn new(color: impl Into<String>) -> Self {
        Self {
            color: color.into(),
            color_name: None,
            disabled: false,
        }
    }

    /// Names the color instead of its English name.
    pub fn color_name(mut self, name: impl Into<String>) -> Self {
        self.color_name = Some(name.into());
        self
    }

    /// Keeps the swatch listed but not pickable.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// A list of color swatches to choose one from, as ui-components' `ColorSwatchPicker`
/// (RC-COLOR-SWATCH-2): one tab stop, arrow keys moving between swatches past disabled ones, and
/// Enter, Space or a press picking. Every item of the picked color shows as picked, whatever its
/// spelling.
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// # let mut color = Some("#2563eb".to_owned());
/// use rusty_components::{ColorSwatchPicker, SwatchItem};
/// let picker = ColorSwatchPicker::new(&mut color)
///     .item(SwatchItem::new("#dc2626"))
///     .item(SwatchItem::new("#2563eb").color_name("Ocean"))
///     .show(ui);
/// # });
/// ```
#[must_use = "show it with `.show(ui)`"]
pub struct ColorSwatchPicker<'a> {
    value: &'a mut Option<String>,
    items: Vec<SwatchItem>,
    label: String,
    layout: SwatchLayout,
    size: SwatchSize,
    enabled: bool,
    id_salt: Option<egui::IdSalt>,
}

impl<'a> ColorSwatchPicker<'a> {
    /// A picker of `value`: the picked color as an item spells it, or none.
    pub fn new(value: &'a mut Option<String>) -> Self {
        Self {
            value,
            items: Vec::new(),
            label: strings::COLOR_SWATCHES.to_owned(),
            layout: SwatchLayout::Grid,
            size: SwatchSize::Md,
            enabled: true,
            id_salt: None,
        }
    }

    /// Adds a choice.
    pub fn item(mut self, item: SwatchItem) -> Self {
        self.items.push(item);
        self
    }

    /// Names the list; `Color swatches` by default.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// A wrapping grid (the default) or a stack.
    pub fn layout(mut self, layout: SwatchLayout) -> Self {
        self.layout = layout;
        self
    }

    /// The size of every swatch in the list; `md` by default.
    pub fn size(mut self, size: SwatchSize) -> Self {
        self.size = size;
        self
    }

    /// Disables every swatch.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Names the picker's kept state; its label by default.
    pub fn id_salt(mut self, id_salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        self.id_salt = Some(egui::IdSalt::new(id_salt));
        self
    }

    /// Draws the list.
    pub fn show(self, ui: &mut Ui) -> SwatchPickResponse {
        let theme = Theme::of(ui);
        let enabled = self.enabled && ui.is_enabled();
        let id = ui.make_persistent_id(
            self.id_salt
                .unwrap_or_else(|| egui::IdSalt::new(&self.label)),
        );
        let items: Vec<(SwatchItem, SwatchColor)> = self
            .items
            .into_iter()
            .filter_map(|item| SwatchColor::parse(&item.color).map(|color| (item, color)))
            .collect();
        let picked_key = self
            .value
            .as_deref()
            .and_then(SwatchColor::parse)
            .map(SwatchColor::key);
        let selected = |index: usize| picked_key.is_some_and(|key| items[index].1.key() == key);
        let usable = |index: usize| enabled && !items[index].0.disabled;
        let item_id = |index: usize| id.with(("swatch", index));

        // `.ui-color-swatch-picker__item { padding: 2px }` around the swatch, `gap: 4px`.
        let (side, corner) = self.size.side_and_corner(&theme);
        let item_side = side + 4.0;
        let gap = 4.0;
        let available = ui.available_width();
        let columns = match self.layout {
            SwatchLayout::Grid => (((available + gap) / (item_side + gap)).floor() as usize)
                .clamp(1, items.len().max(1)),
            SwatchLayout::Stack => 1,
        };
        let rows = items.len().div_ceil(columns);
        let extent = vec2(
            columns as f32 * (item_side + gap) - gap,
            rows as f32 * (item_side + gap) - gap,
        )
        .max(vec2(0.0, 0.0));
        let (rect, _) = ui.allocate_exact_size(extent, Sense::hover());
        let response = ui.interact(rect, id, Sense::hover());
        let label = self.label.clone();
        ui.ctx().accesskit_node_builder(id, |node| {
            node.set_role(accesskit::Role::ListBox);
            node.set_label(label);
            node.set_orientation(match self.layout {
                SwatchLayout::Grid => accesskit::Orientation::Horizontal,
                SwatchLayout::Stack => accesskit::Orientation::Vertical,
            });
        });

        let focused = (0..items.len()).find(|index| ui.memory(|m| m.has_focus(item_id(*index))));
        // One tab stop: the focused swatch, else the first picked one, else the first usable.
        let stop = focused
            .or_else(|| (0..items.len()).find(|index| selected(*index) && usable(*index)))
            .or_else(|| (0..items.len()).find(|index| usable(*index)));
        let mut pick = None;
        let mut move_to = None;
        for (index, (item, color)) in items.iter().enumerate() {
            let cell = Rect::from_min_size(
                pos2(
                    rect.min.x + (index % columns) as f32 * (item_side + gap),
                    rect.min.y + (index / columns) as f32 * (item_side + gap),
                ),
                vec2(item_side, item_side),
            );
            let item_response = ui.interact(
                cell,
                item_id(index),
                if !usable(index) {
                    Sense::hover()
                } else if stop == Some(index) {
                    Sense::click()
                } else {
                    Sense::CLICK
                },
            );
            let name = item.color_name.clone().unwrap_or_else(|| color.name());
            let is_selected = selected(index);
            item_response
                .widget_info(|| WidgetInfo::labeled(Role::ListBoxOption, usable(index), &name));
            // An option is selected (`aria-selected`), not toggled as egui marks a selectable.
            ui.ctx()
                .accesskit_node_builder(item_id(index), |node| node.set_selected(is_selected));
            if ui.input(|input| {
                input.has_accesskit_action_request(item_id(index), accesskit::Action::Focus)
            }) && usable(index)
            {
                ui.memory_mut(|memory| memory.request_focus(item_id(index)));
            }
            if item_response.clicked() && usable(index) {
                pick = Some(item.color.clone());
                ui.memory_mut(|memory| memory.request_focus(item_id(index)));
            }
            if item_response.has_focus() {
                ui.memory_mut(|memory| {
                    memory.set_focus_lock_filter(
                        item_id(index),
                        EventFilter {
                            horizontal_arrows: true,
                            vertical_arrows: true,
                            ..EventFilter::default()
                        },
                    );
                });
                move_to = arrow_target(ui, index, items.len(), columns, self.layout, &usable);
            }
            paint_item(
                ui,
                cell,
                &item_response,
                (is_selected, usable(index)),
                &theme,
            );
            let swatch = Rect::from_center_size(cell.center(), vec2(side, side));
            let painter = faded(ui, !usable(index), &theme);
            paint_swatch(
                &painter,
                swatch,
                Some(color.color32()),
                (corner, self.size.tile()),
                &theme,
                true,
            );
        }
        if let Some(next) = move_to {
            ui.memory_mut(|memory| memory.request_focus(item_id(next)));
        }
        let changed = pick
            .as_ref()
            .is_some_and(|pick| self.value.as_deref() != Some(pick.as_str()));
        if let Some(pick) = &pick {
            *self.value = Some(pick.clone());
        }
        let mut response = response;
        if changed {
            response.mark_changed();
        }
        SwatchPickResponse {
            response,
            picked: pick,
        }
    }
}

/// Where an arrow key, Home or End moves from swatch `index`, passing over disabled swatches: in
/// two dimensions in a grid, up and down in a stack.
fn arrow_target(
    ui: &Ui,
    index: usize,
    count: usize,
    columns: usize,
    layout: SwatchLayout,
    usable: &dyn Fn(usize) -> bool,
) -> Option<usize> {
    let step: Option<isize> = ui.input(|input| {
        let grid = layout == SwatchLayout::Grid;
        if input.key_pressed(Key::ArrowRight) && grid {
            Some(1)
        } else if input.key_pressed(Key::ArrowLeft) && grid {
            Some(-1)
        } else if input.key_pressed(Key::ArrowDown) {
            Some(columns.cast_signed())
        } else if input.key_pressed(Key::ArrowUp) {
            Some(-columns.cast_signed())
        } else {
            None
        }
    });
    if let Some(step) = step {
        let mut at = index.cast_signed() + step;
        while at >= 0 && at < count.cast_signed() {
            if usable(at.cast_unsigned()) {
                return Some(at.cast_unsigned());
            }
            at += step;
        }
        return None;
    }
    if ui.input(|input| input.key_pressed(Key::Home)) {
        return (0..count).find(|at| usable(*at));
    }
    if ui.input(|input| input.key_pressed(Key::End)) {
        return (0..count).rev().find(|at| usable(*at));
    }
    None
}

/// A swatch item's ring: the strong border on hover, the text color while picked, and the focus
/// ring outside it from the keyboard.
fn paint_item(
    ui: &Ui,
    cell: Rect,
    response: &Response,
    (selected, usable): (bool, bool),
    theme: &Theme,
) {
    let corner = CornerRadius::same(theme.tokens.radius.round() as u8);
    let ring = if selected {
        Some(theme.text())
    } else if response.hovered() && usable {
        Some(theme.border_strong())
    } else {
        None
    };
    if let Some(color) = ring {
        ui.painter()
            .rect_stroke(cell, corner, Stroke::new(2.0, color), StrokeKind::Inside);
    }
    if focus_visible(response) {
        // `outline: var(--ref-focus-ring); outline-offset: 1px`.
        ui.painter().rect_stroke(
            cell.expand(1.0),
            CornerRadius::same(corner.nw.saturating_add(1)),
            Stroke::new(2.0, theme.focus()),
            StrokeKind::Outside,
        );
    }
}

/// What [`ColorSwatchPicker::show`] reports.
#[derive(Debug)]
pub struct SwatchPickResponse {
    /// The list's response.
    pub response: Response,
    /// The color a press or a key picked this frame, as its item spells it (`onChange`).
    pub picked: Option<String>,
}

/// An icon button whose glyph sits over a bar of the color it applies, as ui-components'
/// `ColorSwatchButton` (RC-COLOR-SWATCH-3): a text or fill color command showing the color a press
/// would set. The color's name describes the button.
#[must_use = "add it with `ui.add(…)`"]
pub struct ColorSwatchButton {
    glyph: Glyph,
    label: String,
    color: Option<String>,
    color_name: Option<String>,
    variant: Variant,
    size: Size,
    enabled: bool,
    tooltip: Option<String>,
}

impl ColorSwatchButton {
    /// A button named `label`, such as `Text color`, drawing `glyph` over the bar.
    pub fn new(glyph: Glyph, label: impl Into<String>) -> Self {
        Self {
            glyph,
            label: label.into(),
            color: None,
            color_name: None,
            variant: Variant::Ghost,
            size: Size::Md,
            enabled: true,
            tooltip: None,
        }
    }

    /// The color the bar shows; nothing or text a swatch cannot read shows an empty bar.
    pub fn color(mut self, color: Option<&str>) -> Self {
        self.color = color.map(str::to_owned);
        self
    }

    /// Names the color instead of its English name.
    pub fn color_name(mut self, name: impl Into<String>) -> Self {
        self.color_name = Some(name.into());
        self
    }

    /// How the button draws; ghost by default.
    pub fn variant(mut self, variant: Variant) -> Self {
        self.variant = variant;
        self
    }

    /// The control size.
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// Disables the button.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// A tooltip in place of the label.
    pub fn tooltip(mut self, text: impl Into<String>) -> Self {
        self.tooltip = Some(text.into());
        self
    }
}

impl Widget for ColorSwatchButton {
    fn ui(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let mut button = Button::icon(self.glyph, self.label)
            .variant(self.variant)
            .size(self.size)
            .enabled(self.enabled);
        if let Some(tooltip) = self.tooltip {
            button = button.tooltip(tooltip);
        }
        let response = ui.add(button);
        // The bar: the icon box's whole width and its bottom 4.5 of 24 (`height: max(3px,
        // 18.75%)`), with the extra-small corner over a 4 pixel checkerboard.
        let icon = self.size.icon_size(theme.tokens);
        let icon_box = Rect::from_center_size(response.rect.center(), vec2(icon, icon));
        let height = (icon * 0.1875).max(3.0);
        let bar = Rect::from_min_max(pos2(icon_box.min.x, icon_box.max.y - height), icon_box.max);
        let fill = self
            .color
            .as_deref()
            .and_then(SwatchColor::parse)
            .map(SwatchColor::color32);
        let painter = faded(ui, !(self.enabled && ui.is_enabled()), &theme);
        paint_swatch(
            &painter,
            bar,
            fill,
            (theme.tokens.radius_xs, 4.0),
            &theme,
            fill.is_none(),
        );
        let description = swatch_name(self.color.as_deref(), self.color_name.as_deref());
        ui.ctx()
            .accesskit_node_builder(response.id, |node| node.set_description(description));
        response
    }
}
