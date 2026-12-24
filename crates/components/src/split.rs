//! `ResizeHandle` and `SplitView` after ui-components' split view (specs/SPLIT.md).

mod sizes;

use egui::{
    Align, Context, CornerRadius, CursorIcon, EventFilter, Id, Key, Layout, Rect, Response, Role,
    Sense, Stroke, Ui, UiBuilder, WidgetInfo, pos2, vec2,
};
use rusty_theme::{Size, Theme, radius};

use crate::common::{access::Adjustable, focus_visible, memory, paint_focus_inset};
use crate::layout::{finite_area, length_or};

/// The share of the whole one arrow key press moves (RC-SPLIT-1.2).
const STEP: f32 = 0.05;

/// Which way panes are laid out: side by side or stacked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub enum Orientation {
    /// Side by side, divided by vertical bars.
    #[default]
    Horizontal,
    /// Stacked, divided by horizontal bars.
    Vertical,
}

impl Orientation {
    fn axis(self) -> usize {
        match self {
            Self::Horizontal => 0,
            Self::Vertical => 1,
        }
    }

    /// The orientation's name, as labs print it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Horizontal => "horizontal",
            Self::Vertical => "vertical",
        }
    }
}

/// The bar's thickness, grip thickness and grip length by size (`labs/reference/split-view.css`).
fn handle_metrics(size: Size) -> (f32, f32, f32) {
    match size {
        Size::Xs => (6.0, 2.0, 24.0),
        Size::Sm => (8.0, 2.0, 32.0),
        Size::Md => (10.0, 2.0, 40.0),
        Size::Lg => (14.0, 4.0, 56.0),
    }
}

/// What a key press on a focused separator asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum KeyStep {
    By(f32),
    ToMin,
    ToMax,
    Toggle,
}

/// The keys of a focused separator along `axis`: arrows step 5 % of the extent, Shift+arrows 1 %,
/// Home and End jump to the bounds, Enter toggles a collapsible neighbour (RC-SPLIT-1.2).
pub(crate) fn key_step(
    ui: &Ui,
    id: Id,
    axis: usize,
    extent: f32,
    coarse: f32,
    fine: f32,
) -> Option<KeyStep> {
    ui.memory_mut(|memory| {
        memory.set_focus_lock_filter(
            id,
            EventFilter {
                horizontal_arrows: axis == 0,
                vertical_arrows: axis == 1,
                ..EventFilter::default()
            },
        );
    });
    let step = ui.input(|input| {
        let (back, forward) = if axis == 0 {
            (Key::ArrowLeft, Key::ArrowRight)
        } else {
            (Key::ArrowUp, Key::ArrowDown)
        };
        if input.modifiers.alt || input.modifiers.command || input.modifiers.ctrl {
            return None;
        }
        let step = if input.modifiers.shift { fine } else { coarse } * extent;
        if input.key_pressed(forward) {
            Some(KeyStep::By(step))
        } else if input.key_pressed(back) {
            Some(KeyStep::By(-step))
        } else if input.key_pressed(Key::Home) {
            Some(KeyStep::ToMin)
        } else if input.key_pressed(Key::End) {
            Some(KeyStep::ToMax)
        } else if crate::common::press::down(input, Key::Enter) {
            Some(KeyStep::Toggle)
        } else {
            None
        }
    });
    if step.is_some() {
        // egui locks the arrows only from the pass after the focus came.
        ui.memory_mut(|memory| memory.move_focus(egui::FocusDirection::None));
    }
    step
}

/// Paints a separator bar: the surface between two lines along its long edges, and a grip in the
/// middle that turns accent while hovered, focused or dragged, when `movable`.
pub(crate) fn paint_handle(
    ui: &Ui,
    rect: Rect,
    axis: usize,
    size: Size,
    response: &Response,
    fill: egui::Color32,
    movable: bool,
) {
    let theme = Theme::of(ui);
    let (_, grip_thickness, grip_length) = handle_metrics(size);
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::ZERO, fill);
    let line = Stroke::new(1.0, theme.border());
    if axis == 0 {
        painter.vline(rect.min.x + 0.5, rect.y_range(), line);
        painter.vline(rect.max.x - 0.5, rect.y_range(), line);
    } else {
        painter.hline(rect.x_range(), rect.min.y + 0.5, line);
        painter.hline(rect.x_range(), rect.max.y - 0.5, line);
    }
    let grip_size = if axis == 0 {
        vec2(grip_thickness, grip_length.min(rect.height()))
    } else {
        vec2(grip_length.min(rect.width()), grip_thickness)
    };
    let active = response.hovered() || response.has_focus() || response.dragged();
    let enabled = response.enabled();
    let grip_color = if active && movable {
        theme.accent()
    } else {
        theme.tokens.border_strong.color()
    };
    let grip_color = if enabled {
        grip_color
    } else {
        theme.disabled(grip_color)
    };
    painter.rect_filled(
        Rect::from_center_size(rect.center(), grip_size),
        radius(theme.tokens.radius_xs),
        grip_color,
    );
    if focus_visible(response) {
        paint_focus_inset(painter, rect, CornerRadius::ZERO, &theme);
    }
    if movable && (response.hovered() || response.dragged()) {
        ui.ctx().set_cursor_icon(if axis == 0 {
            CursorIcon::ResizeColumn
        } else {
            CursorIcon::ResizeRow
        });
    }
}

