//! Layout primitives after ui-components' `Stack`, `Cluster`, `Grid`, `ToolbarRow` and
//! `StatusBar` (specs/LAYOUT.md).

use egui::{
    Align, Frame, Id, InnerResponse, Layout, Margin, Rect, Sense, Stroke, Ui, UiBuilder, pos2, vec2,
};
use rusty_theme::{Theme, radius};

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

    /// The gap between children.
    pub fn space(mut self, space: Space) -> Self {
        self.space = space;
        self
    }

    /// The padding around the children.
    pub fn gutter(mut self, gutter: Space) -> Self {
        self.gutter = gutter;
        self
    }

    /// The cross-axis alignment: `Min` (the default) stretches, `Center` and `Max` align.
    pub fn align(mut self, align: Align) -> Self {
        self.align = align;
        self
    }

    /// Lays out `content` in the stack.
    pub fn show<R>(self, ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        let justify = self.align == Align::Min;
        Frame::NONE
            .inner_margin(self.gutter.margin())
            .show(ui, |ui| {
                ui.with_layout(
                    Layout::top_down(self.align).with_cross_justify(justify),
                    |ui| {
                        ui.spacing_mut().item_spacing = vec2(self.space.px(), self.space.px());
                        content(ui)
                    },
                )
                .inner
            })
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

    /// The gap between children, along and across rows.
    pub fn space(mut self, space: Space) -> Self {
        self.space = space;
        self
    }

    /// The padding around the children.
    pub fn gutter(mut self, gutter: Space) -> Self {
        self.gutter = gutter;
        self
    }

    /// Whether children wrap onto new rows (the default) or overflow one row.
    pub fn wrap(mut self, wrap: bool) -> Self {
        self.wrap = wrap;
        self
    }

    /// Lays out `content` in the cluster.
    pub fn show<R>(self, ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        Frame::NONE
            .inner_margin(self.gutter.margin())
            .show(ui, |ui| {
                let layout = Layout::left_to_right(Align::Center).with_main_wrap(self.wrap);
                // Rows centre their children on the control height, as `horizontal_wrapped` does,
                // rather than on the whole height left in the parent.
                let row = vec2(ui.available_width(), ui.spacing().interact_size.y);
                ui.allocate_ui_with_layout(row, layout, |ui| {
                    ui.spacing_mut().item_spacing = vec2(self.space.px(), self.space.px());
                    content(ui)
                })
                .inner
            })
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
        if self.next + span > self.count {
            self.next = 0;
            self.row_top = self.row_bottom + self.gap;
        }
        let x = self.origin.x + self.next as f32 * (self.column + self.gap);
        let width = self.column * span as f32 + self.gap * (span - 1) as f32;
        let max_rect = Rect::from_min_size(pos2(x, self.row_top), vec2(width, f32::INFINITY));
        let mut child = self.ui.new_child(
            UiBuilder::new()
                .max_rect(max_rect)
                .layout(Layout::top_down(Align::Min).with_cross_justify(true)),
        );
        child.set_width(width);
        let inner = content(&mut child);
        self.row_bottom = self.row_bottom.max(child.min_rect().max.y);
        self.next += span;
        if self.next >= self.count {
            self.next = 0;
            self.row_top = self.row_bottom + self.gap;
        }
        inner
    }
}

/// A row of controls with a leading group at the start and a trailing group at the end
/// (RC-LAYOUT-2.1). [`StatusBar`] is the same row along the bottom of a view.
#[must_use = "call `show` to lay the row out"]
#[derive(Clone, Copy, Debug)]
pub struct ToolbarRow {
    id_salt: Id,
    space: Space,
    surface: bool,
    status: bool,
}

impl ToolbarRow {
    /// A plain row spaced `md` (8 px); `id_salt` keeps the trailing group's measured width.
    pub fn new(id_salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        Self {
            id_salt: Id::unique(("rusty-toolbar-row", id_salt)),
            space: Space::Md,
            surface: false,
            status: false,
        }
    }

    /// The gap between controls.
    pub fn space(mut self, space: Space) -> Self {
        self.space = space;
        self
    }

    /// Draws the row on the surface color with a border, as `variant="surface"` does.
    pub fn surface(mut self, surface: bool) -> Self {
        self.surface = surface;
        self
    }

