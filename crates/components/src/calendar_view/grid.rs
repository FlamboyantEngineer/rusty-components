//! The month grid and the week and day time grids (`calendar-month.tsx`, `calendar-week.tsx`,
//! `calendar-day.tsx`, `use-calendar-grid.ts`).

use egui::{
    Align, CornerRadius, Layout, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, UiBuilder,
    WidgetInfo, pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use super::event::{self, DAY_MINUTES, Drawn, EventShape, TimeText};
use super::layout::{self, Segment};
use super::{CalendarViewKind, Run};
use crate::{
    Button, Date, Popover, Variant,
    common::{galley, paint_focus_inset},
    date_time_field::day_name,
    focus_visible, strings,
};

/// `.ui-calendar-view__event { height: 20px }` and the 2px gap between lanes.
const LANE: f32 = 22.0;
const EVENT_HEIGHT: f32 = 20.0;
/// `.ui-calendar-view__day-number { margin: 4px 4px 2px; line-height: 1.375rem }`.
const NUMBER_ROW: f32 = 28.0;
/// The height a note takes (`.ui-calendar-view__day-content`, one line of xs text).
const NOTE_ROW: f32 = 16.0;
/// `.ui-calendar-view[data-view='week'] .ui-calendar-view__week { grid-template-rows: auto 960px }`.
const TIMED_HEIGHT: f32 = 960.0;
/// `grid-template-columns: 52px repeat(7, 1fr)`.
const GUTTER: f32 = 52.0;

const WEEKDAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];

/// One day cell: the grid's one tab stop when it is the focused day; the day keys move from it
/// (RC-CALENDAR-VIEW-4.1, 4.2).
fn cell(ui: &mut Ui, run: &mut Run<'_>, date: Date, rect: Rect) -> Response {
    let focused = date == run.focus;
    let sense = if focused {
        Sense::click()
    } else {
        Sense::CLICK
    };
    let id = run.id.with(("day", date.days()));
    let response = ui.interact(rect, id, sense);
    let mut name = day_name(date);
    if run.today == Some(date) {
        name.push_str(", ");
        name.push_str(strings::TODAY);
    }
    response.widget_info(|| WidgetInfo::labeled(Role::GridCell, true, &name));
    if focused && run.memory.focus_cell {
        response.request_focus();
        run.memory.focus_cell = false;
    }
    if response.clicked() {
        run.move_focus(ui, date);
    }
    if response.has_focus()
        && let Some(next) = run.day_key(ui)
    {
        run.move_focus(ui, next);
    }
    run.cells.push((rect, date));
    response
}

/// The day of the month, in a circle filled with the accent on today.
fn paint_number(ui: &Ui, theme: &Theme, date: Date, at: egui::Pos2, today: bool, muted: bool) {
    let tokens = theme.tokens;
    let (weight, color) = if today {
        (Weight::Strong, theme.on_fill())
    } else if muted {
        (Weight::Regular, theme.muted())
    } else {
        (Weight::Regular, theme.text())
    };
    let text = galley(
        ui,
        date.ymd().2.to_string(),
        theme.font(tokens.font_size_sm, weight),
    );
    let width = text.size().x.max(22.0);
    let rect = Rect::from_min_size(at, vec2(width, 22.0));
    if today {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(11), theme.accent());
    }
    ui.painter()
        .galley(rect.center() - text.size() / 2.0, text, color);
}

/// The owner's note for a day, one muted line (`.ui-calendar-view__day-content`).
fn paint_note(ui: &Ui, theme: &Theme, note: &str, rect: Rect) {
    let font = theme.font(theme.tokens.font_size_xs, Weight::Regular);
    let text = galley(ui, note, font);
    ui.painter_at(rect)
        .galley(pos2(rect.min.x + 6.0, rect.min.y), text, theme.muted());
}

/// A bar's rectangle: its lane in the columns it covers.
fn bar_rect(origin: egui::Pos2, column_width: f32, segment: &Segment) -> Rect {
    #[allow(clippy::cast_precision_loss)] // Seven columns and a few lanes.
    let (column, span, lane) = (
        segment.column as f32,
        segment.span as f32,
        segment.lane as f32,
    );
    Rect::from_min_size(
        pos2(
            origin.x + column * column_width + 1.0,
            origin.y + lane * LANE,
        ),
        vec2(span * column_width - 2.0, EVENT_HEIGHT),
    )
}