/// A window splitter on its own, for a host that keeps its own size in any unit (RC-SPLIT-1).
///
/// The value grows as the bar moves toward the end (right or down) unless [`Self::reversed`].
/// The response reports `changed()` on every drag move and key step and `drag_stopped()` when a
/// drag ends.
#[must_use = "add it with `ui.add(handle)`"]
pub struct ResizeHandle<'a> {
    value: &'a mut f32,
    orientation: Orientation,
    min: f32,
    max: f32,
    extent: f32,
    units_per_pixel: f32,
    reversed: bool,
    size: Size,
    label: String,
    length: Option<f32>,
}

impl<'a> ResizeHandle<'a> {
    /// A handle between panes laid out `orientation`, editing `value`.
    pub fn new(value: &'a mut f32, orientation: Orientation) -> Self {
        Self {
            value,
            orientation,
            min: 0.0,
            max: 100.0,
            extent: 100.0,
            units_per_pixel: 1.0,
            reversed: false,
            size: Size::Md,
            label: "Resize".to_owned(),
            length: None,
        }
    }

    /// The bounds of the value.
    pub fn range(mut self, range: std::ops::RangeInclusive<f32>) -> Self {
        let known = |end: f32, fallback: f32| if end.is_nan() { fallback } else { end };
        self.min = known(*range.start(), self.min);
        self.max = known(*range.end(), self.max);
        self
    }

    /// The whole the keyboard steps are a share of: 5 % per arrow, 1 % with Shift (100 by
    /// default).
    pub fn extent(mut self, extent: f32) -> Self {
        self.extent = extent;
        self
    }

    /// How much the value changes per pixel of drag (1 by default).
    pub fn units_per_pixel(mut self, units: f32) -> Self {
        self.units_per_pixel = units;
        self
    }

    /// The value sizes the pane after the bar, so moving toward the end shrinks it.
    pub fn reversed(mut self, reversed: bool) -> Self {
        self.reversed = reversed;
        self
    }

    /// The bar's thickness: `xs` 6, `sm` 8, `md` 10 (the default), `lg` 14 pixels.
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// The accessible name ("Resize" by default).
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// The bar's length; it fills the available cross size by default.
    pub fn length(mut self, length: f32) -> Self {
        self.length = Some(length);
        self
    }
}

impl egui::Widget for ResizeHandle<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let axis = self.orientation.axis();
        let (thickness, _, _) = handle_metrics(self.size);
        let desired = if axis == 0 {
            vec2(
                thickness,
                self.length.unwrap_or_else(|| finite_area(ui).height()),
            )
        } else {
            vec2(
                self.length.unwrap_or_else(|| finite_area(ui).width()),
                thickness,
            )
        };
        let (rect, response) = ui.allocate_exact_size(desired, Sense::click_and_drag());
        let mut response = crate::common::drag::primary(response);
        let sign = if self.reversed { -1.0 } else { 1.0 };
        let (min, max) = (self.min, self.max.max(self.min));
        // A value that is no number is resized from the least size.
        let now = if self.value.is_finite() {
            *self.value
        } else {
            min
        };
        let reach = Adjustable {
            min: f64::from(min),
            max: f64::from(max),
            step: f64::from(self.extent * STEP),
        };
        let moves = Moves {
            sign,
            units_per_pixel: self.units_per_pixel,
            extent: self.extent,
        };
        if let Some(next) = resize(ui, &response, axis, now, reach, moves)
            && ((next - now).abs() > f32::EPSILON || !self.value.is_finite())
        {
            *self.value = next;
            response.mark_changed();
        }
        describe_separator(&response, &self.label, f64::from(*self.value), Some(reach));
        if ui.is_rect_visible(rect) {
            paint_handle(
                ui,
                rect,
                axis,
                self.size,
                &response,
                Theme::of(ui).surface(),
                response.enabled(),
            );
        }
        response
    }
}

/// How a separator's moves change the size it resizes.
#[derive(Clone, Copy)]
pub(crate) struct Moves {
    /// 1 when the size grows as the separator goes right or down, else -1.
    pub sign: f32,
    pub units_per_pixel: f32,
    /// The length whose part one key press moves.
    pub extent: f32,
}

