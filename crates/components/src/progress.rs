//! Spinner, progress bar and seek bar (`specs/PROGRESS.md`).

mod seek;

use std::{f32::consts::TAU, ops::RangeInclusive, sync::Arc};

use egui::{
    Color32, Galley, Pos2, Rect, Response, Role, Sense, Shape, Stroke, Ui, Vec2, Widget,
    WidgetInfo, pos2, vec2,
};
use rusty_theme::{Size, Theme};

use crate::{Tone, common::setters, motion::cubic_bezier};

/// The library spinner: an arc that grows to most of the ring and shrinks back while it makes
/// two eased turns, starting and ending at the top (RC-PROGRESS-1.1). Under reduced motion it
/// holds a quarter arc from the top.
#[must_use = "add it with `ui.add(spinner)`"]
#[derive(Clone, Copy, Debug, Default)]
pub struct Spinner {
    size: Option<f32>,
    color: Option<Color32>,
    still: bool,
}

impl Spinner {
    /// A spinner of `--ref-spinner-size`, in the text color.
    pub fn new() -> Self {
        Self::default()
    }

    setters! {
        /// Its width and height.
        size(size: f32) = crate::layout::bound(size).filter(|size| size.is_finite());
        /// Its color.
        color(color: Color32) = Some(color);
        /// Holds the arc still: the reduced-motion drawing.
        still(still: bool) = still;
    }

    /// Paints the spinner into `rect` and asks for the next frame while it turns; out of view it
    /// does neither (RC-MOTION-1.2).
    pub fn paint(self, ui: &Ui, rect: Rect) {
        if !ui.is_rect_visible(rect) {
            return;
        }
        let theme = Theme::of(ui);
        let color = self.color.unwrap_or_else(|| theme.text());
        let side = rect.width().min(rect.height());
        // The ring of ui-components' spinner: r 13 with a 4 wide stroke in a 32 box.
        let radius = side * 13.0 / 32.0;
        let width = side * 4.0 / 32.0;
        // Reduced motion rests the spinner as its still ring (RC-MOTION-1.3).
        let (start, sweep) = if self.still || crate::motion::reduced(ui.ctx()) {
            (0.0, 0.25)
        } else {
            let t = crate::motion::phase(ui.ctx(), theme.tokens.duration_spin);
            ui.ctx().request_repaint();
            // ref-spinner-turn: two turns on --ref-ease-spin.
            let turn = 2.0 * cubic_bezier(0.4, 0.2, 0.6, 0.8, t);
            // ref-spinner-arc: the dash grows 0 to 70% and back while its start runs 0 to 100%.
            let (length, offset) = if t < 0.5 {
                (0.7 * t / 0.5, 0.15 * t / 0.5)
            } else {
                let s = (t - 0.5) / 0.5;
                (0.7 * (1.0 - s), 0.15 + 0.85 * s)
            };
            (turn + offset, length)
        };
        if sweep <= 0.001 {
            return;
        }
        let center = rect.center();
        let steps = ((sweep * 64.0).ceil() as usize).max(2);
        let points: Vec<Pos2> = (0..=steps)
            .map(|step| {
                // From the top, clockwise.
                let angle = (start + sweep * step as f32 / steps as f32) * TAU - TAU / 4.0;
                center + vec2(angle.cos(), angle.sin()) * radius
            })
            .collect();
        ui.painter()
            .add(Shape::line(points, Stroke::new(width, color)));
    }
}

impl Widget for Spinner {
    fn ui(self, ui: &mut Ui) -> Response {
        let size = self
            .size
            .unwrap_or_else(|| Theme::of(ui).tokens.spinner_size);
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
        crate::common::access::widget_info(&response, &|| {
            WidgetInfo::labeled(Role::ProgressIndicator, true, "Loading")
        });
        self.paint(ui, rect);
        response
    }
}

/// A progress bar: a rounded track filled to the value, or sliding while the amount is unknown,
/// with an optional label and percentage above it (RC-PROGRESS-2).
///
/// [`seek`](Self::seek) and [`steps`](Self::steps) make a bar the reader moves, as the timeline of a
/// player: a slider (RC-PROGRESS-3).
///
/// ```no_run
/// # fn show(ui: &mut egui::Ui, frame: &mut usize, frames: usize) {
/// use rusty_components::{ProgressBar, Size, TooltipExt as _};
///
/// let bar = ProgressBar::steps(frame, frames)
///     .label("Frame")
///     .show_label(false)
///     .size(Size::Sm)
///     .width(156.0);
/// if ui.add(bar).tooltip("Drag or use the arrow keys").changed() {
///     // The reader chose another frame.
/// }
/// # }
/// ```
#[must_use = "add it with `ui.add(progress_bar)`"]
pub struct ProgressBar<'a> {
    value: Option<f32>,
    label: Option<String>,
    show_value: bool,
    size: Size,
    tone: Tone,
    width: Option<f32>,
    show_label: bool,
    seek: Option<seek::Seek<'a>>,
}

