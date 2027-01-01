//! Drawing a linked chart's plots, legends, cursors and menus (RC-CHART-15).

use crate::common::sort::OrderOnce as _;
use crate::common::{access, drag};
use egui::{
    Align2, Color32, CornerRadius, CursorIcon, Id, Key, Pos2, Rect, Response, Role, Sense, Shape,
    Stroke, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use rusty_theme::{Theme, Weight};

use super::channel::{LinkedChannel, Sample, Target};
use super::state::{Radix, StateStyle};
use super::{Layer, LinkedLayout, LinkedLineChart, LinkedMemory, MarkId, MarkKind, YDrag};
use crate::MenuItem;
use crate::chart::frame::{self, RefAxis, Side};
use crate::chart::path;
use crate::chart::viewport::{self, Axis, AxisScale, ViewState};
use crate::chart::{XValue, series_color};
use crate::common::{dashed_line, focus_visible, galley};
use crate::menu::{Menu, context_menu};

mod rows;
mod states;

/// Stacked plots are 160 tall, the overlay 320; the plot leaves 12 above (24 in the overlay,
/// for the axis titles), 28 below for the x axis and 32 on the right.
const STACKED_HEIGHT: f32 = 160.0;
const OVERLAY_HEIGHT: f32 = 320.0;
pub(super) const BOTTOM: f32 = 28.0;
pub(super) const RIGHT: f32 = 32.0;
/// Marks snap to a sample within 8 plot pixels; so do zeros while an axis moves.
const SNAP: f32 = 8.0;

/// One plot: its rect and the channels it draws.
pub(super) struct Lane {
    pub plot: Rect,
    pub channels: Vec<usize>,
    /// Where the plot's point labels were painted, for the cursors' names to keep clear of.
    pub point_labels: Vec<Rect>,
}

/// A channel's y axis this frame.
pub(super) fn y_axis(channel: &LinkedChannel, linked: &LinkedMemory, plot: Rect) -> Axis {
    let domain = linked
        .y_range(channel.axis_key())
        .filter(|(low, high)| {
            low < high && channel.y_scale.forward(*low).is_some() && high.is_finite()
        })
        .or_else(|| {
            linked
                .fitted
                .iter()
                .find(|(key, _)| *key == channel.id)
                .map(|(_, range)| *range)
        })
        .unwrap_or_else(|| linked.home(channel));
    Axis {
        scale: channel.y_scale,
        domain,
        range: (plot.max.y, plot.min.y),
    }
}

pub(super) fn y_ticks(channel: &LinkedChannel, axis: &Axis) -> Vec<(f64, String)> {
    if let Some(states) = &channel.states {
        // A state channel's axis names its states at their levels (RC-CHART-17.3).
        return match states.style {
            StateStyle::Segments => Vec::new(),
            StateStyle::Steps => states
                .list
                .iter()
                .zip(&states.levels)
                .filter(|(_, level)| axis.contains(**level))
                .map(|(state, level)| (*level, state.label.clone()))
                .collect(),
        };
    }
    axis.ticks_every(40.0, channel.axis_format())
}

/// The layers a channel draws, with their legend names.
fn layers(channel: &LinkedChannel) -> Vec<(Layer, String)> {
    let mut layers = vec![(Layer::Trace, channel.title())];
    if !channel.reference.is_empty() {
        layers.push((Layer::Reference, "Reference".to_owned()));
    }
    if !channel.band.is_empty() || channel.has_limits {
        layers.push((Layer::Band, "Band".to_owned()));
    }
    if channel.baseline.is_some() {
        layers.push((Layer::Baseline, "Baseline".to_owned()));
    }
    if channel.threshold.is_some() {
        layers.push((Layer::Threshold, "Threshold".to_owned()));
    }
    layers
}

/// The color a channel draws in: the accent ink when stacked, its series color in the overlay.
pub(super) fn channel_color(chart: &LinkedLineChart, theme: &Theme, index: usize) -> Color32 {
    match chart.layout {
        LinkedLayout::Stacked | LinkedLayout::Rows => theme.accent_ink(),
        LinkedLayout::Overlay => series_color(theme, index, None),
    }
}

/// Draws the plots and handles their pointer and keys; returns the visible x range.
pub(super) fn draw(
    chart: &LinkedLineChart,
    ui: &mut Ui,
    id: Id,
    extent: (f64, f64),
    view: &mut ViewState,
    linked: &mut LinkedMemory,
) -> (f64, f64) {
    let theme = Theme::of(ui);
    if chart.live.is_some() {
        let (low, high) = view.visible(chart.view.scale, extent);
        live_row(ui, id, linked, high - low);
    }
    if chart.layout == LinkedLayout::Rows {
        return rows::draw(chart, ui, id, extent, view, linked);
    }
    // Only rows fit what is visible (RC-CHART-17.6).
    linked.fitted.clear();
    let overlay = chart.layout == LinkedLayout::Overlay;
    let height = chart.channel_height.unwrap_or(if overlay {
        OVERLAY_HEIGHT
    } else {
        STACKED_HEIGHT
    });
    let top = if overlay { 24.0 } else { 12.0 };
    let length = (height - top - BOTTOM).max(1.0);
    // Each axis is as wide as its widest label and 12 more.
    let widths: Vec<f32> = chart
        .channels
        .iter()
        .enumerate()
        .map(|(index, channel)| {
            if overlay && !chart.owns_axis(index) {
                return 0.0;
            }
            let probe = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, length));
            let axis = y_axis(channel, linked, probe);
            frame::widest_label(ui, y_ticks(channel, &axis).into_iter().map(|t| t.1)) + 12.0
        })
        .collect();
    let left = if overlay {
        widths.iter().sum::<f32>()
    } else {
        widths.iter().copied().fold(0.0, f32::max)
    }
    .max(24.0);
    let mut lanes = Vec::new();
    let mut x_axis = None;
    if overlay {
        let width = ui.available_width();
        let (items, size) = legend_items(chart, ui, None);
        // The plot keeps at least half of the width: where it cannot, the legend goes above it.
        let is_beside = left + width * 0.5 + RIGHT + 12.0 + size.x <= width;
        let (items, aside) = if is_beside {
            (items, size.x + 12.0)
        } else {
            let (items, size) = legend_items(chart, ui, Some(width));
            let (above, _) = ui.allocate_exact_size(vec2(width, size.y), Sense::hover());
            overlay_legend(chart, ui, id, (items, above.min), linked, &theme);
            (Vec::new(), 0.0)
        };
        let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        let plot_right = (rect.max.x - aside - RIGHT).max(rect.min.x + left + 1.0);
        let plot = Rect::from_min_max(
            pos2(rect.min.x + left, rect.min.y + top),
            pos2(plot_right, (rect.max.y - BOTTOM).max(rect.min.y + top)),
        );
        let lane = Lane {
            plot,
            channels: (0..chart.channels.len()).collect(),
            point_labels: Vec::new(),
        };
        if is_beside {
            // .ui-linked-line-chart__overlay > .ui-chart__legend: 20px above.
            let corner = pos2(plot_right + RIGHT + 12.0, rect.min.y + 20.0);
            overlay_legend(chart, ui, id, (items, corner), linked, &theme);
        }
        x_axis = Some(lane_view(
            chart, ui, id, 0, &lane, &widths, extent, view, linked,
        ));
        lanes.push(lane);
        x_label(chart, ui, &theme, plot.x_range());
    } else {
        for index in 0..chart.channels.len() {
            title_row(chart, ui, id, index, linked, &theme);
            let width = ui.available_width();
            let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
            let plot = Rect::from_min_max(
                pos2(rect.min.x + left, rect.min.y + top),
                pos2(
                    (rect.max.x - RIGHT).max(rect.min.x + left + 1.0),
                    (rect.max.y - BOTTOM).max(rect.min.y + top),
                ),
            );
            let lane = Lane {
                plot,
                channels: vec![index],
                point_labels: Vec::new(),
            };
            let axis = lane_view(chart, ui, id, index, &lane, &widths, extent, view, linked);
            x_axis.get_or_insert(axis);
            lanes.push(lane);
            x_label(chart, ui, &theme, plot.x_range());
        }
    }
    let Some(axis) = x_axis else {
        return extent;
    };
    // Every lane reads the view as it stands after all of them handled their input.
    let axis = Axis {
        domain: view.visible(chart.view.scale, extent),
        ..axis
    };
    for lane in &mut lanes {
        paint_lane(chart, ui, id, lane, &widths, &axis, linked, &theme);
    }
    lines(chart, ui, id, &lanes, &axis, extent, linked, &theme);
    axis.domain
}