    /// Lays out the groups `content` adds with [`BarUi::leading`] and [`BarUi::trailing`].
    pub fn show<R>(self, ui: &mut Ui, content: impl FnOnce(&mut BarUi<'_>) -> R) -> R {
        let theme = Theme::of(ui);
        let frame = if self.surface || self.status {
            // `padding: 4px 8px` on the surface variant and the status bar.
            Frame::new()
                .fill(theme.surface())
                .stroke(Stroke::new(1.0, theme.border()))
                .corner_radius(radius(theme.tokens.radius))
                .inner_margin(Margin::symmetric(8, 4))
        } else {
            Frame::NONE
        };
        frame
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let height = ui.spacing().interact_size.y;
                let layout = Layout::left_to_right(Align::Center);
                ui.allocate_ui_with_layout(vec2(ui.available_width(), height), layout, |ui| {
                    ui.spacing_mut().item_spacing.x = self.space.px();
                    if self.status {
                        ui.style_mut().override_font_id = Some(
                            theme.font(theme.tokens.font_size_sm, rusty_theme::Weight::Regular),
                        );
                        ui.visuals_mut().override_text_color = Some(theme.muted());
                    }
                    let mut bar = BarUi {
                        ui,
                        id: self.id_salt,
                        wrap: !self.status,
                    };
                    content(&mut bar)
                })
                .inner
            })
            .inner
    }
}

/// A strip of status items along the bottom of a view: muted small text on the surface, leading
/// items at the start and trailing ones at the end (RC-LAYOUT-2.2).
#[must_use = "call `show` to lay the bar out"]
#[derive(Clone, Copy, Debug)]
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
    /// Whether leading controls that do not fit wrap onto more rows (a toolbar row), rather than
    /// running past the end (a status bar).
    wrap: bool,
}

impl BarUi<'_> {
    /// Adds controls after the ones before, from the start of the row. In a [`ToolbarRow`],
    /// controls that do not fit before the trailing group wrap onto more rows, as
    /// `overflow="wrap"`, ui-components' default, does (RC-LAYOUT-2.3).
    pub fn leading<R>(&mut self, content: impl FnOnce(&mut Ui) -> R) -> R {
        let item = self.ui.spacing().item_spacing.x;
        if !self.wrap {
            return self
                .ui
                .horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = item;
                    content(ui)
                })
                .inner;
        }
        let trailing: f32 = self
            .ui
            .data(|data| data.get_temp(self.id.with("trailing")))
            .unwrap_or(0.0);
        let room = if trailing > 0.0 { trailing + item } else { 0.0 };
        let width = (self.ui.max_rect().max.x - room - self.ui.cursor().min.x).max(0.0);
        let height = self.ui.spacing().interact_size.y;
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

    /// Adds controls against the end of the row, in reading order. The group's width is measured
    /// as it is drawn, so a group that changes width settles on the next frame.
    pub fn trailing<R>(&mut self, content: impl FnOnce(&mut Ui) -> R) -> R {
        let id = self.id.with("trailing");
        let width: f32 = self.ui.data(|data| data.get_temp(id)).unwrap_or(0.0);
        let row = self.ui.max_rect();
        let left = (row.max.x - width).max(self.ui.cursor().min.x);
        // Against the first row: wrapped leading controls may have made the row taller.
        let bottom = if self.wrap {
            row.min.y + self.ui.spacing().interact_size.y
        } else {
            row.max.y
        };
        let rect = Rect::from_min_max(pos2(left, row.min.y), pos2(row.max.x.max(left), bottom));
        let item = self.ui.spacing().item_spacing.x;
        let mut child = self.ui.new_child(
            UiBuilder::new()
                .max_rect(rect)
                .layout(Layout::left_to_right(Align::Center)),
        );
        child.spacing_mut().item_spacing.x = item;
        let inner = content(&mut child);
        let used = child.min_rect().width();
        if (used - width).abs() > 0.5 {
            self.ui.data_mut(|data| data.insert_temp(id, used));
            self.ui.ctx().request_discard("toolbar row trailing width");
        }
        self.ui.allocate_rect(child.min_rect(), Sense::hover());
        inner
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
