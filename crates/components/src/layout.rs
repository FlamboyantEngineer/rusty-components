//! Layout primitives after ui-components' `Stack`, `Cluster`, `Grid`, `ToolbarRow` and
//! `StatusBar` (specs/LAYOUT.md).

use egui::{
    Align, Frame, Id, InnerResponse, Layout, Margin, Rect, Sense, Stroke, Ui, UiBuilder, Vec2,
    pos2, vec2,
};
use rusty_theme::{Size, Theme, radius};

use crate::common::reveal::RevealingScroll as _;
use crate::common::rove;
use crate::common::{memory, setters};
use crate::overflow_list::{more_entry, more_menu};

/// The space `ui` has left, for a widget that fills it. A grid cell, a disclosure's body and the
/// like leave their content's height open (infinite); such an axis takes the window's length, as
/// what the widget holds has no size of its own to take (RC-LAYOUT-1.5).
pub(crate) fn finite_area(ui: &Ui) -> Rect {
    let mut area = ui.available_rect_before_wrap();
    let window = ui.ctx().content_rect().size();
    for axis in 0..2 {
        if !area.max[axis].is_finite() {
            area.max[axis] = area.min[axis] + window[axis];
        }
    }
    area
}

/// `value` when it is a length (finite and not negative), else `fallback`: hosts work sizes out
/// (a total over a count of nothing) and read kept ones back.
pub(crate) fn length_or(value: f32, fallback: f32) -> f32 {
    if value.is_finite() && value >= 0.0 {
        value
    } else {
        fallback
    }
}

/// [`length_or`] for a size a widget divides by or draws, which 0 is not.
#[cfg(any(feature = "data-views", feature = "canvas", feature = "codes"))]
pub(crate) fn size_or(value: f32, fallback: f32) -> f32 {
    if value > 0.0 {
        length_or(value, fallback)
    } else {
        fallback
    }
}

/// `value` when it can bound a length (0 to infinity), else `None`.
pub(crate) fn bound(value: f32) -> Option<f32> {
    (value >= 0.0).then_some(value)
}

/// One step of the layout spacing scale, used for gaps and gutters (RC-LAYOUT-1.1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Space {
    /// 0 px.
    #[default]
    None,
    /// 1 px.
    Xxxs,
    /// 2 px.
    Xxs,
    /// 4 px.
    Xs,
    /// 6 px.
    Sm,
    /// 8 px.
    Md,
    /// 10 px.
    Lg,
    /// 12 px.
    Xl,
    /// 16 px.
    Xxl,
    /// 24 px.
    Xxxl,
}

impl Space {
    /// Every step, smallest first.
    pub const ALL: [Self; 10] = [
        Self::None,
        Self::Xxxs,
        Self::Xxs,
        Self::Xs,
        Self::Sm,
        Self::Md,
        Self::Lg,
        Self::Xl,
        Self::Xxl,
        Self::Xxxl,
    ];

    /// The step in pixels (`--ref-layout-gap` in `labs/reference/layout.css`).
    pub fn px(self) -> f32 {
        match self {
            Self::None => 0.0,
            Self::Xxxs => 1.0,
            Self::Xxs => 2.0,
            Self::Xs => 4.0,
            Self::Sm => 6.0,
            Self::Md => 8.0,
            Self::Lg => 10.0,
            Self::Xl => 12.0,
            Self::Xxl => 16.0,
            Self::Xxxl => 24.0,
        }
    }

    /// The step's name, as labs print it.
    pub fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Xxxs => "3xs",
            Self::Xxs => "2xs",
            Self::Xs => "xs",
            Self::Sm => "sm",
            Self::Md => "md",
            Self::Lg => "lg",
            Self::Xl => "xl",
            Self::Xxl => "2xl",
            Self::Xxxl => "3xl",
        }
    }

    fn margin(self) -> Margin {
        Margin::same(self.px() as i8)
    }
}

/// Children in a column, `space` apart, stretched to the column's width (RC-LAYOUT-1.2).
#[must_use = "call `show` to lay the children out"]
#[derive(Clone, Copy, Debug)]
pub struct Stack {
    space: Space,
    gutter: Space,
    align: Align,
}

impl Default for Stack {
    fn default() -> Self {
        Self::new()
    }
}

impl Stack {
    /// A stack spaced `2xl` (16 px) with no gutter.
    pub fn new() -> Self {
        Self {
            space: Space::Xxl,
            gutter: Space::None,
            align: Align::Min,
        }
    }

