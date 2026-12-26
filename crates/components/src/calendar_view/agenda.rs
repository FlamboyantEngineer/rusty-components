//! The agenda: the days of a week or month that hold events, each a heading over its events
//! (`calendar-agenda.tsx`, RC-CALENDAR-VIEW-1.8).

use egui::{
    CornerRadius, Rect, Role, Sense, Shape, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2,
};
use rusty_theme::{Size, Weight};

use super::event::{self, Drawn, EventShape, TimeText};
use super::{AgendaRange, Run, layout};
use crate::common::access::Describe as _;
use crate::{Date, common::galley, date_time_field::day_name, strings};

/// Draws the agenda of the focused day's week or month.
pub(super) fn show(
    ui: &mut Ui,
    run: &mut Run<'_>,
    title: &str,
    range: AgendaRange,
    empty_days: bool,
) {
    let theme = run.theme;
    let tokens = theme.tokens;
    let border = theme.border();
    let days: Vec<Date> = match range {
        AgendaRange::Week => layout::week_days(run.focus, run.first_day).to_vec(),
        AgendaRange::Month => {
            let first = run.focus.month_start(0);
            let count = first.month_start(1).days() - first.days();
            (0..count).map(|offset| first.add_days(offset)).collect()
        }
    };
    let listed: Vec<(Date, Vec<layout::Placed>)> = days
        .iter()
        .map(|day| (*day, layout::day_events(*day, run.events, &run.placed)))
        .filter(|(_, events)| empty_days || !events.is_empty())
        .collect();
    let width = ui.available_width();
    let background = ui.painter().add(Shape::Noop);
    let top = ui.cursor().min.y;
    let left = ui.cursor().min.x;
    let group = ui.interact(
        Rect::from_min_size(pos2(left, top), vec2(width, 1.0)),
        run.id.with("agenda"),
        Sense::hover(),
    );
    let name = title.to_owned();
    group.describe(&|| WidgetInfo::labeled(Role::Group, true, &name));
    let members = crate::common::access::Members::of(ui);
    let previous_spacing = ui.spacing().item_spacing;
    ui.spacing_mut().item_spacing.y = 0.0;
    if listed.iter().all(|(_, events)| events.is_empty()) {
        // `.ui-calendar-view__agenda-empty { padding: 24px 10px; text-align: center }`.
        let text = galley(
            ui,
            strings::NO_EVENTS,
            theme.font(tokens.font_size_md, Weight::Regular),
        );
        let (rect, response) =
            ui.allocate_exact_size(vec2(width, text.size().y + 48.0), Sense::hover());
        response.describe(&|| WidgetInfo::labeled(Role::Label, true, strings::NO_EVENTS));
        ui.painter()
            .galley(rect.center() - text.size() / 2.0, text, theme.muted());
    }
    let heading_font = theme.font(tokens.font_size_sm, Weight::Strong);
    let row_font = theme.font(tokens.font_size_sm, Weight::Regular);
    let mut first = true;
    for (day, events) in &listed {
        if !first {
            let y = ui.cursor().min.y;
            ui.painter()
                .hline(left..=left + width, y + 0.5, Stroke::new(1.0, border));
        }
        first = false;
        // `.ui-calendar-view__agenda-heading { padding: 6px 10px }`.
        let name = day_name(*day);
        let text = galley(ui, &name, heading_font.clone());
        let (rect, heading) =
            ui.allocate_exact_size(vec2(width, text.size().y + 12.0), Sense::hover());
        ui.painter()
            .rect_filled(rect, CornerRadius::ZERO, theme.surface());
        let color = if run.today == Some(*day) {
            theme.accent_ink()
        } else {
            theme.muted()
        };
        ui.painter()
            .galley(pos2(rect.min.x + 10.0, rect.min.y + 6.0), text, color);
        heading.describe(&|| WidgetInfo::labeled(Role::Heading, true, &name));
        if let Some(note) = run.note(*day, false) {
            let text = galley(ui, &note, theme.font(tokens.font_size_xs, Weight::Regular));
            let (rect, _) =
                ui.allocate_exact_size(vec2(width, text.size().y + 4.0), Sense::hover());
            ui.painter().galley(
                pos2(rect.min.x + 10.0, rect.min.y + 4.0),
                text,
                theme.muted(),
            );
        }
        if events.is_empty() {
            continue;
        }
        // `.ui-calendar-view__agenda-events { gap: 2px; padding: 4px 6px 6px }`.
        ui.add_space(4.0);
        for placed in events {
            let Some(title) = run.events.get(placed.index).map(|event| &event.title) else {
                continue;
            };
            let inner = width - 12.0;
            let time_width = (inner * 0.4).min(176.0);
            let title_width = inner - 3.0 - 16.0 - time_width - 12.0;
            let height = ui.fonts_mut(|fonts| {
                fonts
                    .layout(
                        title.clone(),
                        row_font.clone(),
                        theme.text(),
                        title_width.max(1.0),
                    )
                    .size()
                    .y
            });
            let row_height = (height + 8.0).max(Size::Sm.control_height(tokens));
            let (rect, _) = ui.allocate_exact_size(vec2(width, row_height + 2.0), Sense::hover());
            let rect = Rect::from_min_size(rect.min + vec2(6.0, 0.0), vec2(inner, row_height));
            let drawn = Drawn {
                placed: *placed,
                rect,
                shape: EventShape::Agenda,
                ends: (placed.start_day < *day, placed.end_day > *day),
                time: TimeText::Agenda,
                tab_stop: true,
                day: *day,
            };
            event::show(ui, run, &drawn);
        }
        ui.add_space(4.0);
    }
    ui.spacing_mut().item_spacing = previous_spacing;
    let frame = Rect::from_min_max(pos2(left, top), pos2(left + width, ui.cursor().min.y));
    members.join(&ui.interact(frame, group.id, Sense::hover()));
    let radius = rusty_theme::radius(tokens.radius);
    ui.painter().set(
        background,
        Shape::rect_filled(frame, radius, theme.canvas()),
    );
    ui.painter()
        .rect_stroke(frame, radius, Stroke::new(1.0, border), StrokeKind::Inside);
}
