//! Behaviour of the calendar view, driven through its accessibility tree by role and label, with
//! keys and pointer drags as a user would. The harness state owns the events and applies each
//! change, as an owner does.

use egui::{Event, Key, Modifiers, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    CalendarChangeKind, CalendarDragMode, CalendarEvent, CalendarEventChange, CalendarMenuAction,
    CalendarMenuEntry, CalendarTime, CalendarView, CalendarViewKind, CalendarViewState,
    CalendarWhen, Date, MenuEntry,
};

use super::support::{Drive as _, drag, primary, wheel_event};

fn day(text: &str) -> Date {
    Date::parse(text).expect("a date")
}

fn at(text: &str, hour: u32, minute: u32) -> CalendarTime {
    CalendarTime::new(day(text), hour, minute)
}

struct Book {
    events: Vec<CalendarEvent>,
    state: CalendarViewState,
    views: Vec<CalendarViewKind>,
    drag_mode: CalendarDragMode,
    refuse_move: bool,
    /// The owner keeps its events as they are, whatever the calendar reports.
    keeps_events: bool,
    actions: Vec<String>,
    changes: Vec<CalendarEventChange>,
    menu: Vec<CalendarMenuAction>,
    date_changes: usize,
}

fn book(view: CalendarViewKind) -> Book {
    Book {
        events: vec![
            CalendarEvent::all_day("offsite", "Offsite", day("2026-03-02"), day("2026-03-04")),
            CalendarEvent::all_day("sprint", "Sprint", day("2026-03-09"), day("2026-03-13")),
            CalendarEvent::timed(
                "standup",
                "Standup",
                at("2026-03-11", 9, 0),
                at("2026-03-11", 9, 30),
            ),
            CalendarEvent::timed(
                "review",
                "Review",
                at("2026-03-11", 10, 0),
                at("2026-03-11", 11, 0),
            ),
            CalendarEvent::timed(
                "lunch",
                "Lunch",
                at("2026-03-11", 12, 0),
                at("2026-03-11", 13, 0),
            ),
            CalendarEvent::all_day("holiday", "Holiday", day("2026-03-11"), day("2026-03-11"))
                .read_only(true),
            CalendarEvent::timed(
                "retro",
                "Retro",
                at("2026-03-19", 15, 0),
                at("2026-03-19", 16, 0),
            ),
        ],
        state: CalendarViewState {
            view,
            date: day("2026-03-11"),
        },
        views: Vec::new(),
        drag_mode: CalendarDragMode::Move,
        refuse_move: false,
        keeps_events: false,
        actions: Vec::new(),
        changes: Vec::new(),
        menu: Vec::new(),
        date_changes: 0,
    }
}

fn calendar(book: Book) -> Harness<'static, Book> {
    Harness::builder()
        .with_size(egui::vec2(1100.0, 1400.0))
        .build_ui_state(
            |ui, book: &mut Book| {
                let refuse = book.refuse_move;
                let response = CalendarView::new("Team", &book.events, &mut book.state)
                    .views(&book.views)
                    .today(day("2026-03-11"))
                    .editable(true)
                    .drag_mode(book.drag_mode)
                    .can_change(move |_, change| !(refuse && change == CalendarChangeKind::Move))
                    .menu(vec![
                        CalendarMenuEntry::Edit,
                        CalendarMenuEntry::Entry(MenuEntry::Item(MenuEntry::item("copy", "Copy"))),
                    ])
                    .show(ui);
                if let Some(id) = response.action {
                    book.actions.push(id);
                }
                if let Some(change) = response.change {
                    if !book.keeps_events
                        && let Some(event) = book
                            .events
                            .iter_mut()
                            .find(|event| event.id == change.next.id)
                    {
                        *event = change.next.clone();
                    }
                    book.changes.push(change);
                }
                if let Some(chosen) = response.menu_action {
                    book.menu.push(chosen);
                }
                if response.date_changed {
                    book.date_changes += 1;
                }
            },
            book,
        )
}

fn when(harness: &Harness<'_, Book>, id: &str) -> CalendarWhen {
    harness
        .state()
        .events
        .iter()
        .find(|event| event.id == id)
        .expect("the event")
        .when
}

