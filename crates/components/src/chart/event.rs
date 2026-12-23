//! Event chart (RC-CHART-16): points and intervals along one numeric track, under the shared
//! numeric viewport.

use std::hash::Hash;

use egui::{CornerRadius, Rect, Sense, Stroke, Ui, pos2, vec2};
use rusty_theme::{Theme, Weight};

use super::frame::{self, Parts, Side, Table, Tick};
use super::marks::{self, Hit, Mark, Nav, Tip};
use super::viewport::{self, AxisScale, ViewOptions, ViewResponse, ViewState, viewport_options};
use super::{Options, frame_options};
use crate::common::galley;

/// One event: a point at `start`, or an interval from `start` to an inclusive `end`.
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct ChartEvent {
    id: String,
    label: String,
    start: f64,
    end: Option<f64>,
}

impl ChartEvent {
    /// A point named `label` at `at`, keyed by `id`.
    pub fn point(id: impl Into<String>, label: impl Into<String>, at: f64) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            start: at,
            end: None,
        }
    }

    /// An interval named `label` from `start` to `end`, keyed by `id`. One of zero length draws
    /// as a point.
    pub fn interval(id: impl Into<String>, label: impl Into<String>, start: f64, end: f64) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            start,
            end: Some(end),
        }
    }

    /// Whether the event can be drawn: a finite start, and an end at or after it.
    fn is_valid(&self) -> bool {
        self.start.is_finite()
            && self
                .end
                .is_none_or(|end| end.is_finite() && end >= self.start)
    }
}

/// The track: 80 tall, events centred 25 down with a radius of 5, the axis at 46.
const TRACK_HEIGHT: f32 = 80.0;
const CENTRE_Y: f32 = 25.0;
const AXIS_Y: f32 = 46.0;
const RADIUS: f32 = 5.0;

/// Points and intervals along a numeric axis (RC-CHART-16).
#[must_use]
pub struct EventChart {
    id_salt: egui::IdSalt,
    label: String,
    events: Vec<ChartEvent>,
    view: ViewOptions,
    options: Options,
}

impl EventChart {
    /// A chart titled `label`; `id_salt` keys its state.
    pub fn new(id_salt: impl Hash + std::fmt::Debug, label: impl Into<String>) -> Self {
        Self {
            id_salt: egui::IdSalt::new(id_salt),
            label: label.into(),
            events: Vec::new(),
            view: ViewOptions::default(),
            options: Options::default(),
        }
    }

    /// Adds an event.
    pub fn event(mut self, event: ChartEvent) -> Self {
        self.events.push(event);
        self
    }

    /// Adds events.
    pub fn events(mut self, events: impl IntoIterator<Item = ChartEvent>) -> Self {
        self.events.extend(events);
        self
    }

    frame_options!();
    viewport_options!();

    /// A value as names and tables write it: the formatted value, with the exact number after
    /// it when the format changed it (`2.0 s (2.0004)`) (RC-CHART-16.1).
    fn write(&self, value: f64) -> String {
        let raw = value.to_string();
        match &self.view.format_x {
            Some(format_x) => {
                let label = format_x(value);
                if label == raw {
                    raw
                } else {
                    format!("{label} ({raw})")
                }
            }
            None => raw,
        }
    }

    fn detail(&self, event: &ChartEvent) -> String {
        match event.end {
            Some(end) => format!("{} – {}", self.write(event.start), self.write(end)),
            None => self.write(event.start),
        }
    }

    /// The valid events by start, keeping their order at ties.
    fn ordered(&self) -> Vec<&ChartEvent> {
        let mut events: Vec<&ChartEvent> = self
            .events
            .iter()
            .filter(|event| event.is_valid())
            .collect();
        events.sort_by(|a, b| a.start.total_cmp(&b.start));
        events
    }

    /// Draws the chart.
    pub fn show(self, ui: &mut Ui) -> ViewResponse {
        let id = ui.make_persistent_id(self.id_salt);
        let memory = frame::Memory::load(ui, id, &self.options);
        let mut view = ViewState::load(ui, id, &self.view);
        let scale = self.view.scale;
        let ordered = self.ordered();
        let drawable: Vec<&ChartEvent> = ordered
            .iter()
            .copied()
            .filter(|event| scale.forward(event.start).is_some())
            .collect();
        let extent = viewport::extent(
            drawable
                .iter()
                .flat_map(|event| [event.start, event.end.unwrap_or(event.start)]),
            scale,
        )
        .map(|ends| viewport::widen(ends, scale));
        let visible = |view: &ViewState| extent.map(|extent| view.visible(scale, extent));
        let before = visible(&view);
        let count = ordered.len();
        let table = |_: &frame::Memory| Table {
            columns: vec!["Point".to_owned(), "Start".to_owned(), "End".to_owned()],
            rows: ordered
                .iter()
                .map(|event| {
                    vec![
                        event.label.clone(),
                        self.write(event.start),
                        event.end.map_or_else(String::new, |end| self.write(end)),
                    ]
                })
                .collect(),
        };
        let parts = Parts {
            summary: format!("{count} {}", if count == 1 { "item" } else { "items" }),
            empty: extent.is_none(),
            legend: None,
            table: &table,
        };
        let mut shown = extent.unwrap_or((0.0, 1.0));
        let chart = frame::show(
            ui,
            id,
            &self.label,
            &self.options,
            memory,
            &parts,
            |ui, memory| {
                let extent = extent?;
                let (active, visible) = self.draw(ui, id, memory, &drawable, extent, &mut view);
                shown = visible;
                active
            },
        );
        let range_changed = viewport::moved(before, visible(&view));
        view.store(ui, id);
        ViewResponse {
            chart,
            visible_range: shown,
            range_changed,
        }
    }

