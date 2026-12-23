//! Calendar view: events on a month, week or day grid or in an agenda, with a toolbar that moves
//! by the view's period; events are pressed, opened in a menu, and moved or resized by pointer
//! and keyboard, the owner applying each change (`specs/CALENDAR-VIEW.md`).

mod agenda;
mod event;
mod grid;
mod layout;

use std::collections::HashMap;

use egui::{Id, Pos2, Rect, Response, Role, Sense, Ui, Vec2, WidgetInfo, accesskit::Live, vec2};
use rusty_theme::{Size, Theme, Weight};

use crate::{
    Button, Date, Glyph, MenuEntry, SegmentedChoice, Tone, common::live_region,
    date_time_field::day_name, strings,
};
use event::{Drawn, EventShape};
use layout::{Part, Placed};

/// The first day the calendar plans for (`UIC-CALENDAR-VIEW-1.6`).
fn earliest() -> Date {
    Date::new(2, 1, 1).unwrap_or_else(|| Date::from_days(0))
}

/// The last day the calendar plans for.
fn latest() -> Date {
    Date::new(9998, 12, 31).unwrap_or_else(|| Date::from_days(0))
}

/// A day and a time of day: wall-clock time in the owner's zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CalendarTime {
    /// The day.
    pub date: Date,
    /// Minutes since the day's start, 0 to 1439.
    pub minute: u32,
}

impl CalendarTime {
    /// `hour`:`minute` on `date`, at the latest its last minute.
    pub fn new(date: Date, hour: u32, minute: u32) -> Self {
        Self {
            date,
            minute: hour.saturating_mul(60).saturating_add(minute).min(1439),
        }
    }
}

/// When an event happens (RC-CALENDAR-VIEW-2.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CalendarWhen {
    /// Whole days, `first` to `last` included; a `last` before `first` reads as `first`.
    AllDay {
        /// Its first day.
        first: Date,
        /// Its last day.
        last: Date,
    },
    /// From `start` to `end`, excluded; an `end` before `start` reads as `start`.
    Timed {
        /// Its start.
        start: CalendarTime,
        /// Its end.
        end: CalendarTime,
    },
}

/// One event (`CalendarViewEvent`, RC-CALENDAR-VIEW-2.1).
#[derive(Clone, Debug, PartialEq)]
pub struct CalendarEvent {
    /// The event's key, which presses, menus and changes report.
    pub id: String,
    /// Its title.
    pub title: String,
    /// When it happens.
    pub when: CalendarWhen,
    /// Its emphasis.
    pub tone: Tone,
    /// Never changes by drag, key or the Edit entry.
    pub read_only: bool,
}

impl CalendarEvent {
    /// An all-day event from `first` to `last`.
    pub fn all_day(
        id: impl Into<String>,
        title: impl Into<String>,
        first: Date,
        last: Date,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            when: CalendarWhen::AllDay { first, last },
            tone: Tone::Neutral,
            read_only: false,
        }
    }

    /// A timed event from `start` to `end`.
    pub fn timed(
        id: impl Into<String>,
        title: impl Into<String>,
        start: CalendarTime,
        end: CalendarTime,
    ) -> Self {
        Self {
            when: CalendarWhen::Timed { start, end },
            ..Self::all_day(id, title, start.date, start.date)
        }
    }

    /// A timed event of an hour from `start`, as one given no end.
    pub fn at(id: impl Into<String>, title: impl Into<String>, start: CalendarTime) -> Self {
        let end = layout::time_of(layout::instant(start) + 60);
        Self::timed(id, title, start, end)
    }

    /// The event's tone.
    #[must_use]
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// Never changes.
    #[must_use]
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }
}

/// The calendar's views (RC-CALENDAR-VIEW-1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CalendarViewKind {
    /// A grid of the focused day's month: the default.
    #[default]
    Month,
    /// The focused day's week, with a time grid.
    Week,
    /// The focused day alone, with a time grid.
    Day,
    /// The days of the focused day's week or month that hold events, listed.
    Agenda,
}

