//! Behaviour of the calendar view, driven through its accessibility tree by role and label, with
//! keys and pointer drags as a user would. The harness state owns the events and applies each
//! change, as an owner does.

use egui::{Event, Key, Modifiers, PointerButton, Pos2, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    CalendarChangeKind, CalendarDragMode, CalendarEvent, CalendarEventChange, CalendarMenuAction,
    CalendarMenuEntry, CalendarTime, CalendarView, CalendarViewKind, CalendarViewState,
    CalendarWhen, Date, MenuEntry,
};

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

fn press(harness: &Harness<'_, Book>, at: Pos2, pressed: bool) {
    harness.event(Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    });
}

fn drag(harness: &mut Harness<'_, Book>, from: Pos2, to: Pos2) {
    harness.event(Event::PointerMoved(from));
    harness.run();
    press(harness, from, true);
    harness.run();
    for step in 1..=4 {
        let t = step as f32 / 4.0;
        harness.event(Event::PointerMoved(from + (to - from) * t));
        harness.run();
    }
    press(harness, to, false);
    harness.run();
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

    harness
        .get_by_role_and_label(Role::Button, "Next month")
        .click();
    harness.run();
    harness.get_by_role_and_label(Role::Grid, "April 2026");
    assert_eq!(harness.state().state.date, day("2026-04-11"));
    harness.get_by_role_and_label(Role::Button, "Today").click();
    harness.run();
    assert_eq!(harness.state().state.date, day("2026-03-11"));
    assert_eq!(harness.state().date_changes, 2);
}

#[test]
fn day_keys_move_the_focused_day_and_focus_follows() {
    // RC-CALENDAR-VIEW-4.2
    let mut harness = calendar(book(CalendarViewKind::Month));
    harness.run();
    harness
        .get_by_role_and_label(Role::GridCell, "Wednesday, March 11, 2026, Today")
        .focus();
    harness.run();
    harness.key_press(Key::ArrowRight);
    harness.run();
    harness.run();
    assert_eq!(harness.state().state.date, day("2026-03-12"));
    assert!(
        harness
            .get_by_role_and_label(Role::GridCell, "Thursday, March 12, 2026")
            .is_focused()
    );
    harness.key_press(Key::ArrowDown);
    harness.run();
    assert_eq!(harness.state().state.date, day("2026-03-19"));
    harness.key_press(Key::Home);
    harness.run();
    assert_eq!(harness.state().state.date, day("2026-03-15"));
    harness.key_press(Key::End);
    harness.run();
    assert_eq!(harness.state().state.date, day("2026-03-21"));
    harness.key_press(Key::PageDown);
    harness.run();
    harness.run();
    assert_eq!(harness.state().state.date, day("2026-04-21"));
    harness.get_by_role_and_label(Role::Grid, "April 2026");
    assert!(
        harness
            .get_by_role_and_label(Role::GridCell, "Tuesday, April 21, 2026")
            .is_focused()
    );
}

#[test]
fn a_crowded_day_lists_every_event_behind_its_more_button() {
    // RC-CALENDAR-VIEW-2.4
    let mut harness = calendar(book(CalendarViewKind::Month));
    harness.run();
    // Five events cover Mar 11: two rows show, the third is the button.
    harness
        .get_by_role_and_label(Role::Button, "+3 more")
        .click();
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Lunch, 12:00 – 1:00 PM");
    harness
        .get_by_role_and_label(Role::Button, "Review, 10:00 – 11:00 AM")
        .click();
    harness.run();
    assert_eq!(harness.state().actions, vec!["review".to_owned()]);
}