/// The viewport, gutters and menus of one plot; returns its x axis.
#[expect(
    clippy::too_many_arguments,
    reason = "a drawing step of one pass, split out for length: its arguments are that pass's state, not an API"
)]
pub(super) fn lane_view(
    chart: &LinkedLineChart,
    ui: &Ui,
    id: Id,
    index: usize,
    lane: &Lane,
    widths: &[f32],
    extent: (f64, f64),
    view: &mut ViewState,
    linked: &mut LinkedMemory,
) -> Axis {
    let plot = lane.plot;
    let scale = chart.view.scale;
    let name = match chart.layout {
        LinkedLayout::Stacked | LinkedLayout::Rows => chart
            .channel_at(index)
            .map(|channel| channel.label.clone())
            .unwrap_or_default(),
        LinkedLayout::Overlay => chart.label.clone(),
    };
    let (axis, surface) = viewport::viewport(
        ui,
        id.with(("lane", index)),
        &name,
        plot,
        (scale, extent, (plot.min.x, plot.max.x)),
        view,
    );
    gutters(chart, ui, id, lane, widths, linked);
    context_menu(&surface, |menu| {
        plot_menu(chart, menu, &lane.channels, &axis, extent, view, linked);
    });
    axis
}

/// The strips left of the plot that zoom and move each y axis (RC-CHART-15.7, 15.8).
fn gutters(
    chart: &LinkedLineChart,
    ui: &Ui,
    id: Id,
    lane: &Lane,
    widths: &[f32],
    linked: &mut LinkedMemory,
) {
    // Every y axis has its menu (Set range…); zoom and offset are opt-in.
    let plot = lane.plot;
    let mut right = plot.min.x;
    for &index in &lane.channels {
        let Some(channel) = chart.channel_at(index) else {
            continue;
        };
        if chart.layout == LinkedLayout::Overlay && !chart.owns_axis(index) {
            continue;
        }
        let width = match chart.layout {
            LinkedLayout::Stacked | LinkedLayout::Rows => {
                widths.iter().copied().fold(24.0, f32::max)
            }
            LinkedLayout::Overlay => widths.get(index).copied().unwrap_or_default(),
        };
        let strip = Rect::from_x_y_ranges(right - width..=right, plot.y_range());
        right -= width;
        let axis = y_axis(channel, linked, plot);
        let scale = channel.y_scale;
        let mut current = (scale.shown(axis.domain.0), scale.shown(axis.domain.1));
        let home = linked.home(channel);
        let home = (scale.shown(home.0), scale.shown(home.1));
        let response = ui.interact(
            strip,
            id.with(("gutter", index)),
            Sense::CLICK | Sense::DRAG,
        );
        let response = drag::primary(response);
        // A finger's drag is the page's, unless it moves the axis (RC-CHART-14.2).
        let moves = linked
            .y_drag
            .as_ref()
            .is_some_and(|drag| drag.channel == channel.axis_key());
        let _ = crate::finger::drag(ui, &response, [moves; 2]);
        if chart.allows_y_zoom && response.hovered() {
            let zoom = ui.input(egui::InputState::zoom_delta);
            if (zoom - 1.0).abs() > f32::EPSILON
                && let Some(pos) = response.hover_pos()
            {
                let anchor = scale.shown(axis.invert(pos.y));
                let factor = 1.0 / f64::from(zoom);
                let wanted = (
                    anchor - (anchor - current.0) * factor,
                    anchor + (current.1 - anchor) * factor,
                );
                let bound = (home.0.min(current.0), home.1.max(current.1));
                let (span, full) = (wanted.1 - wanted.0, bound.1 - bound.0);
                let zoomed = if span >= full {
                    Some(bound)
                } else if span > full * viewport::DEEPEST {
                    // Rounding can leave `bound.1 - span` a hair below `bound.0`.
                    let start = wanted.0.clamp(bound.0, (bound.1 - span).max(bound.0));
                    Some((start, start + span))
                } else {
                    None
                };
                if let Some(zoomed) = zoomed {
                    set_shown(linked, channel, zoomed, home);
                    // A drag of this axis starts or goes on from the zoomed range.
                    current = zoomed;
                    if let Some(drag) = &mut linked.y_drag
                        && drag.channel == channel.axis_key()
                    {
                        (drag.start, drag.from) = (zoomed, pos.y);
                    }
                }
            }
        }
        if chart.allows_y_pan {
            let command = ui.input(|input| input.modifiers.command || input.modifiers.ctrl);
            if response.drag_started()
                && command
                && let Some(pos) = response.interact_pointer_pos()
            {
                // Where the button went down, not where the drag was noticed.
                let pressed = drag::origin(&response);
                linked.y_drag = Some(YDrag {
                    channel: channel.axis_key().to_owned(),
                    start: current,
                    from: pressed.unwrap_or(pos).y,
                });
            }
            if let (Some(drag), Some(pos)) =
                (linked.y_drag.clone(), response.interact_pointer_pos())
                && drag.channel == channel.axis_key()
                && response.dragged()
            {
                ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
                let span = drag.start.1 - drag.start.0;
                let shift = f64::from((pos.y - drag.from) / plot.height()) * span;
                let mut range = (drag.start.0 + shift, drag.start.1 + shift);
                let alt = ui.input(|input| input.modifiers.alt);
                if scale == AxisScale::Linear && !alt {
                    let place_of_zero =
                        |low: f64| plot.max.y - ((0.0 - low) / span) as f32 * plot.height();
                    let mut targets = vec![plot.center().y];
                    targets.extend(
                        lane.channels
                            .iter()
                            .filter(|&&other| !chart.shares_axis(index, other))
                            .filter_map(|&other| zero_of(chart.channel_at(other)?, linked, plot)),
                    );
                    let at = place_of_zero(range.0);
                    if let Some(target) = targets
                        .into_iter()
                        .filter(|target| (target - at).abs() <= SNAP)
                        .min_by(|a, b| (a - at).abs().total_cmp(&(b - at).abs()))
                    {
                        range = zero_at(target, span, plot);
                        let painter = ui.painter_at(plot);
                        let theme = Theme::of(ui);
                        painter.extend(Shape::dashed_line(
                            &[pos2(plot.min.x, target), pos2(plot.max.x, target)],
                            Stroke::new(1.5, theme.text()),
                            4.0,
                            3.0,
                        ));
                    }
                }
                set_shown(linked, channel, range, home);
            }
            if response.drag_stopped() {
                linked.y_drag = None;
            }
        }
        context_menu(&response, |menu| {
            axis_menu(chart, menu, lane, index, plot, linked);
        });
    }
}

/// Where a linear y axis has its zero, when that is in view.
fn zero_of(channel: &LinkedChannel, linked: &LinkedMemory, plot: Rect) -> Option<f32> {
    let axis = y_axis(channel, linked, plot);
    let shows = channel.y_scale == AxisScale::Linear && axis.contains(0.0);
    shows.then(|| axis.map(0.0)).flatten()
}

/// The range `span` long of a linear y axis with its zero at `target`.
fn zero_at(target: f32, span: f64, plot: Rect) -> (f64, f64) {
    let low = -f64::from((plot.max.y - target) / plot.height()) * span;
    (low, low + span)
}