impl CalendarViewKind {
    /// Every view, in the toolbar's order.
    pub const ALL: [Self; 4] = [Self::Month, Self::Week, Self::Day, Self::Agenda];

    /// The view's name in the toolbar.
    pub fn label(self) -> &'static str {
        match self {
            Self::Month => strings::MONTH,
            Self::Week => strings::WEEK,
            Self::Day => strings::DAY,
            Self::Agenda => strings::AGENDA,
        }
    }
}

/// The period an agenda lists (`agendaRange`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AgendaRange {
    /// The focused day's week: the default.
    #[default]
    Week,
    /// The focused day's month.
    Month,
}

/// What dragging an event does (`eventDragMode`, RC-CALENDAR-VIEW-6.1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CalendarDragMode {
    /// The event drags to move, and its end edge changes its end: the default.
    #[default]
    Move,
    /// Its start edge changes its start and its end edge its end; the event does not move.
    Resize,
}

/// A change the reader may make to an event (`canChangeEvent`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalendarChangeKind {
    /// The built-in Edit entry.
    Edit,
    /// Moving the whole event.
    Move,
    /// Changing its start or end.
    Resize,
}

/// One entry of an event's menu (`eventMenu`, RC-CALENDAR-VIEW-5.1).
#[derive(Clone, Debug, PartialEq)]
pub enum CalendarMenuEntry {
    /// The built-in Edit, shown while the event may be edited; reports `edit`.
    Edit,
    /// An entry of the owner's, shown as given.
    Entry(MenuEntry),
}

/// A change to one event, which the owner applies to its events (`onEventChange`).
#[derive(Clone, Debug, PartialEq)]
pub struct CalendarEventChange {
    /// The event as changed.
    pub next: CalendarEvent,
    /// The event as it was.
    pub previous: CalendarEvent,
}

/// A chosen menu entry (`onEventMenuAction`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarMenuAction {
    /// The event's key.
    pub event: String,
    /// The entry's key: `edit` for the built-in Edit.
    pub action: String,
}

/// The view on show and the focused day, which the owner keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CalendarViewState {
    /// The view chosen.
    pub view: CalendarViewKind,
    /// The focused day; the view shows the period around it.
    pub date: Date,
}

impl CalendarViewState {
    /// The month view around `date`.
    pub fn new(date: Date) -> Self {
        Self {
            view: CalendarViewKind::Month,
            date,
        }
    }
}

/// A day, as the owner's day notes see it (`renderDay`, RC-CALENDAR-VIEW-3.1).
#[derive(Clone, Debug)]
pub struct CalendarDay<'e> {
    /// The day.
    pub date: Date,
    /// Whether it is today.
    pub is_today: bool,
    /// A day of a neighbouring month in the month view.
    pub is_outside_month: bool,
    /// The events covering it.
    pub events: Vec<&'e CalendarEvent>,
}

/// What a calendar view reports.
#[derive(Debug)]
pub struct CalendarViewResponse {
    /// The calendar's response.
    pub response: Response,
    /// The key of the event pressed this pass (`onEventAction`).
    pub action: Option<String>,
    /// A change to apply (`onEventChange`).
    pub change: Option<CalendarEventChange>,
    /// A chosen menu entry (`onEventMenuAction`).
    pub menu_action: Option<CalendarMenuAction>,
    /// The focused day changed (`onDateChange`).
    pub date_changed: bool,
    /// The view changed (`onViewChange`).
    pub view_changed: bool,
}

type CanChangeFn<'a> = dyn Fn(&CalendarEvent, CalendarChangeKind) -> bool + 'a;
type DayNoteFn<'a> = dyn Fn(&CalendarDay<'_>) -> Option<String> + 'a;
type CanChange<'a> = Box<CanChangeFn<'a>>;
type DayNote<'a> = Box<DayNoteFn<'a>>;