/// The size a drag, a key or assistive technology asks of the separator `response` this pass, from
/// the size `now` and within `reach` (RC-SPLIT-1.2, 1.3, RC-DOCK-PANEL-3).
pub(crate) fn resize(
    ui: &Ui,
    response: &Response,
    axis: usize,
    now: f32,
    reach: Adjustable,
    moves: Moves,
) -> Option<f32> {
    let (min, max) = (reach.min as f32, reach.max as f32);
    let start_id = response.id.with("start");
    if response.drag_started() {
        ui.data_mut(|data| data.insert_temp(start_id, now));
    }
    let mut next = None;
    if response.dragged() {
        let start: f32 = ui.data(|data| data.get_temp(start_id)).unwrap_or(now);
        next = crate::common::drag::travel(response)
            .map(|travel| start + moves.sign * travel[axis] * moves.units_per_pixel);
    }
    if response.has_focus() && response.sense.is_focusable() {
        next = match key_step(ui, response.id, axis, moves.extent, STEP, 0.01) {
            Some(KeyStep::By(step)) => Some(now + moves.sign * step),
            Some(KeyStep::ToMin) => Some(min),
            Some(KeyStep::ToMax) => Some(max),
            Some(KeyStep::Toggle) | None => next,
        };
    }
    if let Some(asked) = reach.asked(response, f64::from(now)) {
        next = Some(asked as f32);
    }
    next.map(|next| next.clamp(min, max))
}

/// Tells assistive technology the separator's name and value, and its bounds where it can move.
pub(crate) fn describe_separator(
    response: &Response,
    label: &str,
    value: f64,
    reach: Option<Adjustable>,
) {
    crate::common::access::widget_info(response, &|| {
        let mut info = WidgetInfo::labeled(Role::Splitter, response.enabled(), label);
        info.value = Some(value);
        info
    });
    if let Some(reach) = reach {
        reach.describe(response, value);
    }
}

/// How a split pane's size is counted (RC-SPLIT-2.2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub enum Unit {
    /// A percentage of the space the pixel panes leave.
    #[default]
    Percent,
    /// A fixed number of pixels.
    Pixel,
}

/// One pane of a [`SplitView`]: its id, unit, default size, bounds and whether it collapses.
#[must_use = "add it with `SplitView::pane`"]
#[derive(Clone, Debug)]
pub struct Pane {
    id: String,
    unit: Unit,
    default_size: Option<f32>,
    min: Option<f32>,
    max: Option<f32>,
    collapsible: bool,
    collapsed_size: f32,
}

impl Pane {
    /// A pane sized as a percentage of the space the pixel panes leave, 10 to 90 by default.
    pub fn percent(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            unit: Unit::Percent,
            default_size: None,
            min: None,
            max: None,
            collapsible: false,
            collapsed_size: 0.0,
        }
    }

    /// A pane with a fixed size in pixels, which keeps it as the split resizes.
    pub fn pixel(id: impl Into<String>) -> Self {
        Self {
            unit: Unit::Pixel,
            ..Self::percent(id)
        }
    }

    /// The pane's size at first, in its unit.
    pub fn default_size(mut self, size: f32) -> Self {
        self.default_size = Some(size).filter(is_size);
        self
    }

    /// The smallest size, in the pane's unit.
    pub fn min(mut self, min: f32) -> Self {
        self.min = Some(min).filter(is_size);
        self
    }

    /// The largest size, in the pane's unit.
    pub fn max(mut self, max: f32) -> Self {
        self.max = Some(max).filter(is_size);
        self
    }

    /// The pane collapses when dragged below half way to its minimum, or by Enter on a bar beside
    /// it (RC-SPLIT-2.4).
    pub fn collapsible(mut self, collapsible: bool) -> Self {
        self.collapsible = collapsible;
        self
    }

    /// The size a collapsed pane keeps, in its unit (0 by default; a rail keeps some).
    pub fn collapsed_size(mut self, size: f32) -> Self {
        self.collapsed_size = length_or(size, 0.0);
        self
    }

    /// The pane's id.
    pub fn id(&self) -> &str {
        &self.id
    }

    fn min_size(&self) -> f32 {
        self.min.unwrap_or(match self.unit {
            Unit::Percent => 10.0,
            Unit::Pixel => 0.0,
        })
    }

    /// Half way between the collapsed size and the minimum: a drag below it collapses the pane.
    fn collapse_threshold(&self) -> f32 {
        self.collapsed_size.midpoint(self.min_size())
    }

    fn max_size(&self) -> f32 {
        self.max.unwrap_or(match self.unit {
            Unit::Percent => 90.0,
            Unit::Pixel => f32::INFINITY,
        })
    }
}

/// The sizes a [`SplitView`] keeps, by pane id: what it restores and what a host may save.
#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub struct SplitState {
    /// The panes' ids, in order.
    pub ids: Vec<String>,
    /// Each pane's size, in its unit.
    pub sizes: Vec<f32>,
    /// Whether each pane is collapsed.
    pub collapsed: Vec<bool>,
    /// The size each collapsed pane reopens at.
    pub reopen: Vec<f32>,
}

impl SplitState {
    /// The size of the pane at `at`; 0 past the panes, which [`reconcile`] keeps in step.
    fn size(&self, at: usize) -> f32 {
        self.sizes.get(at).copied().unwrap_or_default()
    }

    fn is_closed(&self, at: usize) -> bool {
        self.collapsed.get(at).copied().unwrap_or(false)
    }

    fn reopen_at(&self, at: usize) -> f32 {
        self.reopen.get(at).copied().unwrap_or_default()
    }

    fn set_size(&mut self, at: usize, size: f32) {
        if let Some(kept) = self.sizes.get_mut(at) {
            *kept = size;
        }
    }