#[test]
fn the_month_grid_names_its_period_days_and_events() {
    // RC-CALENDAR-VIEW-1.1, 1.3, 2.2, 2.3, 4.1
    let mut harness = calendar(book(CalendarViewKind::Month));
    harness.run();
    harness.get_by_role_and_label(Role::Grid, "March 2026");
    harness.get_by_role_and_label(Role::GridCell, "Wednesday, March 11, 2026, Today");
    harness.get_by_role_and_label(Role::GridCell, "Sunday, March 1, 2026");
    // Outside days of the neighbouring month are cells too.
    harness.get_by_role_and_label(Role::GridCell, "Saturday, April 4, 2026");
    harness.get_by_role_and_label(Role::Button, "Offsite, March 2 – 4");
    harness.get_by_role_and_label(Role::ColumnHeader, "Sunday");
    harness.get_by_role_and_label(Role::RadioGroup, "View");

    harness.click(Role::Button, "Next month").run();
    harness.get_by_role_and_label(Role::Grid, "April 2026");
    assert_eq!(harness.state().state.date, day("2026-04-11"));
    harness.click(Role::Button, "Today").run();
    assert_eq!(harness.state().state.date, day("2026-03-11"));
    assert_eq!(harness.state().date_changes, 2);
}

#[test]
fn day_keys_move_the_focused_day_and_focus_follows() {
    // RC-CALENDAR-VIEW-4.2
    let mut harness = calendar(book(CalendarViewKind::Month));
    harness.run();
    harness
        .focus(Role::GridCell, "Wednesday, March 11, 2026, Today")
        .run();
    harness.press(Key::ArrowRight).run();
    harness.run();
    assert_eq!(harness.state().state.date, day("2026-03-12"));
    assert!(harness.has_focus(Role::GridCell, "Thursday, March 12, 2026"));
    harness.press(Key::ArrowDown).run();
    assert_eq!(harness.state().state.date, day("2026-03-19"));
    harness.press(Key::Home).run();
    assert_eq!(harness.state().state.date, day("2026-03-15"));
    harness.press(Key::End).run();
    assert_eq!(harness.state().state.date, day("2026-03-21"));
    harness.press(Key::PageDown).run();
    harness.run();
    assert_eq!(harness.state().state.date, day("2026-04-21"));
    harness.get_by_role_and_label(Role::Grid, "April 2026");
    assert!(harness.has_focus(Role::GridCell, "Tuesday, April 21, 2026"));
}

#[test]
fn a_crowded_day_lists_every_event_behind_its_more_button() {
    // RC-CALENDAR-VIEW-2.4
    let mut harness = calendar(book(CalendarViewKind::Month));
    harness.run();
    // Five events cover Mar 11: two rows show, the third is the button.
    harness.click(Role::Button, "+3 more").run();
    harness.get_by_role_and_label(Role::Button, "Lunch, 12:00 – 1:00 PM");
    harness
        .click(Role::Button, "Review, 10:00 – 11:00 AM")
        .run();
    assert_eq!(harness.state().actions, vec!["review".to_owned()]);
}

#[test]
fn presses_and_keys_report_and_step_events() {
    // RC-CALENDAR-VIEW-2.2, 6.3
    let mut harness = calendar(book(CalendarViewKind::Month));
    harness.run();
    harness.click(Role::Button, "Offsite, March 2 – 4").run();
    assert_eq!(harness.state().actions, vec!["offsite".to_owned()]);

    harness.focus(Role::Button, "Sprint, March 9 – 13").run();
    harness.press(Key::ArrowRight).run();
    harness.run();
    assert_eq!(
        when(&harness, "sprint"),
        CalendarWhen::AllDay {
            first: day("2026-03-10"),
            last: day("2026-03-14")
        }
    );
    // Focus stays on the event, and its new start day is the focused day.
    assert!(harness.has_focus(Role::Button, "Sprint, March 10 – 14"));
    assert_eq!(harness.state().state.date, day("2026-03-10"));
    harness.press(Key::ArrowDown).run();
    assert_eq!(
        when(&harness, "sprint"),
        CalendarWhen::AllDay {
            first: day("2026-03-17"),
            last: day("2026-03-21")
        }
    );
}

#[test]
fn read_only_and_refused_events_stay_put() {
    // RC-CALENDAR-VIEW-6.1
    let mut harness = calendar(Book {
        refuse_move: true,
        ..book(CalendarViewKind::Month)
    });
    harness.run();
    harness.focus(Role::Button, "Sprint, March 9 – 13").run();
    harness.press(Key::ArrowRight).run();
    assert_eq!(harness.state().changes.len(), 0);
    // A refused move leaves the day keys to the grid.
    assert_eq!(harness.state().state.date, day("2026-03-12"));
    // The end edge still resizes.
    harness.get_by_role_and_label(Role::Button, "Change end of Sprint");
    assert!(!harness.shows(Role::Button, "Change end of Holiday"));
}

