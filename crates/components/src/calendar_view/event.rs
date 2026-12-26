//! One event's button: its name, press, menu, drags and key steps, and its drawing
//! (`calendar-event.tsx`, `calendar-event-handles.tsx`, `calendar-event-menu.tsx`).

use egui::{
    Color32, CornerRadius, Key, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo,
    pos2, vec2,
};
use rusty_theme::{Theme, Weight};

use super::layout::{self, DAY, Part, Placed, STEP_MINUTES, Segment};
use super::{
    CalendarChangeKind, CalendarDragMode, CalendarEvent, CalendarEventChange, CalendarMenuAction,
    Drag, Run,
};
use crate::common::access::Describe as _;
use crate::{
    Date,
    common::{dashed_rect, focus_visible, paint_focus_halo},
    fit::hold_arrows,
    strings,
};

/// Where an event is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum EventShape {
    /// A bar across days, in a month cell or a week's all-day area.
    Bar,
    /// A block on a time grid.
    Block,
    /// A row of a crowded day's list.
    List,
    /// A row of an agenda day.
    Agenda,
}

impl EventShape {
    /// Changes by drag and key: on the grids only, never in a list or the agenda.
    pub fn changes(self) -> bool {
        matches!(self, Self::Bar | Self::Block)
    }
}

/// The time an event shows before its title.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TimeText {
    /// None: a week's bars.
    None,
    /// The start, in the month view and a crowded day's list.
    Start,
    /// The time range, on a time grid.
    Range,
    /// The range, the days, or `All day`, in the agenda.
    Agenda,
}

/// One drawing of an event.
pub(super) struct Drawn {
    pub placed: Placed,
    pub rect: Rect,
    pub shape: EventShape,
    /// Goes on before what is drawn, and after it.
    pub ends: (bool, bool),
    pub time: TimeText,
    /// In the Tab sequence: the focused day's events, and every listed one.
    pub tab_stop: bool,
    /// The first day it is drawn on, in its week, day or list.
    pub day: Date,
}

impl Drawn {
    /// A bar of `segment` over the run of `days`, at `rect`.
    pub fn bar(
        segment: &Segment,
        days: &[Date],
        rect: Rect,
        time: TimeText,
        tab_stop: bool,
    ) -> Self {
        let first = days.get(segment.column).copied();
        Self {
            placed: segment.placed,
            rect,
            shape: EventShape::Bar,
            ends: (segment.before, segment.after),
            time,
            tab_stop,
            day: first.unwrap_or(segment.placed.start_day),
        }
    }
}

/// The text shown before the title.
fn time_text(placed: &Placed, time: TimeText) -> Option<String> {
    match time {
        TimeText::Agenda => Some(if placed.all_day && placed.start_day == placed.end_day {
            strings::ALL_DAY.to_owned()
        } else {
            layout::format_when(placed)
        }),
        _ if placed.all_day => None,
        TimeText::None => None,
        TimeText::Start => Some(layout::format_time(layout::time_of(placed.start).minute)),
        TimeText::Range => Some(layout::format_when(placed)),
    }
}

/// Whether an event or edge that is no tab stop takes focus all the same: it has it, as an event of
/// a neighbouring month's day, or assistive technology asks for it.
fn takes_focus(ui: &Ui, id: egui::Id) -> bool {
    let asked =
        ui.input(|input| input.has_accesskit_action_request(id, egui::accesskit::Action::Focus));
    if asked {
        ui.memory_mut(|memory| memory.request_focus(id));
    }
    asked || ui.memory(|memory| memory.has_focus(id))
}