    fn set_closed(&mut self, at: usize, closed: bool) {
        if let Some(kept) = self.collapsed.get_mut(at) {
            *kept = closed;
        }
    }

    fn set_reopen(&mut self, at: usize, size: f32) {
        if let Some(kept) = self.reopen.get_mut(at) {
            *kept = size;
        }
    }

    /// The size of the pane `id`, in its unit.
    pub fn size_of(&self, id: &str) -> Option<f32> {
        let index = self.ids.iter().position(|pane| pane == id)?;
        self.sizes.get(index).copied()
    }

    /// Whether the pane `id` is collapsed.
    pub fn is_collapsed(&self, id: &str) -> bool {
        self.ids
            .iter()
            .position(|pane| pane == id)
            .and_then(|index| self.collapsed.get(index).copied())
            .unwrap_or(false)
    }
}

/// What a [`SplitView`] did this frame.
#[derive(Clone, Debug)]
pub struct SplitResponse {
    /// The sizes after this frame.
    pub state: SplitState,
    /// A drag moved or a key step changed a size this frame.
    pub changed: bool,
    /// A drag ended, or a key step, collapse or opening finished: the moment to save the sizes.
    pub changed_end: bool,
}

/// Panes side by side or stacked, with a window splitter between each pair that resizes them by
/// pointer and keyboard (RC-SPLIT-2).
#[must_use = "call `show` to lay the panes out"]
pub struct SplitView {
    id: Id,
    orientation: Orientation,
    panes: Vec<Pane>,
    handle_size: Size,
    persist: bool,
    given: Option<Vec<f32>>,
}

impl SplitView {
    /// A horizontal split; `id_salt` names its kept sizes and is unique in the whole
    /// application: two at once that share a salt share one state, and `push_id` does not separate
    /// them.
    pub fn new(id_salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        Self {
            id: Id::unique(("rusty-split-view", id_salt)),
            orientation: Orientation::Horizontal,
            panes: Vec::new(),
            handle_size: Size::Md,
            persist: false,
            given: None,
        }
    }

    /// Side by side (the default) or stacked.
    pub fn orientation(mut self, orientation: Orientation) -> Self {
        self.orientation = orientation;
        self
    }

    /// Adds a pane after the others.
    pub fn pane(mut self, pane: Pane) -> Self {
        self.panes.push(pane);
        self
    }

    /// The separators' size (`md` by default).
    pub fn handle_size(mut self, size: Size) -> Self {
        self.handle_size = size;
        self
    }

    /// Keeps the sizes across runs in egui's persisted memory (needs the `persistence` feature;
    /// without it the sizes last as long as the app).
    pub fn persist(mut self, persist: bool) -> Self {
        self.persist = persist;
        self
    }

    /// The panes' sizes, held by the caller, who takes them over once `changed_end` reports new
    /// ones; a drag goes on over them.
    pub(crate) fn sizes(mut self, sizes: Vec<f32>) -> Self {
        self.given = Some(sizes);
        self
    }

    /// The split's id, for [`Self::state`], [`Self::collapse`] and [`Self::expand`].
    pub fn id(&self) -> Id {
        self.id
    }

    /// The sizes the split `id` keeps, if it has been shown.
    pub fn state(ctx: &Context, id: Id) -> Option<SplitState> {
        memory::load_kept(ctx, id)
    }

    /// Collapses the collapsible pane `pane` of the split `id` the next time it shows.
    pub fn collapse(ctx: &Context, id: Id, pane: &str) {
        queue(ctx, id, pane, true);
    }

    /// Opens the collapsed pane `pane` of the split `id` the next time it shows.
    pub fn expand(ctx: &Context, id: Id, pane: &str) {
        queue(ctx, id, pane, false);
    }