impl<'a> ProgressBar<'a> {
    /// A bar filled to `value`, from 0 to 1; one that is no finite number, such as 0/0 with
    /// nothing to do, is 0.
    pub fn new(value: f32) -> Self {
        let value = if value.is_finite() { value } else { 0.0 };
        Self {
            value: Some(value.clamp(0.0, 1.0)),
            label: None,
            show_value: true,
            size: Size::Md,
            tone: Tone::Neutral,
            width: None,
            show_label: true,
            seek: None,
        }
    }

    /// A bar whose amount is not known: a fill that slides along the track.
    pub fn indeterminate() -> Self {
        Self {
            value: None,
            ..Self::new(0.0)
        }
    }

    /// A bar the reader moves along a continuous `range`, such as the seconds of a recording: by a
    /// click, a drag or the keys (RC-PROGRESS-3.1). It writes `position` only when the reader moves
    /// it, and the response then says `changed()`.
    pub fn seek(position: &'a mut f64, range: RangeInclusive<f64>) -> Self {
        Self::seekable(seek::Seek::range(position, range))
    }

    /// A bar the reader moves among `count` steps, such as the frames of an animation: `step` runs
    /// from 0 to `count - 1` (RC-PROGRESS-3.1).
    pub fn steps(step: &'a mut usize, count: usize) -> Self {
        Self::seekable(seek::Seek::steps(step, count))
    }

    fn seekable(seek: seek::Seek<'a>) -> Self {
        Self {
            show_value: false,
            seek: Some(seek),
            ..Self::new(0.0)
        }
    }

    setters! {
        /// A label above the bar, which also names it to assistive technology.
        label(label: impl Into<String>) = Some(label.into());
        /// Whether the percentage shows above the end of the bar; on by default, as `showValueLabel`
        /// is for a linear bar in ui-components. An indeterminate bar never shows it.
        show_value(show: bool) = show;
        /// The track's thickness: 4, 6 or 8 pixels at small, medium and large.
        size(size: Size) = size;
        /// The fill's tone; neutral fills with the accent, and success once complete.
        tone(tone: Tone) = tone;
        /// The bar's width; the available width by default.
        width(width: f32) = crate::layout::bound(width);
        /// Whether the label shows above the bar; on by default. A hidden one still names the bar.
        show_label(show: bool) = show;
    }

    /// How far an arrow key moves a [`seek`](Self::seek) bar, a hundredth of its range by default;
    /// Page Up and Page Down move ten times as far. Other bars take no notice.
    pub fn key_step(mut self, step: f64) -> Self {
        if let Some(seek) = &mut self.seek {
            seek.key_step(step);
        }
        self
    }

    /// Writes a position for assistive technology, and above the bar with
    /// [`show_value`](Self::show_value): `0:42`, say. Without it a [`seek`](Self::seek) bar reads its
    /// percentage and a [`steps`](Self::steps) bar, which gives `write` the step from 0, `3 of 10`.
    /// Other bars take no notice.
    pub fn format_position(mut self, write: impl Fn(f64) -> String + 'a) -> Self {
        if let Some(seek) = &mut self.seek {
            seek.format(Box::new(write));
        }
        self
    }

    /// The line above a bar `width` wide: the label, and `value` at the end.
    fn head(&self, ui: &Ui, width: f32, value: Option<&str>) -> Head {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let value = value.filter(|_| self.show_value).map(|value| {
            let font = theme.font(tokens.font_size_sm, rusty_theme::Weight::Regular);
            crate::common::galley(ui, value, font)
        });
        // `grid-template-columns: minmax(0, 1fr) auto; column-gap: 8px`: the label wraps in what
        // the percentage leaves.
        let label_width = value
            .as_ref()
            .map_or(width, |value| (width - value.size().x - 8.0).max(0.0));
        let label = self.label.as_ref().filter(|_| self.show_label);
        let label = label.map(|text| {
            let font = theme.font(tokens.font_size_md, rusty_theme::Weight::Regular);
            egui::WidgetText::from(text.as_str()).into_galley(
                ui,
                Some(egui::TextWrapMode::Wrap),
                label_width,
                font,
            )
        });
        Head { label, value }
    }