#[test]
fn dragging_a_bar_moves_it_by_days_and_reports_once() {
    // RC-CALENDAR-VIEW-6.2
    let mut harness = calendar(book(CalendarViewKind::Month));
    harness.run();
    let cell = harness.rect_of(Role::GridCell, "Monday, March 2, 2026");
    let bar = harness.rect_of(Role::Button, "Offsite, March 2 – 4");
    let from = bar.center();
    drag(&mut harness, from, from + egui::vec2(cell.width(), 0.0), 4);
    assert_eq!(harness.state().changes.len(), 1);
    assert_eq!(
        when(&harness, "offsite"),
        CalendarWhen::AllDay {
            first: day("2026-03-03"),
            last: day("2026-03-05")
        }
    );
    assert_eq!(
        harness.state().actions,
        Vec::<String>::new(),
        "a drag is not a press"
    );
}

#[test]
fn the_week_time_grid_moves_events_by_quarter_hours() {
    // RC-CALENDAR-VIEW-1.2, 2.5, 6.2
    let mut harness = calendar(book(CalendarViewKind::Week));
    harness.run();
    harness.get_by_role_and_label(Role::Grid, "Mar 8 – 14, 2026");
    let block = harness.rect_of(Role::Button, "Review, 10:00 – 11:00 AM");
    // 40 pixels an hour.
    assert!((block.height() - 40.0).abs() < 1.0);
    let from = block.center();
    drag(&mut harness, from, from + egui::vec2(0.0, 20.0), 4);
    assert_eq!(
        when(&harness, "review"),
        CalendarWhen::Timed {
            start: at("2026-03-11", 10, 30),
            end: at("2026-03-11", 11, 30)
        }
    );
    // The end edge changes the end only.
    let block = harness.rect_of(Role::Button, "Change end of Review");
    drag(
        &mut harness,
        block.center(),
        block.center() + egui::vec2(0.0, 10.0),
        4,
    );
    assert_eq!(
        when(&harness, "review"),
        CalendarWhen::Timed {
            start: at("2026-03-11", 10, 30),
            end: at("2026-03-11", 11, 45)
        }
    );
    // Keys step 15 minutes up and down on the grid.
    harness.focus(Role::Button, "Lunch, 12:00 – 1:00 PM").run();
    harness.press(Key::ArrowUp).run();
    assert_eq!(
        when(&harness, "lunch"),
        CalendarWhen::Timed {
            start: at("2026-03-11", 11, 45),
            end: at("2026-03-11", 12, 45)
        }
    );
}

#[test]
fn resize_mode_drags_edges_and_never_the_event() {
    // RC-CALENDAR-VIEW-6.1
    let mut harness = calendar(Book {
        drag_mode: CalendarDragMode::Resize,
        ..book(CalendarViewKind::Week)
    });
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Change start of Review");
    let block = harness.rect_of(Role::Button, "Review, 10:00 – 11:00 AM");
    drag(
        &mut harness,
        block.center(),
        block.center() + egui::vec2(0.0, 40.0),
        4,
    );
    assert_eq!(harness.state().changes.len(), 0);
}

#[test]
fn the_agenda_lists_days_with_events_and_says_when_none() {
    // RC-CALENDAR-VIEW-1.8
    let mut harness = calendar(Book {
        views: vec![CalendarViewKind::Agenda],
        ..book(CalendarViewKind::Agenda)
    });
    harness.run();
    harness.get_by_role_and_label(Role::Group, "Mar 8 – 14, 2026");
    harness.get_by_role_and_label(Role::Heading, "Wednesday, March 11, 2026");
    assert!(!harness.shows(Role::Heading, "Sunday, March 8, 2026"));
    harness.get_by_role_and_label(Role::Button, "Holiday, March 11");
    // One allowed view shows no choice.
    assert!(!harness.shows(Role::RadioGroup, "View"));
    harness.click(Role::Button, "Next week").run();
    harness.get_by_role_and_label(Role::Heading, "Thursday, March 19, 2026");
    harness.click(Role::Button, "Next week").run();
    harness.get_by_label("No events");
}