    /// Lays out the split in the available space, calling `content` for each pane by id.
    pub fn show(self, ui: &mut Ui, mut content: impl FnMut(&mut Ui, &str)) -> SplitResponse {
        let theme = Theme::of(ui);
        let axis = self.orientation.axis();
        let outer = finite_area(ui);
        let (thickness, _, _) = handle_metrics(self.handle_size);
        let count = self.panes.len();
        let loaded = memory::load_kept::<SplitState>(ui.ctx(), self.id);
        let mut state = loaded.clone().unwrap_or_default();
        let mut changed = self.end_foreign_drag(ui.ctx(), &mut state);
        reconcile(&mut state, &self.panes);
        if let Some(given) = &self.given
            && given.len() == count
            && given.iter().all(is_size)
            && !self.is_dragged(ui.ctx())
        {
            state.sizes.clone_from(given);
        }
        let mut changed_end = false;
        let commands = ui
            .data_mut(|data| data.remove_temp::<Vec<(String, bool)>>(self.id.with("commands")))
            .unwrap_or_default();
        for (pane, collapse) in commands {
            if let Some(index) = self
                .panes
                .iter()
                .position(|p| p.id == pane && p.collapsible)
                && state
                    .collapsed
                    .get(index)
                    .is_some_and(|&now| now != collapse)
            {
                toggle_collapse(&mut state, &self.panes, index);
                changed = true;
                changed_end = true;
            }
        }
        sizes::fit(&mut state, &self.panes);
        // The split's own border, as `.ui-split-view[data-resizable]` draws it.
        let inner = outer.shrink(1.0);
        let length = inner.size()[axis];
        let handles = thickness * count.saturating_sub(1) as f32;
        // What is drawn and dragged; `state` keeps the sizes a larger split takes again.
        let shown = sizes::shown(&state, &self.panes, length - handles);
        let pixel_total: f32 = self
            .panes
            .iter()
            .zip(&shown.sizes)
            .filter(|(pane, _)| pane.unit == Unit::Pixel)
            .map(|(_, size)| size)
            .sum();
        let percent_space = (length - handles - pixel_total).max(0.0);
        let last_percent = self
            .panes
            .iter()
            .rposition(|pane| pane.unit == Unit::Percent);
        // Each pane's length along the axis: the last percent pane takes what the others leave.
        let mut lengths: Vec<f32> = self
            .panes
            .iter()
            .zip(&shown.sizes)
            .map(|(pane, &size)| match pane.unit {
                Unit::Pixel => size,
                Unit::Percent => size / 100.0 * percent_space,
            })
            .collect();
        if let Some(last) = last_percent {
            let others: f32 = lengths
                .iter()
                .enumerate()
                .filter(|&(i, _)| i != last)
                .map(|(_, length)| length)
                .sum();
            if let Some(last_length) = lengths.get_mut(last) {
                *last_length = (length - handles - others).max(0.0);
            }
        }
        let mut cursor = inner.min[axis];
        let mut handle_rects = Vec::new();
        for ((index, pane), &pane_length) in self.panes.iter().enumerate().zip(&lengths) {
            let rect = span_rect(inner, axis, cursor, pane_length);
            cursor += pane_length;
            let mut child = ui.new_child(
                UiBuilder::new()
                    .id_salt(("pane", &pane.id))
                    .max_rect(rect)
                    .layout(Layout::top_down(Align::Min)),
            );
            child.set_clip_rect(rect.intersect(ui.clip_rect()));
            let collapsed = state.collapsed.get(index).copied().unwrap_or(false);
            if !(collapsed && pane_length < 1.0) {
                content(&mut child, &pane.id);
            }
            if index + 1 < count {
                handle_rects.push(span_rect(inner, axis, cursor, thickness));
                cursor += thickness;
            }
        }
        for (index, rect) in handle_rects.into_iter().enumerate() {
            let id = self.id.with(("handle", index));
            let response =
                crate::common::drag::primary(ui.interact(rect, id, Sense::click_and_drag()));
            let edit = separator_edit(
                ui,
                self.id,
                &response,
                axis,
                index,
                &shown,
                &self.panes,
                percent_space,
                length,
            );
            if let Some(mut next) = edit {
                // Only what the edit changed is kept.
                for ((size, &was_shown), &kept) in
                    next.sizes.iter_mut().zip(&shown.sizes).zip(&state.sizes)
                {
                    if (*size - was_shown).abs() < f32::EPSILON {
                        *size = kept;
                    }
                }
                if next != state {
                    state = next;
                    changed = true;
                }
                if response.drag_stopped() || !response.dragged() {
                    changed_end |= response.enabled();
                }
            } else if response.drag_stopped() {
                changed_end |= response.enabled();
            }
            if response.drag_stopped() {
                ui.data_mut(|data| data.remove::<SplitDrag>(drag_id(self.id)));
            }
            let sized = sized_pane(&self.panes, index);
            let value = shown.sizes.get(sized).copied().unwrap_or_default();
            let room = value + percent_space;
            let id_at = |at: usize| self.panes.get(at).map_or("", |pane| pane.id.as_str());
            let label = format!("Resize {} and {}", id_at(index), id_at(index + 1));
            let reach = separator_reach(&shown, &self.panes, index, room, length);
            describe_separator(&response, &label, f64::from(value), Some(reach));
            paint_handle(
                ui,
                rect,
                axis,
                self.handle_size,
                &response,
                theme.surface(),
                response.enabled(),
            );
        }
        ui.painter().rect_stroke(
            outer,
            CornerRadius::ZERO,
            Stroke::new(1.0, theme.border()),
            egui::StrokeKind::Inside,
        );
        ui.allocate_rect(outer, Sense::hover());
        // The kept state is written only when it differs from what was read.
        if loaded.as_ref() != Some(&state) {
            memory::store_kept(ui.ctx(), self.id, state.clone(), self.persist);
        }
        SplitResponse {
            state,
            changed,
            changed_end,
        }
    }
}

impl SplitView {
    /// Ends the drag of a separator once the panes are no longer those it began over, back at the
    /// sizes before it: its start says nothing about the new panes (RC-SPLIT-2.6). Reports whether
    /// it did.
    fn end_foreign_drag(&self, ctx: &Context, state: &mut SplitState) -> bool {
        let id = drag_id(self.id);
        let Some(drag) = memory::load::<SplitDrag>(ctx, id) else {
            return false;
        };
        if holds_panes(&drag.start, &self.panes) {
            return false;
        }
        ctx.data_mut(|data| data.remove::<SplitDrag>(id));
        // One left by a split that went away while it was dragged changes nothing.
        let held = crate::common::drag::lasts(ctx, drag.handle);
        if held {
            *state = drag.start;
        }
        held
    }
}

