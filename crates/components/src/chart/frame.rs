//! The frame every chart shares (RC-CHART-1): header, summary, legend, body or table, and the
//! axes and references drawn in the body.

use crate::common::access;
use std::sync::Arc;

use egui::{
    Align2, Color32, CornerRadius, CursorIcon, EventFilter, Galley, Id, Key, Painter, Pos2, Rect,
    Response, Role, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use super::scale::{Linear, tick_count};
use super::{Options, Reference, XValue};
use crate::common::{dashed_line, focus_visible, galley, paint_focus_halo};
use crate::{Glyph, ProseColumn, ProseRow, ProseTable};

/// Where a drawn value sits along its series (an x, a category, a day), and how many values before
/// it sit there too.
pub(crate) type Place = (u64, usize);

/// A drawn value's identity: its series' id and its place, so it stays the same value when others
/// come or go before it.
pub(crate) type Key2 = (String, Place);

/// What a chart keeps between frames: hidden series, the view, the keyboard's value.
#[derive(Clone, Debug, Default)]
pub(crate) struct Memory {
    pub hidden: Vec<String>,
    pub table: bool,
    pub current: Option<Key2>,
    pub dismissed: Option<Key2>,
    /// The frame Escape dismissed that value's tooltip in.
    pub dismissed_at: Option<u64>,
    pub legend_focus: usize,
    /// The series whose legend item is hovered or focused, or was just shown again, while it
    /// shows: a line chart draws it last (RC-CHART-2.4).
    pub highlight: Option<String>,
}

impl Memory {
    pub fn load(ui: &Ui, id: Id, options: &Options) -> Self {
        ui.data(|data| data.get_temp(id.with("chart-memory")))
            .unwrap_or_else(|| Self {
                hidden: options.default_hidden.clone(),
                table: options.default_table,
                ..Self::default()
            })
    }

    fn store(self, ui: &Ui, id: Id) {
        ui.data_mut(|data| data.insert_temp(id.with("chart-memory"), self));
    }

    pub fn is_hidden(&self, id: &str) -> bool {
        self.hidden.iter().any(|hidden| hidden == id)
    }
}

/// A drawn value that the pointer or the keyboard made active.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValueRef {
    /// Its series' id (a donut segment's id, or empty for a heatmap's one series).
    pub series: String,
    /// Its index in the list the host gave: a bar's category, a point among its series' points, an
    /// event among the chart's events, also when others are unreadable or the list is out of
    /// order. Zero for a donut's segment; a heatmap day's offset from the first day drawn.
    pub index: usize,
}

/// What a chart did this frame.
#[derive(Debug)]
pub struct ChartResponse {
    /// The whole chart.
    pub response: Response,
    /// The ids of the hidden series.
    pub hidden: Vec<String>,
    /// Whether the legend showed or hid a series this frame.
    pub hidden_changed: bool,
    /// Whether the table view shows.
    pub table_view: bool,
    /// Whether the view toggle was pressed this frame.
    pub view_changed: bool,
    /// The hovered or focused value.
    pub active: Option<ValueRef>,
}

/// One series' toggle in a legend.
pub(crate) struct LegendItem {
    pub id: String,
    pub label: String,
    pub color: Color32,
    pub swatch: Swatch,
}

/// How a legend item's swatch draws its series (`.ui-chart-legend__swatch[data-swatch]`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Swatch {
    /// An 8px square, as bars, slices and scatter points fill.
    Square,
    /// An 18px line 2px thick, as a line chart draws a series.
    Line,
    /// [`Swatch::Line`] dashed, as a line chart draws a neutral series.
    Dashed,
}

impl Swatch {
    /// The swatch's box.
    fn size(self) -> Vec2 {
        match self {
            Self::Square => Vec2::splat(8.0),
            Self::Line | Self::Dashed => vec2(18.0, 2.0),
        }
    }
}

/// The table view's columns and rows; each row's first cell heads it.
#[derive(Default)]
pub(crate) struct Table {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

/// What a chart hands its frame.
pub(crate) struct Parts<'a> {
    pub summary: String,
    pub empty: bool,
    pub legend: Option<Vec<LegendItem>>,
    pub table: &'a dyn Fn() -> Table,
}