#[test]
fn a_view_that_is_not_allowed_draws_the_default() {
    // RC-CALENDAR-VIEW-1.3
    let mut harness = calendar(Book {
        views: vec![CalendarViewKind::Week, CalendarViewKind::Day],
        ..book(CalendarViewKind::Agenda)
    });
    harness.run();
    harness.get_by_role_and_label(Role::Grid, "Mar 8 – 14, 2026");
    assert_eq!(harness.state().state.view, CalendarViewKind::Agenda);
    harness.click(Role::RadioButton, "Day").run();
    harness.run();
    harness.get_by_role_and_label(Role::Grid, "Wednesday, March 11, 2026");
    harness.get_by_role_and_label(Role::Button, "Next day");
}

#[test]
fn event_menus_offer_edit_only_while_the_event_may_change() {
    // RC-CALENDAR-VIEW-5.1
    let mut harness = calendar(book(CalendarViewKind::Week));
    harness.run();
    harness
        .focus(Role::Button, "Review, 10:00 – 11:00 AM")
        .run();
    harness.press_with(Modifiers::SHIFT, Key::F10).run();
    assert!(harness.shows(Role::Menu, "Review actions"));
    harness.click_label("Edit").run();
    assert_eq!(
        harness.state().menu,
        vec![CalendarMenuAction {
            event: "review".to_owned(),
            action: "edit".to_owned()
        }]
    );
    harness.focus(Role::Button, "Holiday, March 11").run();
    // The Context Menu key opens it as Shift+F10 does.
    harness.press(Key::Menu).run();
    assert!(!harness.shows_label("Edit"));
    harness.get_by_label("Copy");
}

// RC-FOCUS-3.1, 3.2
#[test]
fn only_the_primary_button_moves_an_event() {
    super::drags::assert_only_the_primary_button_drags(
        "calendar view",
        || calendar(book(CalendarViewKind::Month)),
        |harness| {
            let rect = |role, label| harness.rect_of(role, label);
            let cell = rect(Role::GridCell, "Monday, March 2, 2026");
            let from = rect(Role::Button, "Offsite, March 2 – 4").center();
            (from, from + egui::vec2(cell.width(), 0.0))
        },
        |harness| format!("{:?}", when(harness, "offsite")),
    );
}

// RC-CALENDAR-VIEW-1.3: without a today there is nowhere for Today to go.
#[test]
fn today_is_off_without_a_today() {
    let mut harness = Harness::new_ui_state(
        |ui, book: &mut Book| {
            CalendarView::new("Team", &book.events, &mut book.state).show(ui);
        },
        book(CalendarViewKind::Month),
    );
    harness.run();
    assert!(harness.is_disabled(Role::Button, "Today"));
}

#[test]
fn a_click_on_any_day_takes_focus_and_the_keys_go_on_from_it() {
    // RC-CALENDAR-VIEW-4.2
    let mut harness = calendar(book(CalendarViewKind::Month));
    harness.run();
    for (clicked, reached) in [
        ("Friday, March 13, 2026", "2026-03-14"),
        ("Monday, March 9, 2026", "2026-03-10"),
        ("Tuesday, March 3, 2026", "2026-03-04"),
    ] {
        // Below the day's events.
        let cell = harness.rect_of(Role::GridCell, clicked);
        let at = egui::pos2(cell.center().x, cell.max.y - 3.0);
        harness.event(Event::PointerMoved(at));
        harness.event(primary(at, true));
        harness.event(primary(at, false));
        harness.run();
        assert!(harness.has_focus(Role::GridCell, clicked), "{clicked}");
        harness.press(Key::ArrowRight).run();
        assert_eq!(harness.state().state.date, day(reached));
    }
}

#[test]
fn dragging_a_long_events_end_stays_in_the_period_on_show() {
    // RC-CALENDAR-VIEW-6.2
    let mut trip = book(CalendarViewKind::Month);
    trip.events = vec![CalendarEvent::all_day(
        "trip",
        "Trip",
        day("2026-02-10"),
        day("2026-03-10"),
    )];
    let mut harness = calendar(trip);
    harness.run();
    let width = harness
        .rect_of(Role::GridCell, "Monday, March 2, 2026")
        .width();
    let edge = harness.rect_of(Role::Button, "Change end of Trip").center();
    drag(&mut harness, edge, edge + egui::vec2(2.0 * width, 0.0), 4);
    harness.run();
    assert_eq!(
        when(&harness, "trip"),
        CalendarWhen::AllDay {
            first: day("2026-02-10"),
            last: day("2026-03-12")
        }
    );
    assert_eq!(harness.state().state.date, day("2026-03-11"));
    harness.get_by_role_and_label(Role::Grid, "March 2026");
}