impl SplitView {
    /// Whether one of the separators is dragged, up to the frame that lets go of it.
    fn is_dragged(&self, ctx: &Context) -> bool {
        memory::load::<SplitDrag>(ctx, drag_id(self.id))
            .is_some_and(|drag| crate::common::drag::lasts(ctx, drag.handle))
    }
}

/// Keeps a collapse (`true`) or an opening of `pane` for the next time the split `id` shows.
fn queue(ctx: &Context, id: Id, pane: &str, collapse: bool) {
    ctx.data_mut(|data| {
        data.get_temp_mut_or_default::<Vec<(String, bool)>>(id.with("commands"))
            .push((pane.to_owned(), collapse));
    });
}

/// The drag of one of a split's separators, kept while it lasts.
#[derive(Clone)]
struct SplitDrag {
    /// The separator dragged.
    handle: Id,
    /// The sizes when it began.
    start: SplitState,
}

fn drag_id(split: Id) -> Id {
    split.with("drag")
}

/// Whether `state` is about `panes`, in their order.
fn holds_panes(state: &SplitState, panes: &[Pane]) -> bool {
    state.ids.iter().eq(panes.iter().map(|pane| &pane.id))
}

fn span_rect(inner: Rect, axis: usize, start: f32, length: f32) -> Rect {
    if axis == 0 {
        Rect::from_min_size(pos2(start, inner.min.y), vec2(length, inner.height()))
    } else {
        Rect::from_min_size(pos2(inner.min.x, start), vec2(inner.width(), length))
    }
}

/// Whether a kept size can be one; a saved file may be damaged or from elsewhere.
#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "a filter over kept sizes"
)]
fn is_size(size: &f32) -> bool {
    size.is_finite() && *size >= 0.0
}

/// Brings the kept state in line with the panes shown: sizes follow panes by id, new panes take
/// their defaults, as do kept sizes that are none (RC-SPLIT-2.3, RC-SPLIT-2.8).
/// [`sizes::fit`] then brings the sizes within the panes' bounds.
fn reconcile(state: &mut SplitState, panes: &[Pane]) {
    let whole = [state.collapsed.len(), state.sizes.len(), state.reopen.len()]
        .iter()
        .all(|length| *length == panes.len())
        && state.sizes.iter().chain(&state.reopen).all(is_size);
    if whole && holds_panes(state, panes) {
        return;
    }
    let defaulted: f32 = panes
        .iter()
        .filter(|p| p.unit == Unit::Percent)
        .filter_map(|p| p.default_size)
        .sum();
    let undefaulted = panes
        .iter()
        .filter(|p| p.unit == Unit::Percent && p.default_size.is_none())
        .count();
    let share = if undefaulted == 0 {
        0.0
    } else {
        ((100.0 - defaulted) / undefaulted as f32).max(0.0)
    };
    let mut next = SplitState::default();
    for pane in panes {
        let kept = state.ids.iter().position(|id| *id == pane.id);
        let default = match pane.unit {
            Unit::Percent => pane.default_size.unwrap_or(share),
            Unit::Pixel => pane.default_size.unwrap_or(pane.min_size()),
        };
        next.ids.push(pane.id.clone());
        next.sizes.push(
            kept.and_then(|i| state.sizes.get(i).copied().filter(is_size))
                .unwrap_or(default),
        );
        next.collapsed.push(
            kept.and_then(|i| state.collapsed.get(i).copied())
                .unwrap_or(false),
        );
        next.reopen.push(
            kept.and_then(|i| state.reopen.get(i).copied().filter(is_size))
                .unwrap_or(default),
        );
    }
    *state = next;
}

/// The pane the separator `index` sizes: a pixel pane on either side, else the one before.
fn sized_pane(panes: &[Pane], index: usize) -> usize {
    let unit = |at: usize| panes.get(at).map(|pane| pane.unit);
    if unit(index) == Some(Unit::Percent) && unit(index + 1) == Some(Unit::Pixel) {
        index + 1
    } else {
        index
    }
}

/// The whole a pane's steps are a share of: 100 for a percent pane, the split's length for a pixel
/// pane.
fn step_extent(pane: &Pane, length: f32) -> f32 {
    if pane.unit == Unit::Pixel {
        length
    } else {
        100.0
    }
}

/// The range and the step of a separator's value, for assistive technology.
fn separator_reach(
    state: &SplitState,
    panes: &[Pane],
    index: usize,
    room: f32,
    length: f32,
) -> Adjustable {
    let (lo, hi) = separator_range(state, panes, index, room);
    Adjustable {
        min: f64::from(lo),
        max: f64::from(hi),
        step: f64::from(
            panes
                .get(sized_pane(panes, index))
                .map_or(100.0, |pane| step_extent(pane, length))
                * STEP,
        ),
    }
}

