//! Zoom control: zoom out, a slider over the zoom levels, zoom in and the percentage, with
//! optional presets and a reset (`specs/ZOOM-CONTROL.md`).

use egui::{
    CursorIcon, Event, Id, InputState, Key, Modifiers, MouseWheelUnit, Rect, Response, Role, Sense,
    Stroke, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::common::memory;
use crate::common::sort::OrderOnce as _;
use crate::{
    Button, DropdownMenu, Glyph, MenuItem, Variant,
    common::{focus_visible, paint_focus_halo, setters},
};

/// The zoom levels, in percent, a control steps through when the caller gives none.
pub const DEFAULT_ZOOM_LEVELS: [f64; 9] =
    [25.0, 50.0, 75.0, 100.0, 125.0, 150.0, 200.0, 300.0, 400.0];

const TOLERANCE: f64 = 1e-9;
/// The wheel travel of one step, in points: one mouse wheel notch or less (`pixelsPerStep`).
const NOTCH: f32 = 50.0;
/// The wheel travel a pinch by e counts as, as egui turns the wheel with Ctrl into a zoom
/// (`scroll_zoom_speed`, 1/200).
const PINCH: f32 = 200.0;

/// Finite levels in ascending order without duplicates (RC-ZOOM-CONTROL-1.2).
fn sorted_levels(levels: &[f64]) -> Vec<f64> {
    let mut sorted: Vec<f64> = levels.iter().copied().filter(|l| l.is_finite()).collect();
    sorted.order_by(f64::total_cmp);
    sorted.dedup();
    sorted
}

/// The level above (`up`) or below `value`, or none past the last or first level: a value
/// between levels steps to the neighbouring level on that side (RC-ZOOM-CONTROL-1.3).
pub fn find_next_zoom_level(levels: &[f64], value: f64, up: bool) -> Option<f64> {
    let finite = levels.iter().copied().filter(|level| level.is_finite());
    let exact = finite
        .clone()
        .any(|level| level.to_bits() == value.to_bits());
    let room = if exact { 0.0 } else { TOLERANCE };
    if up {
        finite
            .filter(|level| *level > value + room)
            .reduce(f64::min)
    } else {
        finite
            .filter(|level| *level < value - room)
            .reduce(f64::max)
    }
}

/// The zoom key pressed with `modifiers`, taken from `input`: `+` or `=` zooms in (`true`), `-`
/// out. Shift may be held too, as some keyboards need it for `+`.
pub(crate) fn zoom_key(input: &mut InputState, modifiers: Modifiers) -> Option<bool> {
    let mut pressed = |key| input.consume_key(modifiers, key);
    if pressed(Key::Plus) || pressed(Key::Equals) {
        Some(true)
    } else {
        pressed(Key::Minus).then_some(false)
    }
}

/// The slider's stops: the levels, with a value between or past them as a stop of its own, and
/// the value's stop (RC-ZOOM-CONTROL-1.4).
fn slider_stops(levels: &[f64], value: f64) -> (Vec<f64>, usize) {
    if let Some(index) = levels
        .iter()
        .position(|&level| level.to_bits() == value.to_bits() || (level - value).abs() < TOLERANCE)
    {
        return (levels.to_vec(), index);
    }
    let index = levels
        .iter()
        .position(|&level| level > value)
        .unwrap_or(levels.len());
    let mut stops = levels.to_vec();
    stops.insert(index, value);
    (stops, index)
}

/// A percentage as the control shows it, without rounding: `137.5%`, `1,600%`.
pub fn format_zoom(value: f64) -> String {
    format!("{}%", crate::format::group_whole(&value.to_string()))
}

/// A preset of the preset menu (RC-ZOOM-CONTROL-1.10).
#[derive(Clone, Debug, PartialEq)]
pub enum ZoomPreset {
    /// A percentage, shown like the value, that requests that zoom.
    Percent(f64),
    /// A named preset, such as fit to width, that the caller resolves by `id`.
    Named {
        /// What choosing it reports.
        id: String,
        /// What it reads.
        label: String,
    },
}

impl ZoomPreset {
    /// A named preset.
    pub fn named(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self::Named {
            id: id.into(),
            label: label.into(),
        }
    }
}

/// What a zoom control did this frame.
#[derive(Debug)]
pub struct ZoomResponse {
    /// The group.
    pub response: Response,
    /// The zoom requested this frame, already applied to the value.
    pub requested: Option<f64>,
    /// The id of the named preset chosen this frame, for the caller to resolve.
    pub preset: Option<String>,
}

/// A zoom percentage with the controls that request other levels: zoom out, a slider over the
/// levels, zoom in and the value, then optional presets and a reset (RC-ZOOM-CONTROL-1).
///
/// The value may lie between levels, such as a fit-to-width zoom; every request is applied to
/// the bound value and reported in [`ZoomResponse::requested`].
#[must_use = "show it with `.show(ui)`"]
pub struct ZoomControl<'a> {
    value: &'a mut f64,
    levels: Vec<f64>,
    size: Size,
    reset: Option<f64>,
    presets: Vec<ZoomPreset>,
    enabled: bool,
    wheel: bool,
    slider: bool,
    label: String,
}