/// Draws one event and handles its press, menu, drags and keys.
pub(super) fn show(ui: &Ui, run: &mut Run<'_>, drawn: &Drawn) -> Response {
    let id = run.event_id(drawn);
    let events = run.events;
    let Some(event) = events.get(drawn.placed.index) else {
        return ui.interact(drawn.rect, id, Sense::hover());
    };
    let changes = drawn.shape.changes();
    let movable = changes
        && run.drag_mode == CalendarDragMode::Move
        && run.may(event, CalendarChangeKind::Move);
    let resizable = changes && run.may(event, CalendarChangeKind::Resize);
    let mut sense = crate::common::stop_sense(drawn.tab_stop || takes_focus(ui, id));
    if movable {
        sense |= Sense::DRAG;
    }
    let response = crate::common::drag::primary(crate::common::press::once(
        ui.interact(drawn.rect, id, sense),
    ));
    response.describe(&|| {
        let when = layout::format_when(&drawn.placed);
        WidgetInfo::labeled(
            Role::Button,
            true,
            strings::calendar_event(&event.title, &when),
        )
    });
    let refocus = run.refocus.clone();
    let covers_focus =
        drawn.placed.start_day <= run.focus && run.focus <= drawn.placed.end_day && drawn.tab_stop;
    if covers_focus && refocus == Some((event.id.clone(), Part::Body)) && !run.refocused {
        response.request_focus();
        run.refocused = true;
    }

    let vertical = drawn.shape == EventShape::Block;
    let edges = if resizable {
        let refocus = refocus.as_ref().filter(|_| covers_focus);
        edge_handles(ui, run, drawn, (id, event), refocus)
    } else {
        Vec::new()
    };

    // Drags of the body or an edge (RC-CALENDAR-VIEW-6.2).
    let mut just_dragged = false;
    let mut handles: Vec<(Part, &Response)> =
        edges.iter().map(|(part, edge)| (*part, edge)).collect();
    if movable {
        handles.push((Part::Body, &response));
    }
    for (part, handle) in handles {
        just_dragged |= follow_drag(ui, run, event, (part, handle), vertical);
    }
    if run.memory.abandoned && response.drag_stopped() {
        just_dragged = true;
    }

    // Keys: steps on a focused movable event or edge, else the day keys (RC-CALENDAR-VIEW-6.3).
    let mut stepped = None;
    for (part, handle) in edges
        .iter()
        .map(|(part, edge)| (*part, edge))
        .chain(std::iter::once((Part::Body, &response)))
    {
        if !handle.has_focus() {
            continue;
        }
        let steps = part != Part::Body || movable;
        if steps {
            hold_arrows(ui, handle);
            if let Some((days, minutes)) = step_keys(ui, vertical) {
                stepped = Some((part, days, minutes));
            }
        } else if (changes || drawn.shape == EventShape::List)
            && let Some(next) = run.day_key(ui)
        {
            run.move_focus(ui, next);
        }
    }
    if let Some((part, days, minutes)) = stepped {
        step(run, event, part, (days, minutes));
    }

    // A press, Enter or Space; a press gives the event focus (RC-CALENDAR-VIEW-2.2, 4.2).
    if response.clicked() && !just_dragged {
        response.request_focus();
        run.out.action = Some(event.id.clone());
    }

    run.note_focus(drawn, Part::Body, &response);
    for (part, edge) in &edges {
        run.note_focus(drawn, *part, edge);
    }

    // The menu (RC-CALENDAR-VIEW-5.1).
    if run.has_menu(event) {
        // The entries are built only while the menu shows.
        let chosen = crate::menu::context_menu_keyed(&response, response.has_focus(), |menu| {
            crate::menu::name_menu(menu, &crate::strings::event_actions(&event.title));
            crate::menu_entries::show_entries(menu, &run.menu_entries(event))
        })
        .flatten();
        if let Some(action) = chosen {
            run.out.menu_action = Some(CalendarMenuAction {
                event: event.id.clone(),
                action,
            });
        }
    }

    let dragging = run
        .memory
        .drag
        .as_ref()
        .is_some_and(|drag| drag.event == event.id && drag.moved);
    let look = Look {
        hovered: response.hovered(),
        focused: focus_visible(&response),
        dragging,
    };
    paint(ui, run, drawn, look, false);
    for (_, edge) in &edges {
        if focus_visible(edge) {
            paint_focus_halo(ui.painter(), edge.rect, CornerRadius::ZERO, &run.theme);
        }
    }
    if movable {
        let cursor = if dragging {
            egui::CursorIcon::Grabbing
        } else {
            egui::CursorIcon::Grab
        };
        return response.on_hover_cursor(cursor);
    }
    response
}