/// Keeps a y range given in the axis's displayed scale, or forgets it at the full range.
fn set_shown(
    linked: &mut LinkedMemory,
    channel: &LinkedChannel,
    range: (f64, f64),
    home: (f64, f64),
) {
    let same = crate::chart::same(range.0, home.0) && crate::chart::same(range.1, home.1);
    let scale = channel.y_scale;
    linked.set_y_range(
        channel.axis_key(),
        (!same).then(|| (scale.back(range.0), scale.back(range.1))),
    );
}

/// The menu over a y axis's strip: center zero, align zero with another axis, reset.
fn axis_menu(
    chart: &LinkedLineChart,
    menu: &mut Menu<'_>,
    lane: &Lane,
    index: usize,
    plot: Rect,
    linked: &mut LinkedMemory,
) {
    let Some(channel) = chart.channel_at(index) else {
        return;
    };
    let axis = y_axis(channel, linked, plot);
    let span = axis.domain.1 - axis.domain.0;
    let home = linked.home(channel);
    let linear = channel.y_scale == AxisScale::Linear;
    if chart.allows_y_pan && linear {
        if menu.item("Center zero").clicked() {
            set_shown(linked, channel, (-span / 2.0, span / 2.0), home);
        }
        for &other in &lane.channels {
            if chart.shares_axis(index, other) || !chart.owns_axis(other) {
                continue;
            }
            let Some(other_channel) = chart.channel_at(other) else {
                continue;
            };
            let Some(target) = zero_of(other_channel, linked, plot) else {
                continue;
            };
            if menu
                .item(format!("Align zero with {}", other_channel.title()))
                .clicked()
            {
                set_shown(linked, channel, zero_at(target, span, plot), home);
            }
        }
    }
    if let Some(mut radix) = linked.radix(channel) {
        let before = radix;
        for choice in Radix::ALL {
            menu.radio(&mut radix, choice, choice.label());
        }
        if radix != before {
            linked.set_radix(&channel.id, radix);
        }
        menu.separator();
    }
    // A state channel's levels are fixed: only amplitudes take a typed range.
    if channel.states.is_none() && menu.item("Set range…").clicked() {
        linked.range_dialog = Some(super::range::RangeDraft::new(channel, axis.domain));
    }
    if menu
        .add(MenuItem::new("Reset axis").enabled(linked.y_range(channel.axis_key()).is_some()))
        .clicked()
    {
        linked.set_y_range(channel.axis_key(), None);
    }
}

/// Where a placement puts a line.
#[derive(Clone, Debug)]
enum Place {
    Cursor(String),
    Marker(String),
    NewMarker,
}

fn apply(linked: &mut LinkedMemory, place: &Place, value: f64) {
    match place {
        Place::Cursor(id) => linked.place_cursor(id, value),
        Place::Marker(id) => {
            linked.move_mark(&(MarkKind::Marker, id.clone()), value);
            linked.selected = Some(MarkKind::Marker.key(id));
        }
        Place::NewMarker => linked.add_marker(value),
    }
}

/// The sample of `channel` nearest `at` along the displayed axis, earlier on a tie.
fn nearest(channel: &LinkedChannel, at: f64, scale: AxisScale) -> Option<f64> {
    let shown = scale.forward(at)?;
    channel
        .samples
        .iter()
        .filter(|s| s.y.is_finite())
        .filter_map(|s| scale.forward(s.x).map(|x| (s.x, (x - shown).abs())))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(x, _)| x)
}

/// The plot's menu: cursors and markers, placements, zoom and resets (RC-CHART-15.3, 15.9).
fn plot_menu(
    chart: &LinkedLineChart,
    menu: &mut Menu<'_>,
    channels: &[usize],
    axis: &Axis,
    extent: (f64, f64),
    view: &mut ViewState,
    linked: &mut LinkedMemory,
) {
    let scale = chart.view.scale;
    let visible = view.visible(scale, extent);
    let at = view
        .menu_at
        .unwrap_or_else(|| f64::midpoint(visible.0, visible.1))
        .clamp(extent.0, extent.1);
    // A cursor takes the sample beside the pointer, as a dragged one does.
    let snapped = snap(chart, channels, at, axis);
    if menu.item("Insert cursor").clicked() {
        linked.insert_cursor(snapped);
    }
    let mut places = vec![
        ("Cursor A".to_owned(), Place::Cursor("A".to_owned())),
        ("Cursor B".to_owned(), Place::Cursor("B".to_owned())),
    ];
    places.extend(linked.markers().iter().map(|marker| {
        (
            format!("Marker {}", marker.name()),
            Place::Marker(marker.id.clone()),
        )
    }));
    places.push(("Add marker".to_owned(), Place::NewMarker));
    for (label, place) in places {
        menu.submenu(MenuItem::new(label), |menu| {
            if menu.item("Here").clicked() {
                let here = match place {
                    Place::Cursor(_) => snapped,
                    Place::Marker(_) | Place::NewMarker => at,
                };
                apply(linked, &place, here);
            }
            for &index in channels {
                let Some(channel) = chart.channel_at(index) else {
                    continue;
                };
                if channels.len() > 1 {
                    menu.section(channel.title());
                }
                let near = nearest(channel, at, scale);
                if menu
                    .add(MenuItem::new("Nearest displayed sample").enabled(near.is_some()))
                    .clicked()
                    && let Some(x) = near
                {
                    apply(linked, &place, x);
                }
                for target in Target::ALL {
                    let found = channel.place(target, visible);
                    if menu
                        .add(MenuItem::new(target.label()).enabled(found.is_some()))
                        .clicked()
                        && let Some(x) = found
                    {
                        apply(linked, &place, x);
                    }
                }
            }
        });
    }
    for &index in channels {
        let Some(channel) = chart.channel_at(index) else {
            continue;
        };
        let low = channel.place(Target::Minimum, visible);
        let high = channel.place(Target::Maximum, visible);
        let label = if channels.len() > 1 {
            format!("Place cursors at minimum and maximum of {}", channel.label)
        } else {
            "Place cursors at minimum and maximum".to_owned()
        };
        if menu
            .add(MenuItem::new(label).enabled(low.is_some() && high.is_some()))
            .clicked()
            && let (Some(low), Some(high)) = (low, high)
        {
            linked.place_cursor("A", low);
            linked.place_cursor("B", high);
            linked.selected = Some("delta".to_owned());
        }
    }
    menu.separator();
    let pair = linked.pair();
    if menu
        .add(
            MenuItem::new("Zoom between cursors")
                .enabled(pair.is_some_and(|(a, b)| !crate::chart::same(a, b))),
        )
        .clicked()
        && let Some((a, b)) = pair
    {
        view.zoom_to(scale, extent, a, b);
    }
    if menu
        .add(MenuItem::new("Reset view").enabled(view.is_zoomed(scale, extent)))
        .clicked()
    {
        view.reset();
    }
    if (chart.allows_y_zoom || chart.allows_y_pan)
        && menu
            .add(MenuItem::new("Reset vertical axes").enabled(!linked.y_ranges.is_empty()))
            .clicked()
    {
        linked.y_ranges.clear();
    }
}

/// The x axis's name under a plot.
pub(super) fn x_label(chart: &LinkedLineChart, ui: &mut Ui, theme: &Theme, span: egui::Rangef) {
    let font = theme.font(theme.tokens.font_size_sm, Weight::Regular);
    let text = galley(ui, chart.view.label(), font);
    // .ui-linked-line-chart__x-label: margin-block 4px 8px.
    let (rect, _) = ui.allocate_exact_size(
        vec2(ui.available_width(), text.size().y + 12.0),
        Sense::hover(),
    );
    ui.painter().galley(
        pos2(span.center() - text.size().x / 2.0, rect.min.y + 4.0),
        text,
        theme.muted(),
    );
}