impl<'a> ZoomControl<'a> {
    /// A control over `value`, in percent (`100.0` is 100%), stepping the default levels.
    pub fn new(value: &'a mut f64) -> Self {
        Self {
            value,
            levels: DEFAULT_ZOOM_LEVELS.to_vec(),
            size: Size::Sm,
            reset: None,
            presets: Vec::new(),
            enabled: true,
            wheel: true,
            slider: true,
            label: "Zoom".to_owned(),
        }
    }

    setters! {
        /// The zoom levels in percent; sorted, deduplicated and finite ones only.
        levels(levels: impl Into<Vec<f64>>) = levels.into();
        /// Sizes the buttons and the slider; small by default (RC-ZOOM-CONTROL-1.9).
        size(size: Size) = size;
        /// A reset button after the value that requests `value` (RC-ZOOM-CONTROL-1.6).
        reset(value: f64) = Some(value);
        /// A preset menu after the value (RC-ZOOM-CONTROL-1.10).
        presets(presets: Vec<ZoomPreset>) = presets;
        /// Disables every part (RC-ZOOM-CONTROL-1.7).
        enabled(enabled: bool) = enabled;
        /// Whether the wheel over the control steps the zoom; on by default (RC-ZOOM-CONTROL-1.11).
        zooms_on_wheel(wheel: bool) => wheel = wheel;
        /// Whether the slider shows between the buttons; on by default. Without it the control is
        /// for a narrow toolbar (RC-ZOOM-CONTROL-1.13).
        slider(slider: bool) = slider;
        /// Names the group; "Zoom" by default.
        label(label: impl Into<String>) = label.into();
    }

    /// Draws the control.
    pub fn show(self, ui: &mut Ui) -> ZoomResponse {
        crate::common::upright(ui, |ui| self.show_upright(ui))
    }