/// A calendar of events (`CalendarView`, RC-CALENDAR-VIEW-1).
#[must_use = "show it with `.show(ui)`"]
pub struct CalendarView<'a> {
    label: String,
    events: &'a [CalendarEvent],
    state: &'a mut CalendarViewState,
    views: Vec<CalendarViewKind>,
    today: Option<Date>,
    first_day_of_week: u32,
    max_events: usize,
    min_event_minutes: u32,
    agenda_range: AgendaRange,
    agenda_empty_days: bool,
    editable: bool,
    drag_mode: CalendarDragMode,
    can_change: Option<CanChange<'a>>,
    menu: Vec<CalendarMenuEntry>,
    day_note: Option<DayNote<'a>>,
}

impl<'a> CalendarView<'a> {
    /// A calendar named `label` of `events`, showing the view and day of `state`.
    pub fn new(
        label: impl Into<String>,
        events: &'a [CalendarEvent],
        state: &'a mut CalendarViewState,
    ) -> Self {
        Self {
            label: label.into(),
            events,
            state,
            views: CalendarViewKind::ALL.to_vec(),
            today: None,
            first_day_of_week: 0,
            max_events: 3,
            min_event_minutes: 30,
            agenda_range: AgendaRange::Week,
            agenda_empty_days: false,
            editable: false,
            drag_mode: CalendarDragMode::Move,
            can_change: None,
            menu: vec![CalendarMenuEntry::Edit],
            day_note: None,
        }
    }

    /// The views the reader may choose; repeats are ignored and an empty list allows every view.
    pub fn views(mut self, views: &[CalendarViewKind]) -> Self {
        let mut allowed = Vec::new();
        for view in views {
            if !allowed.contains(view) {
                allowed.push(*view);
            }
        }
        self.views = if allowed.is_empty() {
            CalendarViewKind::ALL.to_vec()
        } else {
            allowed
        };
        self
    }

    /// Today, which the Today button moves to and the grid marks (`getNow`).
    pub fn today(mut self, today: Date) -> Self {
        self.today = Some(today);
        self
    }

    /// The first day of the week, 0 for Sunday (the default, as in English) to 6.
    pub fn first_day_of_week(mut self, day: u32) -> Self {
        self.first_day_of_week = day % 7;
        self
    }

    /// The most rows of events a month cell shows, the `+n more` row included (3 by default).
    pub fn max_events(mut self, count: usize) -> Self {
        self.max_events = count.max(1);
        self
    }

    /// The fewest minutes a timed event is drawn over on the time grid (30 by default).
    pub fn min_event_minutes(mut self, minutes: u32) -> Self {
        self.min_event_minutes = minutes.min(1440);
        self
    }

    /// The period an agenda lists.
    pub fn agenda_range(mut self, range: AgendaRange) -> Self {
        self.agenda_range = range;
        self
    }

    /// Lists every day of the agenda's period, those without events under their heading
    /// (`agendaEmptyDays="show"`).
    pub fn agenda_empty_days(mut self, show: bool) -> Self {
        self.agenda_empty_days = show;
        self
    }

    /// Lets the reader change events by drag, key and the Edit entry (`onEventChange` given).
    pub fn editable(mut self, editable: bool) -> Self {
        self.editable = editable;
        self
    }

    /// What dragging an event does.
    pub fn drag_mode(mut self, mode: CalendarDragMode) -> Self {
        self.drag_mode = mode;
        self
    }

    /// Decides each change the reader may make (`canChangeEvent`).
    pub fn can_change(
        mut self,
        can_change: impl Fn(&CalendarEvent, CalendarChangeKind) -> bool + 'a,
    ) -> Self {
        self.can_change = Some(Box::new(can_change));
        self
    }

    /// The entries of every event's menu (`eventMenu`, `[Edit]` by default); none keeps no menu.
    pub fn menu(mut self, entries: Vec<CalendarMenuEntry>) -> Self {
        self.menu = entries;
        self
    }