#[test]
fn presses_and_keys_report_and_step_events() {
    // RC-CALENDAR-VIEW-2.2, 6.3
    let mut harness = calendar(book(CalendarViewKind::Month));
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Offsite, March 2 – 4")
        .click();
    harness.run();
    assert_eq!(harness.state().actions, vec!["offsite".to_owned()]);

    harness
        .get_by_role_and_label(Role::Button, "Sprint, March 9 – 13")
        .focus();
    harness.run();
    harness.key_press(Key::ArrowRight);
    harness.run();
    harness.run();
    assert_eq!(
        when(&harness, "sprint"),
        CalendarWhen::AllDay {
            first: day("2026-03-10"),
            last: day("2026-03-14")
        }
    );
    // Focus stays on the event, and its new start day is the focused day.
    assert!(
        harness
            .get_by_role_and_label(Role::Button, "Sprint, March 10 – 14")
            .is_focused()
    );
    assert_eq!(harness.state().state.date, day("2026-03-10"));
    harness.key_press(Key::ArrowDown);
    harness.run();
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
    harness
        .get_by_role_and_label(Role::Button, "Sprint, March 9 – 13")
        .focus();
    harness.run();
    harness.key_press(Key::ArrowRight);
    harness.run();
    assert_eq!(harness.state().changes.len(), 0);
    // A refused move leaves the day keys to the grid.
    assert_eq!(harness.state().state.date, day("2026-03-12"));
    // The end edge still resizes.
    harness.get_by_role_and_label(Role::Button, "Change end of Sprint");
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Change end of Holiday")
            .is_none()
    );
}