/// Draws the frame around `body`, which draws the values and returns the active one.
pub(crate) fn show(
    ui: &mut Ui,
    id: Id,
    label: &str,
    options: &Options,
    mut memory: Memory,
    parts: &Parts<'_>,
    body: impl FnOnce(&mut Ui, &mut Memory) -> Option<ValueRef>,
) -> ChartResponse {
    let theme = Theme::of(ui);
    // A chart with nothing drawn is summarised by its empty state (RC-CHART-4.5).
    let summary = options.summary.clone().unwrap_or_else(|| {
        if parts.empty {
            "No data".to_owned()
        } else {
            parts.summary.clone()
        }
    });
    let before = (memory.hidden.clone(), memory.table);
    let mut active = None;
    let inner = ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        header(ui, id, label, &mut memory, &theme);
        if options.show_summary {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(&summary)
                        .color(theme.muted())
                        .font(theme.font(theme.tokens.font_size_md, Weight::Regular))
                        .line_height(Some(theme.line_height(theme.tokens.font_size_md))),
                )
                .wrap(),
            );
        }
        if memory.table {
            table(ui, label, &(parts.table)());
        } else {
            // The legend stays over an empty drawing, so a hidden series can be shown again.
            if let Some(items) = &parts.legend {
                legend(ui, id, items, &mut memory, &theme);
            }
            if parts.empty {
                empty(ui, &theme);
            } else {
                active = body(ui, &mut memory);
            }
        }
    });
    let figure = ui.interact(inner.response.rect, id, Sense::hover());
    access::widget_info(&figure, &|| WidgetInfo::labeled(Role::Figure, true, label));
    access::accesskit_node(ui.ctx(), id, &mut |node| {
        node.set_description(summary.clone());
    });
    let hidden_changed = before.0 != memory.hidden;
    let view_changed = before.1 != memory.table;
    if hidden_changed || view_changed {
        ui.ctx().request_discard("a chart's series or view changed");
    }
    let response = ChartResponse {
        response: figure,
        hidden: memory.hidden.clone(),
        hidden_changed,
        table_view: memory.table,
        view_changed,
        active,
    };
    memory.store(ui, id);
    response
}

/// The title and the "Show as table" toggle (RC-CHART-1.1, RC-CHART-1.3).
fn header(ui: &mut Ui, id: Id, label: &str, memory: &mut Memory, theme: &Theme) {
    let tokens = theme.tokens;
    let title = (!label.is_empty())
        .then(|| galley(ui, label, theme.font(tokens.font_size, Weight::Strong)));
    let text = galley(
        ui,
        "Show as table",
        theme.font(tokens.font_size_sm, Weight::Regular),
    );
    let icon = Size::Sm.icon_size(tokens);
    // .ui-chart__view-toggle: padding 2px 8px, gap 4px, a 1px border around a line of small text.
    let toggle_size = vec2(
        8.0 + icon + 4.0 + text.size().x + 8.0 + 2.0,
        theme.line_height(tokens.font_size_sm).max(icon) + 4.0 + 2.0,
    );
    // The title is a line of body text; the row is as tall as its taller item, both centred.
    let height = if title.is_some() {
        theme.line_height(tokens.font_size).max(toggle_size.y)
    } else {
        toggle_size.y
    };
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    if let Some(title) = title {
        let pos = pos2(row.min.x, row.center().y - title.size().y / 2.0);
        ui.painter().galley(pos, title, theme.text());
    }
    let rect = Rect::from_min_size(
        pos2(
            row.max.x - toggle_size.x,
            row.center().y - toggle_size.y / 2.0,
        ),
        toggle_size,
    );
    let response = crate::common::press::button(ui, rect, id.with("view-toggle"))
        .on_hover_cursor(CursorIcon::PointingHand);
    access::widget_info(&response, &|| {
        WidgetInfo::selected(Role::Button, true, memory.table, "Show as table")
    });
    if response.clicked() {
        memory.table = !memory.table;
    }
    let corner = rusty_theme::radius(tokens.radius);
    let painter = ui.painter();
    let fill = if memory.table {
        theme.selected()
    } else if response.hovered() {
        theme.hover()
    } else {
        theme.canvas()
    };
    painter.rect(
        rect,
        corner,
        fill,
        Stroke::new(1.0, theme.border()),
        StrokeKind::Inside,
    );
    let icon_rect = Rect::from_center_size(
        pos2(rect.min.x + 9.0 + icon / 2.0, rect.center().y),
        Vec2::splat(icon),
    );
    Glyph::TableCells.paint(painter, icon_rect, theme.text());
    painter.galley(
        pos2(icon_rect.max.x + 4.0, rect.center().y - text.size().y / 2.0),
        text,
        theme.text(),
    );
    if focus_visible(&response) {
        paint_focus_halo(painter, rect, corner, theme);
    }
}