    /// A short note drawn in every day cell before its events (`renderDay`).
    pub fn day_note(mut self, note: impl Fn(&CalendarDay<'_>) -> Option<String> + 'a) -> Self {
        self.day_note = Some(Box::new(note));
        self
    }

    /// Shows the calendar.
    pub fn show(self, ui: &mut Ui) -> CalendarViewResponse {
        crate::common::upright(ui, |ui| self.show_upright(ui))
    }

    /// [`Self::show`] in a layout that runs down from the top left.
    fn show_upright(self, ui: &mut Ui) -> CalendarViewResponse {
        let id = ui.make_persistent_id(("calendar-view", &self.label));
        let mut memory: Memory = crate::common::memory::take_state(ui.ctx(), id);
        // A view that is not allowed draws the default view, else the first allowed one.
        let view = if self.views.contains(&self.state.view) {
            self.state.view
        } else if self.views.contains(&CalendarViewKind::Month) {
            CalendarViewKind::Month
        } else {
            self.views
                .first()
                .copied()
                .unwrap_or(CalendarViewKind::Month)
        };
        // A key step the owner applied: the day it reached is the focused day, and focus stays on
        // what it moved. One it did not apply leaves both (RC-CALENDAR-VIEW-6.3).
        let mut date_changed = false;
        let refocus = memory.step.take().and_then(|step| {
            let index = self
                .events
                .iter()
                .position(|event| event.id == step.event)?;
            let event = self.events.get(index)?;
            if event.when == step.source {
                return None;
            }
            let placed = layout::place(index, event);
            let reached = if step.part == Part::End {
                placed.end_day
            } else {
                placed.start_day
            }
            .clamp(earliest(), latest());
            if reached != self.state.date {
                self.state.date = reached;
                date_changed = true;
            }
            Some((step.event, step.part))
        });
        let focus_cell = memory.focus_cell.take();
        let focus = self.state.date.clamp(earliest(), latest());
        let placed = layout::place_all_near(self.events, focus, self.first_day_of_week);
        // A drag belongs to the event as it was when it began (RC-CALENDAR-VIEW-6.2).
        if let Some(drag) = &memory.drag {
            let keep = self.events.iter().any(|event| {
                event.id == drag.event
                    && event.when == drag.source
                    && !event.read_only
                    && self.editable
            }) && view != CalendarViewKind::Agenda
                && !crate::common::drag::over(ui.ctx());
            if !keep {
                memory.drag = None;
            }
        }
        if memory.drag.is_some() && ui.input(|input| input.key_pressed(egui::Key::Escape)) {
            memory.drag = None;
            memory.abandoned = true;
        }
        let theme = Theme::of(ui);
        let start = ui.cursor().min;
        let mut run = Run {
            id,
            theme,
            events: self.events,
            placed,
            today: self.today,
            focus,
            view,
            agenda_range: self.agenda_range,
            first_day: self.first_day_of_week,
            editable: self.editable,
            drag_mode: self.drag_mode,
            can_change: self.can_change.as_deref(),
            menu: &self.menu,
            min_minutes: f32::from(u16::try_from(self.min_event_minutes).unwrap_or(1440)),
            max_events: self.max_events,
            day_note: self.day_note.as_deref(),
            memory,
            cells: Vec::new(),
            out: Out::default(),
            focus_cell,
            refocus,
            refocused: false,
            drawings: HashMap::new(),
            holding: None,
            places: Vec::new(),
            listed: Vec::new(),
        };
        // `.ui-calendar-view { gap: 8px }`.
        let previous_spacing = ui.spacing().item_spacing;
        ui.spacing_mut().item_spacing.y = 8.0;
        let title = period_title(view, focus, self.first_day_of_week, self.agenda_range);
        let mut chosen = view;
        toolbar(ui, &mut run, &self.views, &title, &mut chosen);
        ui.spacing_mut().item_spacing = previous_spacing;
        match view {
            CalendarViewKind::Month => grid::month(ui, &mut run, &title),
            CalendarViewKind::Week | CalendarViewKind::Day => grid::week(ui, &mut run, &title),
            CalendarViewKind::Agenda => agenda::show(
                ui,
                &mut run,
                &title,
                self.agenda_range,
                self.agenda_empty_days,
            ),
        }
        run.settle_focus(ui);
        let rect = Rect::from_min_max(start, ui.min_rect().max);
        let response = ui.interact(rect, id, Sense::hover());
        let label = self.label.clone();
        response.widget_info(|| WidgetInfo::labeled(Role::Group, true, &label));
        let Run {
            mut memory,
            cells,
            out,
            ..
        } = run;
        memory.cells = cells;
        if !ui.input(|input| input.pointer.any_down()) {
            memory.abandoned = false;
        }
        if let Some(next) = out.moved_to {
            let next = next.clamp(earliest(), latest());
            if next != self.state.date {
                self.state.date = next;
                date_changed = true;
            }
        }
        let view_changed = chosen != view;
        if view_changed {
            self.state.view = chosen;
        }
        crate::common::memory::put_state(ui.ctx(), id, memory);
        if date_changed || view_changed || out.change.is_some() {
            ui.ctx().request_repaint();
        }
        CalendarViewResponse {
            response,
            action: out.action,
            change: out.change,
            menu_action: out.menu_action,
            date_changed,
            view_changed,
        }
    }
}

/// The period on show: `March 2026`, `Mar 1 – 7, 2026` or `Monday, March 2, 2026`.
fn period_title(view: CalendarViewKind, focus: Date, first_day: u32, range: AgendaRange) -> String {
    let week = || {
        let days = layout::week_days(focus, first_day);
        layout::format_week(days[0], days[6])
    };
    match view {
        CalendarViewKind::Month => crate::date_time_field::month_heading(focus),
        CalendarViewKind::Week => week(),
        CalendarViewKind::Day => day_name(focus),
        CalendarViewKind::Agenda => match range {
            AgendaRange::Week => week(),
            AgendaRange::Month => crate::date_time_field::month_heading(focus),
        },
    }
}

/// The unit the toolbar moves by.
fn unit(view: CalendarViewKind, range: AgendaRange) -> &'static str {
    match (view, range) {
        (CalendarViewKind::Month, _) | (CalendarViewKind::Agenda, AgendaRange::Month) => "month",
        (CalendarViewKind::Day, _) => "day",
        _ => "week",
    }
}