    setters! {
        /// The gap between children.
        space(space: Space) = space;
        /// The padding around the children.
        gutter(gutter: Space) = gutter;
        /// The cross-axis alignment: `Min` (the default) stretches, `Center` and `Max` align.
        align(align: Align) = align;
    }

    /// Lays out `content` in the stack.
    pub fn show<R>(self, ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        crate::common::with_response(content, |content| self.show_dyn(ui, content))
    }

    /// [`Self::show`] without the content's type.
    fn show_dyn(self, ui: &mut Ui, content: &mut dyn FnMut(&mut Ui)) -> egui::Response {
        let layout = Layout::top_down(self.align).with_cross_justify(self.align == Align::Min);
        let frame = Frame::NONE.inner_margin(self.gutter.margin());
        let shown = frame.show(ui, |ui| {
            ui.with_layout(layout, |ui| {
                ui.spacing_mut().item_spacing = vec2(self.space.px(), self.space.px());
                content(ui);
            });
        });
        shown.response
    }
}

/// Children in a row, `space` apart, centred on the row and wrapping when it is full
/// (RC-LAYOUT-1.3).
#[must_use = "call `show` to lay the children out"]
#[derive(Clone, Copy, Debug)]
pub struct Cluster {
    space: Space,
    gutter: Space,
    wrap: bool,
}

impl Default for Cluster {
    fn default() -> Self {
        Self::new()
    }
}

impl Cluster {
    /// A wrapping cluster spaced `md` (8 px).
    pub fn new() -> Self {
        Self {
            space: Space::Md,
            gutter: Space::None,
            wrap: true,
        }
    }

    setters! {
        /// The gap between children, along and across rows.
        space(space: Space) = space;
        /// The padding around the children.
        gutter(gutter: Space) = gutter;
        /// Whether children wrap onto new rows (the default) or overflow one row.
        wrap(wrap: bool) = wrap;
    }

    /// Lays out `content` in the cluster.
    pub fn show<R>(self, ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        crate::common::with_response(content, |content| self.show_dyn(ui, content))
    }

    /// [`Self::show`] without the content's type.
    fn show_dyn(self, ui: &mut Ui, content: &mut dyn FnMut(&mut Ui)) -> egui::Response {
        let shown = Frame::NONE
            .inner_margin(self.gutter.margin())
            .show(ui, |ui| {
                let layout = Layout::left_to_right(Align::Center).with_main_wrap(self.wrap);
                // `.ui-cluster { align-items: center }` centres every child on the row's tallest
                // child. egui centres each child on the row as tall as it is when the child is
                // placed, so a single row takes the height it grew to last frame (the row only
                // grows: children that get shorter keep the taller row). The first frame starts
                // from nothing and repaints; wrapped rows centre on the control height as
                // `horizontal_wrapped` does.
                let id = ui.next_auto_id().with("cluster-row");
                let known: Option<f32> = memory::load(ui.ctx(), id);
                let row = vec2(ui.available_width(), known.unwrap_or(0.0));
                let inner = ui.allocate_ui_with_layout(row, layout, |ui| {
                    ui.spacing_mut().item_spacing = vec2(self.space.px(), self.space.px());
                    let top = ui.cursor().top();
                    content(ui);
                    let cursor = ui.cursor();
                    let wrapped = cursor.top() > top + 0.5;
                    (!wrapped).then_some(cursor.height())
                });
                let next = inner.inner.unwrap_or(ui.spacing().interact_size.y);
                if known.is_none_or(|known| (known - next).abs() > 0.5) {
                    memory::store(ui.ctx(), id, next);
                    ui.ctx().request_repaint();
                }
            });
        shown.response
    }
}

/// How a [`Grid`] makes its columns (RC-LAYOUT-1.4).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Columns {
    /// That many equal columns.
    Count(usize),
    /// As many equal columns at least this wide as fit, down to one.
    Fit(f32),
}

/// Cells in equal columns, flowing row by row; a cell may span several columns (RC-LAYOUT-1.4).
#[must_use = "call `show` to lay the cells out"]
#[derive(Clone, Copy, Debug)]
pub struct Grid {
    columns: Columns,
    space: Space,
}

impl Grid {
    /// A grid of `columns`, spaced `2xl` (16 px).
    pub fn new(columns: Columns) -> Self {
        Self {
            columns,
            space: Space::Xxl,
        }
    }