    /// [`Self::show`] in a layout that runs down from the top left.
    fn show_upright(self, ui: &mut Ui) -> ZoomResponse {
        let theme = Theme::of(ui);
        let enabled = self.enabled && ui.is_enabled();
        let levels = sorted_levels(&self.levels);
        let value = *self.value;
        // By its place, as two controls in one place may share their label.
        let id = ui.next_auto_id().with("zoom-control");
        let mut requested = None;
        let mut preset = None;
        let previous = find_next_zoom_level(&levels, value, false);
        let next = find_next_zoom_level(&levels, value, true);
        let height = self.size.control_height(theme.tokens);
        let inner = crate::common::line_row(ui, height, |ui| {
            // .ui-zoom-control { gap: 4px }
            ui.spacing_mut().item_spacing.x = 4.0;
            let step = |glyph: Glyph, name: &str, target: Option<f64>| {
                Button::icon(glyph, name)
                    .variant(Variant::Ghost)
                    .size(self.size)
                    .enabled(enabled && target.is_some())
                    .focusable_when_disabled(enabled)
            };
            if ui.add(step(Glyph::Minus, "Zoom out", previous)).clicked() {
                requested = previous;
            }
            if self.slider
                && let Some(level) =
                    self.show_slider(ui, id.with("slider"), &levels, value, enabled)
            {
                requested = Some(level);
            }
            if ui.add(step(Glyph::Plus, "Zoom in", next)).clicked() {
                requested = next;
            }
            self.value_label(ui, value, enabled, &theme);
            if !self.presets.is_empty() {
                let trigger = Button::icon(Glyph::ChevronDown, "Zoom presets")
                    .variant(Variant::Ghost)
                    .size(self.size)
                    .enabled(enabled);
                let menu_size = if self.size == Size::Xs {
                    Size::Sm
                } else {
                    self.size
                };
                let (_, chosen) =
                    DropdownMenu::from_button(trigger)
                        .size(menu_size)
                        .show(ui, |menu| {
                            let mut chosen = None;
                            for entry in &self.presets {
                                match entry {
                                    ZoomPreset::Percent(percent) => {
                                        if menu.add(MenuItem::new(format_zoom(*percent))).clicked()
                                        {
                                            chosen = Some(Err(*percent));
                                        }
                                    }
                                    ZoomPreset::Named { id, label } => {
                                        if menu.add(MenuItem::new(label.as_str())).clicked() {
                                            chosen = Some(Ok(id.clone()));
                                        }
                                    }
                                }
                            }
                            chosen
                        });
                match chosen.flatten() {
                    Some(Ok(id)) => preset = Some(id),
                    Some(Err(percent)) => requested = Some(percent),
                    None => {}
                }
            }
            if let Some(reset) = self.reset {
                let at_reset = (value - reset).abs() < TOLERANCE;
                let button = Button::icon(Glyph::ArrowPath, "Reset zoom")
                    .variant(Variant::Ghost)
                    .size(self.size)
                    .enabled(enabled && !at_reset)
                    .focusable_when_disabled(enabled);
                if ui.add(button).clicked() {
                    requested = Some(reset);
                }
            }
        });
        let response = inner.response;
        let name = self.label.clone();
        crate::common::access::widget_info(&response, &|| {
            WidgetInfo::labeled(Role::Group, enabled, &name)
        });
        if enabled && self.wheel && requested.is_none() {
            requested = wheel_step(ui, id, &response, &levels, value, false);
        }
        if let Some(level) = requested {
            *self.value = level;
        }
        ZoomResponse {
            response: crate::common::marked(response, requested.is_some()),
            requested,
            preset,
        }
    }

    /// The slider's width, track and thumb: --ref-zoom-control-slider-width, -track and -thumb by
    /// size.
    fn slider_sizes(size: Size) -> (f32, f32, f32) {
        match size {
            Size::Xs => (72.0, 2.0, 10.0),
            Size::Sm => (96.0, 4.0, 14.0),
            Size::Md => (112.0, 4.0, 16.0),
            Size::Lg => (136.0, 6.0, 20.0),
        }
    }

    /// How much wider the control is with its slider: its margins and its gap included.
    #[cfg(feature = "pdf")]
    pub(crate) fn slider_room(size: Size) -> f32 {
        let (width, ..) = Self::slider_sizes(size);
        width + 4.0 * 3.0
    }

