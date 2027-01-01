//! The numeric viewport shared by the linked line chart and the event chart (RC-CHART-14): a
//! visible x range over the data's extent, panned, zoomed and reset by pointer and keyboard.

use crate::common::layer::{in_layer, pointer_over};
use crate::common::memory;
use crate::common::{access, drag, drag_dropped};
use crate::zoom_control::zoom_key;
use egui::{CornerRadius, CursorIcon, Id, Key, Rect, Response, Role, Sense, Ui, WidgetInfo};
use rusty_theme::Theme;

use super::frame::Tick;
use super::scale::{Linear, fraction, tick_count};
use super::{Spread, format};

/// How an x axis spaces its values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AxisScale {
    /// Equal differences take equal distances. The default.
    #[default]
    Linear,
    /// Equal ratios take equal distances; only positive values draw.
    Log,
}

impl AxisScale {
    /// The value in the scale's displayed space, or `None` when the scale cannot show it.
    pub(crate) fn forward(self, value: f64) -> Option<f64> {
        match self {
            Self::Linear if value.is_finite() => Some(value),
            Self::Log if value > 0.0 && value.is_finite() => Some(value.log10()),
            Self::Linear | Self::Log => None,
        }
    }

    /// The value in the displayed space, 0 when the scale cannot show it.
    pub(crate) fn shown(self, value: f64) -> f64 {
        self.forward(value).unwrap_or(0.0)
    }

    /// The source value at a displayed one.
    pub(crate) fn back(self, value: f64) -> f64 {
        match self {
            Self::Linear => value,
            Self::Log => 10f64.powf(value),
        }
    }
}

/// An axis from a visible range of source values to pixel positions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Axis {
    pub scale: AxisScale,
    /// The visible range in source units.
    pub domain: (f64, f64),
    pub range: (f32, f32),
}

impl Axis {
    fn shown(&self) -> (f64, f64) {
        (
            self.scale.shown(self.domain.0),
            self.scale.forward(self.domain.1).unwrap_or(1.0),
        )
    }

    /// Where `value` sits, or `None` when the scale cannot show it. Values outside the visible
    /// range map outside the pixel range.
    pub fn map(&self, value: f64) -> Option<f32> {
        let shown = self.scale.forward(value)?;
        let (low, high) = self.shown();
        let (left, right) = self.range;
        if high - low <= 0.0 {
            return Some(f32::midpoint(left, right));
        }
        Some(left + fraction(shown, (low, high)) as f32 * (right - left))
    }

    /// `ticks` with their places, as an axis paints them; one the scale cannot show is left out.
    pub fn tick_marks(&self, ticks: Vec<(f64, String)>) -> Vec<Tick> {
        let ticks = ticks.into_iter();
        ticks
            .filter_map(|(value, label)| self.map(value).map(|position| Tick { position, label }))
            .collect()
    }

    /// The source value at `position`.
    pub fn invert(&self, position: f32) -> f64 {
        let (low, high) = self.shown();
        let (left, right) = self.range;
        let ratio = if right - left == 0.0 {
            0.0
        } else {
            f64::from((position - left) / (right - left))
        };
        let span = high - low;
        self.scale.back(if span.is_finite() {
            low + ratio * span
        } else {
            low * (1.0 - ratio) + high * ratio
        })
    }

    /// Whether `value` lies in the visible range.
    pub fn contains(&self, value: f64) -> bool {
        value >= self.domain.0 && value <= self.domain.1
    }

    /// Round values in the visible range, about one per 80 px, with their labels: steps of 1, 2
    /// or 5 on a linear axis, powers of ten (with 2 and 5 between them over few decades) on a
    /// logarithmic one, or its linear steps where fewer than two of those show.
    pub fn ticks(&self, format_x: Option<&dyn Fn(f64) -> String>) -> Vec<(f64, String)> {
        self.ticks_every(80.0, format_x)
    }