/// "No data", muted and centred (RC-CHART-4.5).
fn empty(ui: &mut Ui, theme: &Theme) {
    let text = galley(
        ui,
        "No data",
        theme.font(theme.tokens.font_size, Weight::Regular),
    );
    // .ui-chart__empty: padding 24px 0.
    let (rect, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), text.size().y + 48.0),
        Sense::hover(),
    );
    access::widget_info(&response, &|| {
        WidgetInfo::labeled(Role::Label, true, "No data")
    });
    ui.painter()
        .galley(rect.center() - text.size() / 2.0, text, theme.muted());
}

/// Items of `sizes` in rows that wrap at `width`, 12 apart and 4 between rows
/// (`.ui-chart-legend { gap: 4px 12px }`): where each goes, and the height they take.
pub(crate) fn wrap_items(sizes: &[Vec2], width: f32) -> (Vec<Rect>, f32) {
    let mut places = Vec::with_capacity(sizes.len());
    let (mut x, mut y, mut row_height) = (0.0f32, 0.0f32, 0.0f32);
    for size in sizes {
        if x > 0.0 && x + size.x > width {
            x = 0.0;
            y += row_height + 4.0;
            row_height = 0.0;
        }
        places.push(Rect::from_min_size(pos2(x, y), *size));
        x += size.x + 12.0;
        row_height = row_height.max(size.y);
    }
    (places, y + row_height)
}

/// The series toggles: one tab stop, arrows between items, one series always shown
/// (RC-CHART-2).
fn legend(ui: &mut Ui, id: Id, items: &[LegendItem], memory: &mut Memory, theme: &Theme) {
    let tokens = theme.tokens;
    let font = theme.font(tokens.font_size_sm, Weight::Regular);
    let galleys: Vec<_> = items
        .iter()
        .map(|item| galley(ui, &item.label, font.clone()))
        .collect();
    // .ui-chart-legend__item: padding 2px 4px around a line of small text, the swatch and 4px
    // after it; gap 4px 12px.
    let line = theme.line_height(tokens.font_size_sm);
    let sizes: Vec<Vec2> = galleys
        .iter()
        .zip(items)
        .map(|(text, item)| {
            vec2(
                4.0 + item.swatch.size().x + 4.0 + text.size().x + 4.0,
                line + 4.0,
            )
        })
        .collect();
    let width = ui.available_width();
    let (places, height) = wrap_items(&sizes, width);
    let (bar, group) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let group_id = id.with("legend");
    access::widget_info(&group, &|| {
        WidgetInfo::labeled(Role::Toolbar, true, "Legend")
    });
    let count = items.len();
    memory.highlight = None;
    memory.legend_focus = memory.legend_focus.min(count.saturating_sub(1));
    let focused = (0..count).find(|index| ui.memory(|m| m.has_focus(group_id.with(index))));
    if let Some(index) = focused {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                group_id.with(index),
                EventFilter {
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    ..EventFilter::default()
                },
            );
        });
        let next = ui.input(|input| {
            if input.key_pressed(Key::ArrowRight) || input.key_pressed(Key::ArrowDown) {
                Some((index + 1).min(count - 1))
            } else if input.key_pressed(Key::ArrowLeft) || input.key_pressed(Key::ArrowUp) {
                Some(index.saturating_sub(1))
            } else if input.key_pressed(Key::Home) {
                Some(0)
            } else if input.key_pressed(Key::End) {
                Some(count - 1)
            } else {
                None
            }
        });
        memory.legend_focus = index;
        if let Some(next) = next.filter(|next| *next != index) {
            memory.legend_focus = next;
            ui.memory_mut(|m| m.request_focus(group_id.with(next)));
        }
    }
    for (index, ((item, text), place)) in items.iter().zip(galleys).zip(places).enumerate() {
        let rect = place.translate(bar.min.to_vec2());
        let sense = if index == memory.legend_focus {
            Sense::click()
        } else {
            Sense::CLICK
        };
        let response = crate::common::press::once(ui.interact(rect, group_id.with(index), sense))
            .on_hover_cursor(CursorIcon::PointingHand);
        let shown = !memory.is_hidden(&item.id);
        access::widget_info(&response, &|| {
            WidgetInfo::selected(Role::Button, true, shown, &item.label)
        });
        if response.clicked() {
            memory.legend_focus = index;
            let shown_count = items
                .iter()
                .filter(|other| !memory.is_hidden(&other.id))
                .count();
            if !shown {
                memory.hidden.retain(|hidden| hidden != &item.id);
            } else if shown_count > 1 {
                memory.hidden.push(item.id.clone());
            }
        }
        let shown = !memory.is_hidden(&item.id);
        if shown && (response.hovered() || response.has_focus()) {
            memory.highlight = Some(item.id.clone());
        }
        let swatch_corner = rusty_theme::radius(tokens.radius_xs);
        paint_legend_item(
            ui,
            &response,
            item.swatch.size(),
            text,
            shown,
            theme,
            &|painter, swatch| match item.swatch {
                Swatch::Square if shown => {
                    painter.rect_filled(swatch, swatch_corner, item.color);
                }
                Swatch::Square => {
                    painter.rect_stroke(
                        swatch,
                        swatch_corner,
                        Stroke::new(1.0, item.color),
                        StrokeKind::Inside,
                    );
                }
                // A hidden item's outline replaces the dashes with a solid 1px border all
                // round, which on a 2px-tall swatch reads as a solid line.
                Swatch::Dashed if shown => {
                    let y = swatch.center().y;
                    painter.extend(Shape::dashed_line(
                        &[pos2(swatch.min.x, y), pos2(swatch.max.x, y)],
                        Stroke::new(2.0, item.color),
                        DASHED_BORDER.0,
                        DASHED_BORDER.1,
                    ));
                }
                Swatch::Line | Swatch::Dashed => {
                    painter.rect_filled(swatch, CornerRadius::ZERO, item.color);
                }
            },
        );
    }
}