    /// The slider over the stops; returns the level it requests this frame.
    fn show_slider(
        &self,
        ui: &mut Ui,
        id: Id,
        levels: &[f64],
        value: f64,
        enabled: bool,
    ) -> Option<f64> {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let (width, track, thumb) = Self::slider_sizes(self.size);
        let height = self.size.control_height(tokens);
        // .ui-zoom-control__slider { margin: 0 4px }
        ui.add_space(4.0);
        let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        let sense = if enabled {
            Sense::click_and_drag()
        } else {
            Sense::hover()
        };
        let response = crate::common::drag::primary(ui.interact(rect, id, sense));
        ui.add_space(4.0);
        let (stops, index) = slider_stops(levels, value);
        let last = stops.len().saturating_sub(1);
        let x_of = |stop: usize| {
            let t = if last == 0 {
                0.0
            } else {
                stop as f32 / last as f32
            };
            rect.min.x + thumb / 2.0 + t * (width - thumb)
        };
        let reach = crate::common::access::Adjustable {
            min: 0.0,
            max: last as f64,
            step: 1.0,
        };
        // The stops are few: an index fits in f64 and back.
        let mut target = reach
            .asked(&response, index as f64)
            .map(|stop| stop.round() as usize);
        if response.has_focus() {
            crate::fit::hold_arrows(ui, &response);
            // Taken, so what surrounds the control does not act on them too (the media viewer
            // moves to another image on the same arrows).
            ui.input_mut(|input| {
                let mut pressed = |key| input.consume_key(Modifiers::NONE, key);
                if pressed(Key::ArrowRight) || pressed(Key::ArrowUp) {
                    target = Some((index + 1).min(last));
                } else if pressed(Key::ArrowLeft) || pressed(Key::ArrowDown) {
                    target = Some(index.saturating_sub(1));
                } else if pressed(Key::Home) {
                    target = Some(0);
                } else if pressed(Key::End) {
                    target = Some(last);
                }
            });
        }
        if (response.dragged() || response.clicked())
            && let Some(pointer) = response.interact_pointer_pos()
        {
            let t = ((pointer.x - rect.min.x - thumb / 2.0) / (width - thumb)).clamp(0.0, 1.0);
            target = Some((t * last as f32).round() as usize);
        }
        let shown = format_zoom(value);
        crate::common::access::widget_info(&response, &|| {
            let mut info = WidgetInfo::slider(enabled, index as f64, "Zoom level");
            info.current_text_value = Some(shown.clone());
            info
        });
        reach.describe(&response, index as f64);
        if ui.is_rect_visible(rect) {
            let painter = ui.painter();
            let track_rect = Rect::from_center_size(rect.center(), vec2(width, track));
            painter.rect_filled(
                track_rect,
                rusty_theme::radius(tokens.radius_full.min(127.0)),
                theme.faded(theme.border_strong(), enabled),
            );
            let center = pos2(x_of(index), rect.center().y);
            let ring = if enabled {
                theme.accent()
            } else {
                theme.border_strong()
            };
            crate::common::paint_ring(
                painter,
                center,
                thumb / 2.0,
                theme.raised(),
                Stroke::new(2.0, ring),
            );
            if focus_visible(&response) {
                paint_focus_halo(painter, rect, rusty_theme::radius(tokens.radius_xs), &theme);
            }
        }
        if enabled {
            response.on_hover_cursor(CursorIcon::PointingHand);
        }
        target
            .filter(|&stop| stop != index)
            .and_then(|stop| stops.get(stop).copied())
    }

    fn value_label(&self, ui: &mut Ui, value: f64, enabled: bool, theme: &Theme) {
        let tokens = theme.tokens;
        let font_size = match self.size {
            Size::Xs => tokens.font_size_xs,
            Size::Lg => tokens.font_size,
            Size::Sm | Size::Md => tokens.font_size_sm,
        };
        let font = theme.font(font_size, Weight::Regular);
        // .ui-zoom-control__value { min-width: 6ch; text-align: end }
        let min = crate::common::galley(ui, "000000", font.clone()).size().x;
        let text = crate::common::galley(ui, format_zoom(value), font);
        let (rect, response) =
            ui.allocate_exact_size(vec2(text.size().x.max(min), text.size().y), Sense::hover());
        let shown = text.text().to_owned();
        crate::common::access::widget_info(&response, &|| {
            WidgetInfo::labeled(Role::Label, enabled, &shown)
        });
        let color = if enabled { theme.text() } else { theme.muted() };
        ui.painter()
            .galley(pos2(rect.max.x - text.size().x, rect.min.y), text, color);
    }
}

/// The wheel or pinch travel not yet spent on a step, in points; positive zooms in.
#[derive(Clone, Copy, Debug, Default)]
struct Travel(f32);

impl Travel {
    /// Adds `points` and returns the step they complete: 1 in, -1 out. One event steps once at
    /// most, and a change of direction starts afresh (`createWheelStepCounter`).
    fn add(&mut self, points: f32) -> i32 {
        if points == 0.0 || !points.is_finite() {
            return 0;
        }
        if self.0 * points < 0.0 {
            self.0 = 0.0;
        }
        self.0 += points;
        if self.0.abs() < NOTCH {
            return 0;
        }
        self.0 = 0.0;
        if points > 0.0 { 1 } else { -1 }
    }
}