/// The days and minutes a plain arrow steps: a day sideways; 15 minutes on a time grid or a week
/// on a bar up and down.
fn step_keys(ui: &Ui, vertical: bool) -> Option<(i64, i64)> {
    ui.input(|input| {
        if !input.modifiers.is_none() {
            return None;
        }
        let sideways = i64::from(input.key_pressed(Key::ArrowRight))
            - i64::from(input.key_pressed(Key::ArrowLeft));
        let down = i64::from(input.key_pressed(Key::ArrowDown))
            - i64::from(input.key_pressed(Key::ArrowUp));
        if sideways != 0 {
            Some((sideways, 0))
        } else if down != 0 {
            Some(if vertical {
                (0, down * STEP_MINUTES)
            } else {
                (down * 7, 0)
            })
        } else {
            None
        }
    })
}

/// Paints a preview of where a dragged event would land, hidden from assistive technology.
pub(super) fn paint_preview(ui: &Ui, run: &Run<'_>, drawn: &Drawn) {
    paint(ui, run, drawn, Look::default(), true);
}

/// The states an event is drawn in.
#[derive(Clone, Copy, Debug, Default)]
struct Look {
    hovered: bool,
    focused: bool,
    dragging: bool,
}

/// Draws an event (`.ui-calendar-view__event`).
fn paint(ui: &Ui, run: &Run<'_>, drawn: &Drawn, look: Look, preview: bool) {
    let theme = &run.theme;
    let tokens = theme.tokens;
    let Some(event) = run.events.get(drawn.placed.index) else {
        return;
    };
    let rect = drawn.rect;
    let mut painter = ui.painter_at(rect.expand(2.0));
    if look.dragging {
        painter.set_opacity(tokens.dragging_opacity);
    }
    let canvas = theme.canvas();
    let tone = match event.tone {
        crate::Tone::Neutral => theme.border_strong(),
        other @ (crate::Tone::Info
        | crate::Tone::Success
        | crate::Tone::Warning
        | crate::Tone::Danger) => other.color(theme),
    };
    let fill_tone = match event.tone {
        crate::Tone::Neutral => theme.border_strong(),
        other @ (crate::Tone::Info
        | crate::Tone::Success
        | crate::Tone::Warning
        | crate::Tone::Danger) => other.fill(theme),
    };
    let mut fill = Theme::mix(canvas, fill_tone, tokens.tint);
    if look.hovered && !preview {
        // `[data-hovered] { filter: brightness(0.96) }`.
        fill = Theme::mix(fill, Color32::BLACK, 0.04);
    }
    let (before, after) = drawn.ends;
    let radius = rusty_theme::radius(tokens.radius_sm);
    let corner = CornerRadius {
        nw: if before { 0 } else { radius.nw },
        sw: if before { 0 } else { radius.sw },
        ne: if after { 0 } else { radius.ne },
        se: if after { 0 } else { radius.se },
    };
    let block = drawn.shape == EventShape::Block;
    painter.rect_filled(rect, corner, fill);
    if block {
        // `border: 1px solid var(--ref-canvas)`.
        painter.rect_stroke(rect, corner, Stroke::new(1.0, canvas), StrokeKind::Inside);
    }
    // `border-inline-start: 3px solid var(--ref-tone)`, none on a bar that started earlier.
    let mut text_left = rect.min.x;
    if !before || block || drawn.shape == EventShape::Agenda {
        let stripe = Rect::from_min_size(rect.min, vec2(3.0, rect.height()));
        painter.rect_filled(
            stripe,
            CornerRadius {
                nw: corner.nw,
                sw: corner.sw,
                ne: 0,
                se: 0,
            },
            tone,
        );
        text_left += 3.0;
    }
    let time = time_text(&drawn.placed, drawn.time);
    let muted = theme.muted();
    let text = theme.text();
    match drawn.shape {
        EventShape::Block => {
            // `padding: 1px 4px; font-size: xs; line-height: 1rem`, time above the title.
            let font = theme.font(tokens.font_size_xs, Weight::Regular);
            let width = rect.max.x - text_left - 8.0;
            let mut top = rect.min.y + 1.0;
            // The outer pixel is the edge that parts events; a line that does not fit whole is
            // left out, but for the first.
            let inside = rect.shrink(1.0);
            let clip = ui.painter_at(inside);
            for (line, color) in [(time.as_deref(), muted), (Some(event.title.as_str()), text)] {
                let Some(line) = line else { continue };
                let mut galley = wrapped(ui, line, font.clone(), color, width);
                let room = inside.max.y - top;
                if galley.size().y > room {
                    let first = galley.rows.first().map_or(1.0, |row| row.height());
                    let lines = (room / first.max(1.0) + 0.01) as usize;
                    if lines == 0 && top > inside.min.y + 1.0 {
                        break;
                    }
                    galley = cut(ui, line, font.clone(), color, width, lines.max(1));
                }
                let height = galley.size().y;
                clip.galley(pos2(text_left + 4.0, top), galley, color);
                top += height;
            }
        }
        EventShape::Agenda => {
            // `grid-template-columns: minmax(0, 11rem) 1fr; gap: 12px; padding: 4px 8px`.
            let font = theme.font(tokens.font_size_sm, Weight::Regular);
            let time_width = (rect.width() * 0.4).min(176.0);
            let left = text_left + 8.0;
            if let Some(time) = time {
                let galley = wrapped(ui, &time, font.clone(), muted, time_width);
                painter.galley(pos2(left, rect.min.y + 4.0), galley, muted);
            }
            let title_left = left + time_width + 12.0;
            let galley = wrapped(ui, &event.title, font, text, rect.max.x - 8.0 - title_left);
            painter.galley(pos2(title_left, rect.min.y + 4.0), galley, text);
        }
        EventShape::Bar | EventShape::List => {
            // `padding: 0 6px; gap: 4px; font-size: sm`, one line cut at the end.
            let font = theme.font(tokens.font_size_sm, Weight::Regular);
            let mut left = text_left + 6.0;
            let clip = ui.painter_at(rect);
            if let Some(time) = time {
                let galley = crate::common::galley(ui, &time, font.clone());
                let width = galley.size().x;
                clip.galley(
                    pos2(left, rect.center().y - galley.size().y / 2.0),
                    galley,
                    muted,
                );
                left += width + 4.0;
            }
            let galley =
                crate::fit::one_line(ui, &event.title, font, text, rect.max.x - 6.0 - left).0;
            clip.galley(
                pos2(left, rect.center().y - galley.size().y / 2.0),
                galley,
                text,
            );
        }
    }
    if preview {
        // `[data-preview] { outline: 2px dashed var(--ref-accent); outline-offset: -2px }`.
        let stroke = Stroke::new(2.0, theme.accent());
        painter.extend(dashed_rect(rect.shrink(1.0), corner, stroke, 4.0, 3.0));
    } else if look.focused {
        paint_focus_halo(ui.painter(), rect, radius, theme);
    }
}