    /// The gap between cells, along and across rows.
    pub fn space(mut self, space: Space) -> Self {
        self.space = space;
        self
    }

    /// Lays out the cells `content` adds with [`GridUi::cell`].
    pub fn show<R>(self, ui: &mut Ui, content: impl FnOnce(&mut GridUi<'_>) -> R) -> R {
        crate::common::upright(ui, |ui| self.show_upright(ui, content))
    }

    /// [`Self::show`] in a layout that runs down from the top left.
    fn show_upright<R>(self, ui: &mut Ui, content: impl FnOnce(&mut GridUi<'_>) -> R) -> R {
        let gap = self.space.px();
        let width = ui.available_width();
        let count = match self.columns {
            Columns::Count(count) => count.max(1),
            // `minmax(<min>, 1fr)` repeated with auto-fit: as many as fit, at least one.
            Columns::Fit(min) => (((width + gap) / (min.max(1.0) + gap)).floor() as usize).max(1),
        };
        let column = ((width - gap * (count - 1) as f32) / count as f32).max(0.0);
        let origin = ui.cursor().min;
        let mut grid = GridUi {
            ui,
            origin,
            count,
            column,
            gap,
            next: 0,
            drawn: 0,
            row_top: origin.y,
            row_bottom: origin.y,
        };
        let inner = content(&mut grid);
        let bottom = grid.row_bottom;
        let rect = Rect::from_min_max(origin, pos2(origin.x + width, bottom));
        grid.ui.allocate_rect(rect, Sense::hover());
        inner
    }
}

/// The cells of a [`Grid`] being laid out.
pub struct GridUi<'a> {
    ui: &'a mut Ui,
    origin: egui::Pos2,
    count: usize,
    column: f32,
    gap: f32,
    next: usize,
    /// How many cells were drawn.
    drawn: usize,
    row_top: f32,
    row_bottom: f32,
}

impl GridUi<'_> {
    /// The number of columns the grid resolved to.
    pub fn columns(&self) -> usize {
        self.count
    }

    /// Adds a cell one column wide.
    pub fn cell<R>(&mut self, content: impl FnOnce(&mut Ui) -> R) -> R {
        self.cell_span(1, content)
    }

    /// Adds a cell `span` columns wide; a span past the row's end starts a new row.
    pub fn cell_span<R>(&mut self, span: usize, content: impl FnOnce(&mut Ui) -> R) -> R {
        let span = span.clamp(1, self.count);
        if span > self.count.saturating_sub(self.next) {
            self.next = 0;
            self.row_top = self.row_bottom + self.gap;
        }
        let x = self.origin.x + self.next as f32 * (self.column + self.gap);
        let width = self.column * span as f32 + self.gap * (span - 1) as f32;
        let max_rect = Rect::from_min_size(pos2(x, self.row_top), vec2(width, f32::INFINITY));
        let mut child = self.ui.new_child(
            UiBuilder::new()
                // Two cells may hold controls of one name.
                .id_salt(("grid-cell", self.drawn))
                .max_rect(max_rect)
                .layout(Layout::top_down(Align::Min).with_cross_justify(true)),
        );
        child.set_width(width);
        let inner = content(&mut child);
        self.row_bottom = self.row_bottom.max(child.min_rect().max.y);
        self.next += span;
        self.drawn += 1;
        if self.next >= self.count {
            self.next = 0;
            self.row_top = self.row_bottom + self.gap;
        }
        inner
    }
}

/// What a [`ToolbarRow`] does with controls that do not fit on one row (`overflow`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ToolbarOverflow {
    /// Leading controls wrap onto more rows. The default, as in ui-components.
    #[default]
    Wrap,
    /// Leading controls stay on one row that scrolls sideways, with paging buttons at the edges
    /// that hide controls unless [`ToolbarRow::show_scroll_buttons`] turns them off.
    Scroll,
    /// The tools given to [`BarUi::items`] that fit stay in the row and the others go to a
    /// "more" menu at its end; other leading controls keep one row.
    Menu,
    /// One row; overflow is left to the caller.
    None,
}