/// A stacked channel's name, with its layer toggles when it draws more than its trace.
fn title_row(
    chart: &LinkedLineChart,
    ui: &mut Ui,
    id: Id,
    index: usize,
    linked: &mut LinkedMemory,
    theme: &Theme,
) {
    let Some(channel) = chart.channel_at(index) else {
        return;
    };
    let font = theme.font(theme.tokens.font_size_sm, Weight::Strong);
    let title = galley(ui, channel.title(), font);
    let (rect, _) = ui.allocate_exact_size(
        vec2(ui.available_width(), title.size().y + 8.0),
        Sense::hover(),
    );
    let title_width = title.size().x;
    ui.painter().galley(
        pos2(rect.min.x, rect.center().y - title.size().y / 2.0),
        title,
        theme.text(),
    );
    let layers = layers(channel);
    if layers.len() < 2 {
        return;
    }
    let mut x = rect.min.x + title_width + 16.0;
    for (layer, label) in layers {
        let size = toggle_size(ui, &label, theme);
        let place = Rect::from_min_size(pos2(x, rect.center().y - size.y / 2.0), size);
        toggle(
            chart,
            ui,
            id,
            (index, layer),
            &label,
            place,
            false,
            linked,
            theme,
        );
        x += size.x + 8.0;
    }
}

fn toggle_size(ui: &Ui, label: &str, theme: &Theme) -> egui::Vec2 {
    let font = theme.font(theme.tokens.font_size_sm, Weight::Regular);
    let text = galley(ui, label, font);
    // .ui-chart-legend__item: padding 2px 4px, a 16px line swatch and 4px after it.
    vec2(4.0 + 16.0 + 4.0 + text.size().x + 4.0, text.size().y + 4.0)
}

/// A legend toggle that shows or hides one layer of a channel.
#[expect(
    clippy::too_many_arguments,
    reason = "a drawing step of one pass, split out for length: its arguments are that pass's state, not an API"
)]
fn toggle(
    chart: &LinkedLineChart,
    ui: &Ui,
    id: Id,
    (index, layer): (usize, Layer),
    label: &str,
    rect: Rect,
    strong: bool,
    linked: &mut LinkedMemory,
    theme: &Theme,
) -> Response {
    let response = crate::common::press::button(ui, rect, id.with(("layer", index, layer as u8)))
        .on_hover_cursor(CursorIcon::PointingHand);
    let Some(channel) = chart.channel_at(index) else {
        return response;
    };
    let shown = linked.shows(&channel.id, layer);
    access::widget_info(&response, &|| {
        WidgetInfo::selected(Role::Button, true, shown, label)
    });
    if response.clicked() {
        if shown {
            linked.hidden_layers.push((channel.id.clone(), layer));
        } else {
            linked
                .hidden_layers
                .retain(|(key, hidden)| key != &channel.id || *hidden != layer);
        }
    }
    let shown = linked.shows(&channel.id, layer);
    let color = channel_color(chart, theme, index);
    let alpha = if shown { 1.0 } else { 0.35 };
    let weight = if strong {
        Weight::Strong
    } else {
        Weight::Regular
    };
    let text = galley(ui, label, theme.font(theme.tokens.font_size_sm, weight));
    frame::paint_legend_item(
        ui,
        &response,
        vec2(16.0, 8.0),
        text,
        shown,
        theme,
        &|painter, swatch| {
            let mid = swatch.center().y;
            let ends = [pos2(swatch.min.x, mid), pos2(swatch.max.x, mid)];
            match layer {
                Layer::Trace => {
                    painter.line_segment(ends, Stroke::new(2.0, color.gamma_multiply(alpha)));
                }
                Layer::Reference => painter.extend(Shape::dashed_line(
                    &ends,
                    Stroke::new(
                        2.0,
                        reference_color(chart, theme, color).gamma_multiply(alpha),
                    ),
                    5.0,
                    3.0,
                )),
                Layer::Band => {
                    painter.rect_filled(
                        swatch,
                        CornerRadius::ZERO,
                        color.gamma_multiply(0.3 * alpha),
                    );
                }
                Layer::Baseline => painter.extend(Shape::dotted_line(
                    &ends,
                    baseline_color(chart, theme, color).gamma_multiply(alpha),
                    3.0,
                    1.0,
                )),
                Layer::Threshold => painter.extend(Shape::dashed_line(
                    &ends,
                    Stroke::new(1.5, theme.text().gamma_multiply(alpha)),
                    4.0,
                    3.0,
                )),
            }
        },
    );
    response
}

fn reference_color(chart: &LinkedLineChart, theme: &Theme, color: Color32) -> Color32 {
    match chart.layout {
        LinkedLayout::Stacked | LinkedLayout::Rows => theme.muted(),
        LinkedLayout::Overlay => color.gamma_multiply(0.6),
    }
}

fn baseline_color(chart: &LinkedLineChart, theme: &Theme, color: Color32) -> Color32 {
    match chart.layout {
        LinkedLayout::Stacked | LinkedLayout::Rows => theme.muted(),
        LinkedLayout::Overlay => color,
    }
}

/// A toggle of the overlay's legend: its channel, layer and name, and its place from the corner.
type LegendItem = (usize, Layer, String, Rect);

/// The places of the legend's toggles: one under the other, or in lines no wider than `width`.
fn legend_items(chart: &LinkedLineChart, ui: &Ui, width: Option<f32>) -> (Vec<LegendItem>, Vec2) {
    let theme = Theme::of(ui);
    let mut items = Vec::new();
    let mut at = Pos2::ZERO;
    let mut line = 0.0_f32;
    let mut extent = Vec2::ZERO;
    for (index, channel) in chart.channels.iter().enumerate() {
        for (layer, label) in layers(channel) {
            let size = toggle_size(ui, &label, &theme);
            if width.is_some_and(|width| at.x > 0.0 && at.x + size.x > width) {
                at = pos2(0.0, at.y + line + 2.0);
                line = 0.0;
            }
            let place = Rect::from_min_size(at, size);
            extent = extent.max(place.max.to_vec2());
            line = line.max(size.y);
            if width.is_some() {
                at.x += size.x + 2.0;
            } else {
                at.y += size.y + 2.0;
            }
            items.push((index, layer, label, place));
        }
        // .ui-chart__legend: channels stand 10px apart.
        if width.is_some() {
            at.x += 8.0;
        } else {
            at.y += 8.0;
        }
    }
    (items, extent)
}

/// The overlay's legend: a group of layer toggles per channel (RC-CHART-15.5).
fn overlay_legend(
    chart: &LinkedLineChart,
    ui: &Ui,
    id: Id,
    (items, corner): (Vec<LegendItem>, Pos2),
    linked: &mut LinkedMemory,
    theme: &Theme,
) {
    let mut front = None;
    let mut last = None;
    for (index, layer, label, place) in items {
        let item = place.translate(corner.to_vec2());
        let is_first = last.replace(index) != Some(index);
        let response = toggle(
            chart,
            ui,
            id,
            (index, layer),
            &label,
            item,
            is_first,
            linked,
            theme,
        );
        if (response.hovered() || response.has_focus())
            && let Some(channel) = chart.channel_at(index)
        {
            front = Some(channel.id.clone());
        }
    }
    linked.front = front;
}