/// The state after a drag or key step on separator `index`, if it asked for a change.
#[expect(
    clippy::too_many_arguments,
    reason = "a drawing step of one pass, split out for length: its arguments are that pass's state, not an API"
)]
fn separator_edit(
    ui: &Ui,
    split: Id,
    response: &Response,
    axis: usize,
    index: usize,
    state: &SplitState,
    panes: &[Pane],
    percent_space: f32,
    length: f32,
) -> Option<SplitState> {
    if response.drag_started() {
        let drag = SplitDrag {
            handle: response.id,
            start: state.clone(),
        };
        memory::store(ui.ctx(), drag_id(split), drag);
    }
    let sized = sized_pane(panes, index);
    let sign = if sized == index { 1.0 } else { -1.0 };
    let units_per_pixel = if panes
        .get(sized)
        .is_some_and(|pane| pane.unit == Unit::Pixel)
    {
        1.0
    } else if percent_space > 0.0 {
        100.0 / percent_space
    } else {
        0.0
    };
    // What a pixel pane may take: its own size now and what the percent panes hold. The two change
    // together, so the sum holds still while the separator moves.
    let room = state.size(sized) + percent_space;
    if response.dragged() {
        // Without its start the drag was ended by a change of the panes.
        let start = memory::load::<SplitDrag>(ui.ctx(), drag_id(split))
            .filter(|drag| drag.handle == response.id)?
            .start;
        let travel = crate::common::drag::travel(response)?[axis];
        let raw = start.size(sized) + sign * travel * units_per_pixel;
        return Some(apply_size(&start, panes, index, sized, raw, room, true));
    }
    let reach = separator_reach(state, panes, index, room, length);
    if let Some(asked) = reach.asked(response, f64::from(state.size(sized))) {
        // An end of the range collapses the pane it shuts, as Home and End do.
        let ends = asked <= reach.min || asked >= reach.max;
        let asked = asked as f32;
        return Some(apply_size(state, panes, index, sized, asked, room, ends));
    }
    if !response.has_focus() {
        return None;
    }
    let extent = step_extent(panes.get(sized)?, length);
    let step = key_step(ui, response.id, axis, extent, STEP, 0.01)?;
    let (lo, hi) = separator_range(state, panes, index, room);
    let next = match step {
        KeyStep::By(step) => {
            let current = if state.is_closed(sized) {
                state.reopen_at(sized)
            } else {
                state.size(sized)
            };
            apply_size(
                state,
                panes,
                index,
                sized,
                current + sign * step,
                room,
                false,
            )
        }
        KeyStep::ToMin => apply_size(state, panes, index, sized, lo, room, true),
        KeyStep::ToMax => apply_size(state, panes, index, sized, hi, room, true),
        KeyStep::Toggle => {
            let target = [sized, index, index + 1]
                .into_iter()
                .find(|&i| panes.get(i).is_some_and(|pane| pane.collapsible))?;
            let mut next = state.clone();
            toggle_collapse(&mut next, panes, target);
            next
        }
    };
    Some(next)
}

/// The bounds of the sized pane: its own, and for a percent pair the other pane's as their
/// complement; conflicting bounds collapse to the upper one (RC-SPLIT-2.2). A pixel pane goes up
/// to `room` pixels at most.
fn bounds(state: &SplitState, panes: &[Pane], index: usize, sized: usize, room: f32) -> (f32, f32) {
    let Some(pane) = panes.get(sized) else {
        return (0.0, 0.0);
    };
    if pane.unit == Unit::Pixel {
        let hi = pane.max_size().min(room).max(pane.min_size());
        return (pane.min_size().min(hi), hi);
    }
    let other = index + 1;
    let Some(partner) = panes.get(other) else {
        return (pane.min_size(), pane.max_size());
    };
    let pair = state.size(index) + state.size(other);
    let lo = pane.min_size().max(pair - partner.max_size());
    let hi = pane.max_size().min(pair - partner.min_size());
    if lo > hi { (hi, hi) } else { (lo, hi) }
}

/// The range of a separator's value: the bounds of the pane it sizes, down to the collapsed size
/// of one that collapses and up to where the other pane of a percent pair collapses.
fn separator_range(state: &SplitState, panes: &[Pane], index: usize, room: f32) -> (f32, f32) {
    let sized = sized_pane(panes, index);
    let (mut lo, mut hi) = bounds(state, panes, index, sized, room);
    let Some(pane) = panes.get(sized) else {
        return (lo, hi);
    };
    if pane.collapsible {
        lo = lo.min(pane.collapsed_size);
    }
    if let Some(other) = panes.get(index + 1)
        && pane.unit == Unit::Percent
        && other.collapsible
    {
        let pair = state.size(index) + state.size(index + 1);
        hi = hi.max(pair - other.collapsed_size);
    }
    (lo, hi)
}

