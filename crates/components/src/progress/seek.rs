//! The bar a reader moves: a slider drawn as a progress bar (RC-PROGRESS-3).

use std::ops::RangeInclusive;

use egui::{
    CursorIcon, Key, Modifiers, Rect, Response, Role, Sense, Stroke, Ui, WidgetInfo, pos2, vec2,
};
use rusty_theme::{Size, Theme};

use super::ProgressBar;
use crate::Tone;
use crate::common::access::{Adjustable, accesskit_node, widget_info};
use crate::common::{drag, focus_visible, keys, paint_focus_halo, paint_ring};

/// Page Up and Page Down go as far as this many arrow keys.
const PAGE: f64 = 10.0;

/// Where the bound position is kept.
enum Target<'a> {
    Range(&'a mut f64),
    /// The bound step and how many steps there are.
    Step(&'a mut usize, usize),
}

/// The position a bar is bound to, and how the reader moves it.
pub(super) struct Seek<'a> {
    target: Target<'a>,
    reach: Adjustable,
    page: f64,
    write: Option<Box<dyn Fn(f64) -> String + 'a>>,
}

impl<'a> Seek<'a> {
    /// A range with an end that is no finite number, or that ends before it starts, has one place:
    /// its bar does not move. Finite ends whose difference overflows (`-f64::MAX..=f64::MAX`) are
    /// a range like any other: the span is only ever taken as halves.
    pub(super) fn range(position: &'a mut f64, range: RangeInclusive<f64>) -> Self {
        let (min, max) = range.into_inner();
        let min = if min.is_finite() { min } else { 0.0 };
        let max = if max.is_finite() { max.max(min) } else { min };
        let step = (max / 2.0 - min / 2.0) / 50.0;
        Self {
            target: Target::Range(position),
            reach: Adjustable { min, max, step },
            page: step * PAGE,
            write: None,
        }
    }

    pub(super) fn steps(step: &'a mut usize, count: usize) -> Self {
        let last = count.saturating_sub(1) as f64;
        Self {
            target: Target::Step(step, count),
            reach: Adjustable {
                min: 0.0,
                max: last,
                step: 1.0,
            },
            page: (last / PAGE).round().max(1.0),
            write: None,
        }
    }

    pub(super) fn key_step(&mut self, step: f64) {
        if step > 0.0 && step.is_finite() && matches!(self.target, Target::Range(_)) {
            self.reach.step = step;
            self.page = step * PAGE;
        }
    }

    pub(super) fn format(&mut self, write: Box<dyn Fn(f64) -> String + 'a>) {
        self.write = Some(write);
    }

    /// The position inside the bounds; the start for one that is no number.
    fn now(&self) -> f64 {
        let at = match &self.target {
            Target::Range(position) => **position,
            Target::Step(step, _) => **step as f64,
        };
        self.held(if at.is_nan() { self.reach.min } else { at })
    }

    fn held(&self, at: f64) -> f64 {
        at.min(self.reach.max).max(self.reach.min)
    }

    /// `at` as a position the bar can take: a whole step, or any place of a range.
    fn settled(&self, at: f64) -> f64 {
        self.held(match self.target {
            Target::Range(_) => at,
            Target::Step(..) => at.round(),
        })
    }

    fn store(&mut self, at: f64) {
        match &mut self.target {
            Target::Range(position) => **position = at,
            // Whole and inside the bounds, which came from a `usize`.
            Target::Step(step, _) => **step = at as usize,
        }
    }

    /// Half the way from one end to the other, which fits an `f64` for any finite ends.
    fn half_span(&self) -> f64 {
        self.reach.max / 2.0 - self.reach.min / 2.0
    }

    /// The share of the way that lies behind `at`.
    fn share(&self, at: f64) -> f64 {
        let half = self.half_span();
        if half > 0.0 {
            (at / 2.0 - self.reach.min / 2.0) / half
        } else {
            0.0
        }
    }

    /// The place `share` of the way along; from halves, so it fits between the ends.
    fn at_share(&self, share: f64) -> f64 {
        (self.reach.min / 2.0 + share * self.half_span()) * 2.0
    }

    fn text(&self, at: f64) -> String {
        match (&self.write, &self.target) {
            (Some(write), _) => write(at),
            (None, Target::Range(_)) => crate::format::percent_with(self.share(at), 0),
            (None, Target::Step(_, 0)) => crate::strings::step_of_total(0, 0),
            (None, Target::Step(_, count)) => {
                crate::strings::step_of_total(at as usize + 1, *count)
            }
        }
    }

