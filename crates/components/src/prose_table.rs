//! Prose table: a table that belongs to running text, with plain headings and rows in the text's
//! typography and no interaction of its own (RC-PROSE-TABLE-1, RC-PROSE-TABLE-2).

use std::sync::Arc;

use egui::text::LayoutJob;
use egui::{
    Align, Galley, Rect, Response, Role, Sense, Stroke, Ui, UiBuilder, WidgetInfo, pos2, vec2,
};
use rusty_theme::{Theme, Weight};

use crate::common::memory::memo;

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

    /// Aligns the heading and every cell of the column (RC-PROSE-TABLE-2.4).
    pub fn align(mut self, align: ColumnAlign) -> Self {
        self.align = align;
        self
    }

    /// Makes the column's cells row headers, so each names its row (RC-PROSE-TABLE-2.3).
    pub fn row_header(mut self, row_header: bool) -> Self {
        self.row_header = row_header;
        self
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Head,
    Body,
    Foot,
}

/// `.ui-prose-table :is(th, td) { padding: 4px 8px }`.
const PAD_X: f32 = 8.0;
const PAD_Y: f32 = 4.0;
/// The cell border width. Borders are centred on cell edges, so the outer ones stick out by half
/// of it; the table keeps that half inside its own box, as the collapsing border model does,
/// so a clipping frame (the Markdown scroll area) never cuts the outer edges off.
const BORDER: f32 = 1.0;

/// Up to this many cells a table draws whole, so assistive technology reads all of it; a longer
/// one draws the rows and columns in view (RC-PROSE-TABLE-1.6).
const DRAWN_WHOLE: usize = 1_000;