/// A tool of a [`ToolbarRow`] given as data ([`BarUi::items`]), which the row draws or, with
/// [`ToolbarOverflow::Menu`], moves into its "more" menu when it does not fit.
#[must_use]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolbarItem {
    /// The tool's key, which [`BarUi::items`] returns when its menu entry is chosen.
    pub id: String,
    /// The tool's name, and its text in the overflow menu.
    pub label: String,
    /// The tool's glyph in the overflow menu.
    pub glyph: Option<crate::Glyph>,
    /// Whether the tool can be used; its menu entry is disabled otherwise.
    pub enabled: bool,
    /// A toggle tool's state: its menu entry is checked while it is on.
    pub selected: Option<bool>,
    /// Tools with a higher priority stay in the row longer; 0 by default.
    pub priority: i32,
}

impl ToolbarItem {
    /// An enabled tool `id` named `label`.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            glyph: None,
            enabled: true,
            selected: None,
            priority: 0,
        }
    }

    setters! {
        /// The glyph its menu entry shows.
        glyph(glyph: crate::Glyph) = Some(glyph);
        /// Whether it can be used.
        enabled(enabled: bool) = enabled;
        /// A toggle tool's state.
        selected(selected: bool) = Some(selected);
        /// How long it stays in the row as room runs out; higher stays longer.
        priority(priority: i32) = priority;
    }
}

/// A row of controls with a leading group at the start and a trailing group at the end
/// (RC-LAYOUT-2.1). [`StatusBar`] is the same row along the bottom of a view.
#[must_use = "call `show` to lay the row out"]
#[derive(Clone, Debug)]
pub struct ToolbarRow {
    id_salt: Id,
    label: Option<String>,
    space: Space,
    surface: bool,
    edge: bool,
    size: Size,
    status: bool,
    overflow: ToolbarOverflow,
    scroll_buttons: bool,
}

impl ToolbarRow {
    /// A plain row spaced `md` (8 px); `id_salt` tells it from other rows in the same place.
    pub fn new(id_salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        Self {
            id_salt: Id::unique(("rusty-toolbar-row", id_salt)),
            label: None,
            space: Space::Md,
            surface: false,
            edge: false,
            size: Size::Md,
            status: false,
            overflow: ToolbarOverflow::Wrap,
            scroll_buttons: true,
        }
    }

    setters! {
        /// The gap between controls.
        space(space: Space) = space;
        /// The toolbar's name for assistive technology (`aria-label`, RC-LAYOUT-2.6).
        label(label: impl Into<String>) = Some(label.into());
        /// Draws the row on the surface color with a border, as `variant="surface"` does.
        surface(surface: bool) = surface;
        /// Draws the row as a strip along the top edge of the view under it: the surface color from
        /// side to side with a line below, and no gap before the view (RC-LAYOUT-2.8).
        edge(edge: bool) = edge;
        /// The size of the controls it holds, which its height follows; [`Size::Md`] by default.
        size(size: Size) = size;
        /// What happens to controls that do not fit; [`ToolbarOverflow::Wrap`] by default
        /// (RC-LAYOUT-2.3 to 2.5).
        overflow(overflow: ToolbarOverflow) = overflow;
        /// Whether a scrolling row draws paging buttons at the edges that hide controls; on by
        /// default (`showScrollButtons`, RC-LAYOUT-2.4).
        show_scroll_buttons(show: bool) => scroll_buttons = show;
    }

