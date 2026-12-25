//! Prose table: a table that belongs to running text, with plain headings and rows in the text's
//! typography and no interaction of its own (RC-PROSE-TABLE-1, RC-PROSE-TABLE-2).

use std::sync::Arc;

use egui::text::LayoutJob;
use egui::{
    Align, Galley, Pos2, Rect, Response, Role, Sense, Stroke, Ui, UiBuilder, WidgetInfo, pos2, vec2,
};
use rusty_theme::{Theme, Weight};

use crate::common::{memory::memo, setters};

/// How a column's cells align (Markdown's `:---`, `:---:` and `---:`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ColumnAlign {
    /// At the start, the default.
    #[default]
    Start,
    /// Centered.
    Center,
    /// At the end, for figures.
    End,
}

impl ColumnAlign {
    /// Where content `width` wide starts in `inner`.
    pub(crate) fn left(self, inner: Rect, width: f32) -> f32 {
        match self {
            Self::Start => inner.left(),
            Self::Center => inner.center().x - width / 2.0,
            Self::End => inner.right() - width,
        }
    }
}

/// A column heading.
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use]
pub struct ProseColumn {
    label: String,
    align: ColumnAlign,
    row_header: bool,
}

impl ProseColumn {
    /// A column headed `label`.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            align: ColumnAlign::Start,
            row_header: false,
        }
    }

    setters! {
        /// Aligns the heading and every cell of the column (RC-PROSE-TABLE-2.4).
        align(align: ColumnAlign) = align;
        /// Makes the column's cells row headers, so each names its row (RC-PROSE-TABLE-2.3).
        row_header(row_header: bool) = row_header;
    }
}

/// A body or footer row.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[must_use]
pub struct ProseRow {
    cells: Vec<String>,
    current: bool,
}

impl ProseRow {
    /// A row of `cells`, in column order; missing cells are empty (RC-PROSE-TABLE-1.2).
    pub fn new<S: Into<String>>(cells: impl IntoIterator<Item = S>) -> Self {
        Self {
            cells: cells.into_iter().map(Into::into).collect(),
            current: false,
        }
    }

    /// Marks the row as the current one in a related view (`aria-current`).
    pub fn current(mut self, current: bool) -> Self {
        self.current = current;
        self
    }
}

/// A table in running text: headings over body rows and optional footer rows, a caption naming
/// it, column alignment, row headers and a header that sticks to the top of a scroll area.
#[must_use = "add it with `ui.add(prose_table)`"]
pub struct ProseTable {
    columns: Vec<ProseColumn>,
    rows: Vec<ProseRow>,
    footer: Vec<ProseRow>,
    caption: Option<String>,
    name: Option<String>,
    text_size: Option<f32>,
    sticky_header: bool,
}

impl ProseTable {
    /// A table under `columns`.
    pub fn new(columns: impl IntoIterator<Item = ProseColumn>) -> Self {
        Self {
            columns: columns.into_iter().collect(),
            rows: Vec::new(),
            footer: Vec::new(),
            caption: None,
            name: None,
            text_size: None,
            sticky_header: false,
        }
    }

    /// Adds a body row.
    pub fn row(mut self, row: ProseRow) -> Self {
        self.rows.push(row);
        self
    }

    /// Adds body rows.
    pub fn rows(mut self, rows: impl IntoIterator<Item = ProseRow>) -> Self {
        self.rows.extend(rows);
        self
    }

    /// Adds a footer row, such as totals, after the body (RC-PROSE-TABLE-2.2).
    pub fn footer(mut self, row: ProseRow) -> Self {
        self.footer.push(row);
        self
    }

    /// A caption over the table, which names it (RC-PROSE-TABLE-2.1).
    pub fn caption(mut self, caption: impl Into<String>) -> Self {
        self.caption = Some(caption.into()).filter(|caption| !caption.is_empty());
        self
    }