/// Whether a bar covers the focused day: it is then in the Tab sequence.
fn covers(days: &[Date], segment: &Segment, focus: Date) -> bool {
    days[segment.column..segment.column + segment.span].contains(&focus)
}

/// The grid's frame, named by the period on show (RC-CALENDAR-VIEW-4.1).
fn grid_frame(ui: &mut Ui, run: &Run<'_>, size: egui::Vec2, title: &str) -> Rect {
    let (frame, response) = ui.allocate_exact_size(size, Sense::hover());
    let name = title.to_owned();
    response.widget_info(|| WidgetInfo::labeled(Role::Grid, true, &name));
    let radius = rusty_theme::radius(run.theme.tokens.radius);
    ui.painter().rect_filled(frame, radius, run.theme.canvas());
    frame
}

/// A column header, named by its weekday or day in full.
fn column_header(ui: &Ui, run: &Run<'_>, rect: Rect, name: &str, key: i64) {
    let response = ui.interact(rect, run.id.with(("weekday", key)), Sense::hover());
    let name = name.to_owned();
    response.widget_info(|| WidgetInfo::labeled(Role::ColumnHeader, true, &name));
}

/// The month view (RC-CALENDAR-VIEW-1.1, 2.3, 2.4).
pub(super) fn month(ui: &mut Ui, run: &mut Run<'_>, title: &str) {
    let theme = run.theme;
    let tokens = theme.tokens;
    let border = theme.border();
    let weeks = layout::month_weeks(run.focus, run.first_day);
    let month = run.focus.month_start(0);
    let width = ui.available_width();
    let column_width = width / 7.0;
    // `.ui-calendar-view__weekday { padding: 4px 6px }`: one line of small text.
    let header_height = 28.0;
    let draft = run.draft();
    let laid: Vec<_> = weeks
        .iter()
        .map(|days| {
            let (segments, lanes) = layout::layout_week(days, run.events, &run.placed, false);
            let visible = layout::visible_lanes(&segments, 7, run.max_events);
            let shown = lanes.min(visible);
            let crowded = segments.iter().any(|segment| segment.lane >= shown);
            let notes: Vec<Option<String>> = days
                .iter()
                .map(|day| run.note(*day, day.month_start(0) != month))
                .collect();
            let note_height = if notes.iter().any(Option::is_some) {
                NOTE_ROW
            } else {
                0.0
            };
            #[allow(clippy::cast_precision_loss)] // A few rows.
            let rows = (shown + usize::from(crowded)) as f32;
            // `.ui-calendar-view__day { min-height: 104px; padding-bottom: 4px }`.
            let height = (NUMBER_ROW + note_height + rows * LANE + 4.0).max(104.0);
            (segments, shown, crowded, notes, note_height, height)
        })
        .collect();
    let total = header_height + laid.iter().map(|week| week.5).sum::<f32>();
    let frame = grid_frame(ui, run, vec2(width, total), title);
    let painter = ui.painter().clone();
    let header = Rect::from_min_size(frame.min, vec2(width, header_height));
    painter.rect_filled(
        header,
        CornerRadius {
            nw: rusty_theme::radius(tokens.radius).nw,
            ne: rusty_theme::radius(tokens.radius).ne,
            sw: 0,
            se: 0,
        },
        theme.surface(),
    );
    let head_font = theme.font(tokens.font_size_sm, Weight::Strong);
    for (column, day) in weeks[0].iter().enumerate() {
        #[allow(clippy::cast_precision_loss)] // Seven columns.
        let left = frame.min.x + column as f32 * column_width;
        let rect = Rect::from_min_size(pos2(left, frame.min.y), vec2(column_width, header_height));
        let long = WEEKDAYS[day.weekday() as usize];
        column_header(ui, run, rect, long, i64::from(day.weekday()));
        let text = galley(ui, &long[..3], head_font.clone());
        ui.painter_at(rect).galley(
            pos2(left + 6.0, rect.center().y - text.size().y / 2.0),
            text,
            theme.muted(),
        );
    }
    painter.hline(
        frame.x_range(),
        header.max.y - 0.5,
        Stroke::new(1.0, border),
    );
    let mut top = header.max.y;
    for (days, (segments, shown, crowded, notes, note_height, height)) in weeks.iter().zip(&laid) {
        let row = Rect::from_min_size(pos2(frame.min.x, top), vec2(width, *height));
        // Cells first, so events sit over them.
        let mut cells = Vec::with_capacity(7);
        for (column, day) in days.iter().enumerate() {
            #[allow(clippy::cast_precision_loss)] // Seven columns.
            let left = row.min.x + column as f32 * column_width;
            let rect = Rect::from_min_size(pos2(left, row.min.y), vec2(column_width, row.height()));
            let outside = day.month_start(0) != month;
            if outside {
                ui.painter()
                    .rect_filled(rect, CornerRadius::ZERO, theme.surface());
            }
            let response = cell(ui, run, *day, rect);
            cells.push(response);
        }
        for (column, day) in days.iter().enumerate() {
            let rect = cells[column].rect;
            let outside = day.month_start(0) != month;
            paint_number(
                ui,
                &theme,
                *day,
                rect.min + vec2(4.0, 4.0),
                run.today == Some(*day),
                outside,
            );
            if let Some(note) = &notes[column] {
                paint_note(
                    ui,
                    &theme,
                    note,
                    Rect::from_min_size(
                        rect.min + vec2(0.0, NUMBER_ROW),
                        vec2(rect.width(), NOTE_ROW),
                    ),
                );
            }
        }
        let events_top = pos2(row.min.x, row.min.y + NUMBER_ROW + note_height);
        for segment in segments.iter().filter(|segment| segment.lane < *shown) {
            let drawn = Drawn {
                placed: segment.placed,
                rect: bar_rect(events_top, column_width, segment),
                shape: EventShape::Bar {
                    before: segment.before,
                    after: segment.after,
                },
                time: TimeText::Start,
                tab_stop: covers(days, segment, run.focus),
                key: (0, days[segment.column].days()),
            };
            event::show(ui, run, &drawn);
        }
        if *crowded {
            for (column, day) in days.iter().enumerate() {
                let hidden = layout::covering(segments, column)
                    .filter(|segment| segment.lane >= *shown)
                    .count();
                if hidden == 0 {
                    continue;
                }
                #[allow(clippy::cast_precision_loss)] // A few lanes.
                let y = events_top.y + *shown as f32 * LANE;
                let rect = Rect::from_min_size(
                    pos2(cells[column].rect.min.x + 4.0, y),
                    vec2(column_width - 8.0, EVENT_HEIGHT),
                );
                more(ui, run, *day, hidden, rect);
            }
        }
        if let Some(draft) = &draft
            && let Some(segment) = layout::preview_segment(days, draft, false)
        {
            let drawn = Drawn {
                placed: *draft,
                rect: bar_rect(events_top, column_width, &segment),
                shape: EventShape::Bar {
                    before: segment.before,
                    after: segment.after,
                },
                time: TimeText::Start,
                tab_stop: false,
                key: (9, 0),
            };
            event::paint_preview(ui, run, &drawn);
        }
        for (column, response) in cells.iter().enumerate() {
            if column > 0 {
                ui.painter().vline(
                    response.rect.min.x + 0.5,
                    response.rect.y_range(),
                    Stroke::new(1.0, border),
                );
            }
            if focus_visible(response) {
                paint_focus_inset(ui.painter(), response.rect, CornerRadius::ZERO, &theme);
            }
        }
        if top > header.max.y {
            ui.painter()
                .hline(row.x_range(), row.min.y + 0.5, Stroke::new(1.0, border));
        }
        top += height;
    }
    let radius = rusty_theme::radius(tokens.radius);
    ui.painter()
        .rect_stroke(frame, radius, Stroke::new(1.0, border), StrokeKind::Inside);
}