/// Paints one plot: axes, references, bands, traces, levels and points.
#[expect(
    clippy::too_many_arguments,
    reason = "a drawing step of one pass, split out for length: its arguments are that pass's state, not an API"
)]
pub(super) fn paint_lane(
    chart: &LinkedLineChart,
    ui: &Ui,
    id: Id,
    lane: &mut Lane,
    widths: &[f32],
    axis: &Axis,
    linked: &mut LinkedMemory,
    theme: &Theme,
) {
    let plot = lane.plot;
    let overlay = chart.layout == LinkedLayout::Overlay;
    let mut offset = 0.0;
    // Rows draw their own names, separators and one x axis (RC-CHART-17.5).
    let y_axes = if chart.layout == LinkedLayout::Rows {
        &[][..]
    } else {
        &lane.channels[..]
    };
    for (place, &index) in y_axes.iter().enumerate() {
        let Some(channel) = chart.channel_at(index) else {
            continue;
        };
        if overlay && !chart.owns_axis(index) {
            continue;
        }
        let y = y_axis(channel, linked, plot);
        let ticks = y.tick_marks(y_ticks(channel, &y));
        let axis_box = Rect::from_x_y_ranges(plot.min.x - offset..=plot.max.x, plot.y_range());
        // An axis that several channels read has the color of none of them.
        let is_own = overlay && !chart.has_shared_axis(index);
        let color = is_own.then(|| channel_color(chart, theme, index));
        frame::paint_axis_in(ui, axis_box, Side::Left, &ticks, place == 0, color);
        if overlay {
            let title = channel
                .unit
                .clone()
                .unwrap_or_else(|| channel.label.clone());
            let font = theme.font(theme.tokens.font_size_sm, Weight::Strong);
            let text = galley(ui, title, font);
            let at = Align2::RIGHT_BOTTOM
                .anchor_size(pos2(axis_box.min.x + 4.0, plot.min.y - 6.0), text.size());
            ui.painter()
                .galley(at.min, text, color.unwrap_or(theme.text()));
        }
        offset += widths.get(index).copied().unwrap_or_default();
    }
    if chart.layout != LinkedLayout::Rows {
        let x_ticks = axis.tick_marks(axis.ticks(chart.view.format_x.as_deref()));
        frame::paint_axis(ui, plot, Side::Bottom, &x_ticks, true);
    }
    frame::paint_references(
        ui,
        plot,
        RefAxis::Across,
        &chart.x_references,
        &|value| match value {
            XValue::Number(value) => axis.map(value),
            XValue::Date(_) => None,
        },
    );
    let mut order = lane.channels.clone();
    if let Some(front) = &linked.front
        && let Some(place) = order.iter().position(|&index| {
            chart
                .channel_at(index)
                .is_some_and(|channel| channel.id == *front)
        })
    {
        let index = order.remove(place);
        order.push(index);
    }
    let painter = ui.painter_at(plot.expand(1.0));
    let columns = plot.width();
    for index in order {
        let Some(channel) = chart.channel_at(index) else {
            continue;
        };
        let y = y_axis(channel, linked, plot);
        let color = channel_color(chart, theme, index);
        let window = channel.window(axis.domain);
        let place = |x: f64, value: f64| Some(pos2(axis.map(x)?, y.map(value)?));
        if linked.shows(&channel.id, Layer::Band) {
            let fill = color.gamma_multiply(if overlay { 0.12 } else { 0.15 });
            for edges in envelopes(channel, window, axis.domain, place) {
                painter.add(path::strip(thin_edges(&edges, columns), fill));
            }
        }
        if linked.shows(&channel.id, Layer::Baseline)
            && let Some(level) = channel.baseline.and_then(|level| y.map(level))
        {
            painter.extend(Shape::dotted_line(
                &[pos2(plot.min.x, level), pos2(plot.max.x, level)],
                baseline_color(chart, theme, color),
                3.0,
                if overlay { 1.25 } else { 1.0 },
            ));
        }
        if linked.shows(&channel.id, Layer::Threshold)
            && let Some(level) = channel.threshold
        {
            let reference = crate::chart::Reference::line("threshold", "Threshold", level);
            frame::paint_references(ui, plot, RefAxis::Up, &[reference], &|value| match value {
                XValue::Number(value) => y.map(value),
                XValue::Date(_) => None,
            });
        }
        if linked.shows(&channel.id, Layer::Reference) {
            let points: Vec<Pos2> = channel
                .reference_window(axis.domain)
                .iter()
                .filter_map(|(x, value)| place(*x, *value))
                .collect();
            painter.extend(dashed_line(
                painter.clip_rect(),
                &thin_dense(&points, columns),
                Stroke::new(1.5, reference_color(chart, theme, color)),
                DASH.0,
                DASH.1,
            ));
        }
        if linked.shows(&channel.id, Layer::Trace) {
            if let Some(states) = &channel.states {
                // The last state holds to the end of the capture, the newest sample of all
                // channels (RC-CHART-17.4).
                let hold = chart.newest();
                let radix = linked.radix(channel);
                states::paint(ui, &painter, (states, radix), window, axis, &y, color, hold);
            } else {
                for run in trace(window, axis, &y) {
                    painter.add(Shape::line(run, Stroke::new(1.5, color)));
                }
            }
        }
        if linked.shows(&channel.id, Layer::Trace) {
            states::sampling(ui, &painter, &chart.channels, channel, axis, &y, color);
        }
        lane.point_labels
            .extend(points(chart, ui, id, index, axis, &y, plot, linked, theme));
    }
    // Peak-to-peak rings each channel's lowest and highest sample in view.
    if linked.selected.as_deref() == Some("peak") {
        for &index in &lane.channels {
            let Some(channel) = chart.channel_at(index) else {
                continue;
            };
            let y = y_axis(channel, linked, plot);
            for target in [Target::Minimum, Target::Maximum] {
                if let Some(x) = channel.place(target, axis.domain)
                    && let Some(reading) = channel.sample_at(x, axis.scale)
                    && let (Some(px), Some(py)) = (axis.map(x), y.map(reading.y))
                {
                    // `r={5}`, whose edge of 2 px straddles it.
                    crate::common::paint_ring(
                        &painter,
                        pos2(px, py),
                        6.0,
                        Color32::TRANSPARENT,
                        Stroke::new(2.0, theme.focus()),
                    );
                }
            }
        }
    }
}

/// The Live toggle above the plots: pressed while the view follows the newest data; pressing
/// it again resumes following at the current zoom (RC-CHART-18.2).
fn live_row(ui: &mut Ui, id: Id, linked: &mut LinkedMemory, span: f64) {
    let mut following = !linked.paused;
    ui.horizontal(|ui| {
        ui.spacing_mut().interact_size.y = 0.0;
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let response = ui
                .push_id(id.with("live"), |ui| {
                    ui.add(
                        crate::ToggleButton::new(&mut following, "Live").button(|button| {
                            button.size(crate::Size::Sm).start_glyph(crate::Glyph::Play)
                        }),
                    )
                })
                .inner;
            // Following again keeps the reader's zoom.
            if response.changed() {
                linked.paused = !following;
                linked.live_span = Some(span);
            }
        });
    });
}

/// Dash and gap of the reference trace, in points.
const DASH: (f32, f32) = (5.0, 3.0);

/// The trace's runs, keeping each pixel column's first, lowest, highest and last sample
/// (RC-CHART-15.1).
pub(super) fn trace(window: &[Sample], x: &Axis, y: &Axis) -> Vec<Vec<Pos2>> {
    let place = |sample: &Sample| {
        let point = pos2(x.map(sample.x)?, y.map(sample.y)?);
        sample.y.is_finite().then_some(point)
    };
    // Placed and thinned in one pass: a capture may hold far more samples than the plot columns.
    let mut runs = Vec::new();
    let mut run = path::Thinned::new();
    let mut end = |run: path::Thinned<Pos2, f32>| {
        if run.len() > 1 {
            runs.push(run.finish());
        }
    };
    for sample in window {
        if let Some(point) = place(sample) {
            run.push(point, point.x.floor(), f64::from(point.y));
        } else {
            end(std::mem::replace(&mut run, path::Thinned::new()));
        }
    }
    end(run);
    runs
}

/// Whether a layer of `len` points is dense enough to thin on a plot `columns` wide: more than
/// four points to the column on average. A column keeps up to four, so a sparser layer would
/// lose next to nothing and draws whole; the trace always thins (RC-CHART-15.1).
fn dense(len: usize, columns: f32) -> bool {
    len as f32 > 4.0 * columns
}