    /// Lays out the groups `content` adds with [`BarUi::leading`] and [`BarUi::trailing`].
    #[expect(
        clippy::expect_used,
        clippy::missing_panics_doc,
        reason = "the row draws its groups exactly once"
    )]
    pub fn show<R>(self, ui: &mut Ui, content: impl FnOnce(&mut BarUi<'_>) -> R) -> R {
        let (mut content, mut inner) = (Some(content), None);
        self.show_dyn(ui, &mut |bar| inner = content.take().map(|add| add(bar)));
        inner.expect("the row draws its groups once")
    }

    /// [`Self::show`] without the content's type.
    fn show_dyn(mut self, ui: &mut Ui, content: &mut dyn FnMut(&mut BarUi<'_>)) {
        // Its measures belong to its place, so `push_id` tells rows with one salt apart.
        self.id_salt = ui.make_persistent_id(self.id_salt);
        let theme = Theme::of(ui);
        let frame = if self.edge && !self.status {
            // The surface variant's `padding: 4px 8px`, its border on the side of the view alone.
            Frame::new()
                .fill(theme.surface())
                .inner_margin(Margin::symmetric(8, 4))
        } else if self.surface || self.status {
            // `padding: 4px 8px` on the surface variant and the status bar.
            Frame::new()
                .fill(theme.surface())
                .stroke(Stroke::new(1.0, theme.border()))
                .corner_radius(radius(theme.tokens.radius))
                .inner_margin(Margin::symmetric(8, 4))
        } else {
            Frame::NONE
        };
        let overflow = if self.status {
            ToolbarOverflow::None
        } else {
            self.overflow
        };
        let edge = self.edge && !self.status;
        let drawn = frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            // The row is as tall as a control, from the tokens: a host whose style keeps
            // egui's own interact size still lines its groups up (RC-LAYOUT-2.1).
            let height = self.size.control_height(theme.tokens);
            let layout = Layout::left_to_right(Align::Center);
            ui.allocate_ui_with_layout(vec2(ui.available_width(), height), layout, |ui| {
                ui.spacing_mut().item_spacing.x = self.space.px();
                if !self.status {
                    crate::common::access::accesskit_node(ui.ctx(), ui.unique_id(), &mut |node| {
                        node.set_role(egui::accesskit::Role::Toolbar);
                        if let Some(label) = &self.label {
                            node.set_label(label.as_str());
                        }
                    });
                }
                if self.status {
                    ui.style_mut().override_font_id =
                        Some(theme.font(theme.tokens.font_size_sm, rusty_theme::Weight::Regular));
                    ui.visuals_mut().override_text_color = Some(theme.muted());
                }
                let row =
                    Rect::from_min_size(ui.max_rect().min, vec2(ui.max_rect().width(), height));
                let roves =
                    (!self.status).then(|| rove::begin(ui, self.id_salt, rove::Rove::default()));
                if overflow == ToolbarOverflow::Scroll {
                    self.scroll_strip(ui, row, content);
                } else {
                    let clip = ui.clip_rect();
                    let mut bar = BarUi {
                        ui,
                        id: self.id_salt,
                        overflow,
                        height,
                        row,
                        clip,
                    };
                    content(&mut bar);
                }
                if let Some(roves) = roves {
                    roves.end(ui);
                }
            });
        });
        if edge {
            let strip = drawn.response.rect;
            let line = Stroke::new(1.0, theme.border());
            let y = strip.bottom() - 0.5;
            ui.painter().hline(strip.x_range(), y, line);
            if ui.layout().main_dir() == egui::Direction::TopDown {
                ui.add_space(-ui.spacing().item_spacing.y);
            }
        }
    }

    /// The leading controls on one row that scrolls sideways, before the trailing group, with a
    /// paging button over each edge that hides controls (RC-LAYOUT-2.4).
    fn scroll_strip(self, ui: &mut Ui, row: Rect, content: &mut dyn FnMut(&mut BarUi<'_>)) {
        let trailing: f32 = memory::load(ui.ctx(), self.id_salt.with("trailing")).unwrap_or(0.0);
        let gap = ui.spacing().item_spacing.x;
        let room = if trailing > 0.0 { trailing + gap } else { 0.0 };
        let width = (row.width() - room).max(0.0);
        let strip_id = self.id_salt.with("strip");
        let item = ui.spacing().item_spacing.x;
        // A page a button asked for on the frame before.
        let page_id = strip_id.with("page");
        let page: Option<f32> = ui.data_mut(|data| data.remove_temp(page_id));
        let clip = ui.clip_rect();
        let mut area = egui::ScrollArea::horizontal();
        if let Some(page) = page {
            area = area.horizontal_scroll_offset(page);
        }
        let output = area
            .id_salt(strip_id)
            .max_width(width)
            .min_scrolled_width(width)
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show_revealing(ui, |ui| {
                let room = vec2(ui.available_width(), row.height());
                ui.allocate_ui_with_layout(room, Layout::left_to_right(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = item;
                    let mut bar = BarUi {
                        ui,
                        id: self.id_salt,
                        overflow: ToolbarOverflow::Scroll,
                        height: row.height(),
                        row,
                        clip,
                    };
                    content(&mut bar);
                });
            });
        let view = output.inner_rect;
        let offset = output.state.clamped_offset().x;
        let range = (output.content_size.x - view.width()).max(0.0);
        let hides = [offset > 0.5, offset < range - 0.5];
        if self.scroll_buttons {
            let mut moved = None;
            for (index, ((glyph, label), hides)) in [
                (crate::Glyph::ChevronLeft, crate::strings::SCROLL_BACKWARD),
                (crate::Glyph::ChevronRight, crate::strings::SCROLL_FORWARD),
            ]
            .into_iter()
            .zip(hides)
            .enumerate()
            {
                if !hides {
                    continue;
                }
                // `.ui-toolbar-row__scroll-button`: a small ghost button over the edge, on the
                // canvas, out of the tab order.
                let size = Size::Sm.control_height(Theme::of(ui).tokens);
                let x = if index == 0 {
                    view.min.x
                } else {
                    view.max.x - size
                };
                let rect =
                    Rect::from_min_size(pos2(x, view.center().y - size / 2.0), Vec2::splat(size));
                ui.painter().rect_filled(rect, 0.0, Theme::of(ui).canvas());
                let button = crate::Button::icon(glyph, label)
                    .variant(crate::Variant::Ghost)
                    .size(Size::Sm)
                    .tab_stop(false);
                if ui.put(rect, button).clicked() {
                    // `pageFraction`: 80% of the strip's width.
                    let step = (view.width() * 0.8).max(1.0);
                    moved = Some(if index == 0 {
                        (offset - step).max(0.0)
                    } else {
                        (offset + step).min(range)
                    });
                }
            }
            if let Some(page) = moved {
                memory::store(ui.ctx(), page_id, page);
                ui.ctx().request_repaint();
            }
        }
    }
}