/// Today, previous and next, the period on show and the choice of view (RC-CALENDAR-VIEW-1.3).
fn toolbar(
    ui: &mut Ui,
    run: &mut Run<'_>,
    views: &[CalendarViewKind],
    title: &str,
    chosen: &mut CalendarViewKind,
) {
    let theme = run.theme;
    let period = unit(run.view, run.agenda_range);
    let views_key = run.id.with("views-width");
    ui.horizontal(|ui| {
        // `.ui-calendar-view__toolbar { gap: 4px }`.
        ui.spacing_mut().item_spacing.x = 4.0;
        let today = Button::new(strings::TODAY)
            .size(Size::Sm)
            .enabled(run.today.is_some());
        if ui.add(today).clicked()
            && let Some(today) = run.today
        {
            run.out.moved_to = Some(today);
        }
        let back = ui
            .add(Button::icon(Glyph::ChevronLeft, strings::previous_range(period)).size(Size::Sm));
        let on =
            ui.add(Button::icon(Glyph::ChevronRight, strings::next_range(period)).size(Size::Sm));
        for (response, direction) in [(back, -1), (on, 1)] {
            if response.clicked() {
                run.out.moved_to = Some(run.step_period(direction));
            }
        }
        // `.ui-calendar-view__title { margin-inline-start: 8px; flex: 1 }`.
        ui.add_space(4.0);
        let font = theme.font(theme.tokens.font_size_lg, Weight::Strong);
        let galley = crate::common::galley(ui, title, font);
        // The title takes the room the choice of view leaves, as measured last pass.
        let views_width = if views.len() > 1 {
            ui.data(|data| data.get_temp::<f32>(views_key))
                .unwrap_or(220.0)
                + 4.0
        } else {
            0.0
        };
        let width = (ui.available_width() - views_width).max(galley.size().x);
        let (rect, response) =
            ui.allocate_exact_size(vec2(width, galley.size().y.max(28.0)), Sense::hover());
        ui.painter().galley(
            Pos2::new(rect.min.x, rect.center().y - galley.size().y / 2.0),
            galley,
            theme.text(),
        );
        let text = title.to_owned();
        response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &text));
        live_region(ui, response.id, Role::Status, Live::Polite);
        if views.len() > 1 {
            let mut current = *chosen;
            let choice = ui.add(
                SegmentedChoice::new(&mut current, views.iter().map(|view| (*view, view.label())))
                    .label(strings::CALENDAR_VIEWS)
                    .size(Size::Sm),
            );
            let measured = choice.rect.width();
            ui.data_mut(|data| data.insert_temp(views_key, measured));
            *chosen = current;
        }
    });
}