#[test]
fn dragging_a_short_events_edge_out_and_back_changes_nothing() {
    // RC-CALENDAR-VIEW-6.2
    let mut short = book(CalendarViewKind::Day);
    short.events = vec![CalendarEvent::timed(
        "call",
        "Call",
        at("2026-03-11", 2, 0),
        at("2026-03-11", 2, 5),
    )];
    let mut harness = calendar(short);
    harness.run();
    let edge = harness.rect_of(Role::Button, "Change end of Call").center();
    drag(&mut harness, edge, edge + egui::vec2(30.0, 0.0), 4);
    assert_eq!(harness.state().changes, Vec::new());
    drag(&mut harness, edge, edge + egui::vec2(0.0, 20.0), 4);
    assert_eq!(
        harness.state().changes.len(),
        1,
        "a real drag still reports"
    );
}

#[test]
fn a_press_gives_an_event_focus_and_makes_its_day_the_focused_day() {
    // RC-CALENDAR-VIEW-4.2, 2.2
    let mut harness = calendar(book(CalendarViewKind::Month));
    harness.run();
    harness.click(Role::Button, "Offsite, March 2 – 4").run();
    assert_eq!(harness.state().actions, vec!["offsite".to_owned()]);
    assert_eq!(harness.state().state.date, day("2026-03-02"));
    assert!(harness.has_focus(Role::Button, "Offsite, March 2 – 4"));
    harness.press(Key::ArrowRight).run();
    assert_eq!(
        when(&harness, "offsite"),
        CalendarWhen::AllDay {
            first: day("2026-03-03"),
            last: day("2026-03-05")
        }
    );
    assert!(harness.has_focus(Role::Button, "Offsite, March 3 – 5"));
    // The owner may still move the calendar elsewhere.
    harness.state_mut().state.date = day("2026-03-26");
    harness.run();
    assert_eq!(harness.state().state.date, day("2026-03-26"));
}

#[test]
fn a_focused_event_keeps_focus_when_its_owner_changes_it() {
    // RC-CALENDAR-VIEW-2.2
    for view in [CalendarViewKind::Month, CalendarViewKind::Week] {
        let mut harness = calendar(book(view));
        harness.run();
        harness.focus(Role::Button, "Sprint, March 9 – 13").run();
        harness.state_mut().events[1].when = CalendarWhen::AllDay {
            first: day("2026-03-12"),
            last: day("2026-03-13"),
        };
        harness.run();
        assert!(
            harness.has_focus(Role::Button, "Sprint, March 12 – 13"),
            "{view:?}"
        );
        assert_eq!(harness.state().state.date, day("2026-03-12"));
        harness.press(Key::ArrowRight).run();
        assert_eq!(harness.state().changes.len(), 1, "{view:?}");
    }
}

#[test]
fn a_focused_event_that_goes_hands_focus_to_its_day() {
    // RC-CALENDAR-VIEW-2.2
    for view in [CalendarViewKind::Month, CalendarViewKind::Week] {
        let mut harness = calendar(book(view));
        harness.run();
        harness.focus(Role::Button, "Sprint, March 9 – 13").run();
        harness
            .state_mut()
            .events
            .retain(|event| event.id != "sprint");
        harness.run();
        assert!(
            harness.has_focus(Role::GridCell, "Wednesday, March 11, 2026, Today"),
            "{view:?}"
        );
        harness.press(Key::ArrowRight).run();
        assert_eq!(harness.state().state.date, day("2026-03-12"));
    }
}

#[test]
fn a_focused_agenda_event_that_goes_hands_focus_to_the_nearest() {
    // RC-CALENDAR-VIEW-2.2
    let mut agenda = book(CalendarViewKind::Agenda);
    agenda.events.retain(|event| event.id != "sprint");
    let mut harness = calendar(agenda);
    harness.run();
    harness
        .focus(Role::Button, "Review, 10:00 – 11:00 AM")
        .run();
    harness
        .state_mut()
        .events
        .retain(|event| event.id != "review");
    harness.run();
    assert!(harness.has_focus(Role::Button, "Lunch, 12:00 – 1:00 PM"));
    harness
        .state_mut()
        .events
        .retain(|event| event.id != "lunch");
    harness.run();
    assert!(harness.has_focus(Role::Button, "Standup, 9:00 – 9:30 AM"));
}