/// The dash and gap of a 2px dashed border as Chromium draws it on an 18px edge.
const DASHED_BORDER: (f32, f32) = (6.0, 6.0);

/// Paints one legend item (`.ui-chart-legend__item`, padding 2px 4px, the swatch and 4px after
/// it) over its response: the hover fill, the swatch that `paint_swatch` draws in its box, the
/// label (muted and struck through when the item is hidden) and the focus halo.
pub(super) fn paint_legend_item(
    ui: &Ui,
    response: &Response,
    swatch: Vec2,
    text: Arc<Galley>,
    shown: bool,
    theme: &Theme,
    paint_swatch: &dyn Fn(&Painter, Rect),
) {
    let rect = response.rect;
    let painter = ui.painter();
    let corner = rusty_theme::radius(theme.tokens.radius_sm);
    if response.hovered() {
        painter.rect_filled(rect, corner, theme.hover());
    }
    let swatch = Rect::from_min_size(
        pos2(rect.min.x + 4.0, rect.center().y - swatch.y / 2.0),
        swatch,
    );
    paint_swatch(painter, swatch);
    let color = if shown { theme.text() } else { theme.muted() };
    let text_pos = pos2(swatch.max.x + 4.0, rect.center().y - text.size().y / 2.0);
    let text_rect = Rect::from_min_size(text_pos, text.size());
    painter.galley(text_pos, text, color);
    if !shown {
        painter.hline(
            text_rect.x_range(),
            text_rect.center().y + 1.0,
            Stroke::new(1.0, color),
        );
    }
    if focus_visible(response) {
        paint_focus_halo(painter, rect.shrink(1.0), corner, theme);
    }
}

/// The values as a prose table named by the chart, each row headed by its first cell
/// (RC-CHART-1.3).
fn table(ui: &mut Ui, label: &str, table: &Table) {
    let columns = table
        .columns
        .iter()
        .enumerate()
        .map(|(index, heading)| ProseColumn::new(heading).row_header(index == 0));
    ui.add(
        ProseTable::new(columns)
            .name(label)
            .text_size(Theme::of(ui).tokens.font_size)
            .rows(
                table
                    .rows
                    .iter()
                    .map(|row| ProseRow::new(row.iter().cloned())),
            ),
    );
}

