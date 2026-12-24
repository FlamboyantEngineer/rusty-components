//! Calendar heatmap (RC-CHART-11).

use crate::common::access;
use crate::common::reveal::RevealingScroll as _;
use std::collections::BTreeMap;
use std::hash::Hash;

use egui::{
    Color32, CornerRadius, Rect, Role, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use rusty_theme::{Theme, Weight};

use super::frame::{self, Parts, Table};
use super::marks::{self, Hit, Mark, Nav, Tip};
use super::scale::{finite_end, fraction};
use super::{Options, Spread, format, frame_options};
use crate::Date;
use crate::common::{dashed_rect, galley};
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

/// The longest span a heatmap takes from the given days, about twenty years: a stray far-off day
/// must not draw thousands of years. A longer one, which the host asks for with both ends, draws
/// only the weeks in view.
const LONGEST_SPAN: i64 = 7305;

/// The weeks drawn beside those in view: a month's name starts up to five weeks before its last
/// column and gives way to one that starts within three.
const WEEKS_BESIDE: i64 = 6;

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

    /// The first and last day drawn: with both ends given those, with one the furthest given day
    /// within twenty years of it, else the twenty years that hold the most given days, the latest
    /// of equals (RC-CHART-11.1).
    fn range(&self) -> Option<(Date, Date)> {
        let (from, to) = match (self.start, self.end) {
            (Some(start), Some(end)) => return (start <= end).then_some((start, end)),
            (Some(start), None) => (start, start.add_days(LONGEST_SPAN)),
            (None, Some(end)) => (end.add_days(-LONGEST_SPAN), end),
            (None, None) => {
                return crate::date::densest_span(
                    self.days.keys().copied().collect(),
                    LONGEST_SPAN,
                );
            }
        };
        let mut given = self.days.range(from..=to).map(|(date, _)| *date);
        let first = given.next()?;
        let last = given.next_back().unwrap_or(first);
        Some((self.start.unwrap_or(first), self.end.unwrap_or(last)))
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
        let values = range.map_or(Spread::EMPTY, |(first, last)| {
            Spread::of(
                self.days
                    .range(first..=last)
                    .map(|(_, value)| *value)
                    .filter(|value| value.is_finite()),
            )
        });
        let span = self.span();
        let summary = match range {
            Some((first, last)) if values.count > 0 => {
                let days = last.days() - first.days() + 1;
                format!(
                    "{days} {}, {} {}, from {} to {}",
                    if days == 1 { "day" } else { "days" },
                    values.count,
                    if values.count == 1 { "value" } else { "values" },
                    format::number_in(values.low, span),
                    format::number_in(values.high, span)
                )
            }
            _ => "No data".to_owned(),
        };
        let table = || Table {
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
            empty: values.count == 0,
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
                self.draw(ui, id, memory, first, last, values)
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
        values: Spread,
    ) -> Option<frame::ValueRef> {
        let theme = Theme::of(ui);
        let low = finite_end(self.min_value).unwrap_or(values.low.min(0.0));
        let high = finite_end(self.max_value).unwrap_or(values.high).max(low);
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
                .show_revealing(ui, |ui| {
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
        // One series, which has no id.
        let owner = marks::Series::new(id, "");
        let mut marks = Vec::new();
        let mut states = Vec::new();
        let heat = tokens.category_0.color();
        // The columns the clip rectangle shows.
        let column_at = |x: f32| ((x - rect.min.x - left) / pitch) as i64;
        let clip = ui.clip_rect();
        let in_view = (column_at(clip.min.x), column_at(clip.max.x));
        for offset in offsets(last.days() - first.days(), in_view, {
            let current = memory.current.as_ref();
            current.map(|(_, (day, _))| day.cast_signed() - first.days())
        }) {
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
                series: owner,
                place: (date.days().cast_unsigned(), 0),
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
        let describe = |at: usize, mark: &Mark<'_>| {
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
            // As the SVG cell draws it: square corners and the stroke on its edge.
            let (square, border) = ((square, CornerRadius::ZERO), (border, StrokeKind::Middle));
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
        let sizes: Vec<Vec2> = texts
            .iter()
            .map(|text| vec2(14.0 + 4.0 + text.size().x, line))
            .collect();
        let (places, height) = frame::wrap_items(&sizes, width);
        let (bar, response) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        access::widget_info(&response, &|| {
            WidgetInfo::labeled(Role::List, true, "Scale")
        });
        for (((fill, state, label), text), place) in items.into_iter().zip(texts).zip(places) {
            let rect = place.translate(bar.min.to_vec2());
            let item = ui.interact(rect, response.id.with(&label), Sense::hover());
            access::widget_info(&item, &|| WidgetInfo::labeled(Role::ListItem, true, &label));
            let square =
                Rect::from_min_size(pos2(rect.min.x, rect.center().y - 7.0), Vec2::splat(14.0));
            // A 1px border inside small corners.
            let corner = rusty_theme::radius(theme.tokens.radius_xs);
            let border = (Stroke::new(1.0, theme.border()), StrokeKind::Inside);
            paint_square(ui.painter(), (square, corner), fill, border, state, theme);
            ui.painter().galley(
                pos2(square.max.x + 4.0, rect.center().y - text.size().y / 2.0),
                text,
                theme.text(),
            );
        }
    }
}

/// The days to draw of those from 0 to `last`: all of them up to the longest span a heatmap takes
/// by itself; of more, those near the columns in view and those the keyboard can reach from the
/// `current` one: a week either way, and the first and last week.
fn offsets(last: i64, (left, right): (i64, i64), current: Option<i64>) -> Vec<i64> {
    if last <= LONGEST_SPAN {
        return (0..=last).collect();
    }
    let sevens = last / 7;
    let current = current.map_or(0, |day| day / 7);
    let mut drawn: Vec<i64> = [
        (0, 0),
        (current - 1, current + 1),
        (left - WEEKS_BESIDE, right + WEEKS_BESIDE),
        (sevens - 1, sevens),
    ]
    .into_iter()
    .flat_map(|(from, to)| from.max(0)..=to.min(sevens))
    .collect();
    drawn.sort_unstable();
    drawn.dedup();
    drawn
        .into_iter()
        .flat_map(|seven| seven * 7..=(seven * 7 + 6).min(last))
        .collect()
}

/// A day's square or its swatch in the scale, dashed when missing and faded when absent.
fn paint_square(
    painter: &egui::Painter,
    (square, corner): (Rect, CornerRadius),
    fill: Color32,
    (border, kind): (Stroke, StrokeKind),
    state: DayState,
    theme: &Theme,
) {
    match state {
        DayState::Missing => {
            painter.rect_filled(square, corner, fill);
            // `stroke-dasharray: 2 2` along the middle of the border.
            let inset = match kind {
                StrokeKind::Inside => border.width / 2.0,
                StrokeKind::Middle => 0.0,
                StrokeKind::Outside => -border.width / 2.0,
            };
            painter.extend(dashed_rect(square.shrink(inset), corner, border, 2.0, 2.0));
        }
        DayState::Absent => {
            let border = Stroke::new(border.width, theme.disabled(border.color));
            painter.rect(square, corner, theme.disabled(fill), border, kind);
        }
        DayState::Value(_) => {
            painter.rect(square, corner, fill, border, kind);
        }
    }
}