/// Sets the sized pane to `raw`, snapping a collapsible pane closed below half way to its
/// minimum and keeping the other pane of a percent pair in step.
fn apply_size(
    start: &SplitState,
    panes: &[Pane],
    index: usize,
    sized: usize,
    raw: f32,
    room: f32,
    snapping: bool,
) -> SplitState {
    let mut next = start.clone();
    let (lo, hi) = bounds(start, panes, index, sized, room);
    let Some(pane) = panes.get(sized) else {
        return next;
    };
    if pane.unit == Unit::Pixel {
        if snapping && pane.collapsible && raw < pane.collapse_threshold() {
            set_collapsed(&mut next, sized, pane.collapsed_size, start);
        } else {
            next.set_size(sized, raw.clamp(lo, hi));
            next.set_closed(sized, false);
        }
        return next;
    }
    let other = index + 1;
    let pair = start.size(index) + start.size(other);
    let Some(partner) = panes.get(other) else {
        return next;
    };
    let value = if snapping && pane.collapsible && raw < pane.collapse_threshold() {
        set_collapsed(&mut next, index, pane.collapsed_size, start);
        next.set_closed(other, false);
        pane.collapsed_size
    } else if snapping && partner.collapsible && pair - raw < partner.collapse_threshold() {
        set_collapsed(&mut next, other, partner.collapsed_size, start);
        next.set_closed(index, false);
        pair - partner.collapsed_size
    } else {
        next.set_closed(index, false);
        next.set_closed(other, false);
        raw.clamp(lo, hi)
    };
    next.set_size(index, value);
    next.set_size(other, pair - value);
    next
}

fn set_collapsed(next: &mut SplitState, index: usize, size: f32, start: &SplitState) {
    if !start.is_closed(index) {
        next.set_reopen(index, start.size(index));
    }
    next.set_closed(index, true);
    next.set_size(index, size);
}

/// Collapses an open pane or reopens a collapsed one at its size before, giving or taking the
/// difference from the next open percent pane, else the previous one (RC-SPLIT-2.4).
fn toggle_collapse(state: &mut SplitState, panes: &[Pane], index: usize) {
    let Some(pane) = panes.get(index) else {
        return;
    };
    let target = if state.is_closed(index) {
        state.reopen_at(index).max(pane.min_size())
    } else {
        state.set_reopen(index, state.size(index));
        pane.collapsed_size
    };
    let difference = target - state.size(index);
    state.set_size(index, target);
    state.set_closed(index, !state.is_closed(index));
    if pane.unit == Unit::Percent {
        let donor = (index + 1..panes.len()).chain((0..index).rev()).find(|&i| {
            panes.get(i).is_some_and(|pane| pane.unit == Unit::Percent) && !state.is_closed(i)
        });
        if let Some(donor) = donor {
            state.set_size(donor, (state.size(donor) - difference).max(0.0));
        }
    }
}

/// The two-track split's ratios when the sizes are fixed (RC-SPLIT-3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ratio {
    /// Two equal halves.
    #[default]
    Equal,
    /// A flexible main track and a 120 to 200 px sidebar (48 to 64 px stacked).
    MainSidebar,
    /// A flexible main track and a 96 px rail (48 px stacked).
    MainRail,
}

impl Ratio {
    /// Every ratio.
    pub const ALL: [Self; 3] = [Self::Equal, Self::MainSidebar, Self::MainRail];

    /// The ratio's name, as labs print it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Equal => "equal",
            Self::MainSidebar => "main-sidebar",
            Self::MainRail => "main-rail",
        }
    }

    /// The second track's length in a split `length` long, before gaps.
    fn second(self, length: f32, axis: usize) -> f32 {
        match (self, axis) {
            (Self::Equal, _) => length / 2.0,
            // `minmax(120px, 200px)`: the grid gives the track its maximum when it fits.
            (Self::MainSidebar, 0) => (length / 2.0).clamp(120.0, 200.0),
            (Self::MainSidebar, _) => (length / 2.0).clamp(48.0, 64.0),
            (Self::MainRail, 0) => 96.0,
            (Self::MainRail, _) => 48.0,
        }
    }
}

/// Two tracks at a fixed ratio, each with its own border and clipping, without separators
/// (RC-SPLIT-3).
pub fn fixed_split(
    ui: &mut Ui,
    orientation: Orientation,
    ratio: Ratio,
    gap: f32,
    mut content: impl FnMut(&mut Ui, usize),
) {
    let theme = Theme::of(ui);
    let axis = orientation.axis();
    let gap = length_or(gap, 0.0);
    let outer = finite_area(ui);
    let length = outer.size()[axis] - gap;
    let second = ratio.second(length, axis).min(length);
    let first = length - second;
    let mut start = outer.min[axis];
    for (index, track) in [first, second].into_iter().enumerate() {
        let rect = span_rect(outer, axis, start, track);
        start += track + gap;
        let mut child = ui.new_child(
            UiBuilder::new()
                .id_salt(("track", index))
                .max_rect(rect.shrink(1.0))
                .layout(Layout::top_down(Align::Min)),
        );
        child.set_clip_rect(rect.intersect(ui.clip_rect()));
        content(&mut child, index);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::ZERO,
            Stroke::new(1.0, theme.border()),
            egui::StrokeKind::Inside,
        );
    }
    ui.allocate_rect(outer, Sense::hover());
}