#[test]
fn a_step_the_owner_refuses_leaves_the_focused_day_and_focus() {
    // RC-CALENDAR-VIEW-6.3
    let mut harness = calendar(Book {
        keeps_events: true,
        ..book(CalendarViewKind::Week)
    });
    harness.run();
    let name = "Review, 10:00 – 11:00 AM";
    harness.focus(Role::Button, name).run();
    harness.press(Key::ArrowRight).run();
    assert_eq!(harness.state().changes.len(), 1);
    assert_eq!(harness.state().state.date, day("2026-03-11"));
    assert!(harness.has_focus(Role::Button, name));
    // Nothing waits for the event: focus elsewhere stays there.
    harness.focus(Role::Button, "Today").run();
    harness.state_mut().events[3].when = CalendarWhen::Timed {
        start: at("2026-03-12", 10, 0),
        end: at("2026-03-12", 11, 0),
    };
    harness.run();
    assert!(harness.has_focus(Role::Button, "Today"));
}

#[test]
fn a_time_past_the_day_is_its_last_minute() {
    // RC-CALENDAR-VIEW-2.1
    for (hour, minute) in [
        (24, 0),
        (23, 90),
        (u32::MAX, 0),
        (71_582_789, 0),
        (0, u32::MAX),
        (u32::MAX, u32::MAX),
    ] {
        let time = at("2026-03-02", hour, minute);
        assert_eq!(time.minute, 1439, "{hour}:{minute}");
    }
}

// RC-CALENDAR-VIEW-1.4: only today's cell is named as today.
#[test]
fn only_today_is_named_today() {
    let mut harness = calendar(book(CalendarViewKind::Month));
    harness.run();
    let today: Vec<String> = harness
        .query_all_by_role(Role::GridCell)
        .filter_map(|cell| cell.accesskit_node().label())
        .filter(|name| name.ends_with(", Today"))
        .collect();
    assert_eq!(today, ["Wednesday, March 11, 2026, Today"]);
}

// RC-CALENDAR-VIEW-1.6: the focused day stops at the last day the calendar reaches.
#[test]
fn the_focused_day_stops_at_the_ends() {
    let mut late = book(CalendarViewKind::Month);
    late.state.date = day("9998-12-20");
    let mut harness = calendar(late);
    harness.run();
    harness.click(Role::Button, "Next month").run();
    assert_eq!(harness.state().state.date, day("9998-12-31"));
    let mut early = book(CalendarViewKind::Month);
    early.state.date = day("0002-01-10");
    let mut harness = calendar(early);
    harness.run();
    harness.click(Role::Button, "Previous month").run();
    assert_eq!(harness.state().state.date, day("0002-01-01"));
}

// RC-CALENDAR-VIEW-1.7: the day view is one column of the week's time grid.
#[test]
fn the_day_view_shows_one_day() {
    let mut harness = calendar(book(CalendarViewKind::Day));
    harness.run();
    harness.get_by_role_and_label(Role::Group, "Team");
    assert_eq!(harness.query_all_by_role(Role::ColumnHeader).count(), 1);
    harness.get_by_role_and_label(Role::Button, "Review, 10:00 – 11:00 AM");
    assert!(harness.query_by_label_contains("Retro").is_none());
}

fn noted(date: Date) -> Option<String> {
    (date == day("2026-03-11")).then(|| "On call".to_owned())
}