/// A tick on an axis: where it sits and its label.
pub(crate) struct Tick {
    pub position: f32,
    pub label: String,
}

/// Allocates a chart body `height` tall across the available width and returns it with its plot, inset
/// by `(top, right, bottom, left)`; the plot keeps its left edge when the body is too narrow
/// (RC-CHART-4.6).
pub(crate) fn plot_rect(
    ui: &mut Ui,
    height: f32,
    (top, right, bottom, left): (f32, f32, f32, f32),
) -> (Rect, Rect) {
    let (rect, _) =
        ui.allocate_exact_size(vec2(ui.available_width().floor(), height), Sense::hover());
    let plot = Rect::from_min_max(
        pos2(rect.min.x + left, rect.min.y + top),
        pos2(
            (rect.max.x - right).max(rect.min.x + left),
            (rect.max.y - bottom).max(rect.min.y + top),
        ),
    );
    (rect, plot)
}

/// The widest of `labels` in the chart's body font, rounded up, for the left margin
/// (RC-CHART-4.6).
pub(crate) fn widest_label(ui: &Ui, labels: impl IntoIterator<Item = String>) -> f32 {
    let theme = Theme::of(ui);
    // ui-components measures the labels in the chart's own font, the body text, and rounds up.
    let font = theme.font(theme.tokens.font_size, Weight::Regular);
    labels
        .into_iter()
        .map(|label| galley(ui, label, font.clone()).size().x)
        .fold(0.0, f32::max)
        .ceil()
}

/// The value axis up the left side of a chart `height` tall, over `extent` unless the host fixed
/// its ends: a tick about every 40, and its labels 12 off the plot, which leaves the `margins` of
/// the other sides (top, right, bottom). Returns the scale, the chart's whole
/// area and its plot (RC-CHART-4.6).
pub(crate) fn value_axis(
    ui: &mut Ui,
    extent: (f64, f64),
    fixed: (Option<f64>, Option<f64>),
    height: f32,
    (top, right, bottom): (f32, f32, f32),
) -> (Linear, Rect, Rect) {
    let length = height - top - bottom;
    let scale = Linear::bounded(extent, fixed, (length, 0.0), tick_count(length, 40.0));
    let left = widest_label(ui, scale.ticks().into_iter().map(|t| scale.label(t))) + 12.0;
    let (rect, plot) = plot_rect(ui, height, (top, right, bottom, left));
    let range = (plot.max.y, plot.min.y);
    (Linear { range, ..scale }, rect, plot)
}

/// Draws an upright or level line dashed by `(dash, gap)` from its first end, over what the
/// painter's clip shows of it only.
pub(crate) fn dashed(painter: &Painter, ends: [Pos2; 2], stroke: Stroke, (dash, gap): (f32, f32)) {
    painter.extend(dashed_line(painter.clip_rect(), &ends, stroke, dash, gap));
}

/// Where an axis runs.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    Bottom,
    Left,
}

/// An axis along a side of `plot`: its line, ticks 4px out, labels 8px out, and with `grid`
/// dashed grid lines across the plot (RC-CHART-3).
pub(crate) fn paint_axis(ui: &Ui, plot: Rect, side: Side, ticks: &[Tick], grid: bool) {
    paint_axis_in(ui, plot, side, ticks, grid, None);
}