/// A dense line thinned as the trace is, a sparse one whole.
fn thin_dense(line: &[Pos2], columns: f32) -> Vec<Pos2> {
    if dense(line.len(), columns) {
        thin(line)
    } else {
        line.to_vec()
    }
}

/// A line's points with each pixel column's first, lowest, highest and last only.
fn thin(line: &[Pos2]) -> Vec<Pos2> {
    path::decimate(line, |point| point.x.floor(), |point| f64::from(point.y))
}

/// The edges of the envelopes `channel` has over `window`, its samples in view: their limits, then
/// its acceptance band. A channel without one lists nothing for it.
fn envelopes(
    channel: &LinkedChannel,
    window: &[Sample],
    domain: (f64, f64),
    place: impl Fn(f64, f64) -> Option<Pos2>,
) -> Vec<Vec<Option<(Pos2, Pos2)>>> {
    let edge = |x, lower, upper| Some((place(x, lower)?, place(x, upper)?));
    let mut envelopes = Vec::new();
    if channel.has_limits {
        let limits = window.iter().map(|s| {
            let (lower, upper) = s.limits?;
            edge(s.x, lower, upper)
        });
        envelopes.push(limits.collect());
    }
    if !channel.band.is_empty() {
        let band = channel.band_window(domain).iter();
        envelopes.push(
            band.map(|(x, lower, upper)| edge(*x, *lower, *upper))
                .collect(),
        );
    }
    envelopes
}

/// An envelope's `(lower, upper)` edges, thinned per pixel column when dense on a plot `columns`
/// wide: within each unbroken run, the edges either limit keeps (UIC-CHART-15.1), with a break
/// between runs.
fn thin_edges(edges: &[Option<(Pos2, Pos2)>], columns: f32) -> Vec<Option<(Pos2, Pos2)>> {
    if !dense(edges.len(), columns) {
        return edges.to_vec();
    }
    let mut thinned = Vec::with_capacity(edges.len().min(4096));
    for (_, run) in path::runs(edges, Option::is_some) {
        let run: Vec<(usize, (Pos2, Pos2))> = run.iter().flatten().copied().enumerate().collect();
        let column = |(_, edge): &(usize, (Pos2, Pos2))| edge.0.x.floor();
        let mut kept = path::decimate(&run, column, |(_, edge)| f64::from(edge.0.y));
        kept.extend(path::decimate(&run, column, |(_, edge)| {
            f64::from(edge.1.y)
        }));
        kept.order_by_key(|(at, _)| *at);
        kept.dedup_by_key(|(at, _)| *at);
        if !thinned.is_empty() {
            thinned.push(None);
        }
        thinned.extend(kept.into_iter().map(|(_, edge)| Some(edge)));
    }
    thinned
}

/// A channel's fixed points: labelled circles that select their readout row. Returns where their
/// labels are.
#[expect(
    clippy::too_many_arguments,
    reason = "a drawing step of one pass, split out for length: its arguments are that pass's state, not an API"
)]
fn points(
    chart: &LinkedLineChart,
    ui: &Ui,
    id: Id,
    index: usize,
    x: &Axis,
    y: &Axis,
    plot: Rect,
    linked: &mut LinkedMemory,
    theme: &Theme,
) -> Vec<Rect> {
    let mut labels = Vec::new();
    let Some(channel) = chart.channel_at(index) else {
        return labels;
    };
    let color = channel_color(chart, theme, index);
    for point in &channel.points {
        let (Some(px), Some(py)) = (x.map(point.x), y.map(point.y)) else {
            continue;
        };
        let centre = pos2(px, py);
        if !plot.contains(centre) {
            continue;
        }
        let key = format!("point:{}:{}", channel.id, point.id);
        let selected = linked.selected.as_deref() == Some(key.as_str());
        let font = theme.font(theme.tokens.font_size_xs, Weight::Medium);
        let text = galley(ui, &point.label, font);
        let label = Align2::LEFT_BOTTOM.anchor_size(centre + vec2(6.0, -4.0), text.size());
        let response = ui
            .interact(
                Rect::from_center_size(centre, vec2(12.0, 12.0)).union(label),
                id.with(&key),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        access::widget_info(&response, &|| {
            let name = format!(
                "{}, {} {}, {} {}",
                point.label,
                chart.view.label(),
                chart.view.write(point.x),
                channel.label,
                channel.write(point.y)
            );
            WidgetInfo::selected(Role::Button, true, selected, name)
        });
        if response.clicked() {
            linked.selected = if selected { None } else { Some(key.clone()) };
        }
        let selected = linked.selected.as_deref() == Some(key.as_str());
        let painter = ui.painter_at(plot.expand(16.0));
        let ring = if selected || focus_visible(&response) {
            Stroke::new(3.0, theme.focus())
        } else {
            Stroke::new(1.0, color)
        };
        // `r={3.5}`, whose edge straddles it.
        crate::common::paint_ring(
            &painter,
            centre,
            3.5 + ring.width / 2.0,
            color
                .gamma_multiply(0.2)
                .blend(theme.canvas().gamma_multiply(0.8)),
            ring,
        );
        painter.galley(label.min, text, theme.text());
        labels.push(label);
    }
    labels
}

/// The value nearest `raw` among the samples of `channels` in view within 8 px, else `raw`.
fn snap(chart: &LinkedLineChart, channels: &[usize], raw: f64, axis: &Axis) -> f64 {
    let Some(at) = axis.map(raw) else {
        return raw;
    };
    channels
        .iter()
        .flat_map(|&index| {
            let samples = chart
                .channel_at(index)
                .map_or(&[][..], |channel| &channel.samples[..]);
            let after = samples.partition_point(|s| s.x < raw);
            [after.checked_sub(1), Some(after)]
                .into_iter()
                .flatten()
                .filter_map(|i| samples.get(i))
                .filter(|s| s.y.is_finite() && axis.contains(s.x))
                .filter_map(|s| axis.map(s.x).map(|px| (s.x, (px - at).abs())))
                .collect::<Vec<_>>()
        })
        .filter(|(_, distance)| *distance <= SNAP)
        .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.total_cmp(&b.0)))
        .map_or(raw, |(x, _)| x)
}

/// Where a line at `value` goes when it is asked to `raw`: inside the view, at the sample near
/// there. Snapping never moves it back past where it was.
fn snap_ahead(
    chart: &LinkedLineChart,
    lanes: &[Lane],
    axis: &Axis,
    extent: (f64, f64),
    (value, raw): (f64, f64),
) -> f64 {
    let raw = raw
        .clamp(extent.0, extent.1)
        .clamp(axis.domain.0, axis.domain.1);
    let channels = lanes.iter().flat_map(|lane| lane.channels.iter().copied());
    let snapped = snap(chart, &channels.collect::<Vec<_>>(), raw, axis);
    if (snapped - value) * (raw - value) > 0.0 {
        snapped
    } else {
        raw
    }
}