    /// Where the keys pressed this pass lead from `now`. They are taken, so what surrounds the bar
    /// does not act on them too.
    fn keyed(&self, ui: &Ui, now: f64) -> Option<f64> {
        let step = self.reach.step;
        ui.input_mut(|input| {
            let mut at = None;
            for (key, by) in [
                (Key::ArrowRight, step),
                (Key::ArrowUp, step),
                (Key::ArrowLeft, -step),
                (Key::ArrowDown, -step),
                (Key::PageUp, self.page),
                (Key::PageDown, -self.page),
                (Key::Home, f64::NEG_INFINITY),
                (Key::End, f64::INFINITY),
            ] {
                if keys::take_exact(input, Modifiers::NONE, key) {
                    at = Some(self.held(at.unwrap_or(now) + by));
                }
            }
            at
        })
    }

    /// Draws `bar` as a slider.
    pub(super) fn show(mut self, bar: &ProgressBar<'_>, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let track = bar.track();
        // The zoom control's thumbs (`--ref-zoom-control-slider-thumb`).
        let thumb = match bar.size {
            Size::Xs => 10.0,
            Size::Sm => 14.0,
            Size::Md => 16.0,
            Size::Lg => 20.0,
        };
        let width = bar.width.unwrap_or_else(|| ui.available_width()).max(thumb);
        let mut at = self.now();
        let shown = self.text(at);
        let head = bar.head(ui, width, Some(&shown));
        let height = bar.size.control_height(tokens);
        let (rect, whole) =
            ui.allocate_exact_size(vec2(width, head.height() + height), Sense::hover());
        let bed = Rect::from_min_max(pos2(rect.min.x, rect.max.y - height), rect.max);
        let enabled = ui.is_enabled() && self.reach.max > self.reach.min;
        let sense = if enabled {
            Sense::click_and_drag()
        } else {
            Sense::hover()
        };
        let response = ui.interact(bed, whole.id.with("seek"), sense);
        // The middle of the thumb runs from `thumb / 2` inside one end to the other.
        let run = (width - thumb).max(1.0);
        let start = bed.min.x + thumb / 2.0;
        let mut target = self.reach.asked(&response, at);
        if response.has_focus() {
            crate::fit::hold_arrows(ui, &response);
            target = self.keyed(ui, at).or(target);
        }
        if let Some(pointer) = drag::held(&response) {
            response.request_focus();
            let share = f64::from(((pointer.x - start) / run).clamp(0.0, 1.0));
            target = Some(self.at_share(share));
        }
        let target = target.map(|target| self.settled(target));
        let moved = target.filter(|target| (target - at).abs() > 0.0);
        if let Some(to) = moved {
            at = to;
            self.store(at);
            // The line above the bar was laid out for the place it left.
            ui.ctx().request_repaint();
        }
        let name = bar.label.as_deref().unwrap_or("");
        widget_info(&response, &|| {
            let mut info = WidgetInfo::labeled(Role::Slider, enabled, name);
            info.value = Some(at);
            info
        });
        self.reach.describe(&response, at);
        accesskit_node(ui.ctx(), response.id, &mut |node| {
            node.set_value(self.text(at));
        });
        if ui.is_rect_visible(rect) {
            head.paint(ui, rect);
            let painter = ui.painter();
            let line = Rect::from_center_size(bed.center(), vec2(width, track));
            let corner = rusty_theme::radius(track / 2.0);
            painter.rect_filled(line, corner, theme.border());
            let color = match bar.tone {
                Tone::Neutral | Tone::Info => theme.accent(),
                Tone::Success | Tone::Warning | Tone::Danger => bar.tone.fill(&theme),
            };
            let color = theme.faded(color, enabled);
            let middle = pos2(start + self.share(at) as f32 * run, bed.center().y);
            let fill = Rect::from_min_max(line.min, pos2(middle.x, line.max.y));
            painter.rect_filled(fill, corner, color);
            let edge = Stroke::new(2.0, color);
            paint_ring(painter, middle, thumb / 2.0, theme.raised(), edge);
            if focus_visible(&response) {
                paint_focus_halo(painter, bed, rusty_theme::radius(tokens.radius_xs), &theme);
            }
        }
        let response = if enabled {
            response.on_hover_and_drag_cursor(CursorIcon::PointingHand)
        } else {
            response
        };
        crate::common::marked(response, moved.is_some())
    }
}