/// [`paint_axis`] with its line, ticks and labels in `color` when one is given.
pub(crate) fn paint_axis_in(
    ui: &Ui,
    plot: Rect,
    side: Side,
    ticks: &[Tick],
    grid: bool,
    color: Option<Color32>,
) {
    let theme = Theme::of(ui);
    let painter = ui.painter();
    let line = Stroke::new(1.0, color.unwrap_or(theme.border_strong()));
    let label_color = color.unwrap_or(theme.muted());
    let grid_stroke = Stroke::new(1.0, theme.border());
    let font = theme.font(theme.tokens.font_size_xs, Weight::Regular);
    // As the SVG axis draws them: lines on the exact coordinates (a 1px line on a whole pixel
    // spreads over the two pixels it straddles), a grid line from the axis across the plot at
    // every tick, dashed 2 3 from the axis, then the axis line over the grid.
    match side {
        Side::Bottom => {
            let y = plot.max.y;
            for tick in ticks {
                let x = tick.position;
                if grid {
                    let ends = [pos2(x, y), pos2(x, plot.min.y)];
                    dashed(painter, ends, grid_stroke, (2.0, 3.0));
                }
                painter.vline(x, y..=y + 4.0, line);
                // `dominant-baseline: hanging` 8px below the axis puts the line box's top
                // about 6px below it.
                let text = galley(ui, &tick.label, font.clone());
                painter.galley(pos2(x - text.size().x / 2.0, y + 6.0), text, label_color);
            }
            painter.hline(plot.min.x..=plot.max.x, y, line);
        }
        Side::Left => {
            let x = plot.min.x;
            for tick in ticks {
                let y = tick.position;
                if grid {
                    let ends = [pos2(x, y), pos2(plot.max.x, y)];
                    dashed(painter, ends, grid_stroke, (2.0, 3.0));
                }
                painter.hline(x - 4.0..=x, y, line);
                // `dominant-baseline: middle` centres the em box, which sits a pixel above the
                // line box's centre.
                let text = galley(ui, &tick.label, font.clone());
                painter.galley(
                    pos2(x - 8.0 - text.size().x, y - text.size().y / 2.0 - 1.0),
                    text,
                    label_color,
                );
            }
            painter.vline(x, plot.min.y..=plot.max.y, line);
        }
    }
}

/// Which way a reference's axis runs across the plot.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum RefAxis {
    /// Values rise up the plot: references are horizontal lines and bands.
    Up,
    /// Values run across the plot: references are vertical lines and bands.
    Across,
}

/// Draws `references` under the values (RC-CHART-9.1). `read` places a value on the axis, or
/// says it cannot be read; lines outside the plot and bands wholly outside draw nothing.
pub(crate) fn paint_references(
    ui: &Ui,
    plot: Rect,
    axis: RefAxis,
    references: &[Reference],
    read: &dyn Fn(XValue) -> Option<f32>,
) {
    let theme = Theme::of(ui);
    let painter = ui.painter_at(plot.expand(1.0));
    let font = theme.font(theme.tokens.font_size_xs, Weight::Medium);
    let span = match axis {
        RefAxis::Up => plot.y_range(),
        RefAxis::Across => plot.x_range(),
    };
    for reference in references {
        let color = reference
            .tone
            .map_or(theme.text(), |tone| tone.color(&theme));
        let Some(from) = read(reference.from) else {
            continue;
        };
        let text = galley(ui, &reference.label, font.clone());
        let label_at: Pos2;
        let align: Align2;
        if let Some(to) = reference.to {
            let Some(to) = read(to) else { continue };
            let (low, high) = (from.min(to).max(span.min), from.max(to).min(span.max));
            if low > high {
                continue;
            }
            let band = match axis {
                RefAxis::Up => Rect::from_x_y_ranges(plot.x_range(), low..=high),
                RefAxis::Across => Rect::from_x_y_ranges(low..=high, plot.y_range()),
            };
            painter.rect_filled(band, CornerRadius::ZERO, color.gamma_multiply(0.12));
            (label_at, align) = match axis {
                RefAxis::Up => (pos2(plot.max.x - 4.0, band.min.y + 2.0), Align2::RIGHT_TOP),
                RefAxis::Across => (pos2(band.max.x - 4.0, plot.min.y + 2.0), Align2::RIGHT_TOP),
            };
        } else {
            if !span.contains(from) {
                continue;
            }
            let ends = match axis {
                RefAxis::Up => [pos2(plot.min.x, from), pos2(plot.max.x, from)],
                RefAxis::Across => [pos2(from, plot.min.y), pos2(from, plot.max.y)],
            };
            dashed(&painter, ends, Stroke::new(1.5, color), (6.0, 4.0));
            (label_at, align) = match axis {
                RefAxis::Up => (pos2(plot.max.x - 4.0, from - 2.0), Align2::RIGHT_BOTTOM),
                RefAxis::Across => (pos2(from + 4.0, plot.min.y + 2.0), Align2::LEFT_TOP),
            };
        }
        let rect = align.anchor_size(label_at, text.size());
        painter.galley(rect.min, text, color);
    }
}