/// The cursors and markers: draggable, focusable sliders across every plot (RC-CHART-15.2).
#[expect(
    clippy::too_many_arguments,
    reason = "a drawing step of one pass, split out for length: its arguments are that pass's state, not an API"
)]
pub(super) fn lines(
    chart: &LinkedLineChart,
    ui: &Ui,
    id: Id,
    lanes: &[Lane],
    axis: &Axis,
    extent: (f64, f64),
    linked: &mut LinkedMemory,
    theme: &Theme,
) {
    let scale = axis.scale;
    let mut marks: Vec<(MarkId, bool)> = Vec::new();
    for kind in MarkKind::ALL {
        let of_kind = linked.lines(kind).iter();
        marks.extend(of_kind.map(|line| ((kind, line.id.clone()), line.permanent)));
    }
    let value_of = |linked: &LinkedMemory, (kind, id): &MarkId| {
        let mut of_kind = linked.lines(*kind).iter();
        of_kind
            .find(|line| line.id == *id)
            .map(|line| (line.value, line.name().to_owned()))
    };
    // A drag ends with its mark, when the host takes it away.
    if let Some(dragging) = &linked.dragging
        && !marks.iter().any(|(mark, _)| mark == dragging)
    {
        linked.dragging = None;
    }
    for (mark, permanent) in marks {
        let Some((value, short)) = value_of(linked, &mark) else {
            continue;
        };
        // The mark being dragged keeps its handle, at the plot's edge, when the view leaves it.
        if !axis.contains(value) && linked.dragging.as_ref() != Some(&mark) {
            continue;
        }
        let Some(px) = axis.map(value) else { continue };
        let px = px.clamp(axis.range.0, axis.range.1.max(axis.range.0));
        let key = mark.0.key(&mark.1);
        let slider_id = id.with(("mark", &key));
        let mut focused = false;
        for (place, lane) in lanes.iter().enumerate() {
            let strip = Rect::from_x_y_ranges(px - 4.0..=px + 4.0, lane.plot.y_range());
            let handle = if place == 0 {
                slider_id
            } else {
                id.with(("mark", &key, place))
            };
            let sense = if place == 0 {
                Sense::click_and_drag()
            } else {
                Sense::CLICK | Sense::DRAG
            };
            let response = drag::primary(ui.interact(strip, handle, sense))
                .on_hover_cursor(CursorIcon::ResizeHorizontal);
            if place == 0 {
                let start = scale.shown(axis.domain.0);
                let span =
                    (scale.forward(axis.domain.1).unwrap_or(1.0) - start).max(f64::MIN_POSITIVE);
                let percent = |value: f64| (scale.shown(value) - start) / span * 100.0;
                // A step is the hundredth of the view an arrow key moves.
                let reach = access::Adjustable {
                    min: 0.0,
                    max: 100.0,
                    step: 1.0,
                };
                let mut now = value;
                if let Some(asked) = reach.asked(&response, percent(value)) {
                    let raw = scale.back(start + span * asked / 100.0);
                    now = snap_ahead(chart, lanes, axis, extent, (value, raw));
                    linked.move_mark(&mark, now);
                    linked.selected = Some(key.clone());
                }
                access::widget_info(&response, &|| {
                    WidgetInfo::slider(true, percent(now), mark.0.name(&short))
                });
                reach.describe(&response, percent(now));
                access::accesskit_node(ui.ctx(), slider_id, &mut |node| {
                    node.set_value(slider_text(chart, now, lanes, linked));
                });
                focused = response.has_focus();
            }
            if response.drag_started() || response.clicked() {
                linked.dragging = response.drag_started().then(|| mark.clone());
                linked.selected = Some(key.clone());
                ui.memory_mut(|m| m.request_focus(slider_id));
            }
            // A finger that goes down the line scrolls the page (RC-CHART-14.2), and until it has a
            // direction the mark waits.
            let finger = ui.input(egui::InputState::any_touches);
            let carried = crate::finger::drag(ui, &response, [true, false])
                .is_some_and(|by| !finger || by != Vec2::ZERO);
            if carried
                && response.dragged()
                && linked.dragging.as_ref() == Some(&mark)
                && let Some(pos) = response.interact_pointer_pos()
            {
                // Past the plot's edge the mark waits at the edge.
                let raw = axis
                    .invert(pos.x)
                    .clamp(extent.0, extent.1)
                    .clamp(axis.domain.0, axis.domain.1);
                linked.move_mark(&mark, snap(chart, &lane.channels, raw, axis));
            }
            if response.drag_stopped() {
                linked.dragging = None;
            }
            linked.delete_menu(&response, &mark, permanent);
        }
        if focused {
            move_by_keys(
                chart,
                ui,
                (slider_id, &mark, value),
                lanes,
                axis,
                extent,
                permanent,
                linked,
            );
        }
        // Paint where the line is now.
        let Some((value, _)) = value_of(linked, &mark) else {
            continue;
        };
        let Some(px) = axis.map(value).filter(|_| axis.contains(value)) else {
            continue;
        };
        let dragging = linked.dragging.as_ref() == Some(&mark);
        let selected = linked.selected.as_deref() == Some(key.as_str())
            || (linked.selected.as_deref() == Some("delta")
                && mark.0 == MarkKind::Cursor
                && (mark.1 == "A" || mark.1 == "B"));
        let active = dragging || focused;
        let color = if selected {
            theme.focus()
        } else {
            theme.text()
        };
        let stroke = Stroke::new(if active { 2.0 } else { 1.0 }, color);
        let rows = chart.layout == LinkedLayout::Rows;
        for (place, lane) in lanes.iter().enumerate() {
            let plot = lane.plot;
            let painter = ui.painter_at(plot.expand(1.0));
            let ends = [pos2(px, plot.min.y), pos2(px, plot.max.y)];
            match mark.0 {
                MarkKind::Cursor => {
                    painter.line_segment(ends, stroke);
                }
                MarkKind::Marker => frame::dashed(&painter, ends, stroke, (2.0, 3.0)),
            }
            // Rows name each line once, in the strip above the first row (RC-CHART-17.5).
            if !rows || place == 0 {
                let font = theme.font(theme.tokens.font_size_sm, Weight::Strong);
                let text = galley(ui, &short, font);
                let top = if rows {
                    plot.min.y - text.size().y - 1.0
                } else {
                    plot.min.y + 2.0
                };
                let at = if px + 4.0 + text.size().x > plot.max.x {
                    Align2::RIGHT_TOP.anchor_size(pos2(px - 4.0, top), text.size())
                } else {
                    Align2::LEFT_TOP.anchor_size(pos2(px + 4.0, top), text.size())
                };
                let at = if rows {
                    at
                } else {
                    below_labels(at, &lane.point_labels, plot)
                };
                ui.painter().galley(at.min, text, color);
            }
            for &index in &lane.channels {
                let Some(channel) = chart.channel_at(index) else {
                    continue;
                };
                if !linked.shows(&channel.id, Layer::Trace) {
                    continue;
                }
                let y = y_axis(channel, linked, plot);
                if let Some(reading) = channel.sample_at(value, scale)
                    && let Some(py) = y.map(reading.y)
                    && plot.y_range().contains(py)
                {
                    painter.circle_filled(pos2(px, py), 3.5, channel_color(chart, theme, index));
                }
            }
        }
    }
}

/// A cursor's name moved down its line until it covers no point's label, or left where it was
/// when the plot has no room (RC-CHART-15.2).
fn below_labels(name: Rect, labels: &[Rect], plot: Rect) -> Rect {
    let mut at = name;
    while let Some(label) = labels.iter().find(|label| label.intersects(at)) {
        // A point of space: rects that touch intersect, so this always moves on.
        at = at.translate(vec2(0.0, label.max.y + 1.0 - at.min.y));
    }
    if at.max.y <= plot.max.y { at } else { name }
}

/// What a cursor's slider reads: `x 1.25, Voltage ≈3.2 V, Current 0.4 A`.
fn slider_text(
    chart: &LinkedLineChart,
    value: f64,
    lanes: &[Lane],
    linked: &LinkedMemory,
) -> String {
    let mut parts = vec![format!(
        "{} {}",
        chart.view.label(),
        chart.view.write(value)
    )];
    for lane in lanes {
        for &index in &lane.channels {
            let Some(channel) = chart.channel_at(index) else {
                continue;
            };
            let reading = channel.sample_at(value, chart.view.scale).map_or_else(
                || "No data".to_owned(),
                |reading| {
                    let unit = match (&channel.unit, reading.state) {
                        (Some(unit), None) => format!(" {unit}"),
                        _ => String::new(),
                    };
                    format!("{}{unit}", channel.text(reading, linked.radix(channel)))
                },
            );
            parts.push(format!("{} {reading}", channel.label));
        }
    }
    parts.join(", ")
}