/// `text` wrapped to `width`.
fn wrapped(
    ui: &Ui,
    text: &str,
    font: egui::FontId,
    color: Color32,
    width: f32,
) -> std::sync::Arc<egui::Galley> {
    ui.fonts_mut(|fonts| fonts.layout(text.to_owned(), font, color, width.max(1.0)))
}

/// `text` wrapped to `width`, its first `lines` lines.
fn cut(
    ui: &Ui,
    text: &str,
    font: egui::FontId,
    color: Color32,
    width: f32,
    lines: usize,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple(text.to_owned(), font, color, width.max(1.0));
    job.wrap.max_rows = lines;
    // CSS cuts the text without a mark.
    job.wrap.overflow_character = None;
    ui.fonts_mut(|fonts| fonts.layout_job(job))
}

/// Minutes in a day, as drawn on a time grid.
pub(super) const DAY_MINUTES: f32 = DAY as f32;

/// The invisible targets over an event's ends that resize it, never meeting
/// (RC-CALENDAR-VIEW-6.1); the one `refocus` names takes focus.
fn edge_handles(
    ui: &Ui,
    run: &mut Run<'_>,
    drawn: &Drawn,
    (id, event): (egui::Id, &CalendarEvent),
    refocus: Option<&(String, Part)>,
) -> Vec<(Part, Response)> {
    let (before, after) = drawn.ends;
    let vertical = drawn.shape == EventShape::Block;
    let rect = drawn.rect;
    let reach = if vertical {
        (rect.height() * 0.25).min(6.0)
    } else {
        (rect.width() * 0.25).min(6.0)
    };
    let start_edge = run.drag_mode == CalendarDragMode::Resize && !before;
    let mut edges = Vec::new();
    for (part, wanted) in [(Part::Start, start_edge), (Part::End, !after)] {
        if !wanted {
            continue;
        }
        let edge = match (vertical, part) {
            (true, Part::Start) => Rect::from_min_size(rect.min, vec2(rect.width(), reach)),
            (true, _) => Rect::from_min_max(pos2(rect.min.x, rect.max.y - reach), rect.max),
            (false, Part::Start) => Rect::from_min_size(rect.min, vec2(reach, rect.height())),
            (false, _) => Rect::from_min_max(pos2(rect.max.x - reach, rect.min.y), rect.max),
        };
        let edge_id = id.with(part);
        let edge_sense = if drawn.tab_stop || takes_focus(ui, edge_id) {
            Sense::FOCUSABLE | Sense::DRAG
        } else {
            Sense::DRAG
        };
        let cursor = if vertical {
            egui::CursorIcon::ResizeVertical
        } else {
            egui::CursorIcon::ResizeHorizontal
        };
        let edge_response = crate::common::drag::primary(ui.interact(edge, edge_id, edge_sense))
            .on_hover_cursor(cursor);
        let label = match part {
            Part::Start => strings::change_event_start(&event.title),
            Part::Body | Part::End => strings::change_event_end(&event.title),
        };
        edge_response.describe(&|| WidgetInfo::labeled(Role::Button, true, &label));
        if refocus == Some(&(event.id.clone(), part)) && !run.refocused {
            edge_response.request_focus();
            run.refocused = true;
        }
        edges.push((part, edge_response));
    }
    edges
}