/// What the calendar keeps between passes.
#[derive(Clone, Debug, Default)]
struct Memory {
    /// The drag under way.
    drag: Option<Drag>,
    /// A drag Escape abandoned while the pointer is still held: its release is no press.
    abandoned: bool,
    /// Focus moves to this day's cell once it is the focused day.
    focus_cell: Option<Date>,
    /// A key step reported last pass, which the owner may apply.
    step: Option<KeyStep>,
    /// The focused event.
    held: Option<Held>,
    /// Where each day was drawn last pass, for finding the day under the pointer.
    cells: Vec<(Rect, Date)>,
}

/// A key step on an event's body or one of its edges (RC-CALENDAR-VIEW-6.3).
#[derive(Clone, Debug)]
struct KeyStep {
    event: String,
    part: Part,
    /// When the event happened before the step.
    source: CalendarWhen,
}

/// The event that had focus at the end of a pass.
#[derive(Clone, Debug)]
struct Held {
    event: String,
    part: Part,
    id: Id,
    when: CalendarWhen,
    /// The focused day then.
    focus: Date,
    /// Its place among the agenda's events.
    rank: usize,
}

/// Where an event is drawn, for placing focus.
#[derive(Clone, Copy, Debug)]
struct FocusPlace {
    id: Id,
    part: Part,
    day: Date,
    tab_stop: bool,
    /// On a grid, not in the agenda.
    grid: bool,
}

/// A drag of an event's body or one of its edges (RC-CALENDAR-VIEW-6.2).
#[derive(Clone, Debug)]
struct Drag {
    event: String,
    part: Part,
    /// When the event happened as the drag began.
    source: CalendarWhen,
    /// Where the press began, from the start of the day cells, and the day under it.
    origin: Pos2,
    origin_day: Option<Date>,
    /// Began on a time grid: moves by minutes too.
    timed: bool,
    /// Travelled far enough to be a drag.
    moved: bool,
    /// Where the event would land.
    draft: CalendarWhen,
}

/// What a pass reports.
#[derive(Debug, Default)]
struct Out {
    action: Option<String>,
    change: Option<CalendarEventChange>,
    menu_action: Option<CalendarMenuAction>,
    moved_to: Option<Date>,
}

/// One pass of a calendar view: what every view draws with.
struct Run<'a> {
    id: Id,
    theme: Theme,
    events: &'a [CalendarEvent],
    placed: Vec<Placed>,
    today: Option<Date>,
    focus: Date,
    view: CalendarViewKind,
    agenda_range: AgendaRange,
    first_day: u32,
    editable: bool,
    drag_mode: CalendarDragMode,
    can_change: Option<&'a CanChangeFn<'a>>,
    menu: &'a [CalendarMenuEntry],
    min_minutes: f32,
    max_events: usize,
    day_note: Option<&'a DayNoteFn<'a>>,
    memory: Memory,
    cells: Vec<(Rect, Date)>,
    out: Out,
    /// The day whose cell takes focus this pass.
    focus_cell: Option<Date>,
    /// The event part a key step moved, which takes focus where it is drawn now.
    refocus: Option<(String, Part)>,
    refocused: bool,
    /// How often each event was drawn so far, by kind of drawing.
    drawings: HashMap<(usize, &'static str), usize>,
    /// The focused event as drawn this pass.
    holding: Option<(Held, FocusPlace)>,
    /// Where the event focused last pass is drawn now.
    places: Vec<FocusPlace>,
    /// Where the agenda's events are drawn, in order.
    listed: Vec<FocusPlace>,
}