#[test]
fn dragging_a_bar_moves_it_by_days_and_reports_once() {
    // RC-CALENDAR-VIEW-6.2
    let mut harness = calendar(book(CalendarViewKind::Month));
    harness.run();
    let cell = harness
        .get_by_role_and_label(Role::GridCell, "Monday, March 2, 2026")
        .rect();
    let bar = harness
        .get_by_role_and_label(Role::Button, "Offsite, March 2 – 4")
        .rect();
    let from = bar.center();
    drag(&mut harness, from, from + egui::vec2(cell.width(), 0.0));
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
    let block = harness
        .get_by_role_and_label(Role::Button, "Review, 10:00 – 11:00 AM")
        .rect();
    // 40 pixels an hour.
    assert!((block.height() - 40.0).abs() < 1.0);
    let from = block.center();
    drag(&mut harness, from, from + egui::vec2(0.0, 20.0));
    assert_eq!(
        when(&harness, "review"),
        CalendarWhen::Timed {
            start: at("2026-03-11", 10, 30),
            end: at("2026-03-11", 11, 30)
        }
    );
    // The end edge changes the end only.
    let block = harness
        .get_by_role_and_label(Role::Button, "Change end of Review")
        .rect();
    drag(
        &mut harness,
        block.center(),
        block.center() + egui::vec2(0.0, 10.0),
    );
    assert_eq!(
        when(&harness, "review"),
        CalendarWhen::Timed {
            start: at("2026-03-11", 10, 30),
            end: at("2026-03-11", 11, 45)
        }
    );
    // Keys step 15 minutes up and down on the grid.
    harness
        .get_by_role_and_label(Role::Button, "Lunch, 12:00 – 1:00 PM")
        .focus();
    harness.run();
    harness.key_press(Key::ArrowUp);
    harness.run();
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
    let block = harness
        .get_by_role_and_label(Role::Button, "Review, 10:00 – 11:00 AM")
        .rect();
    drag(
        &mut harness,
        block.center(),
        block.center() + egui::vec2(0.0, 40.0),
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
    assert!(
        harness
            .query_by_role_and_label(Role::Heading, "Sunday, March 8, 2026")
            .is_none()
    );
    harness.get_by_role_and_label(Role::Button, "Holiday, March 11");
    // One allowed view shows no choice.
    assert!(
        harness
            .query_by_role_and_label(Role::RadioGroup, "View")
            .is_none()
    );
    harness
        .get_by_role_and_label(Role::Button, "Next week")
        .click();
    harness.run();
    harness.get_by_role_and_label(Role::Heading, "Thursday, March 19, 2026");
    harness
        .get_by_role_and_label(Role::Button, "Next week")
        .click();
    harness.run();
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
    harness
        .get_by_role_and_label(Role::RadioButton, "Day")
        .click();
    harness.run();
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
        .get_by_role_and_label(Role::Button, "Review, 10:00 – 11:00 AM")
        .focus();
    harness.run();
    harness.key_press_modifiers(Modifiers::SHIFT, Key::F10);
    harness.run();
    harness.get_by_label("Edit").click();
    harness.run();
    assert_eq!(
        harness.state().menu,
        vec![CalendarMenuAction {
            event: "review".to_owned(),
            action: "edit".to_owned()
        }]
    );
    harness
        .get_by_role_and_label(Role::Button, "Holiday, March 11")
        .focus();
    harness.run();
    // The Context Menu key opens it as Shift+F10 does.
    harness.key_press(Key::Menu);
    harness.run();
    assert!(harness.query_by_label("Edit").is_none());
    harness.get_by_label("Copy");
}

// RC-FOCUS-3.1, 3.2
#[test]
fn only_the_primary_button_moves_an_event() {
    super::drags::assert_only_the_primary_button_drags(
        "calendar view",
        || calendar(book(CalendarViewKind::Month)),
        |harness| {
            let rect = |role, label| harness.get_by_role_and_label(role, label).rect();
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
    assert!(
        harness
            .get_by_role_and_label(Role::Button, "Today")
            .accesskit_node()
            .is_disabled()
    );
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
        let cell = harness
            .get_by_role_and_label(Role::GridCell, clicked)
            .rect();
        let at = egui::pos2(cell.center().x, cell.max.y - 3.0);
        harness.event(Event::PointerMoved(at));
        press(&harness, at, true);
        press(&harness, at, false);
        harness.run();
        assert!(
            harness
                .get_by_role_and_label(Role::GridCell, clicked)
                .is_focused(),
            "{clicked}"
        );
        harness.key_press(Key::ArrowRight);
        harness.run();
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
        .get_by_role_and_label(Role::GridCell, "Monday, March 2, 2026")
        .rect()
        .width();
    let edge = harness
        .get_by_role_and_label(Role::Button, "Change end of Trip")
        .rect()
        .center();
    drag(&mut harness, edge, edge + egui::vec2(2.0 * width, 0.0));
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
    let edge = harness
        .get_by_role_and_label(Role::Button, "Change end of Call")
        .rect()
        .center();
    drag(&mut harness, edge, edge + egui::vec2(30.0, 0.0));
    assert_eq!(harness.state().changes, Vec::new());
    drag(&mut harness, edge, edge + egui::vec2(0.0, 20.0));
    assert_eq!(
        harness.state().changes.len(),
        1,
        "a real drag still reports"
    );
}

fn event_focused(harness: &Harness<'_, Book>, label: &str) -> bool {
    harness
        .get_by_role_and_label(Role::Button, label)
        .is_focused()
}

#[test]
fn a_press_gives_an_event_focus_and_makes_its_day_the_focused_day() {
    // RC-CALENDAR-VIEW-4.2, 2.2
    let mut harness = calendar(book(CalendarViewKind::Month));
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Offsite, March 2 – 4")
        .click();
    harness.run();
    assert_eq!(harness.state().actions, vec!["offsite".to_owned()]);
    assert_eq!(harness.state().state.date, day("2026-03-02"));
    assert!(event_focused(&harness, "Offsite, March 2 – 4"));
    harness.key_press(Key::ArrowRight);
    harness.run();
    assert_eq!(
        when(&harness, "offsite"),
        CalendarWhen::AllDay {
            first: day("2026-03-03"),
            last: day("2026-03-05")
        }
    );
    assert!(event_focused(&harness, "Offsite, March 3 – 5"));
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
        harness
            .get_by_role_and_label(Role::Button, "Sprint, March 9 – 13")
            .focus();
        harness.run();
        harness.state_mut().events[1].when = CalendarWhen::AllDay {
            first: day("2026-03-12"),
            last: day("2026-03-13"),
        };
        harness.run();
        assert!(event_focused(&harness, "Sprint, March 12 – 13"), "{view:?}");
        assert_eq!(harness.state().state.date, day("2026-03-12"));
        harness.key_press(Key::ArrowRight);
        harness.run();
        assert_eq!(harness.state().changes.len(), 1, "{view:?}");
    }
}

#[test]
fn a_focused_event_that_goes_hands_focus_to_its_day() {
    // RC-CALENDAR-VIEW-2.2
    for view in [CalendarViewKind::Month, CalendarViewKind::Week] {
        let mut harness = calendar(book(view));
        harness.run();
        harness
            .get_by_role_and_label(Role::Button, "Sprint, March 9 – 13")
            .focus();
        harness.run();
        harness
            .state_mut()
            .events
            .retain(|event| event.id != "sprint");
        harness.run();
        assert!(
            harness
                .get_by_role_and_label(Role::GridCell, "Wednesday, March 11, 2026, Today")
                .is_focused(),
            "{view:?}"
        );
        harness.key_press(Key::ArrowRight);
        harness.run();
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
        .get_by_role_and_label(Role::Button, "Review, 10:00 – 11:00 AM")
        .focus();
    harness.run();
    harness
        .state_mut()
        .events
        .retain(|event| event.id != "review");
    harness.run();
    assert!(event_focused(&harness, "Lunch, 12:00 – 1:00 PM"));
    harness
        .state_mut()
        .events
        .retain(|event| event.id != "lunch");
    harness.run();
    assert!(event_focused(&harness, "Standup, 9:00 – 9:30 AM"));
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
    harness.get_by_role_and_label(Role::Button, name).focus();
    harness.run();
    harness.key_press(Key::ArrowRight);
    harness.run();
    assert_eq!(harness.state().changes.len(), 1);
    assert_eq!(harness.state().state.date, day("2026-03-11"));
    assert!(event_focused(&harness, name));
    // Nothing waits for the event: focus elsewhere stays there.
    harness.get_by_role_and_label(Role::Button, "Today").focus();
    harness.run();
    harness.state_mut().events[3].when = CalendarWhen::Timed {
        start: at("2026-03-12", 10, 0),
        end: at("2026-03-12", 11, 0),
    };
    harness.run();
    assert!(event_focused(&harness, "Today"));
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
    harness
        .get_by_role_and_label(Role::Button, "Next month")
        .click();
    harness.run();
    assert_eq!(harness.state().state.date, day("9998-12-31"));
    let mut early = book(CalendarViewKind::Month);
    early.state.date = day("0002-01-10");
    let mut harness = calendar(early);
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Previous month")
        .click();
    harness.run();
    assert_eq!(harness.state().state.date, day("0002-01-01"));
}

// RC-CALENDAR-VIEW-1.7: the day view is one column of the week's time grid.
#[test]
fn the_day_view_shows_one_day() {
    let mut harness = calendar(book(CalendarViewKind::Day));
    harness.run();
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
    let cell = harness
        .get_by_role_and_label(Role::GridCell, "Wednesday, March 11, 2026, Today")
        .rect();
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
        .get_by_role_and_label(Role::Button, "Review, 10:00 – 11:00 AM")
        .focus();
    harness.run();
    harness.key_press_modifiers(Modifiers::SHIFT, Key::F10);
    harness.run();
    harness.get_by_label("Edit").click();
    harness.run();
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
            let rect = |role, label| harness.get_by_role_and_label(role, label).rect();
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
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    harness.event(Event::PointerMoved(grab));
    harness.run();
    harness.event(button(grab, true));
    harness.run();
    for by in [4.0, 10.0] {
        harness.event(Event::PointerMoved(grab + egui::vec2(0.0, by)));
        harness.run();
    }
    harness.event(Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -200.0),
        phase: egui::TouchPhase::Move,
        modifiers: Modifiers::NONE,
        source: egui::MouseWheelSource::Wheel,
    });
    harness.run_steps(30);
    let to = grab + egui::vec2(0.0, 10.0);
    harness.event(button(to, false));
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