// RC-CALENDAR-VIEW-3.1: `day_note` draws its text in the day's cell; no note draws nothing.
#[test]
fn day_notes_draw_in_their_cells() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1100.0, 1400.0))
        .build_ui_state(
            |ui, book: &mut Book| {
                let _ = CalendarView::new("Team", &book.events, &mut book.state)
                    .today(day("2026-03-11"))
                    .day_note(|day| noted(day.date))
                    .show(ui);
            },
            book(CalendarViewKind::Month),
        );
    harness.run();
    let cell = harness.rect_of(Role::GridCell, "Wednesday, March 11, 2026, Today");
    let notes: Vec<egui::Pos2> = harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| {
            if let egui::Shape::Text(text) = &clipped.shape
                && text.galley.text() == "On call"
            {
                Some(text.pos)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(notes.len(), 1, "one day has a note");
    assert!(
        notes.iter().all(|note| cell.contains(*note)),
        "{notes:?} {cell:?}"
    );
}

// RC-CALENDAR-VIEW-5.2: Edit reports the choice and opens no editor of the calendar's own.
#[test]
fn edit_opens_no_editor() {
    let mut harness = calendar(book(CalendarViewKind::Week));
    harness.run();
    harness
        .focus(Role::Button, "Review, 10:00 – 11:00 AM")
        .run();
    harness.press_with(Modifiers::SHIFT, Key::F10).run();
    harness.click_label("Edit").run();
    harness.run();
    assert_eq!(harness.state().menu.len(), 1);
    assert_eq!(harness.query_all_by_role(Role::TextInput).count(), 0);
    assert!(harness.query_by_role(Role::Dialog).is_none());
}

// RC-FOCUS-3.3: an event let go while the calendar is not drawn is drawn on its own days again.
#[test]
fn an_event_let_go_unseen_stays_on_its_days() {
    super::drags::assert_a_drag_let_go_unseen_is_over(
        "calendar view",
        || calendar(book(CalendarViewKind::Month)),
        |harness| {
            let rect = |role, label| harness.rect_of(role, label);
            let cell = rect(Role::GridCell, "Monday, March 2, 2026");
            let from = rect(Role::Button, "Offsite, March 2 – 4").center();
            (from, from + egui::vec2(cell.width(), 5.0 * cell.height()))
        },
        |harness| {
            format!(
                "{:?} {}",
                when(harness, "offsite"),
                dashed_shapes(harness.output())
            )
        },
    );
}

/// How many lines the frame draws: the outline of a preview is dashed, a line a dash.
fn dashed_shapes(output: &egui::FullOutput) -> usize {
    output
        .shapes
        .iter()
        .filter(|clipped| matches!(clipped.shape, egui::Shape::LineSegment { .. }))
        .count()
}

// RC-CALENDAR-VIEW-6.2: an event dragged on the time grid takes the minute under the pointer, also
// while the wheel scrolls the page under it.
#[test]
fn an_event_dragged_over_a_scrolling_grid_takes_the_time_under_the_pointer() {
    let mut book = book(CalendarViewKind::Week);
    book.events = vec![CalendarEvent::timed(
        "early",
        "Early",
        at("2026-03-11", 6, 0),
        at("2026-03-11", 7, 0),
    )];
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1100.0, 600.0))
        .build_ui_state(
            |ui, book: &mut Book| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let response = CalendarView::new("Team", &book.events, &mut book.state)
                        .editable(true)
                        .show(ui);
                    book.changes.extend(response.change);
                });
            },
            book,
        );
    harness.run();
    let event = |harness: &Harness<'_, Book>| {
        harness
            .query_all_by_role(Role::Button)
            .find(|node| {
                let label = node.accesskit_node().label().unwrap_or_default();
                label.starts_with("Early")
            })
            .expect("the event")
            .rect()
    };
    let before = event(&harness);
    let grab = before.center();
    harness.event(Event::PointerMoved(grab));
    harness.run();
    harness.event(primary(grab, true));
    harness.run();
    for by in [4.0, 10.0] {
        harness.event(Event::PointerMoved(grab + egui::vec2(0.0, by)));
        harness.run();
    }
    harness.event(wheel_event(egui::vec2(0.0, -200.0)));
    harness.run_steps(30);
    let to = grab + egui::vec2(0.0, 10.0);
    harness.event(primary(to, false));
    harness.run();
    // 210 pixels down the grid at 40 an hour: 5 hours and a quarter.
    let changes: Vec<CalendarWhen> = harness
        .state()
        .changes
        .iter()
        .map(|change| change.next.when)
        .collect();
    let landed = CalendarEvent::timed(
        "early",
        "Early",
        at("2026-03-11", 11, 15),
        at("2026-03-11", 12, 15),
    );
    assert_eq!(changes, [landed.when]);
}

/// The painted order of the first shape that `found` picks.
fn painted_at<S>(harness: &Harness<'_, S>, found: impl Fn(&egui::Shape) -> bool) -> Option<usize> {
    let shapes = &harness.output().shapes;
    shapes.iter().position(|clipped| found(&clipped.shape))
}

// RC-CALENDAR-VIEW-2.3: an event over several days lies on the lines between them, in one piece.
#[test]
fn day_lines_lie_under_the_events_that_cross_them() {
    for view in [CalendarViewKind::Month, CalendarViewKind::Week] {
        let mut harness = calendar(book(view));
        harness.run();
        let bar = harness
            .get_all_by_role(Role::Button)
            .find(|node| {
                node.accesskit_node()
                    .label()
                    .is_some_and(|label| label.contains("Sprint"))
            })
            .map(|node| node.rect())
            .expect("the bar");
        let fill = painted_at(&harness, |shape| {
            matches!(shape, egui::Shape::Rect(rect)
                if rect.rect.contains(bar.center()) && rect.rect.height() < bar.height() + 2.0)
        })
        .expect("the bar's fill");
        let crossing = |shape: &egui::Shape| {
            matches!(shape, egui::Shape::LineSegment { points: [a, b], .. }
                if (a.x - b.x).abs() < 0.01
                    && a.x > bar.left() + 1.0
                    && a.x < bar.right() - 1.0
                    && egui::Rangef::new(a.y, b.y).contains(bar.center().y))
        };
        let shapes = &harness.output().shapes;
        let last = shapes.iter().rposition(|clipped| crossing(&clipped.shape));
        assert!(last.expect("a day line") < fill, "{view:?}");
    }
}