/// A table's column widths and row heights, with what their key only points to.
struct Measures {
    widths: Vec<f32>,
    head: f32,
    body: Vec<f32>,
    foot: Vec<f32>,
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

impl egui::Widget for ProseTable {
    fn ui(self, ui: &mut Ui) -> Response {
        crate::common::upright(ui, |ui| self.show_upright(ui))
    }
}

impl ProseTable {
    /// Draws it from its top left corner down.
    #[expect(
        clippy::too_many_lines,
        reason = "one pass lays out, paints and names the table"
    )]
    fn show_upright(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let size = self.text_size.unwrap_or(tokens.font_size_md);
        let regular = theme.font(size, Weight::Regular);
        let strong = theme.font(size, Weight::Strong);
        // Cells inherit the document's `line-height: 1.5` (RC-THEME-3.2).
        let line_height = theme.line_height(size);
        let count = self.columns.len().max(1);
        let cell_text = |row: &ProseRow, column: usize| -> String {
            row.cells.get(column).cloned().unwrap_or_default()
        };
        let font_of = |part: Part, column: usize| {
            let header = part == Part::Head
                || part == Part::Foot
                || self.columns.get(column).is_some_and(|c| c.row_header);
            if header {
                strong.clone()
            } else {
                regular.clone()
            }
        };
        let width = ui.available_width();
        // The column widths and row heights take every cell: they are kept while what they come
        // from stays the same (RC-PROSE-TABLE-1.6).
        let probe = crate::common::atlas_probe(ui);
        let cells = |rows: &[ProseRow]| {
            egui::util::hash(rows.iter().map(|row| &row.cells).collect::<Vec<_>>())
        };
        let inputs = (
            self.columns
                .iter()
                .map(|column| (&column.label, column.row_header))
                .collect::<Vec<_>>(),
            [cells(&self.rows), cells(&self.footer)],
            (&regular, &strong),
            [width, line_height, ui.ctx().pixels_per_point()].map(f32::to_bits),
            Arc::as_ptr(&probe).addr(),
        );
        let ctx = ui.ctx().clone();
        let layout = |text: &str, font: egui::FontId, wrap: f32| -> Arc<Galley> {
            let mut job = LayoutJob::simple(text.to_owned(), font, theme.text(), wrap);
            for section in &mut job.sections {
                section.format.line_height = Some(line_height);
            }
            job.wrap.max_width = wrap;
            ctx.fonts_mut(|fonts| fonts.layout_job(job))
        };
        let heading = |column: usize| {
            self.columns
                .get(column)
                .map(|column| column.label.clone())
                .unwrap_or_default()
        };
        let measures_id = ui.next_auto_id().with("prose-table-measures");
        let measures = memo(ui.ctx(), measures_id, &inputs, || {
            // Natural and least widths per column, over every row.
            let mut natural = vec![0.0_f32; count];
            let mut least = vec![0.0_f32; count];
            let mut measure = |text: &str, font: &egui::FontId, column: usize| {
                let line = crate::common::galley(ui, text, font.clone()).size().x;
                let word = text
                    .split_whitespace()
                    .map(|word| crate::common::galley(ui, word, font.clone()).size().x)
                    .fold(0.0_f32, f32::max);
                if let Some(natural) = natural.get_mut(column) {
                    *natural = natural.max(line + PAD_X * 2.0);
                }
                if let Some(least) = least.get_mut(column) {
                    *least = least.max(word + PAD_X * 2.0);
                }
            };
            for (column, heading) in self.columns.iter().enumerate() {
                measure(&heading.label, &strong, column);
            }
            for (part, rows) in [(Part::Body, &self.rows), (Part::Foot, &self.footer)] {
                for row in rows {
                    for column in 0..count {
                        measure(&cell_text(row, column), &font_of(part, column), column);
                    }
                }
            }
            let widths = column_widths(&natural, &least, (width - BORDER).max(0.0));
            let height = |part: Part, text: &dyn Fn(usize) -> String| {
                widths
                    .iter()
                    .enumerate()
                    .map(|(column, width)| {
                        let wrap = width - PAD_X * 2.0;
                        layout(&text(column), font_of(part, column), wrap).size().y
                    })
                    .fold(0.0_f32, f32::max)
                    + PAD_Y * 2.0
            };
            let head = height(Part::Head, &|column| heading(column));
            let body = self
                .rows
                .iter()
                .map(|row| height(Part::Body, &|c| cell_text(row, c)));
            let foot = self
                .footer
                .iter()
                .map(|row| height(Part::Foot, &|c| cell_text(row, c)));
            Arc::new(Measures {
                head,
                body: body.collect(),
                foot: foot.collect(),
                widths,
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
        ui.scope_builder(builder, |ui| {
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
            let row_ui = |ui: &mut Ui,
                          y: f32,
                          part: Part,
                          text: &dyn Fn(usize) -> String,
                          height: f32,
                          current: bool,
                          paint: bool| {
                let rect = Rect::from_min_size(pos2(left, y), vec2(table_width, height));
                if long && part != Part::Head && !ui.is_rect_visible(rect) {
                    return;
                }
                let row_builder = UiBuilder::new()
                    .max_rect(rect)
                    .accessibility_role(Role::Row)
                    .layout(egui::Layout::left_to_right(Align::Min));
                ui.scope_builder(row_builder, |ui| {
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
                        if long && !ui.is_rect_visible(cell) {
                            continue;
                        }
                        let galley =
                            layout(&text(column), font_of(part, column), width - PAD_X * 2.0);
                        let row_header =
                            part != Part::Head && columns.get(column).is_some_and(|c| c.row_header);
                        let role = match part {
                            Part::Head => Role::ColumnHeader,
                            _ if row_header => Role::RowHeader,
                            Part::Body | Part::Foot => Role::Cell,
                        };
                        let response = ui.allocate_rect(cell, Sense::hover());
                        let text = galley.text().to_owned();
                        crate::common::access::widget_info(&response, &|| {
                            WidgetInfo::labeled(role, true, &text)
                        });
                        if paint && ui.is_rect_visible(cell) {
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
                            let gx = match align {
                                ColumnAlign::Start => inner.left(),
                                ColumnAlign::Center => inner.center().x - galley.size().x / 2.0,
                                ColumnAlign::End => inner.right() - galley.size().x,
                            };
                            painter.galley(pos2(gx, inner.top()), galley, theme.text());
                        }
                    }
                });
            };
            let head_y = y;
            row_ui(ui, y, Part::Head, &heading, measures.head, false, !sticky);
            y += measures.head;
            for (part, rows, heights) in [
                (Part::Body, &self.rows, &measures.body),
                (Part::Foot, &self.footer, &measures.foot),
            ] {
                for (row, height) in rows.iter().zip(heights) {
                    let text = |column: usize| cell_text(row, column);
                    row_ui(ui, y, part, &text, *height, row.current, true);
                    y += height;
                }
            }
            if sticky {
                // The heading row sticks to the top of the visible area while the table passes.
                let stuck = ui
                    .clip_rect()
                    .top()
                    .clamp(head_y, (y - measures.head).max(head_y));
                let painter = ui.painter().clone().with_layer_id(egui::LayerId::new(
                    egui::Order::Middle,
                    ui.scope_id().with("sticky-header"),
                ));
                let painter = painter.with_clip_rect(ui.clip_rect());
                let mut x = left;
                for (column, width) in widths.iter().enumerate() {
                    let galley = layout(&heading(column), strong.clone(), width - PAD_X * 2.0);
                    let cell = Rect::from_min_size(pos2(x, stuck), vec2(*width, measures.head));
                    painter.rect_filled(cell, 0.0, theme.surface());
                    painter.rect_stroke(
                        cell,
                        0.0,
                        Stroke::new(BORDER, border),
                        egui::StrokeKind::Middle,
                    );
                    let align = columns.get(column).map(|c| c.align).unwrap_or_default();
                    let inner = cell.shrink2(vec2(PAD_X, PAD_Y));
                    let gx = match align {
                        ColumnAlign::Start => inner.left(),
                        ColumnAlign::Center => inner.center().x - galley.size().x / 2.0,
                        ColumnAlign::End => inner.right() - galley.size().x,
                    };
                    painter.galley(pos2(gx, inner.top()), galley, theme.text());
                    x += *width;
                }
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