/// Arrows move the focused line a hundredth of the view (Shift, a tenth), snapping toward
/// samples ahead; Home and End take it to the view's edges; Delete removes it.
#[expect(
    clippy::too_many_arguments,
    reason = "a drawing step of one pass, split out for length: its arguments are that pass's state, not an API"
)]
fn move_by_keys(
    chart: &LinkedLineChart,
    ui: &Ui,
    (slider, mark, value): (Id, &MarkId, f64),
    lanes: &[Lane],
    axis: &Axis,
    extent: (f64, f64),
    permanent: bool,
    linked: &mut LinkedMemory,
) {
    crate::fit::hold_arrows_along(ui, slider, crate::fit::Arrows::Horizontal);
    let scale = axis.scale;
    let span = scale.shown(axis.domain.1) - scale.shown(axis.domain.0);
    let (left, right, shift, home, end, delete) = ui.input(|input| {
        let held = input.modifiers;
        let free = !(held.alt || held.ctrl || held.command);
        (
            free && input.key_pressed(Key::ArrowLeft),
            free && input.key_pressed(Key::ArrowRight),
            held.shift,
            free && input.key_pressed(Key::Home),
            free && input.key_pressed(Key::End),
            input.key_pressed(Key::Delete) || input.key_pressed(Key::Backspace),
        )
    });
    let step = span * if shift { 0.1 } else { 0.01 };
    let target = if left || right {
        let raw = scale.back(scale.shown(value) + if left { -step } else { step });
        Some(snap_ahead(chart, lanes, axis, extent, (value, raw)))
    } else if home {
        Some(axis.domain.0.max(extent.0))
    } else if end {
        Some(axis.domain.1.min(extent.1))
    } else {
        None
    };
    if let Some(target) = target {
        linked.move_mark(mark, target);
        linked.selected = Some(mark.0.key(&mark.1));
    }
    if delete && !permanent {
        linked.delete(mark);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(x: f64, y: f64) -> Sample {
        Sample {
            x,
            y,
            limits: None,
            state: None,
            value: None,
        }
    }

    // RC-CHART-15.1: within each unbroken run the trace keeps each pixel column's first, lowest,
    // highest and last sample; a missing sample breaks it.
    #[test]
    fn trace_keeps_each_columns_extremes_and_breaks_at_gaps() {
        let axis = |range| Axis {
            scale: AxisScale::Linear,
            domain: (0.0, 10.0),
            range,
        };
        let (x, y) = (axis((0.0, 10.0)), axis((10.0, 0.0)));
        let mut window: Vec<Sample> = (0..10).map(|i| sample(f64::from(i) * 0.1, 5.0)).collect();
        window[3].y = 9.0;
        window[6].y = 1.0;
        window.push(sample(1.5, f64::NAN));
        window.extend([sample(2.0, 2.0), sample(3.0, 3.0)]);
        let runs = trace(&window, &x, &y);
        assert_eq!(runs.len(), 2);
        // Column 0 keeps the first, the highest (y 9 at x 0.3), the lowest (y 1 at x 0.6) and
        // the last; column 1 keeps its one sample.
        let tenths: Vec<f32> = runs[0]
            .iter()
            .map(|point| (point.x * 10.0).round())
            .collect();
        assert_eq!(tenths, vec![0.0, 3.0, 6.0, 9.0]);
        assert_eq!(runs[1], vec![pos2(2.0, 8.0), pos2(3.0, 7.0)]);
    }

    // RC-CHART-15.1: a deep zoom dashes the plot only, along either axis, and the dashes stay in
    // phase.
    #[test]
    fn dashes_are_bounded_and_keep_their_phase() {
        let plot = Rect::from_min_max(pos2(0.0, 0.0), pos2(100.0, 50.0));
        let stroke = Stroke::new(1.0, Color32::RED);
        let dashes = |line: &[Pos2]| {
            let shapes = dashed_line(plot, line, stroke, DASH.0, DASH.1);
            let ends = shapes.into_iter().map(|shape| {
                let Shape::LineSegment { points, .. } = shape else {
                    panic!("no dash: {shape:?}");
                };
                points
            });
            ends.collect::<Vec<_>>()
        };
        for (from, to) in [
            (pos2(-1.0e6, 10.0), pos2(1.0e6, 10.0)),
            (pos2(10.0, -1.0e6), pos2(10.0, 1.0e6)),
        ] {
            let drawn = dashes(&[from, to]);
            assert!((8..=20).contains(&drawn.len()), "{}", drawn.len());
            for [start, end] in drawn {
                let phase = (start.distance(from) + 1.0) % 8.0 - 1.0;
                assert!(phase.abs() < 0.2, "{start:?}");
                assert!((start.distance(end) - 5.0).abs() < 0.1, "{start:?}");
            }
        }
        // Around a corner and across it, as egui dashes the whole path.
        let path = [
            pos2(0.0, 1.0),
            pos2(50.0, 2.0),
            pos2(50.0, 40.0),
            pos2(90.0, 3.0),
        ];
        let whole = Shape::dashed_line(&path, stroke, DASH.0, DASH.1);
        let drawn = dashes(&path);
        assert_eq!(drawn.len(), whole.len());
        for (dash, whole) in drawn.iter().zip(&whole) {
            let whole = whole.visual_bounding_rect();
            let dash = Shape::line_segment(*dash, stroke).visual_bounding_rect();
            assert!(
                dash.min.distance(whole.min) < 0.01,
                "{dash:?} is not {whole:?}"
            );
            assert!(
                dash.max.distance(whole.max) < 0.01,
                "{dash:?} is not {whole:?}"
            );
        }
    }

    // RC-CHART-15.1: a channel without limits or a band lists none of its samples for them.
    #[test]
    fn a_channel_without_limits_lists_no_edges() {
        let samples: Vec<Sample> = (0..100).map(|i| sample(f64::from(i), 1.0)).collect();
        let edges = |channel: &LinkedChannel| {
            let place = |x: f64, y: f64| Some(pos2(x as f32, y as f32));
            let envelopes = envelopes(channel, &samples, (0.0, 99.0), place);
            envelopes.iter().map(Vec::len).collect::<Vec<_>>()
        };
        let plain = LinkedChannel::new("a", "Alpha", [(0.0, 1.0), (99.0, 1.0)]);
        assert_eq!(edges(&plain), Vec::<usize>::new());
        assert_eq!(edges(&plain.band([(0.0, 0.0, 2.0), (99.0, 0.0, 2.0)])), [2]);
        let limited = LinkedChannel::with_limits("a", "Alpha", [(0.0, 1.0, 0.0, 2.0)]);
        assert_eq!(edges(&limited), [100]);
    }

    // RC-CHART-15.1: sparse envelopes keep every edge and break where a limit is missing; a dense
    // column keeps the edges either limit needs.
    #[test]
    fn envelopes_thin_per_column_and_keep_breaks() {
        let edge = |x: f32, low: f32, high: f32| Some((pos2(x, low), pos2(x, high)));
        let sparse = vec![
            edge(0.0, 9.0, 1.0),
            edge(1.0, 8.0, 2.0),
            None,
            edge(2.0, 7.0, 3.0),
        ];
        assert_eq!(thin_edges(&sparse, 0.5), sparse);
        let dense: Vec<_> = (0..10)
            .map(|i| edge(0.05 * i as f32, 9.0 - i as f32 * 0.1, 1.0 + (i % 3) as f32))
            .collect();
        let thinned = thin_edges(&dense, 1.0);
        assert_eq!(thin_edges(&dense, 100.0), dense);
        assert!(thinned.len() < dense.len());
        assert_eq!(thinned.first(), dense.first());
        assert_eq!(thinned.last(), dense.last());
    }
}