/// A strip of status items along the bottom of a view: muted small text on the surface, leading
/// items at the start and trailing ones at the end (RC-LAYOUT-2.2).
#[must_use = "call `show` to lay the bar out"]
#[derive(Clone, Debug)]
pub struct StatusBar(ToolbarRow);

impl StatusBar {
    /// A status bar spaced `xs` (4 px).
    pub fn new(id_salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        let mut row = ToolbarRow::new(("status", id_salt)).space(Space::Xs);
        row.status = true;
        Self(row)
    }

    /// The gap between items.
    pub fn space(self, space: Space) -> Self {
        Self(self.0.space(space))
    }

    /// Lays out the groups `content` adds with [`BarUi::leading`] and [`BarUi::trailing`].
    pub fn show<R>(self, ui: &mut Ui, content: impl FnOnce(&mut BarUi<'_>) -> R) -> R {
        self.0.show(ui, content)
    }
}

/// The groups of a [`ToolbarRow`] or [`StatusBar`] being laid out.
pub struct BarUi<'a> {
    ui: &'a mut Ui,
    id: Id,
    /// What the row does with controls that do not fit.
    overflow: ToolbarOverflow,
    /// The height of the row's controls.
    height: f32,
    /// The row's first line, which the trailing group sits against.
    row: Rect,
    /// What the row itself may draw in, outside the strip its leading controls scroll in.
    clip: Rect,
}