    /// Names the table for assistive technology without a visible caption, as `aria-label` or
    /// `aria-labelledby` do; a caption names it instead (RC-PROSE-TABLE-2.1).
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into()).filter(|name| !name.is_empty());
        self
    }

    /// Sets the table's text in `size` instead of the medium text size, as a table inherits the
    /// font of what holds it (a chart's table view is in body text).
    #[cfg(feature = "charts")]
    pub(crate) fn text_size(mut self, size: f32) -> Self {
        self.text_size = Some(size);
        self
    }

    /// Keeps the heading row at the top of the enclosing scroll area while the rows scroll under
    /// it (RC-PROSE-TABLE-2.5).
    pub fn sticky_header(mut self, sticky: bool) -> Self {
        self.sticky_header = sticky;
        self
    }
}

/// A part of the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Part {
    Head,
    Body,
    Foot,
}

/// Where a cell stands: its part, its row in the part (0 for the heading) and its column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct CellAt {
    pub(crate) part: Part,
    pub(crate) row: usize,
    pub(crate) column: usize,
}

/// What a table's cells hold: the plain text of [`ProseRow`]s, or a caller's own laid-out text
/// (a Markdown table's formatting, links and chips).
pub(crate) trait TableCells {
    /// Changes whenever what a cell shows does: the measures are kept while it stays the same.
    fn key(&self, ui: &Ui) -> u64;
    /// The cell's text, as assistive technology reads it.
    fn plain(&self, at: CellAt) -> String;
    /// The cell's text laid out in the table's type, `strong` in a heading, wrapping at `wrap`.
    fn job(&self, ui: &Ui, at: CellAt, strong: bool, wrap: f32) -> LayoutJob;
    /// Whether the cell holds something Tab stops at, so that it is there out of view too.
    fn has_stops(&self, _ui: &Ui, _at: CellAt) -> bool {
        false
    }
    /// Draws the laid-out cell at `origin`.
    fn paint(&mut self, ui: &mut Ui, at: CellAt, galley: Arc<Galley>, origin: Pos2);
}

/// A [`ProseTable`]'s own cells: its headings and its rows' plain text.
struct PlainCells<'t> {
    table: &'t ProseTable,
    size: f32,
    line_height: f32,
}

impl TableCells for PlainCells<'_> {
    fn key(&self, _ui: &Ui) -> u64 {
        let cells = |row: &ProseRow| egui::util::hash(&row.cells);
        let body: Vec<u64> = self.table.rows.iter().map(cells).collect();
        let foot: Vec<u64> = self.table.footer.iter().map(cells).collect();
        egui::util::hash((body, foot))
    }

    fn plain(&self, at: CellAt) -> String {
        let row = match at.part {
            Part::Head => {
                return self
                    .table
                    .columns
                    .get(at.column)
                    .map(|column| column.label.clone())
                    .unwrap_or_default();
            }
            Part::Body => self.table.rows.get(at.row),
            Part::Foot => self.table.footer.get(at.row),
        };
        row.and_then(|row| row.cells.get(at.column))
            .cloned()
            .unwrap_or_default()
    }

    fn job(&self, ui: &Ui, at: CellAt, strong: bool, wrap: f32) -> LayoutJob {
        let theme = Theme::of(ui);
        let weight = if strong {
            Weight::Strong
        } else {
            Weight::Regular
        };
        let font = theme.font(self.size, weight);
        let mut job = LayoutJob::simple(self.plain(at), font, theme.text(), wrap);
        for section in &mut job.sections {
            section.format.line_height = Some(self.line_height);
        }
        job.wrap.max_width = wrap;
        job
    }

    fn paint(&mut self, ui: &mut Ui, _at: CellAt, galley: Arc<Galley>, origin: Pos2) {
        let color = Theme::of(ui).text();
        ui.painter().galley(origin, galley, color);
    }
}