    /// The thickness of the track.
    fn track(&self) -> f32 {
        match self.size {
            Size::Xs | Size::Sm => 4.0,
            Size::Md => 6.0,
            Size::Lg => 8.0,
        }
    }
}

/// The label and the value above a bar.
struct Head {
    label: Option<Arc<Galley>>,
    value: Option<Arc<Galley>>,
}

impl Head {
    /// Its height, with the gap to the bar.
    fn height(&self) -> f32 {
        let line = [&self.label, &self.value]
            .into_iter()
            .flatten()
            .map(|galley| galley.size().y)
            .fold(0.0_f32, f32::max);
        if line > 0.0 { line + 4.0 } else { 0.0 }
    }

    fn paint(self, ui: &Ui, rect: Rect) {
        let theme = Theme::of(ui);
        let painter = ui.painter();
        if let Some(galley) = self.label {
            painter.galley(rect.min, galley, theme.text());
        }
        if let Some(galley) = self.value {
            painter.galley(
                pos2(rect.max.x - galley.size().x, rect.min.y),
                galley,
                theme.muted(),
            );
        }
    }
}

impl Widget for ProgressBar<'_> {
    fn ui(mut self, ui: &mut Ui) -> Response {
        if let Some(seek) = self.seek.take() {
            return seek.show(&self, ui);
        }
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let width = self.width.unwrap_or_else(|| ui.available_width()).max(80.0);
        let track = self.track();
        // By the digits of the caller's number, not of its nearest f64.
        let digits = |value: f32| value.to_string().parse::<f64>().unwrap_or(0.0);
        let percent = self.value.map(|value| {
            // 100% only once the work is done, so 299 of 300 reads 99%.
            let value = if value < 1.0 { value.min(0.99) } else { value };
            crate::format::percent_with(digits(value), 0)
        });
        let head = self.head(ui, width, percent.as_deref());
        let size = vec2(width, head.height() + track);
        let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
        crate::common::access::widget_info(&response, &|| {
            WidgetInfo::labeled(
                Role::ProgressIndicator,
                true,
                self.label.as_deref().unwrap_or(""),
            )
        });
        if let (Some(value), Some(percent)) = (self.value, &percent) {
            crate::common::access::accesskit_node(ui.ctx(), response.id, &mut |node| {
                node.set_numeric_value((digits(value) * 1000.0).round() / 10.0);
                node.set_min_numeric_value(0.0);
                node.set_max_numeric_value(100.0);
                node.set_value(percent.as_str());
            });
        }
        if !ui.is_rect_visible(rect) {
            return response;
        }
        head.paint(ui, rect);
        let painter = ui.painter();
        let track_rect = Rect::from_min_max(pos2(rect.min.x, rect.max.y - track), rect.max);
        let corner = rusty_theme::radius(track / 2.0);
        painter.rect_filled(track_rect, corner, theme.border());
        let fill_color = match (self.tone, self.value) {
            (Tone::Neutral | Tone::Info, Some(value)) if value >= 1.0 => tokens.success.color(),
            (Tone::Neutral | Tone::Info, _) => theme.accent(),
            (tone, _) => tone.fill(&theme),
        };
        let fill = if let Some(value) = self.value {
            // `.ui-progress-bar__fill { transition: width var(--ref-duration) }` (RC-PROGRESS-2.3).
            let value = crate::motion::tween(
                ui.ctx(),
                response.id.with("fill"),
                value.clamp(0.0, 1.0),
                tokens.duration,
                crate::motion::Ease::Smooth,
            );
            Rect::from_min_size(track_rect.min, vec2(track_rect.width() * value, track))
        } else if crate::motion::reduced(ui.ctx()) {
            // Reduced motion: the 40% fill rests at the start (RC-MOTION-1.3).
            Rect::from_min_size(track_rect.min, vec2(track_rect.width() * 0.4, track))
        } else {
            {
                // ref-progress-slide: a 40% fill crossing the track, eased in and out.
                let t = crate::motion::phase(ui.ctx(), tokens.duration_loop);
                ui.ctx().request_repaint();
                let eased = cubic_bezier(0.42, 0.0, 0.58, 1.0, t);
                let span = track_rect.width() * 0.4;
                let left = track_rect.min.x - span + (track_rect.width() + span) * eased;
                Rect::from_min_max(
                    pos2(left, track_rect.min.y),
                    pos2(left + span, track_rect.max.y),
                )
                .intersect(track_rect)
            }
        };
        if fill.width() > 0.0 {
            painter.rect_filled(fill, corner, fill_color);
        }
        response
    }
}