    fn draw(
        &self,
        ui: &mut Ui,
        id: egui::Id,
        memory: &mut frame::Memory,
        events: &[&ChartEvent],
        extent: (f64, f64),
        view: &mut ViewState,
    ) -> (Option<frame::ValueRef>, (f64, f64)) {
        let theme = Theme::of(ui);
        let width = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(vec2(width, TRACK_HEIGHT), Sense::hover());
        // The track runs from 24 to 36 short of the right edge, as the reference's does.
        let x_range = (
            rect.min.x + 24.0,
            (rect.max.x - 36.0).max(rect.min.x + 25.0),
        );
        let scale = self.view.scale;
        let (axis, surface) = viewport::viewport(
            ui,
            id,
            self.view.label(),
            rect,
            (scale, extent, x_range),
            view,
        );
        crate::menu::context_menu(&surface, |menu| {
            if menu
                .add(crate::MenuItem::new("Reset view").enabled(view.is_zoomed(scale, extent)))
                .clicked()
            {
                view.reset();
            }
        });
        let format_x = self.view.format_x.as_deref();
        let ticks: Vec<Tick> = axis
            .ticks(format_x)
            .into_iter()
            .filter_map(|(value, label)| axis.map(value).map(|position| Tick { position, label }))
            .collect();
        let line = Rect::from_x_y_ranges(x_range.0..=x_range.1, rect.min.y..=rect.min.y + AXIS_Y);
        frame::paint_axis(ui, line, Side::Bottom, &ticks, false);
        let centre = rect.min.y + CENTRE_Y;
        let mut seen = marks::Places::default();
        let marks: Vec<Mark> = events
            .iter()
            .enumerate()
            .filter(|(_, event)| {
                event.start <= axis.domain.1 && event.end.unwrap_or(event.start) >= axis.domain.0
            })
            .filter_map(|(index, event)| {
                let start = axis.map(event.start)?.max(x_range.0);
                let point = event.end.is_none_or(|end| super::same(end, event.start));
                let hit = if point {
                    Hit::Circle(pos2(start, centre), RADIUS)
                } else {
                    let end = event
                        .end
                        .and_then(|end| axis.map(end))
                        .unwrap_or(x_range.1)
                        .min(x_range.1);
                    Hit::Rect(Rect::from_min_max(
                        pos2(start, centre - RADIUS),
                        pos2(end.max(start + 1.0), centre + RADIUS),
                    ))
                };
                Some(Mark {
                    key: (event.id.clone(), seen.next(&event.id)),
                    index,
                    row: 0,
                    along: event.start,
                    hit,
                    color: theme.accent_ink(),
                })
            })
            .collect();
        let describe = |_: usize, mark: &Mark| {
            let event = events.get(mark.index)?;
            let detail = self.detail(event);
            let name = format!("{}, {detail}", event.label);
            let tip = Tip {
                title: None,
                label: event.label.clone(),
                value: detail,
            };
            Some((name, tip))
        };
        let state = marks::interact(
            ui,
            id,
            memory,
            &marks,
            Nav::Series { swap: false },
            rect,
            &describe,
        );
        let painter = ui.painter_at(rect);
        for (index, mark) in marks.iter().enumerate() {
            let fill = if state.is_active(index) {
                theme.text()
            } else {
                theme.accent_ink()
            };
            let stroke = if state.has_ring(index) {
                Stroke::new(2.0, theme.focus())
            } else {
                Stroke::NONE
            };
            match mark.hit {
                Hit::Circle(at, radius) => {
                    painter.circle(at, radius, fill, stroke);
                }
                Hit::Rect(bar) => {
                    painter.rect(
                        bar,
                        CornerRadius::same(RADIUS as u8),
                        fill,
                        stroke,
                        egui::StrokeKind::Outside,
                    );
                }
                Hit::Slice { .. } => {}
            }
        }
        // The axis's name, in its own row under the track.
        let font = theme.font(theme.tokens.font_size_sm, Weight::Regular);
        let name = galley(ui, self.view.label(), font);
        let (row, _) = ui.allocate_exact_size(vec2(width, name.size().y), Sense::hover());
        ui.painter().galley(
            pos2(
                f32::midpoint(x_range.0, x_range.1) - name.size().x / 2.0,
                row.min.y,
            ),
            name,
            theme.muted(),
        );
        (marks::active_ref(&marks, state), axis.domain)
    }
}