/// `.ui-prose-table :is(th, td) { padding: 4px 8px }`.
const PAD_X: f32 = 8.0;
const PAD_Y: f32 = 4.0;
/// The cell border width. Borders are centred on cell edges, so the outer ones stick out by half
/// of it; the table keeps that half inside its own box, as the collapsing border model does,
/// so a clipping frame (the Markdown scroll area) never cuts the outer edges off.
const BORDER: f32 = 1.0;

/// Up to this many cells a table draws whole, so assistive technology reads all of it; a longer
/// one draws the rows and columns in view, and the cells with links next to them
/// (RC-PROSE-TABLE-1.6).
const DRAWN_WHOLE: usize = 1_000;

/// A table's column widths and row heights, with what their key only points to.
struct Measures {
    widths: Vec<f32>,
    head: f32,
    body: Vec<f32>,
    foot: Vec<f32>,
    /// The cells Tab stops in, in reading order.
    stops: Vec<CellAt>,
    _probe: Arc<Galley>,
}

/// Column widths for `natural` (unwrapped) and `least` (longest word) content widths filling
/// `width`, as an automatic table layout does: extra room goes to each column by its natural
/// width; short room takes from the columns that can wrap.
fn column_widths(natural: &[f32], least: &[f32], width: f32) -> Vec<f32> {
    let total: f32 = natural.iter().sum();
    if total <= width || total <= 0.0 {
        let extra = (width - total).max(0.0);
        return natural
            .iter()
            .map(|w| {
                w + if total > 0.0 {
                    extra * w / total
                } else {
                    extra / natural.len() as f32
                }
            })
            .collect();
    }
    let floor: f32 = least.iter().sum();
    if floor >= width {
        return least.to_vec();
    }
    let slack: f32 = natural.iter().zip(least).map(|(n, l)| n - l).sum();
    let room = width - floor;
    natural
        .iter()
        .zip(least)
        .map(|(n, l)| {
            l + if slack > 0.0 {
                room * (n - l) / slack
            } else {
                0.0
            }
        })
        .collect()
}

/// Whether the widget with keyboard focus is among those drawn so far.
fn holds_focus(ui: &Ui) -> bool {
    ui.memory(egui::Memory::focused).is_some_and(|id| {
        ui.ctx()
            .viewport(|view| view.this_pass.widgets.contains(id))
    })
}

impl egui::Widget for ProseTable {
    fn ui(self, ui: &mut Ui) -> Response {
        let size = self.size(ui);
        let line_height = Theme::of(ui).line_height(size);
        let mut cells = PlainCells {
            table: &self,
            size,
            line_height,
        };
        crate::common::upright(ui, |ui| self.show_upright(ui, &mut cells))
    }
}

impl ProseTable {
    /// The size of its text: that of the text around it (`.ui-prose-table { font: inherit }`)
    /// unless the table sets its own.
    fn size(&self, ui: &Ui) -> f32 {
        self.text_size
            .unwrap_or_else(|| egui::FontSelection::Default.resolve(ui.style()).size)
    }

    /// Draws the table with `cells` in place of its rows' plain text: its rows give their number
    /// and the current one.
    #[cfg(feature = "conversation")]
    pub(crate) fn show_cells(&self, ui: &mut Ui, cells: &mut dyn TableCells) -> Response {
        crate::common::upright(ui, |ui| self.show_upright(ui, cells))
    }

    /// Whether the cells of `part` in `column` are headers, in the strong face.
    fn is_header(&self, part: Part, column: usize) -> bool {
        part == Part::Head
            || part == Part::Foot
            || self.columns.get(column).is_some_and(|c| c.row_header)
    }