    /// Round values about one per `spacing` px, as [`Self::ticks`] chooses them.
    pub fn ticks_every(
        &self,
        spacing: f32,
        format_x: Option<&dyn Fn(f64) -> String>,
    ) -> Vec<(f64, String)> {
        let count = tick_count((self.range.1 - self.range.0).abs(), spacing);
        // Without a format a linear axis writes its step's decimals (RC-CHART-3.3).
        let label = |value: f64, linear: &Linear| match format_x {
            Some(format_x) => format_x(value),
            None if self.scale == AxisScale::Linear => linear.label(value),
            None => format::reading(value),
        };
        match self.scale {
            AxisScale::Linear => {
                let linear = Linear {
                    domain: self.domain,
                    range: self.range,
                    count,
                };
                // A tick a rounding error from zero is zero, not -0.
                let span = (self.domain.1 - self.domain.0).abs().min(f64::MAX);
                linear
                    .ticks()
                    .into_iter()
                    .map(|value| {
                        if value.abs() < span * 1e-9 {
                            0.0
                        } else {
                            value
                        }
                    })
                    .map(|value| (value, label(value, &linear)))
                    .collect()
            }
            AxisScale::Log => {
                let (low, high) = self.shown();
                let linear = Linear {
                    domain: (low, high),
                    range: self.range,
                    count,
                };
                let factors: &[f64] = if high - low < 3.0 {
                    &[1.0, 2.0, 5.0]
                } else {
                    &[1.0]
                };
                let mut values = Vec::new();
                let mut power = low.floor() as i32;
                while f64::from(power) <= high.ceil() && values.len() < 200 {
                    for factor in factors {
                        let value = factor * 10f64.powi(power);
                        if self.contains(value) {
                            values.push(value);
                        }
                    }
                    power += 1;
                }
                // A view inside a decade holds fewer than two of them: it takes linear ticks of
                // the values it shows (ui's numeric axis).
                if values.len() < 2 {
                    let within = Linear {
                        domain: self.domain,
                        range: self.range,
                        count,
                    };
                    return within
                        .ticks()
                        .into_iter()
                        .filter(|value| *value > 0.0)
                        .map(|value| (value, label(value, &within)))
                        .collect();
                }
                let keep = values.len().div_ceil(count.max(1)).max(1);
                values
                    .into_iter()
                    .step_by(keep)
                    .map(|value| (value, label(value, &linear)))
                    .collect()
            }
        }
    }
}

/// The lowest and highest of `values` that `scale` can show.
pub(crate) fn extent(values: impl Iterator<Item = f64>, scale: AxisScale) -> Option<(f64, f64)> {
    Spread::of(values.filter(|value| scale.forward(*value).is_some())).range()
}

/// The extent an axis shows for data from `low` to `high`: a single place widens by a twentieth of
/// itself either side, or by 1 for zero, and to half and double on a logarithmic axis.
pub(crate) fn widen((low, high): (f64, f64), scale: AxisScale) -> (f64, f64) {
    if !super::same(low, high) {
        return (low, high);
    }
    let (low, high) = match scale {
        AxisScale::Log => (low / 2.0, high * 2.0),
        AxisScale::Linear if low == 0.0 => (-1.0, 1.0),
        AxisScale::Linear => {
            let by = low.abs() * 0.05;
            (low - by, high + by)
        }
    };
    let lowest = match scale {
        AxisScale::Log => f64::MIN_POSITIVE,
        AxisScale::Linear => f64::MIN,
    };
    (low.max(lowest), high.min(f64::MAX))
}

/// A drag in progress on the viewport.
#[derive(Clone, Copy, Debug)]
enum Drag {
    /// Moving the view: the range and pointer x when it started.
    Pan { range: (f64, f64), from: f32 },
    /// Choosing an interval to zoom to, from a pointer x.
    Select { from: f32 },
}

/// What the viewport keeps between frames.
#[derive(Clone, Debug, Default)]
pub(crate) struct ViewState {
    /// The visible range, `None` for the whole extent.
    pub range: Option<(f64, f64)>,
    drag: Option<Drag>,
    /// Where the last context menu opened, in source units.
    pub menu_at: Option<f64>,
}