/// Steps the zoom once per wheel notch over the control, adding small trackpad deltas up to a
/// notch, and keeps the page still while it does (RC-ZOOM-CONTROL-1.11). With `gestures`, for a
/// viewport that zooms, a pinch and the wheel with Ctrl or Cmd step it too; a control leaves them
/// to the system.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "egui's input events: this reads only the ones it names, and egui adds more"
)]
pub(crate) fn wheel_step(
    ui: &Ui,
    id: Id,
    response: &Response,
    levels: &[f64],
    value: f64,
    gestures: bool,
) -> Option<f64> {
    if !response.contains_pointer() {
        return None;
    }
    let acc_id = id.with("wheel");
    let mut travel: Travel = memory::load(ui.ctx(), acc_id).unwrap_or_default();
    let mut steps: i32 = 0;
    let mut used = false;
    ui.input(|input| {
        for event in &input.events {
            match event {
                Event::MouseWheel {
                    unit,
                    delta,
                    modifiers,
                    ..
                } => {
                    let gesture = modifiers.ctrl || modifiers.command;
                    // Shift turns a mouse wheel sideways on some platforms: it still steps.
                    let delta = if modifiers.shift && delta.y == 0.0 {
                        vec2(0.0, delta.x)
                    } else {
                        *delta
                    };
                    // A mostly sideways wheel stays with the page.
                    let sideways = !gesture && delta.x.abs() > delta.y.abs();
                    if (gesture && !gestures) || sideways {
                        continue;
                    }
                    used = true;
                    steps += match unit {
                        MouseWheelUnit::Point => travel.add(delta.y),
                        // Each event of a wheel that counts in lines is a notch.
                        MouseWheelUnit::Line | MouseWheelUnit::Page => {
                            travel = Travel::default();
                            travel.add(delta.y.signum() * NOTCH * f32::from(delta.y != 0.0))
                        }
                    };
                }
                Event::Zoom(factor) if gestures => steps += travel.add(factor.ln() * PINCH),
                _ => {}
            }
        }
        if gestures && let Some(touch) = input.multi_touch() {
            steps += travel.add(touch.zoom_delta.ln() * PINCH);
        }
    });
    memory::store(ui.ctx(), acc_id, travel);
    if used {
        ui.ctx()
            .input_mut(|input| input.smooth_scroll_delta = Vec2::ZERO);
    }
    let mut level = value;
    let mut moved = false;
    for _ in 0..steps.unsigned_abs() {
        match find_next_zoom_level(levels, level, steps > 0) {
            Some(next) => {
                level = next;
                moved = true;
            }
            None => break,
        }
    }
    moved.then_some(level)
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-ZOOM-CONTROL-1.3: steps reach the neighbouring level, from between levels too.
    #[test]
    fn steps_to_neighbouring_levels() {
        let levels = DEFAULT_ZOOM_LEVELS;
        assert_eq!(find_next_zoom_level(&levels, 100.0, true), Some(125.0));
        assert_eq!(find_next_zoom_level(&levels, 137.5, false), Some(125.0));
        assert_eq!(find_next_zoom_level(&levels, 137.5, true), Some(150.0));
        assert_eq!(find_next_zoom_level(&levels, 400.0, true), None);
        assert_eq!(find_next_zoom_level(&levels, 25.0, false), None);
        // Levels in any order, repeated or no numbers, step as the sorted ones do.
        let mixed = [200.0, f64::NAN, 50.0, 100.0, f64::INFINITY, 100.0];
        for (value, down, up) in [
            (100.0, Some(50.0), Some(200.0)),
            (100.0 + TOLERANCE / 2.0, Some(50.0), Some(200.0)),
            (120.0, Some(100.0), Some(200.0)),
            (200.0, Some(100.0), None),
            (f64::NAN, None, None),
        ] {
            assert_eq!(find_next_zoom_level(&mixed, value, false), down, "{value}");
            assert_eq!(find_next_zoom_level(&mixed, value, true), up, "{value}");
        }
    }

    // RC-ZOOM-CONTROL-1.4: a value between levels is a stop of its own.
    #[test]
    fn value_between_levels_is_a_stop() {
        let (stops, index) = slider_stops(&[50.0, 100.0, 200.0], 137.5);
        assert_eq!(stops, vec![50.0, 100.0, 137.5, 200.0]);
        assert_eq!(index, 2);
    }

    // RC-ZOOM-CONTROL-1.5: the percentage is not rounded and is grouped.
    #[test]
    fn formats_without_rounding() {
        assert_eq!(format_zoom(137.5), "137.5%");
        assert_eq!(format_zoom(100.0), "100%");
        assert_eq!(format_zoom(1600.0), "1,600%");
    }
}