/// A crowded day's `+n more` button, opening every event of the day (RC-CALENDAR-VIEW-2.4).
fn more(ui: &mut Ui, run: &mut Run<'_>, day: Date, hidden: usize, rect: Rect) {
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    let response = child.add(
        Button::new(strings::more_events(hidden))
            .variant(Variant::Ghost)
            .size(Size::Xs)
            .tab_stop(day == run.focus),
    );
    if response.has_focus()
        && let Some(next) = run.day_key(ui)
    {
        run.move_focus(ui, next);
    }
    let _ = Popover::new(("calendar-more", day.days()))
        .title(day_name(day))
        .show_close_button(true)
        .show(&response, |ui, _close| {
            // Listed only while open.
            let listed = layout::day_events(day, run.events, &run.placed);
            // `.ui-calendar-view__more-list { gap: 4px; min-width: 220px }`.
            ui.spacing_mut().item_spacing.y = 4.0;
            for placed in &listed {
                let (rect, _) = ui.allocate_exact_size(vec2(220.0, EVENT_HEIGHT), Sense::hover());
                let drawn = Drawn {
                    placed: *placed,
                    rect,
                    shape: EventShape::List,
                    time: TimeText::Start,
                    tab_stop: true,
                    key: (2, day.days()),
                };
                event::show(ui, run, &drawn);
            }
        });
}