impl Run<'_> {
    /// Whether the reader may make `change` to `event` (RC-CALENDAR-VIEW-6.1).
    fn may(&self, event: &CalendarEvent, change: CalendarChangeKind) -> bool {
        self.editable
            && !event.read_only
            && self
                .can_change
                .is_none_or(|can_change| can_change(event, change))
    }

    /// The focused day moved by the view's period.
    fn step_period(&self, direction: i64) -> Date {
        match self.view {
            CalendarViewKind::Month => layout::shift_months(self.focus, direction),
            CalendarViewKind::Agenda if self.agenda_range == AgendaRange::Month => {
                layout::shift_months(self.focus, direction)
            }
            CalendarViewKind::Week | CalendarViewKind::Agenda => self.focus.add_days(7 * direction),
            CalendarViewKind::Day => self.focus.add_days(direction),
        }
    }

    /// The day under `pos` as drawn last pass.
    fn day_at(&self, pos: Pos2) -> Option<Date> {
        self.memory
            .cells
            .iter()
            .find(|(rect, _)| rect.contains(pos))
            .map(|(_, date)| *date)
    }

    /// Where the day cells began last pass.
    fn cells_origin(&self) -> Vec2 {
        self.memory
            .cells
            .first()
            .map_or(Vec2::ZERO, |(rect, _)| rect.min.to_vec2())
    }

    /// The day `date`'s note, if the owner gives one.
    fn note(&self, date: Date, outside: bool) -> Option<String> {
        let note = self.day_note?;
        let events = self
            .placed
            .iter()
            .filter(|placed| placed.start_day <= date && date <= placed.end_day)
            .filter_map(|placed| self.events.get(placed.index))
            .collect();
        note(&CalendarDay {
            date,
            is_today: self.today == Some(date),
            is_outside_month: outside,
            events,
        })
        .filter(|text| !text.is_empty())
    }

    /// The day keys on a focused day or event: the day they move to (RC-CALENDAR-VIEW-4.2).
    fn day_key(&self, ui: &Ui) -> Option<Date> {
        let from = self.focus;
        let week = layout::week_days(from, self.first_day);
        ui.input_mut(|input| {
            // Only plain keys: a plain pattern also matches a chord with Alt or Control held.
            if !input.modifiers.is_none() {
                return None;
            }
            let mut next = None;
            for (key, days) in [
                (egui::Key::ArrowLeft, -1),
                (egui::Key::ArrowRight, 1),
                (egui::Key::ArrowUp, -7),
                (egui::Key::ArrowDown, 7),
            ] {
                if input.consume_key(egui::Modifiers::NONE, key) {
                    next = Some(from.add_days(days));
                }
            }
            if input.consume_key(egui::Modifiers::NONE, egui::Key::Home) {
                next = Some(week[0]);
            }
            if input.consume_key(egui::Modifiers::NONE, egui::Key::End) {
                next = Some(week[6]);
            }
            for (key, direction) in [(egui::Key::PageUp, -1), (egui::Key::PageDown, 1)] {
                if input.consume_key(egui::Modifiers::NONE, key) {
                    next = Some(self.step_period(direction));
                }
            }
            next
        })
    }

    /// Moves the focused day to `next` and focus to its cell.
    fn move_focus(&mut self, ui: &Ui, next: Date) {
        ui.memory_mut(|memory| memory.move_focus(egui::FocusDirection::None));
        let next = next.clamp(earliest(), latest());
        if next != self.focus {
            self.out.moved_to = Some(next);
        }
        self.memory.focus_cell = Some(next);
    }

    /// The id of an event's button: the event's own, with its place among the event's drawings, so
    /// an event that changes keeps its button and focus (RC-CALENDAR-VIEW-2.2).
    fn event_id(&mut self, drawn: &Drawn) -> Id {
        let kind = match drawn.shape {
            EventShape::Bar { .. } | EventShape::Block { .. } => "grid",
            EventShape::List => "list",
            EventShape::Agenda { .. } => "agenda",
        };
        let nth = self
            .drawings
            .entry((drawn.placed.index, kind))
            .and_modify(|count| *count += 1)
            .or_insert(0);
        let event = self.events.get(drawn.placed.index).map(|event| &event.id);
        self.id.with(("event", event, kind, *nth))
    }

    /// Keeps track of the focused event, and of where the one focused last pass is drawn now.
    fn note_focus(&mut self, drawn: &Drawn, part: Part, response: &Response) {
        // A crowded day's list keeps its own focus.
        if drawn.shape == EventShape::List {
            return;
        }
        let Some(event) = self.events.get(drawn.placed.index) else {
            return;
        };
        let place = FocusPlace {
            id: response.id,
            part,
            day: drawn.day(),
            tab_stop: drawn.tab_stop,
            grid: drawn.shape.changes(),
        };
        if response.has_focus() {
            self.holding = Some((
                Held {
                    event: event.id.clone(),
                    part,
                    id: response.id,
                    when: event.when,
                    focus: self.focus,
                    rank: self.listed.len(),
                },
                place,
            ));
        }
        if let Some(held) = &self.memory.held
            && held.event == event.id
        {
            self.places.push(place);
        }
        if !place.grid && part == Part::Body {
            self.listed.push(place);
        }
    }

    /// Settles focus once everything is drawn: focus that landed on an event makes its day the
    /// focused day, and focus whose button went away moves to the event's nearest drawing, else to
    /// the focused day, or in the agenda to the nearest event (RC-CALENDAR-VIEW-2.2, 4.2).
    fn settle_focus(&mut self, ui: &Ui) {
        let held = self.memory.held.take();
        if let Some((now, place)) = self.holding.take() {
            let moved = held.is_none_or(|held| {
                held.id != now.id || (held.when != now.when && held.focus == self.focus)
            });
            if moved {
                self.land(place);
            }
            self.memory.held = Some(now);
            return;
        }
        let Some(held) = held else { return };
        if self.places.iter().any(|place| place.id == held.id)
            || !crate::common::focus_is_free(ui, held.id)
        {
            return;
        }
        let nearest = self
            .places
            .iter()
            .max_by_key(|place| (place.part == held.part, place.tab_stop))
            .or_else(|| self.listed.get(held.rank))
            .or_else(|| self.listed.last())
            .copied();
        if let Some(place) = nearest {
            ui.memory_mut(|memory| memory.request_focus(place.id));
            self.land(place);
        } else {
            self.memory.focus_cell = Some(self.focus);
        }
        ui.ctx().request_repaint();
    }

    /// Focus landed on an event of a grid: its day becomes the focused day, unless the event
    /// covers it already or belongs to a neighbouring month (RC-CALENDAR-VIEW-4.2).
    fn land(&mut self, place: FocusPlace) {
        let shown = self.view != CalendarViewKind::Month
            || place.day.month_start(0) == self.focus.month_start(0);
        if place.grid && !place.tab_stop && shown {
            self.out.moved_to.get_or_insert(place.day);
        }
    }

    /// Whether `event` has a menu entry: Edit only while it may be edited.
    fn has_menu(&self, event: &CalendarEvent) -> bool {
        self.menu.iter().any(|entry| match entry {
            CalendarMenuEntry::Edit => self.may(event, CalendarChangeKind::Edit),
            CalendarMenuEntry::Entry(_) => true,
        })
    }

    /// The menu entries of `event`: Edit only while it may be edited.
    fn menu_entries(&self, event: &CalendarEvent) -> Vec<MenuEntry> {
        self.menu
            .iter()
            .filter_map(|entry| match entry {
                CalendarMenuEntry::Edit => self
                    .may(event, CalendarChangeKind::Edit)
                    .then(|| MenuEntry::Item(MenuEntry::item("edit", strings::EDIT))),
                CalendarMenuEntry::Entry(entry) => Some(entry.clone()),
            })
            .collect()
    }

    /// The draft of the drag under way, read as a placed event.
    fn draft(&self) -> Option<Placed> {
        let drag = self.memory.drag.as_ref().filter(|drag| drag.moved)?;
        let index = self
            .events
            .iter()
            .position(|event| event.id == drag.event)?;
        let event = CalendarEvent {
            when: drag.draft,
            ..self.events.get(index)?.clone()
        };
        Some(layout::place(index, &event))
    }
}