/// Follows a drag of an event's body or edge (RC-CALENDAR-VIEW-6.2): says whether one ended
/// that moved.
fn follow_drag(
    ui: &Ui,
    run: &mut Run<'_>,
    event: &CalendarEvent,
    (part, handle): (Part, &Response),
    vertical: bool,
) -> bool {
    if handle.drag_started() && !run.memory.abandoned {
        let origin = crate::common::drag::origin(handle).unwrap_or(handle.rect.center());
        run.memory.drag = Some(Drag {
            event: event.id.clone(),
            part,
            source: event.when,
            origin: origin - run.cells_origin(),
            origin_day: run.day_at(origin),
            timed: vertical,
            moved: false,
            draft: event.when,
        });
    }
    let ours = |drag: &Drag| drag.event == event.id && drag.part == part;
    if handle.dragged()
        && let Some(now) = crate::common::layer::interact_pos(ui)
        && let Some(drag) = run.memory.drag.as_ref().filter(|drag| ours(drag))
    {
        // From the grid as it stands now: a page scrolled under the pointer moves the event too.
        let travel = now - run.cells_origin() - drag.origin;
        // `UIC-CALENDAR-VIEW-6.2`: a drag once the press travels 4 pixels.
        let moved = drag.moved || travel.length() >= 4.0;
        let day = run.day_at(now);
        let days = match (day, drag.origin_day) {
            (Some(day), Some(origin)) => Some(day.days() - origin.days()),
            _ => None,
        };
        let minutes = if drag.timed {
            // 40 pixels an hour: 10 pixels a step of 15 minutes.
            let steps = (travel.y / 10.0).round() as i64;
            steps * STEP_MINUTES
        } else {
            0
        };
        let draft = days.map(|days| layout::shifted(event, part, days, minutes));
        if let Some(drag) = run.memory.drag.as_mut() {
            drag.moved = moved;
            if moved && let Some(draft) = draft {
                drag.draft = draft;
            }
        }
    }
    if handle.drag_stopped()
        && let Some(drag) = run.memory.drag.take_if(|drag| ours(drag))
        && drag.moved
    {
        if drag.draft != drag.source {
            run.out.change = Some(CalendarEventChange {
                next: CalendarEvent {
                    when: drag.draft,
                    ..event.clone()
                },
                previous: event.clone(),
            });
        }
        return true;
    }
    false
}

/// Applies a key step of an event's part by `days` and `minutes`: the focused day follows once the
/// owner applies it (RC-CALENDAR-VIEW-6.3).
fn step(run: &mut Run<'_>, event: &CalendarEvent, part: Part, (days, minutes): (i64, i64)) {
    let when = layout::shifted(event, part, days, minutes);
    if when != event.when {
        let next = CalendarEvent {
            when,
            ..event.clone()
        };
        run.memory.step = Some(super::KeyStep {
            event: event.id.clone(),
            part,
            source: event.when,
        });
        run.out.change = Some(CalendarEventChange {
            next,
            previous: event.clone(),
        });
    }
}