/// The viewport options a chart's builder sets (RC-CHART-14.1).
#[derive(Default)]
pub(crate) struct ViewOptions {
    pub scale: AxisScale,
    /// A range the host holds; the reader's changes come back in the response.
    pub visible_range: Option<(f64, f64)>,
    pub default_visible_range: Option<(f64, f64)>,
    pub format_x: Option<Box<dyn Fn(f64) -> String>>,
    pub x_label: Option<String>,
}

impl ViewOptions {
    /// A value as the x axis writes it.
    pub fn write(&self, value: f64) -> String {
        self.format_x
            .as_ref()
            .map_or_else(|| format::reading(value), |format_x| format_x(value))
    }

    /// The axis's name, `x` by default.
    pub fn label(&self) -> &str {
        self.x_label.as_deref().unwrap_or("x")
    }
}

/// Adds the viewport options to a chart builder.
macro_rules! viewport_options {
    () => {
        $crate::common::setters! {
            /// Spaces x linearly (the default) or logarithmically (RC-CHART-14.1).
            x_scale(scale: AxisScale) => view.scale = scale;
        }

        /// Shows `from..to` of x, held by the host: pass back
        /// [`ViewResponse::visible_range`] to follow the reader's pans and zooms.
        pub fn visible_range(mut self, from: f64, to: f64) -> Self {
            self.view.visible_range = Some((from, to));
            self
        }

        /// The x range shown first; the reader pans and zooms from it.
        pub fn default_visible_range(mut self, from: f64, to: f64) -> Self {
            self.view.default_visible_range = Some((from, to));
            self
        }

        $crate::common::setters! {
            /// Writes x values on the axis, in names and in tables.
            format_x(format_x: impl Fn(f64) -> String + 'static) => view.format_x =
                Some(Box::new(format_x));
            /// Names the x axis under it, `x` by default.
            x_label(label: impl Into<String>) => view.x_label = Some(label.into());
        }
    };
}
pub(crate) use viewport_options;

/// What a chart with a numeric viewport reports besides the frame's response.
#[derive(Debug)]
pub struct ViewResponse {
    /// The frame's response.
    pub chart: super::ChartResponse,
    /// The x range shown, in source units.
    pub visible_range: (f64, f64),
    /// Whether the reader panned, zoomed or reset the view this frame.
    pub range_changed: bool,
}

/// Whether the visible range moved by more than rounding.
pub(crate) fn moved(before: Option<(f64, f64)>, after: Option<(f64, f64)>) -> bool {
    match (before, after) {
        (Some(before), Some(after)) => {
            let hair = (after.1 - after.0).abs() * 1e-9;
            (after.0 - before.0).abs() > hair || (after.1 - before.1).abs() > hair
        }
        _ => before != after,
    }
}

impl ViewState {
    /// The state kept for chart `id`, following the host's range when it holds one.
    pub fn load(ui: &Ui, id: Id, options: &ViewOptions) -> Self {
        let mut state: Self = memory::load(ui.ctx(), id.with("view")).unwrap_or_else(|| Self {
            range: options.default_visible_range,
            ..Self::default()
        });
        if let Some(range) = options.visible_range {
            state.range = Some(range);
        }
        state
    }

    pub fn store(self, ui: &Ui, id: Id) {
        memory::store(ui.ctx(), id.with("view"), self);
    }
}

/// The deepest zoom, as a share of the whole extent.
pub(crate) const DEEPEST: f64 = 1e-6;
/// The narrowest view, as a count of the smallest steps numbers of the extent's size can take: wide
/// enough for ticks that differ.
const NARROWEST: f64 = 64.0;

/// The visible range in the scale's displayed space, held inside the extent.
fn clamp_shown(scale: AxisScale, extent: (f64, f64), wanted: (f64, f64)) -> (f64, f64) {
    let (e0, e1) = (scale.shown(extent.0), scale.shown(extent.1));
    let full = e1 - e0;
    if !full.is_finite() {
        return extent;
    }
    let resolution = e0.abs().max(e1.abs()) * f64::EPSILON * NARROWEST;
    let deepest = (full * DEEPEST).max(resolution).min(full);
    let span = (wanted.1 - wanted.0).clamp(deepest, full);
    // Rounding can leave `e1 - span` a hair below `e0` when the view spans the whole extent.
    let start = wanted.0.clamp(e0, (e1 - span).max(e0));
    // At the extent's ends the view takes them as they are, not as the scale rounds them.
    (
        if start <= e0 {
            extent.0
        } else {
            scale.back(start)
        },
        if start + span >= e1 {
            extent.1
        } else {
            scale.back(start + span)
        },
    )
}

impl ViewState {
    /// The visible range: the kept one inside `extent`, else the whole extent.
    pub fn visible(&self, scale: AxisScale, extent: (f64, f64)) -> (f64, f64) {
        let Some((low, high)) = self.range else {
            return extent;
        };
        let (low, high) = (low.max(extent.0), high.min(extent.1));
        match (scale.forward(low), scale.forward(high)) {
            (Some(a), Some(b)) if b > a => clamp_shown(scale, extent, (a, b)),
            _ => extent,
        }
    }

    /// Keeps the range the reader chose; the whole extent is kept as no range, so the view follows
    /// data added later.
    fn keep(&mut self, extent: (f64, f64), range: (f64, f64)) {
        self.range = (range != extent).then_some(range);
    }

    /// Shows `from..to` (source units), cut at the extent's ends.
    pub fn zoom_to(&mut self, scale: AxisScale, extent: (f64, f64), from: f64, to: f64) {
        let (low, high) = (from.min(to).max(extent.0), from.max(to).min(extent.1));
        if let (Some(a), Some(b)) = (scale.forward(low), scale.forward(high))
            && b > a
        {
            self.keep(extent, clamp_shown(scale, extent, (a, b)));
        }
    }

    /// Moves a view that starts before the extent to its start, keeping its width.
    pub fn slide_inside(&mut self, scale: AxisScale, extent: (f64, f64)) {
        if let Some((low, high)) = self.range
            && low < extent.0
            && let (Some(a), Some(b)) = (scale.forward(low), scale.forward(high))
            && b > a
        {
            self.range = Some(clamp_shown(scale, extent, (a, b)));
        }
    }

    /// Shows the whole extent again.
    pub fn reset(&mut self) {
        self.range = None;
    }

    /// Whether the reader holds the view: a drag moving it is under way.
    pub fn is_held(&self, ui: &Ui) -> bool {
        matches!(self.drag, Some(Drag::Pan { .. }))
            && ui.input(|input| input.pointer.primary_down())
    }

    /// Whether part of the extent is out of view.
    pub fn is_zoomed(&self, scale: AxisScale, extent: (f64, f64)) -> bool {
        let visible = self.visible(scale, extent);
        visible.0 > extent.0 || visible.1 < extent.1
    }

    /// A drag that pans goes on from the `zoomed` view, with the pointer at `x`, when the zoom
    /// changed the one `before`.
    fn go_on_from(&mut self, before: (f64, f64), zoomed: (f64, f64), x: f32) {
        if zoomed != before && matches!(self.drag, Some(Drag::Pan { .. })) {
            self.drag = Some(Drag::Pan {
                range: zoomed,
                from: x,
            });
        }
    }

    /// Zooms by `factor` (below 1 zooms in) around `anchor` in the displayed space.
    fn zoom(&mut self, scale: AxisScale, extent: (f64, f64), factor: f64, anchor: f64) {
        let (low, high) = self.visible(scale, extent);
        let (a, b) = (scale.shown(low), scale.shown(high));
        let wanted = (
            anchor - (anchor - a) * factor,
            anchor + (b - anchor) * factor,
        );
        self.keep(extent, clamp_shown(scale, extent, wanted));
    }

    /// Moves the view by `share` of its span (negative moves left).
    fn pan(&mut self, scale: AxisScale, extent: (f64, f64), share: f64) {
        let (low, high) = self.visible(scale, extent);
        let (a, b) = (scale.shown(low), scale.shown(high));
        let step = (b - a) * share;
        self.keep(extent, clamp_shown(scale, extent, (a + step, b + step)));
    }
}

/// The viewport over `rect`: a focusable surface named `<label> plot` whose drags pan (when
/// zoomed) or, with Shift, choose an interval to zoom to; Ctrl+wheel (a pinch) zooms around the
/// pointer; Left and Right pan a fifth of the view, + and − zoom at its centre, Home resets.
/// Returns the axis of the visible range across `x_range` and the surface's response, whose
/// context menu the chart fills.
pub(crate) fn viewport(
    ui: &Ui,
    id: Id,
    label: &str,
    rect: Rect,
    (scale, extent, x_range): (AxisScale, (f64, f64), (f32, f32)),
    state: &mut ViewState,
) -> (Axis, Response) {
    let response = ui.interact(rect, id.with("viewport"), Sense::click_and_drag());
    let response = drag::primary(response);
    access::widget_info(&response, &|| {
        WidgetInfo::labeled(Role::Pane, true, format!("{label} plot"))
    });
    let axis_now = |state: &ViewState| Axis {
        scale,
        domain: state.visible(scale, extent),
        range: x_range,
    };
    let shown_at = |state: &ViewState, x: f32| scale.shown(axis_now(state).invert(x));
    // Drags.
    if response.drag_started()
        && let Some(pos) = response.interact_pointer_pos()
    {
        let shift = ui.input(|input| input.modifiers.shift);
        // The drag is noticed only once the pointer moved: it started where the button went down.
        let pos = drag::origin(&response).unwrap_or(pos);
        state.drag = if shift {
            Some(Drag::Select { from: pos.x })
        } else if state.is_zoomed(scale, extent) {
            Some(Drag::Pan {
                range: state.visible(scale, extent),
                from: pos.x,
            })
        } else {
            None
        };
    }
    // A finger down the plot, or along one with nothing to pan, scrolls the page (`pan-y`).
    if crate::finger::drag(ui, &response, [state.drag.is_some(), false]).is_none() {
        state.drag = None;
    }
    // An interval starts and ends on the axis, wherever the pointer went.
    let on_axis = |x: f32| x.clamp(x_range.0, x_range.1.max(x_range.0));
    let pointer = response.interact_pointer_pos().or(response.hover_pos());
    let mut selection = None;
    match (state.drag, pointer) {
        (Some(Drag::Pan { range, from }), Some(pos)) if response.dragged() => {
            let start = ViewState {
                range: Some(range),
                ..ViewState::default()
            };
            let moved = shown_at(&start, from) - shown_at(&start, pos.x);
            let wanted = (scale.shown(range.0) + moved, scale.shown(range.1) + moved);
            state.keep(extent, clamp_shown(scale, extent, wanted));
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        }
        (Some(Drag::Select { from }), Some(pos)) if response.dragged() => {
            let (from, to) = (on_axis(from), on_axis(pos.x));
            selection = Some((from.min(to), from.max(to)));
            ui.ctx().set_cursor_icon(CursorIcon::ZoomIn);
        }
        _ => {}
    }
    if response.drag_stopped() {
        if let (Some(Drag::Select { from }), Some(pos)) = (state.drag, pointer)
            && (pos.x - from).abs() > 3.0
            && drag_dropped(&response)
        {
            let axis = axis_now(state);
            let (from, to) = (axis.invert(on_axis(from)), axis.invert(on_axis(pos.x)));
            state.zoom_to(scale, extent, from, to);
        }
        state.drag = None;
    }
    if state.drag.is_none() && response.hovered() {
        if ui.input(|input| input.modifiers.shift) {
            ui.ctx().set_cursor_icon(CursorIcon::ZoomIn);
        } else if state.is_zoomed(scale, extent) {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
        }
    }
    // Ctrl+wheel and pinches arrive as zoom, over the cursors, points and events on the plot too.
    if pointer_over(ui, rect) {
        let zoom = ui.input(egui::InputState::zoom_delta);
        if (zoom - 1.0).abs() > f32::EPSILON
            && let Some(pos) = ui.ctx().pointer_hover_pos()
        {
            let pos = in_layer(ui.ctx(), ui.layer_id(), pos);
            let anchor = shown_at(state, pos.x);
            let before = state.visible(scale, extent);
            state.zoom(scale, extent, 1.0 / f64::from(zoom), anchor);
            state.go_on_from(before, state.visible(scale, extent), pos.x);
        }
    }
    if response.secondary_clicked()
        && let Some(pos) = response.interact_pointer_pos()
    {
        state.menu_at = Some(axis_now(state).invert(pos.x));
    }
    if response.has_focus() {
        crate::fit::hold_arrows_along(ui, response.id, crate::fit::Arrows::Horizontal);
        let centre = shown_at(state, f32::midpoint(x_range.0, x_range.1));
        let pressed = |key| ui.input(|input| input.key_pressed(key) && !input.modifiers.any());
        if pressed(Key::ArrowLeft) {
            state.pan(scale, extent, -0.2);
        } else if pressed(Key::ArrowRight) {
            state.pan(scale, extent, 0.2);
        } else if pressed(Key::Home) {
            state.reset();
        } else if let Some(up) = ui.input_mut(|input| {
            // egui matches a key without Alt also while Alt is held.
            (!input.modifiers.alt)
                .then(|| zoom_key(input, egui::Modifiers::NONE))
                .flatten()
        }) {
            state.zoom(scale, extent, if up { 0.8 } else { 1.25 }, centre);
        }
        if crate::common::focus_visible(&response) {
            crate::common::paint_focus_inset(
                ui.painter(),
                rect,
                CornerRadius::ZERO,
                &Theme::of(ui),
            );
        }
        state.menu_at = state.menu_at.or(Some(
            axis_now(state).invert(f32::midpoint(x_range.0, x_range.1)),
        ));
    }
    if let Some((from, to)) = selection {
        let theme = Theme::of(ui);
        ui.painter().rect_filled(
            Rect::from_x_y_ranges(from..=to, rect.y_range()),
            CornerRadius::ZERO,
            theme.accent_ink().gamma_multiply(0.15),
        );
    }
    (axis_now(state), response)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zooming_and_panning_stay_inside_the_extent() {
        let extent = (0.0, 100.0);
        let mut state = ViewState::default();
        state.zoom(AxisScale::Linear, extent, 0.5, 50.0);
        assert_eq!(state.visible(AxisScale::Linear, extent), (25.0, 75.0));
        state.pan(AxisScale::Linear, extent, 0.2);
        assert_eq!(state.visible(AxisScale::Linear, extent), (35.0, 85.0));
        for _ in 0..10 {
            state.pan(AxisScale::Linear, extent, 0.2);
        }
        assert_eq!(state.visible(AxisScale::Linear, extent), (50.0, 100.0));
        state.zoom(AxisScale::Linear, extent, 4.0, 75.0);
        assert_eq!(state.visible(AxisScale::Linear, extent), extent);
    }

    #[test]
    fn log_axes_space_ratios_evenly() {
        let axis = Axis {
            scale: AxisScale::Log,
            domain: (10.0, 1000.0),
            range: (0.0, 200.0),
        };
        assert_eq!(axis.map(100.0), Some(100.0));
        assert_eq!(axis.map(-1.0), None);
        let ticks: Vec<f64> = axis.ticks(None).into_iter().map(|(v, _)| v).collect();
        assert_eq!(ticks.first(), Some(&10.0));
        assert!(ticks.contains(&100.0));
    }
}
