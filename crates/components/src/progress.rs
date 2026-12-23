//! Spinner and progress bar (`specs/PROGRESS.md`).

use std::f32::consts::TAU;

use egui::{
    Color32, Pos2, Rect, Response, Role, Sense, Shape, Stroke, Ui, Vec2, Widget, WidgetInfo, pos2,
    vec2,
};
use rusty_theme::{Size, Theme};

use crate::Tone;

/// CSS `cubic-bezier(x1, y1, x2, y2)` at `t`, solved for x by bisection.
pub(crate) fn cubic_bezier(x1: f32, y1: f32, x2: f32, y2: f32, t: f32) -> f32 {
    let curve = |a: f32, b: f32, s: f32| {
        let u = 1.0 - s;
        3.0 * u * u * s * a + 3.0 * u * s * s * b + s * s * s
    };
    let (mut low, mut high) = (0.0_f32, 1.0_f32);
    for _ in 0..24 {
        let mid = f32::midpoint(low, high);
        if curve(x1, x2, mid) < t {
            low = mid;
        } else {
            high = mid;
        }
    }
    curve(y1, y2, f32::midpoint(low, high))
}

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

    /// Its width and height.
    pub fn size(mut self, size: f32) -> Self {
        self.size = crate::layout::bound(size).filter(|size| size.is_finite());
        self
    }

    /// Its color.
    pub fn color(mut self, color: Color32) -> Self {
        self.color = Some(color);
        self
    }

    /// Holds the arc still: the reduced-motion drawing.
    pub fn still(mut self, still: bool) -> Self {
        self.still = still;
        self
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
#[must_use = "add it with `ui.add(progress_bar)`"]
pub struct ProgressBar {
    value: Option<f32>,
    label: Option<String>,
    show_value: bool,
    size: Size,
    tone: Tone,
    width: Option<f32>,
}

impl ProgressBar {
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
        }
    }

    /// A bar whose amount is not known: a fill that slides along the track.
    pub fn indeterminate() -> Self {
        Self {
            value: None,
            ..Self::new(0.0)
        }
    }

    /// A label above the bar, which also names it to assistive technology.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Whether the percentage shows above the end of the bar; on by default, as `showValueLabel`
    /// is for a linear bar in ui-components. An indeterminate bar never shows it.
    pub fn show_value(mut self, show: bool) -> Self {
        self.show_value = show;
        self
    }

    /// The track's thickness: 4, 6 or 8 pixels at small, medium and large.
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// The fill's tone; neutral fills with the accent, and success once complete.
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// The bar's width; the available width by default.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }
}

impl Widget for ProgressBar {
    fn ui(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let width = self.width.unwrap_or_else(|| ui.available_width()).max(80.0);
        let track = match self.size {
            Size::Xs | Size::Sm => 4.0,
            Size::Md => 6.0,
            Size::Lg => 8.0,
        };
        let value_text = self.value.filter(|_| self.show_value).map(|value| {
            // 100% only once the work is done, so 299 of 300 reads 99%.
            let value = if value < 1.0 { value.min(0.99) } else { value };
            crate::common::galley(
                ui,
                // By the digits of the caller's number, not of its nearest f64.
                crate::format::percent_with(value.to_string().parse().unwrap_or(0.0), 0),
                theme.font(tokens.font_size_sm, rusty_theme::Weight::Regular),
            )
        });
        // `grid-template-columns: minmax(0, 1fr) auto; column-gap: 8px`: the label wraps in what
        // the percentage leaves.
        let label_width = value_text
            .as_ref()
            .map_or(width, |value| (width - value.size().x - 8.0).max(0.0));
        let label = self.label.as_ref().map(|text| {
            let font = theme.font(tokens.font_size_md, rusty_theme::Weight::Regular);
            egui::WidgetText::from(text.as_str()).into_galley(
                ui,
                Some(egui::TextWrapMode::Wrap),
                label_width,
                font,
            )
        });
        let head = label
            .as_ref()
            .map(|galley| galley.size().y)
            .into_iter()
            .chain(value_text.as_ref().map(|galley| galley.size().y))
            .fold(0.0_f32, f32::max);
        let gap = if head > 0.0 { 4.0 } else { 0.0 };
        let (rect, response) =
            ui.allocate_exact_size(vec2(width, head + gap + track), Sense::hover());
        crate::common::access::widget_info(&response, &|| {
            let mut info = WidgetInfo::labeled(
                Role::ProgressIndicator,
                true,
                self.label.as_deref().unwrap_or(""),
            );
            info.value = self.value.map(|value| f64::from(value) * 100.0);
            info
        });
        if !ui.is_rect_visible(rect) {
            return response;
        }
        let painter = ui.painter();
        if let Some(galley) = label {
            painter.galley(rect.min, galley, theme.text());
        }
        if let Some(galley) = value_text {
            painter.galley(
                pos2(rect.max.x - galley.size().x, rect.min.y),
                galley,
                theme.muted(),
            );
        }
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