    /// Draws it from its top left corner down.
    #[expect(
        clippy::too_many_lines,
        reason = "one pass lays out, paints and names the table"
    )]
    fn show_upright(&self, ui: &mut Ui, cells: &mut dyn TableCells) -> Response {
        let theme = Theme::of(ui);
        let size = self.size(ui);
        let regular = theme.font(size, Weight::Regular);
        let strong = theme.font(size, Weight::Strong);
        // Cells inherit the document's `line-height: 1.5` (RC-THEME-3.2).
        let line_height = theme.line_height(size);
        let count = self.columns.len().max(1);
        let font_of = |part: Part, column: usize| {
            if self.is_header(part, column) {
                strong.clone()
            } else {
                regular.clone()
            }
        };
        let width = ui.available_width();
        // The column widths and row heights take every cell: they are kept while what they come
        // from stays the same (RC-PROSE-TABLE-1.6).
        let probe = crate::common::atlas_probe(ui);
        let inputs = (
            self.columns
                .iter()
                .map(|column| (&column.label, column.row_header))
                .collect::<Vec<_>>(),
            (cells.key(ui), self.rows.len(), self.footer.len()),
            (&regular, &strong),
            [width, line_height, ui.ctx().pixels_per_point()].map(f32::to_bits),
            Arc::as_ptr(&probe).addr(),
        );
        let ctx = ui.ctx().clone();
        let layout = |ui: &Ui, cells: &dyn TableCells, at: CellAt, wrap: f32| -> Arc<Galley> {
            let job = cells.job(ui, at, self.is_header(at.part, at.column), wrap);
            ctx.fonts_mut(|fonts| fonts.layout_job(job))
        };
        let measures_id = ui.next_auto_id().with("prose-table-measures");
        let parts = [
            (Part::Body, self.rows.len()),
            (Part::Foot, self.footer.len()),
        ];
        let measures = memo(ui.ctx(), measures_id, &inputs, || {
            // Natural and least widths per column, over every row.
            let mut natural = vec![0.0_f32; count];
            let mut least = vec![0.0_f32; count];
            let mut stops = Vec::new();
            let mut measure = |at: CellAt| {
                if cells.has_stops(ui, at) {
                    stops.push(at);
                }
                let line = layout(ui, &*cells, at, f32::INFINITY).size().x;
                let font = font_of(at.part, at.column);
                let word = cells
                    .plain(at)
                    .split_whitespace()
                    .map(|word| crate::common::galley(ui, word, font.clone()).size().x)
                    .fold(0.0_f32, f32::max);
                if let Some(natural) = natural.get_mut(at.column) {
                    *natural = natural.max(line + PAD_X * 2.0);
                }
                if let Some(least) = least.get_mut(at.column) {
                    *least = least.max(word + PAD_X * 2.0);
                }
            };
            for column in 0..self.columns.len() {
                measure(CellAt {
                    part: Part::Head,
                    row: 0,
                    column,
                });
            }
            for (part, rows) in parts {
                for row in 0..rows {
                    for column in 0..count {
                        measure(CellAt { part, row, column });
                    }
                }
            }
            let widths = column_widths(&natural, &least, (width - BORDER).max(0.0));
            let height = |part: Part, row: usize| {
                widths
                    .iter()
                    .enumerate()
                    .map(|(column, width)| {
                        let at = CellAt { part, row, column };
                        layout(ui, &*cells, at, width - PAD_X * 2.0).size().y
                    })
                    .fold(0.0_f32, f32::max)
                    + PAD_Y * 2.0
            };
            Arc::new(Measures {
                head: height(Part::Head, 0),
                body: (0..self.rows.len())
                    .map(|row| height(Part::Body, row))
                    .collect(),
                foot: (0..self.footer.len())
                    .map(|row| height(Part::Foot, row))
                    .collect(),
                widths,
                stops,
                _probe: Arc::clone(&probe),
            })
        });
        let widths = &measures.widths;
        let table_width: f32 = widths.iter().sum();
        // A long table draws only the cells in view.
        let long = count * (self.rows.len() + self.footer.len()) > DRAWN_WHOLE;
        let caption = self.caption.as_deref().map(|text| {
            let mut job = LayoutJob::simple(text.to_owned(), regular.clone(), theme.muted(), width);
            job.wrap.max_width = width;
            ui.fonts_mut(|fonts| fonts.layout_job(job))
        });
        let mut builder = UiBuilder::new().accessibility_role(Role::Table);
        if let Some(name) = self.caption.as_ref().or(self.name.as_ref()) {
            builder = builder.accessibility_label(name.clone());
        }
        let columns = &self.columns;
        let sticky = self.sticky_header;
        let focused_id = measures_id.with("focused");
        let was_focused: Option<CellAt> = if long {
            crate::common::memory::load::<Option<CellAt>>(ui.ctx(), focused_id).flatten()
        } else {
            None
        };
        let mut focused = None;
        crate::common::access::scope(ui, builder, |ui| {
            // .ui-prose-table { margin-block: 8px }; sticky tables drop the top margin.
            let top = ui.cursor().min.y + if sticky { 0.0 } else { 8.0 };
            let edge = ui.cursor().min.x;
            let left = edge + BORDER / 2.0;
            let mut y = top;
            if let Some(galley) = caption {
                // .ui-prose-table__caption { padding-block-end: 4px }
                ui.painter()
                    .galley(pos2(edge, y), galley.clone(), theme.muted());
                y += galley.size().y + 4.0;
            }
            y += BORDER / 2.0;
            let border = theme.border();
            // The cells out of view whose links Tab reaches: all of them, or in a long table the
            // focused one and the nearest before and after it and the view.
            let mut near = Vec::new();
            if long && !measures.stops.is_empty() {
                let mut row_top = y + measures.head;
                let mut place = |part: Part, heights: &[f32]| -> Vec<(CellAt, f32, f32)> {
                    let from = |height: &f32| {
                        let top = row_top;
                        row_top += height;
                        (top, row_top)
                    };
                    let rows: Vec<(f32, f32)> = heights.iter().map(from).collect();
                    let stops = measures.stops.iter().filter(|at| at.part == part);
                    stops
                        .filter_map(|at| rows.get(at.row).map(|(top, end)| (*at, *top, *end)))
                        .collect()
                };
                let mut stops = place(Part::Body, &measures.body);
                stops.extend(place(Part::Foot, &measures.foot));
                let view = ui.clip_rect().y_range();
                let at_focus = stops.iter().position(|stop| Some(stop.0) == was_focused);
                let before = stops.iter().rposition(|(_, _, end)| *end <= view.min);
                let after = stops.iter().position(|(_, top, _)| *top >= view.max);
                let beside = at_focus.map(|at| [at.checked_sub(1), Some(at), Some(at + 1)]);
                near = [before, after]
                    .into_iter()
                    .chain(beside.into_iter().flatten())
                    .flatten()
                    .filter_map(|at| stops.get(at).map(|stop| stop.0))
                    .collect();
            }
            let kept = |at: CellAt| {
                if long {
                    near.contains(&at)
                } else {
                    measures.stops.contains(&at)
                }
            };
            let mut row_ui = |ui: &mut Ui,
                              cells: &mut dyn TableCells,
                              (y, height): (f32, f32),
                              (part, row): (Part, usize),
                              current: bool,
                              paint: bool| {
                let rect = Rect::from_min_size(pos2(left, y), vec2(table_width, height));
                let near = near.iter().any(|at| (at.part, at.row) == (part, row));
                if long && part != Part::Head && !near && !ui.is_rect_visible(rect) {
                    return;
                }
                let row_builder = UiBuilder::new()
                    .max_rect(rect)
                    .accessibility_role(Role::Row)
                    .layout(egui::Layout::left_to_right(Align::Min));
                crate::common::access::scope(ui, row_builder, |ui| {
                    if current {
                        crate::common::access::accesskit_node(
                            ui.ctx(),
                            ui.unique_id(),
                            &mut |node| {
                                node.set_aria_current(egui::accesskit::AriaCurrent::True);
                            },
                        );
                    }
                    let mut x = left;
                    for (column, width) in widths.iter().enumerate() {
                        let cell = Rect::from_min_size(pos2(x, y), vec2(*width, height));
                        x += width;
                        let at = CellAt { part, row, column };
                        let kept = kept(at);
                        if long && !kept && !ui.is_rect_visible(cell) {
                            continue;
                        }
                        let galley = layout(ui, &*cells, at, width - PAD_X * 2.0);
                        let row_header =
                            part != Part::Head && columns.get(column).is_some_and(|c| c.row_header);
                        let role = match part {
                            Part::Head => Role::ColumnHeader,
                            _ if row_header => Role::RowHeader,
                            Part::Body | Part::Foot => Role::Cell,
                        };
                        let response = ui.allocate_rect(cell, Sense::hover());
                        let text = cells.plain(at);
                        crate::common::access::widget_info(&response, &|| {
                            WidgetInfo::labeled(role, true, &text)
                        });
                        if paint && (kept || ui.is_rect_visible(cell)) {
                            let painter = ui.painter();
                            if part == Part::Head {
                                painter.rect_filled(cell, 0.0, theme.surface());
                            }
                            // border-collapse: neighbours' borders share one centred line.
                            painter.rect_stroke(
                                cell,
                                0.0,
                                Stroke::new(BORDER, border),
                                egui::StrokeKind::Middle,
                            );
                            if part == Part::Foot {
                                // tfoot cells: border-top-width: 2px.
                                painter.hline(
                                    cell.x_range(),
                                    cell.top() + 1.0,
                                    Stroke::new(2.0, border),
                                );
                            }
                            let align = columns.get(column).map(|c| c.align).unwrap_or_default();
                            let inner = cell.shrink2(vec2(PAD_X, PAD_Y));
                            let gx = align.left(inner, galley.size().x);
                            let had_focus = long && holds_focus(ui);
                            cells.paint(ui, at, galley, pos2(gx, inner.top()));
                            if long && !had_focus && holds_focus(ui) {
                                focused = Some(at);
                            }
                        }
                    }
                });
            };
            let head_y = y;
            row_ui(
                ui,
                cells,
                (y, measures.head),
                (Part::Head, 0),
                false,
                !sticky,
            );
            y += measures.head;
            for (part, rows, heights) in [
                (Part::Body, &self.rows, &measures.body),
                (Part::Foot, &self.footer, &measures.foot),
            ] {
                for (index, (row, height)) in rows.iter().zip(heights).enumerate() {
                    row_ui(ui, cells, (y, *height), (part, index), row.current, true);
                    y += height;
                }
            }
            if sticky {
                // The heading row sticks to the top of the visible area while the table passes.
                let stuck = ui
                    .clip_rect()
                    .top()
                    .clamp(head_y, (y - measures.head).max(head_y));
                // Painted last, it covers the rows on their own layer.
                let mut x = left;
                for (column, width) in widths.iter().enumerate() {
                    let at = CellAt {
                        part: Part::Head,
                        row: 0,
                        column,
                    };
                    let galley = layout(ui, &*cells, at, width - PAD_X * 2.0);
                    let cell = Rect::from_min_size(pos2(x, stuck), vec2(*width, measures.head));
                    let painter = ui.painter();
                    painter.rect_filled(cell, 0.0, theme.surface());
                    painter.rect_stroke(
                        cell,
                        0.0,
                        Stroke::new(BORDER, border),
                        egui::StrokeKind::Middle,
                    );
                    let align = columns.get(column).map(|c| c.align).unwrap_or_default();
                    let inner = cell.shrink2(vec2(PAD_X, PAD_Y));
                    let gx = align.left(inner, galley.size().x);
                    cells.paint(ui, at, galley, pos2(gx, inner.top()));
                    x += *width;
                }
            }
            if long {
                crate::common::memory::store_if_changed(ui.ctx(), focused_id, focused);
            }
            let bottom = y + BORDER / 2.0 + 8.0;
            ui.allocate_rect(
                Rect::from_min_max(
                    pos2(edge, top - if sticky { 0.0 } else { 8.0 }),
                    pos2(left + table_width + BORDER / 2.0, bottom),
                ),
                Sense::hover(),
            );
        })
        .response
    }
}