impl BarUi<'_> {
    /// Adds controls after the ones before, from the start of the row. In a [`ToolbarRow`],
    /// controls that do not fit before the trailing group wrap onto more rows, as
    /// `overflow="wrap"`, ui-components' default, does (RC-LAYOUT-2.3), unless the row's
    /// [`ToolbarOverflow`] says otherwise.
    pub fn leading<R>(&mut self, content: impl FnOnce(&mut Ui) -> R) -> R {
        let item = self.ui.spacing().item_spacing.x;
        let height = self.height;
        if self.overflow != ToolbarOverflow::Wrap {
            // As high as the row: controls in a lower line would hang down from its top.
            let room = vec2(self.ui.available_width(), height);
            return self
                .ui
                .allocate_ui_with_layout(room, Layout::left_to_right(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = item;
                    content(ui)
                })
                .inner;
        }
        let width = (self.leading_end() - self.ui.cursor().min.x).max(0.0);
        self.ui
            .allocate_ui_with_layout(
                vec2(width, height),
                Layout::left_to_right(Align::Center).with_main_wrap(true),
                |ui| {
                    ui.spacing_mut().item_spacing = vec2(item, item);
                    content(ui)
                },
            )
            .inner
    }

    /// Where leading controls end: before the trailing group and a gap.
    fn leading_end(&self) -> f32 {
        let trailing: f32 = memory::load(self.ui.ctx(), self.id.with("trailing")).unwrap_or(0.0);
        let item = self.ui.spacing().item_spacing.x;
        let room = if trailing > 0.0 { trailing + item } else { 0.0 };
        self.row.max.x - room
    }

    /// Adds tools given as data, each drawn by `render`. With [`ToolbarOverflow::Menu`] only the
    /// tools that fit before the trailing group stay, highest priority first, and the others go
    /// to a "more" menu at their end, named `N more items` (RC-LAYOUT-2.5); in the other modes
    /// every tool is drawn as a leading group. Returns the id of a tool chosen from the menu,
    /// which the caller runs as a press of that tool.
    pub fn items(
        &mut self,
        items: &[ToolbarItem],
        mut render: impl FnMut(&mut Ui, &ToolbarItem),
    ) -> Option<String> {
        if self.overflow != ToolbarOverflow::Menu {
            self.leading(|ui| {
                for item in items {
                    render(ui, item);
                }
            });
            return None;
        }
        let width = (self.leading_end() - self.ui.cursor().min.x).max(0.0);
        let height = self.height;
        let gap = self.ui.spacing().item_spacing.x;
        let priorities: Vec<i32> = items.iter().map(|item| item.priority).collect();
        let id = self.id;
        let mut chosen = None;
        self.ui.allocate_ui_with_layout(
            vec2(width, height),
            Layout::left_to_right(Align::Center),
            |ui| {
                let _ = crate::OverflowList::new(id.with("items"))
                    .priorities(priorities)
                    .gap(gap)
                    .show(
                        ui,
                        items,
                        |item| item.id.clone(),
                        |ui, item, _| render(ui, item),
                        |ui, hidden| {
                            let look = (Size::Sm, true, true);
                            let (_, picked) = more_menu(ui, look, hidden.len(), |menu| {
                                let mut picked = None;
                                for item in hidden {
                                    let entry = more_entry(
                                        &item.label,
                                        item.glyph,
                                        item.enabled,
                                        item.selected,
                                    );
                                    if menu.add(entry).clicked() {
                                        picked = Some(item.id.clone());
                                    }
                                }
                                picked
                            });
                            chosen = picked.flatten();
                        },
                    );
            },
        );
        chosen
    }

    /// Adds controls against the end of the row, in reading order. The group's width is measured
    /// as it is drawn, so a group that changes width settles on the next frame.
    pub fn trailing<R>(&mut self, content: impl FnOnce(&mut Ui) -> R) -> R {
        let (mut child, width) = self.trailing_begin();
        let inner = content(&mut child);
        self.trailing_end(&child, width);
        inner
    }

    /// The trailing group's own `Ui` at the end of the row, by last frame's width.
    fn trailing_begin(&mut self) -> (Ui, f32) {
        let id = self.id.with("trailing");
        let width: f32 = memory::load(self.ui.ctx(), id).unwrap_or(0.0);
        let row = self.row;
        let left = (row.max.x - width).max(row.min.x);
        let rect = Rect::from_min_max(pos2(left, row.min.y), pos2(row.max.x.max(left), row.max.y));
        let item = self.ui.spacing().item_spacing.x;
        let mut child = self.ui.new_child(crate::common::row_in(rect));
        // A scrolling strip clips its content; the trailing group sits outside it.
        child.set_clip_rect(rect.expand(4.0).intersect(self.clip));
        child.spacing_mut().item_spacing.x = item;
        (child, width)
    }

    /// Measures the trailing group drawn in `child` for the next frame and takes its room.
    fn trailing_end(&mut self, child: &Ui, width: f32) {
        let id = self.id.with("trailing");
        let used = child.min_rect().width();
        crate::common::keep_size(self.ui, id, width, used, "a toolbar row's trailing group");
        if self.overflow != ToolbarOverflow::Scroll {
            self.ui.allocate_rect(child.min_rect(), Sense::hover());
        }
    }

    /// Adds a vertical separator between groups (RC-LAYOUT-2.1).
    pub fn separator(&mut self) {
        toolbar_separator(self.ui);
    }

    /// The row's own `Ui`, for anything the groups do not cover.
    pub fn ui(&mut self) -> &mut Ui {
        self.ui
    }
}

/// A 1 px vertical rule at least 16 px tall, between groups of controls.
pub fn toolbar_separator(ui: &mut Ui) {
    let theme = Theme::of(ui);
    let height = ui.available_height().max(16.0);
    let (rect, _) = ui.allocate_exact_size(vec2(1.0, height), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, theme.border());
}
