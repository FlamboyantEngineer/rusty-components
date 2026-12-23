//! Calendar heatmap (RC-CHART-11).

use crate::common::access;
use std::collections::BTreeMap;
use std::hash::Hash;

use egui::{
    Color32, Rect, Role, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use rusty_theme::{Theme, Weight};

use super::frame::{self, Parts, Table};
use super::marks::{self, Hit, Mark, Nav, Tip};
use super::scale::{finite_end, fraction};
use super::{Options, Spread, format, frame_options};
use crate::Date;
use crate::common::galley;
use crate::layout::length_or;

/// A day's state.
#[derive(Clone, Copy, Debug, PartialEq)]
enum DayState {
    /// A finite value.
    Value(f64),
    /// Given, but not a finite number.
    Missing,
    /// Not given.
    Absent,
}

/// A calendar heatmap: a square per day, a week per column, a weekday per row, shaded by
/// level (RC-CHART-11).
#[must_use]
pub struct CalendarHeatmap {
    id_salt: egui::IdSalt,
    label: String,
    days: BTreeMap<Date, f64>,
    start: Option<Date>,
    end: Option<Date>,
    first_day_of_week: u32,
    levels: u32,
    min_value: Option<f64>,
    max_value: Option<f64>,
    cell_size: f32,
    show_scale: bool,
    options: Options,
}

/// The space between two days, and the room above them for the month names.
const GAP: f32 = 2.0;
const MONTHS: f32 = 18.0;

/// The most levels a heatmap shades: more read as one gradient, and the scale names each.
const MOST_LEVELS: u32 = 100;

/// The most days a heatmap draws, ten years: a stray far-off day must not draw thousands of years.
const MOST_DAYS: i64 = 3660;

/// A value's level from 0 to `levels`, and the scale's ends.
#[derive(Clone, Copy)]
struct Levels {
    low: f64,
    high: f64,
    count: u32,
}

impl Levels {
    fn of(&self, value: f64) -> u32 {
        if value <= self.low {
            return 0;
        }
        if value >= self.high {
            return self.count;
        }
        let step = (self.high - self.low) / f64::from(self.count);
        let steps = if step.is_finite() {
            (value - self.low) / step
        } else {
            fraction(value, (self.low, self.high)) * f64::from(self.count)
        };
        (steps.ceil() as u32).clamp(1, self.count)
    }

    fn bound(&self, level: u32) -> f64 {
        let span = self.high - self.low;
        let share = f64::from(level) / f64::from(self.count);
        if (span * f64::from(self.count)).is_finite() {
            self.low + span * f64::from(level) / f64::from(self.count)
        } else {
            self.low * (1.0 - share) + self.high * share
        }
    }
}

impl CalendarHeatmap {
    /// A heatmap titled `label`; `id_salt` keys its state.
    pub fn new(id_salt: impl Hash + std::fmt::Debug, label: impl Into<String>) -> Self {
        Self {
            id_salt: egui::IdSalt::new(id_salt),
            label: label.into(),
            days: BTreeMap::new(),
            start: None,
            end: None,
            first_day_of_week: 0,
            levels: 4,
            min_value: None,
            max_value: None,
            cell_size: 14.0,
            show_scale: true,
            options: Options::default(),
        }
    }

    /// The days and their values; a value that is not finite is a missing reading, and a
    /// repeated day keeps its first value.
    pub fn days(mut self, days: impl IntoIterator<Item = (Date, f64)>) -> Self {
        for (date, value) in days {
            self.days.entry(date).or_insert(value);
        }
        self
    }

    /// The first day drawn, by default the first given day.
    pub fn start(mut self, date: Date) -> Self {
        self.start = Some(date);
        self
    }

    /// The last day drawn, by default the last given day.
    pub fn end(mut self, date: Date) -> Self {
        self.end = Some(date);
        self
    }

    /// The weekday that starts each column: 0 for Sunday (the default) to 6 for Saturday.
    pub fn first_day_of_week(mut self, weekday: u32) -> Self {
        self.first_day_of_week = weekday % 7;
        self
    }

    /// How many levels above the lowest, 4 by default, from 1 to 100.
    pub fn levels(mut self, levels: u32) -> Self {
        self.levels = levels.clamp(1, MOST_LEVELS);
        self
    }

    /// The value at or below which a day is level 0; zero, or a lower value, by default.
    pub fn min_value(mut self, value: f64) -> Self {
        self.min_value = Some(value);
        self
    }

    /// The value at or above which a day is the top level; the highest value by default.
    pub fn max_value(mut self, value: f64) -> Self {
        self.max_value = Some(value);
        self
    }

    /// The widest a day's square may be, 14 by default; it shrinks to fit, down to 8.
    pub fn cell_size(mut self, size: f32) -> Self {
        self.cell_size = length_or(size, self.cell_size);
        self
    }

    /// Hides the scale that names each level.
    pub fn show_scale(mut self, show: bool) -> Self {
        self.show_scale = show;
        self
    }

    frame_options!();

    /// The first and last day asked for: the host's, else the first and last given.
    fn asked(&self) -> Option<(Date, Date)> {
        let first = self.start.or_else(|| self.days.keys().next().copied())?;
        let last = self.end.or_else(|| self.days.keys().next_back().copied())?;
        (first <= last).then_some((first, last))
    }

    /// The first and last day drawn: those asked for, or where they lie more than ten years apart
    /// the ten years at the end the host fixed, else those holding the most given days, the latest
    /// of equals (RC-CHART-11.1).
    fn range(&self) -> Option<(Date, Date)> {
        let (first, last) = self.asked()?;
        if last.days() - first.days() < MOST_DAYS {
            return Some((first, last));
        }
        let from = |last: Date| last.add_days(1 - MOST_DAYS);
        if self.end.is_some() {
            return Some((from(last), last));
        }
        if let Some(start) = self.start {
            return Some((start, start.add_days(MOST_DAYS - 1)));
        }
        let days: Vec<Date> = self.days.keys().copied().collect();
        let mut oldest = 0;
        let (mut most, mut best) = (0, last);
        for (place, day) in days.iter().enumerate() {
            while days.get(oldest).is_some_and(|oldest| *oldest < from(*day)) {
                oldest += 1;
            }
            if place + 1 - oldest >= most {
                (most, best) = (place + 1 - oldest, *day);
            }
        }
        // The first given day of those ten years starts them.
        let first = self
            .days
            .range(from(best)..)
            .next()
            .map_or(best, |day| *day.0);
        Some((first, best))
    }

    fn state(&self, date: Date) -> DayState {
        match self.days.get(&date) {
            Some(value) if value.is_finite() => DayState::Value(*value),
            Some(_) => DayState::Missing,
            None => DayState::Absent,
        }
    }

    fn day_text(state: DayState, span: f64) -> String {
        match state {
            DayState::Value(value) => format::number_in(value, span),
            DayState::Missing => "Not recorded".to_owned(),
            DayState::Absent => "No data".to_owned(),
        }
    }

    /// How far apart the recorded values are.
    fn span(&self) -> f64 {
        Spread::of(
            self.days
                .values()
                .copied()
                .filter(|value| value.is_finite()),
        )
        .span()
    }

    /// Draws the heatmap.
    pub fn show(self, ui: &mut Ui) -> frame::ChartResponse {
        let id = ui.make_persistent_id(self.id_salt);
        let memory = frame::Memory::load(ui, id, &self.options);
        let range = self.range();
        let values: Vec<f64> = range
            .map(|(first, last)| {
                self.days
                    .range(first..=last)
                    .map(|(_, value)| *value)
                    .filter(|value| value.is_finite())
                    .collect()
            })
            .unwrap_or_default();
        let span = self.span();
        let summary = match range {
            Some((first, last)) if !values.is_empty() => {
                let days = last.days() - first.days() + 1;
                let low = values.iter().copied().fold(f64::INFINITY, f64::min);
                let high = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                format!(
                    "{days} {}, {} {}, from {} to {}",
                    if days == 1 { "day" } else { "days" },
                    values.len(),
                    if values.len() == 1 { "value" } else { "values" },
                    format::number_in(low, span),
                    format::number_in(high, span)
                )
            }
            _ => "No data".to_owned(),
        };
        let table = |_: &frame::Memory| Table {
            columns: vec!["Date".to_owned(), "Value".to_owned()],
            rows: self
                .asked()
                .map(|(first, last)| {
                    self.days
                        .range(first..=last)
                        .map(|(date, _)| {
                            vec![date.medium(), Self::day_text(self.state(*date), span)]
                        })
                        .collect()
                })
                .unwrap_or_default(),
        };
        let parts = Parts {
            summary,
            empty: values.is_empty(),
            legend: None,
            table: &table,
        };
        frame::show(
            ui,
            id,
            &self.label,
            &self.options,
            memory,
            &parts,
            |ui, memory| {
                let (first, last) = range?;
                self.draw(ui, id, memory, first, last, &values)
            },
        )
    }

    fn draw(
        &self,
        ui: &mut Ui,
        id: egui::Id,
        memory: &mut frame::Memory,
        first: Date,
        last: Date,
        values: &[f64],
    ) -> Option<frame::ValueRef> {
        let theme = Theme::of(ui);
        let low = finite_end(self.min_value)
            .unwrap_or_else(|| values.iter().copied().fold(0.0, f64::min));
        let high = finite_end(self.max_value)
            .unwrap_or_else(|| values.iter().copied().fold(f64::NEG_INFINITY, f64::max))
            .max(low);
        let levels = Levels {
            low,
            high,
            count: self.levels,
        };
        // The scale of levels shows above the days, as a chart's legend does (RC-CHART-11.2).
        if self.show_scale {
            let given = self.days.range(first..=last);
            let days = last.days() - first.days() + 1;
            let missing = given.clone().any(|(_, value)| !value.is_finite());
            let absent = i64::try_from(given.count()).is_ok_and(|given| given < days);
            self.scale(ui, &levels, (missing, absent), &theme);
        }
        let first_week = first.add_days(-i64::from(
            (first.weekday() + 7 - self.first_day_of_week) % 7,
        ));
        let weeks = ((last.days() - first_week.days()) / 7 + 1) as usize;
        // Room for the weekday names: the widest, measured as the axes measure theirs, plus 12.
        let left = frame::widest_label(
            ui,
            (0..7).map(|row| first_week.add_days(row).weekday_name().to_owned()),
        ) + 12.0;
        let room = (ui.available_width() - left) / weeks as f32 - GAP;
        let cell = room.floor().clamp(8.0, self.cell_size.max(8.0));
        let pitch = cell + GAP;
        let size = vec2(left + weeks as f32 * pitch, MONTHS + 7.0 * pitch);
        // Days that do not fit scroll sideways under the scale (`overflow-x: auto`).
        if size.x > ui.available_width() {
            return egui::ScrollArea::horizontal()
                .id_salt(id.with("days"))
                .show(ui, |ui| {
                    self.squares(
                        ui,
                        id,
                        memory,
                        (first, last, first_week),
                        &levels,
                        (cell, size),
                    )
                })
                .inner;
        }
        self.squares(
            ui,
            id,
            memory,
            (first, last, first_week),
            &levels,
            (cell, size),
        )
    }

    /// The days from `first` to `last` in a drawing of `size`, each a square `cell` wide.
    fn squares(
        &self,
        ui: &mut Ui,
        id: egui::Id,
        memory: &mut frame::Memory,
        (first, last, first_week): (Date, Date, Date),
        levels: &Levels,
        (cell, size): (f32, Vec2),
    ) -> Option<frame::ValueRef> {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let font = theme.font(tokens.font_size_sm, Weight::Regular);
        let pitch = cell + GAP;
        let top = MONTHS;
        let weeks = (last.days() - first_week.days()) / 7 + 1;
        let left = size.x - weeks as f32 * pitch;
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        let painter = ui.painter();
        for row in [1, 3, 5] {
            let text = galley(ui, first_week.add_days(row).weekday_name(), font.clone());
            let y = rect.min.y + top + row as f32 * pitch + cell / 2.0 - text.size().y / 2.0;
            painter.galley(pos2(rect.min.x + 4.0, y), text, theme.muted());
        }
        let mut months: Vec<(usize, Date)> = Vec::new();
        let mut marks = Vec::new();
        let mut states = Vec::new();
        let heat = tokens.category_0.color();
        for offset in 0..=(last.days() - first.days()) {
            let date = first.add_days(offset);
            let place = (date.days() - first_week.days()) as usize;
            let (column, row) = (place / 7, place % 7);
            if offset == 0 || date.ymd().2 == 1 {
                months.push((column, date));
            }
            let state = self.state(date);
            let at = pos2(
                rect.min.x + left + column as f32 * pitch,
                rect.min.y + top + row as f32 * pitch,
            );
            let fill = match state {
                DayState::Value(value) => Theme::mix(
                    theme.canvas(),
                    heat,
                    levels.of(value) as f32 / levels.count as f32,
                ),
                DayState::Missing | DayState::Absent => theme.canvas(),
            };
            marks.push(Mark {
                key: (String::new(), (date.days().cast_unsigned(), 0)),
                index: offset as usize,
                row: 0,
                along: offset as f64,
                hit: Hit::Rect(Rect::from_min_size(at, Vec2::splat(cell))),
                color: fill,
            });
            states.push(state);
        }
        for (place, (column, date)) in months.iter().enumerate() {
            let next = months.get(place + 1).map_or(usize::MAX, |(next, _)| *next);
            if next - column >= 3 {
                let text = galley(ui, date.month_name(), font.clone());
                painter.galley(
                    pos2(rect.min.x + left + *column as f32 * pitch, rect.min.y),
                    text,
                    theme.muted(),
                );
            }
        }
        let span = self.span();
        let describe = |at: usize, mark: &Mark| {
            let date = first.add_days(i64::try_from(mark.index).unwrap_or_default());
            let text = Self::day_text(*states.get(at)?, span);
            let name = format!("{}: {text}", date.medium());
            let tip = Tip {
                title: Some(date.medium()),
                label: String::new(),
                value: text,
            };
            Some((name, tip))
        };
        let state = marks::interact(ui, id, memory, &marks, Nav::Calendar, rect, &describe);
        let painter = ui.painter();
        for (index, (mark, day)) in marks.iter().zip(&states).enumerate() {
            let Hit::Rect(square) = mark.hit else {
                continue;
            };
            if !ui.is_rect_visible(square) {
                continue;
            }
            let border = if state.has_ring(index) {
                Stroke::new(2.0, theme.focus())
            } else if state.is_active(index) {
                Stroke::new(1.0, theme.text())
            } else {
                Stroke::new(1.0, theme.border())
            };
            paint_square(painter, square, mark.color, border, *day, &theme);
        }
        marks::active_ref(&marks, state)
    }

    /// The scale naming each level, then missing and absent days when any draw (RC-CHART-11.2).
    fn scale(&self, ui: &mut Ui, levels: &Levels, (missing, absent): (bool, bool), theme: &Theme) {
        let heat = theme.tokens.category_0.color();
        let span = self.span();
        let mut items: Vec<(Color32, DayState, String)> = vec![(
            theme.canvas(),
            DayState::Value(0.0),
            format!("{} or less", format::number_in(levels.low, span)),
        )];
        let named = if levels.high > levels.low {
            levels.count
        } else {
            0
        };
        for level in 1..=named {
            let fill = Theme::mix(theme.canvas(), heat, level as f32 / levels.count as f32);
            let from = format::number_in(levels.bound(level - 1), span);
            let label = if level == levels.count {
                format!("{from} or more")
            } else {
                format!("{from} to {}", format::number_in(levels.bound(level), span))
            };
            items.push((fill, DayState::Value(0.0), label));
        }
        if missing {
            items.push((theme.canvas(), DayState::Missing, "Not recorded".to_owned()));
        }
        if absent {
            items.push((theme.canvas(), DayState::Absent, "No data".to_owned()));
        }
        // .ui-calendar-heatmap__legend: wrapping items of small text, gap 4px 12px; each a 14px
        // swatch (12px and its border), 4px, then the label, on a line of small text.
        let font = theme.font(theme.tokens.font_size_sm, Weight::Regular);
        let line = theme.line_height(theme.tokens.font_size_sm);
        let texts: Vec<_> = items
            .iter()
            .map(|(_, _, label)| galley(ui, label, font.clone()))
            .collect();
        let width = ui.available_width();
        let mut places = Vec::with_capacity(texts.len());
        let (mut x, mut y) = (0.0_f32, 0.0_f32);
        for text in &texts {
            let size = vec2(14.0 + 4.0 + text.size().x, line);
            if x > 0.0 && x + size.x > width {
                x = 0.0;
                y += line + 4.0;
            }
            places.push(Rect::from_min_size(pos2(x, y), size));
            x += size.x + 12.0;
        }
        let (bar, response) = ui.allocate_exact_size(vec2(width, y + line), Sense::hover());
        access::widget_info(&response, &|| {
            WidgetInfo::labeled(Role::List, true, "Scale")
        });
        for (((fill, state, label), text), place) in items.into_iter().zip(texts).zip(places) {
            let rect = place.translate(bar.min.to_vec2());
            let item = ui.interact(rect, response.id.with(&label), Sense::hover());
            access::widget_info(&item, &|| WidgetInfo::labeled(Role::ListItem, true, &label));
            let square =
                Rect::from_min_size(pos2(rect.min.x, rect.center().y - 7.0), Vec2::splat(14.0));
            paint_swatch(ui.painter(), square, fill, state, theme);
            ui.painter().galley(
                pos2(square.max.x + 4.0, rect.center().y - text.size().y / 2.0),
                text,
                theme.text(),
            );
        }
    }
}

/// A scale swatch: a box with a 1px border inside it and small corners, dashed when missing,
/// faded when absent.
fn paint_swatch(
    painter: &egui::Painter,
    square: Rect,
    fill: Color32,
    state: DayState,
    theme: &Theme,
) {
    let corner = rusty_theme::radius(theme.tokens.radius_xs);
    let border = Stroke::new(1.0, theme.border());
    match state {
        DayState::Missing => {
            painter.rect_filled(square, corner, fill);
            dashed_outline(painter, square.shrink(0.5), border);
        }
        DayState::Absent => {
            painter.rect(
                square,
                corner,
                theme.disabled(fill),
                Stroke::new(1.0, theme.disabled(border.color)),
                StrokeKind::Inside,
            );
        }
        DayState::Value(_) => {
            painter.rect(square, corner, fill, border, StrokeKind::Inside);
        }
    }
}

/// A rectangle's outline dashed 2 2, as `stroke-dasharray: 2 2` draws it.
fn dashed_outline(painter: &egui::Painter, edge: Rect, border: Stroke) {
    let outline = [
        edge.left_top(),
        edge.right_top(),
        edge.right_bottom(),
        edge.left_bottom(),
        edge.left_top(),
    ];
    painter.extend(Shape::dashed_line(&outline, border, 2.0, 2.0));
}

/// A day's square as the SVG cell draws it: square corners and a 1px stroke on its edge,
/// dashed when missing, the whole cell faded when absent.
fn paint_square(
    painter: &egui::Painter,
    square: Rect,
    fill: Color32,
    border: Stroke,
    state: DayState,
    theme: &Theme,
) {
    let corner = egui::CornerRadius::ZERO;
    match state {
        DayState::Missing => {
            painter.rect_filled(square, corner, fill);
            dashed_outline(painter, square, border);
        }
        DayState::Absent => {
            painter.rect(
                square,
                corner,
                theme.disabled(fill),
                Stroke::new(border.width, theme.disabled(border.color)),
                StrokeKind::Middle,
            );
        }
        DayState::Value(_) => {
            painter.rect(square, corner, fill, border, StrokeKind::Middle);
        }
    }
}