/// The week and day views: a header of days, their all-day bars, and a time grid of 40 pixel
/// hours (RC-CALENDAR-VIEW-1.2, 1.7, 2.5).
pub(super) fn week(ui: &mut Ui, run: &mut Run<'_>, title: &str) {
    let theme = run.theme;
    let tokens = theme.tokens;
    let border = theme.border();
    let days = if run.view == CalendarViewKind::Day {
        vec![run.focus]
    } else {
        layout::week_days(run.focus, run.first_day)
    };
    let width = ui.available_width();
    #[allow(clippy::cast_precision_loss)] // Seven columns at most.
    let column_width = (width - GUTTER) / days.len() as f32;
    let header_height = 30.0;
    let (segments, lanes) = layout::layout_week(&days, run.events, &run.placed, true);
    let notes: Vec<Option<String>> = days.iter().map(|day| run.note(*day, false)).collect();
    let note_height = if notes.iter().any(Option::is_some) {
        NOTE_ROW
    } else {
        0.0
    };
    // `.ui-calendar-view__all-day { min-height: 24px; padding: 2px 0; gap: 2px }`.
    #[allow(clippy::cast_precision_loss)] // A few lanes.
    let all_day_height = (lanes as f32 * LANE + 2.0).max(24.0) + note_height;
    let total = header_height + all_day_height + TIMED_HEIGHT;
    let frame = grid_frame(ui, run, vec2(width, total), title);
    let header = Rect::from_min_size(frame.min, vec2(width, header_height));
    let radius = rusty_theme::radius(tokens.radius);
    ui.painter().rect_filled(
        header,
        CornerRadius {
            nw: radius.nw,
            ne: radius.ne,
            sw: 0,
            se: 0,
        },
        theme.surface(),
    );
    let all_day_top = header.max.y;
    let timed_top = all_day_top + all_day_height;
    let column_left = |column: usize| {
        #[allow(clippy::cast_precision_loss)] // Seven columns at most.
        let left = frame.min.x + GUTTER + column as f32 * column_width;
        left
    };
    // Column headers: the short weekday and the day of the month, named by the day in full.
    let head_font = theme.font(tokens.font_size_sm, Weight::Strong);
    for (column, day) in days.iter().enumerate() {
        let rect = Rect::from_min_size(
            pos2(column_left(column), frame.min.y),
            vec2(column_width, header_height),
        );
        column_header(ui, run, rect, &day_name(*day), day.days());
        let today = run.today == Some(*day);
        let color = if today {
            theme.accent_ink()
        } else {
            theme.muted()
        };
        let text = galley(ui, day.weekday_name(), head_font.clone());
        let text_width = text.size().x;
        ui.painter_at(rect).galley(
            pos2(rect.min.x + 6.0, rect.center().y - text.size().y / 2.0),
            text,
            color,
        );
        paint_number(
            ui,
            &theme,
            *day,
            pos2(rect.min.x + 6.0 + text_width + 4.0, rect.center().y - 11.0),
            today,
            false,
        );
    }
    // Cells over the all-day area and the time grid, then the bars and the blocks over them.
    let mut cells = Vec::with_capacity(days.len());
    for (column, day) in days.iter().enumerate() {
        let rect = Rect::from_min_max(
            pos2(column_left(column), all_day_top),
            pos2(column_left(column) + column_width, frame.max.y),
        );
        cells.push(cell(ui, run, *day, rect));
    }
    // The gutter: `All day`, and the hours at their share of the day.
    let small = theme.font(tokens.font_size_xs, Weight::Regular);
    let label = galley(ui, strings::ALL_DAY, small.clone());
    ui.painter_at(Rect::from_min_size(
        pos2(frame.min.x, all_day_top),
        vec2(GUTTER, all_day_height),
    ))
    .galley(
        pos2(frame.min.x + 4.0, all_day_top + 4.0),
        label,
        theme.muted(),
    );
    let hour_height = TIMED_HEIGHT / 24.0;
    for hour in 0..24u32 {
        #[allow(clippy::cast_precision_loss)] // 24 hours.
        let y = timed_top + hour as f32 * hour_height;
        ui.painter().hline(
            frame.min.x + GUTTER..=frame.max.x,
            y + 0.5,
            Stroke::new(1.0, border),
        );
        let text = galley(ui, layout::format_hour(hour), small.clone());
        ui.painter()
            .galley(pos2(frame.min.x + 4.0, y + 1.0), text, theme.muted());
    }
    for (column, note) in notes.iter().enumerate() {
        if let Some(note) = note {
            paint_note(
                ui,
                &theme,
                note,
                Rect::from_min_size(
                    pos2(column_left(column), all_day_top + 2.0),
                    vec2(column_width, NOTE_ROW),
                ),
            );
        }
    }
    let bars_top = pos2(frame.min.x + GUTTER, all_day_top + 2.0 + note_height);
    for segment in &segments {
        let drawn = Drawn {
            placed: segment.placed,
            rect: bar_rect(bars_top, column_width, segment),
            shape: EventShape::Bar {
                before: segment.before,
                after: segment.after,
            },
            time: TimeText::None,
            tab_stop: covers(&days, segment, run.focus),
            key: (1, days[segment.column].days()),
        };
        event::show(ui, run, &drawn);
    }
    let scale = TIMED_HEIGHT / DAY_MINUTES;
    let block_rect = |column: usize, block: &layout::Block| {
        let left = column_left(column) + block.left * column_width;
        Rect::from_min_size(
            pos2(left, timed_top + block.top * scale),
            vec2(block.width * column_width - 1.0, block.height * scale),
        )
    };
    for (column, day) in days.iter().enumerate() {
        for block in layout::layout_day(*day, &run.placed, run.min_minutes) {
            let drawn = Drawn {
                placed: block.placed,
                rect: block_rect(column, &block),
                shape: EventShape::Block {
                    before: block.before,
                    after: block.after,
                },
                time: TimeText::Range,
                tab_stop: *day == run.focus,
                key: (3, day.days()),
            };
            event::show(ui, run, &drawn);
        }
    }
    // Where a dragged event would land, packed with nothing.
    if let Some(draft) = run.draft() {
        if let Some(segment) = layout::preview_segment(&days, &draft, true) {
            let drawn = Drawn {
                placed: draft,
                rect: bar_rect(bars_top, column_width, &segment),
                shape: EventShape::Bar {
                    before: segment.before,
                    after: segment.after,
                },
                time: TimeText::None,
                tab_stop: false,
                key: (9, 0),
            };
            event::paint_preview(ui, run, &drawn);
        }
        for (column, day) in days.iter().enumerate() {
            if let Some(block) = layout::preview_block(*day, &draft, run.min_minutes) {
                let drawn = Drawn {
                    placed: draft,
                    rect: block_rect(column, &block),
                    shape: EventShape::Block {
                        before: block.before,
                        after: block.after,
                    },
                    time: TimeText::Range,
                    tab_stop: false,
                    key: (9, 1),
                };
                event::paint_preview(ui, run, &drawn);
            }
        }
    }
    let painter = ui.painter();
    painter.hline(
        frame.x_range(),
        header.max.y - 0.5,
        Stroke::new(1.0, border),
    );
    painter.hline(frame.x_range(), timed_top - 0.5, Stroke::new(1.0, border));
    for column in 0..days.len() {
        painter.vline(
            column_left(column) + 0.5,
            frame.y_range(),
            Stroke::new(1.0, border),
        );
    }
    for response in &cells {
        if focus_visible(response) {
            paint_focus_inset(painter, response.rect, CornerRadius::ZERO, &theme);
        }
    }
    painter.rect_stroke(frame, radius, Stroke::new(1.0, border), StrokeKind::Inside);
}