// RC-CALENDAR-VIEW-2.5: a short event shows no part of a line that does not fit.
#[test]
fn a_half_hour_event_cuts_no_letters() {
    let mut harness = calendar(book(CalendarViewKind::Week));
    harness.run();
    let event = harness
        .get_all_by_role(Role::Button)
        .find(|node| {
            node.accesskit_node()
                .label()
                .is_some_and(|label| label.contains("Standup"))
        })
        .map(|node| node.rect())
        .expect("the event");
    let lines = harness.output().shapes.iter().filter_map(|clipped| {
        let egui::Shape::Text(text) = &clipped.shape else {
            return None;
        };
        event
            .contains(text.pos)
            .then_some((text, clipped.clip_rect))
    });
    let mut drawn = 0;
    for (text, clip) in lines {
        drawn += 1;
        assert!(clip.bottom() <= event.bottom() - 1.0, "{clip:?} {event:?}");
        for row in &text.galley.rows {
            let top = text.pos.y + row.pos.y;
            assert!(
                drawn == 1 || top + row.height() <= event.bottom(),
                "{:?} hangs out",
                text.galley.text()
            );
        }
    }
    assert!(drawn > 0);
}

// RC-CALENDAR-VIEW-1.4: the week's column header and the agenda's heading draw today in the accent
// ink and the other days muted.
#[test]
fn today_stands_out_in_the_week_and_the_agenda() {
    for (kind, today, other) in [
        (CalendarViewKind::Week, "Wed", "Tue"),
        (CalendarViewKind::Agenda, "Wednesday, March 11, 2026", ""),
    ] {
        let mut harness = calendar(book(kind));
        harness.run();
        let theme = rusty_components::Theme::of_ctx(&harness.ctx);
        let texts = super::drawing::painted_texts(&harness);
        let color = |name: &str| {
            let mut found = texts.iter().filter(|painted| painted.text == name);
            found.next().map(|painted| painted.color)
        };
        assert_eq!(color(today), Some(theme.accent_ink()), "{kind:?}");
        if !other.is_empty() {
            assert_eq!(color(other), Some(theme.muted()), "{kind:?}");
        }
    }
}

// RC-CALENDAR-VIEW-6.2: while an event is dragged, dashes in the accent color outline the place
// where it would land.
#[test]
fn a_dragged_event_shows_a_dashed_preview() {
    let mut harness = calendar(book(CalendarViewKind::Week));
    harness.run();
    let accent = rusty_components::Theme::of_ctx(&harness.ctx).accent();
    let dashes = |harness: &Harness<'_, Book>| {
        let mut places = egui::Rect::NOTHING;
        for clipped in &harness.output().shapes {
            if let egui::Shape::LineSegment { points, stroke } = &clipped.shape
                && stroke.color == accent
                && (stroke.width - 2.0).abs() < 0.01
                && points[0].distance(points[1]) < 5.0
            {
                places.extend_with(points[0]);
                places.extend_with(points[1]);
            }
        }
        places
    };
    assert_eq!(dashes(&harness), egui::Rect::NOTHING);
    let block = harness.rect_of(Role::Button, "Review, 10:00 – 11:00 AM");
    let from = block.center();
    harness.event(Event::PointerMoved(from));
    harness.run();
    harness.event(primary(from, true));
    harness.run();
    for down in [20.0, 40.0] {
        harness.event(Event::PointerMoved(from + egui::vec2(0.0, down)));
        harness.run();
    }
    let preview = dashes(&harness);
    assert!(
        (preview.center().y - block.center().y - 40.0).abs() < 2.0,
        "an hour on: {preview:?} from {block:?}"
    );
    assert!(
        (preview.height() - block.height()).abs() < 4.0,
        "{preview:?}"
    );
    harness.event(primary(from + egui::vec2(0.0, 40.0), false));
    harness.run();
    assert_eq!(dashes(&harness), egui::Rect::NOTHING, "gone once dropped");
}
