//! Behaviour of the timeline, driven through its accessibility tree by role and label, with
//! keys and pointer drags as a user would. The harness state owns the items and applies each
//! change, as an owner does.

use std::collections::BTreeSet;

use egui::{Event, Key, Modifiers, PointerButton, Pos2, Role, Shape, pos2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    Date, SelectionMode, Timeline, TimelineChange, TimelineChangeKind, TimelineDependency,
    TimelineItem, TimelineRow, TimelineScale, TimelineView,
};

fn day(text: &str) -> Date {
    Date::parse(text).expect("a date")
}

struct Plan {
    rows: Vec<TimelineRow>,
    items: Vec<TimelineItem>,
    dependencies: Vec<TimelineDependency>,
    scale: TimelineScale,
    selection: BTreeSet<String>,
    mode: SelectionMode,
    changes: Vec<TimelineChange>,
    refuse_resize: bool,
    view: TimelineView,
    range: Option<(Date, Date)>,
    editable: bool,
}

fn plan() -> Plan {
    Plan {
        rows: vec![
            TimelineRow::new("design", "Design").children(vec![
                TimelineRow::new("research", "Research"),
                TimelineRow::new("layout", "Layout"),
            ]),
            TimelineRow::new("launch", "Launch"),
        ],
        items: vec![
            TimelineItem::bar(
                "interviews",
                "research",
                "Interviews",
                day("2026-03-02"),
                day("2026-03-06"),
            )
            .progress(0.5),
            TimelineItem::bar(
                "sketches",
                "layout",
                "Sketches",
                day("2026-03-05"),
                day("2026-03-10"),
            ),
            TimelineItem::milestone("release", "launch", "Release", day("2026-03-16")),
            TimelineItem::bar(
                "notes",
                "launch",
                "Notes",
                day("2026-03-18"),
                day("2026-03-19"),
            )
            .read_only(true),
        ],
        dependencies: vec![
            TimelineDependency::new("interviews", "sketches"),
            TimelineDependency::new("sketches", "release"),
        ],
        scale: TimelineScale::Day,
        selection: BTreeSet::new(),
        mode: SelectionMode::Single,
        changes: Vec::new(),
        refuse_resize: false,
        view: TimelineView::Chart,
        range: None,
        editable: true,
    }
}

fn timeline(plan: Plan) -> Harness<'static, Plan> {
    Harness::builder()
        .with_size(egui::vec2(1200.0, 600.0))
        .build_ui_state(
            |ui, plan: &mut Plan| {
                let refuse = plan.refuse_resize;
                let mut timeline = Timeline::new("Plan", &plan.rows, &plan.items);
                if let Some((first, last)) = plan.range {
                    timeline = timeline.range(first, last);
                }
                let response = timeline
                    .dependencies(&plan.dependencies)
                    .scale(plan.scale)
                    .today(day("2026-03-04"))
                    .selection(plan.mode, &mut plan.selection)
                    .editable(plan.editable)
                    .view(plan.view)
                    .can_change(move |_, change| !(refuse && change == TimelineChangeKind::Resize))
                    .show(ui);
                if let Some(change) = response.change {
                    if let Some(item) = plan.items.iter_mut().find(|item| item.id == change.next.id)
                    {
                        *item = change.next.clone();
                    }
                    plan.changes.push(change);
                }
            },
            plan,
        )
}

fn description(harness: &Harness<'_, Plan>, label: &str) -> String {
    harness
        .get_by_role_and_label(Role::Button, label)
        .accesskit_node()
        .description()
        .unwrap_or_default()
}

fn days(harness: &Harness<'_, Plan>, id: &str) -> (Date, Date) {
    harness
        .state()
        .items
        .iter()
        .find(|item| item.id == id)
        .expect("the item")
        .days()
}

#[test]
fn items_are_described_buttons_in_named_rows() {
    // RC-TIMELINE-1.1, 1.5, 1.6, 1.7, 4.1, 4.2
    let mut harness = timeline(plan());
    harness.run();
    harness.get_by_role_and_label(Role::Group, "Plan");
    assert_eq!(
        description(&harness, "Interviews"),
        "Mar 2, 2026 to Mar 6, 2026. 50% complete. Arrow keys move it; Shift and arrow keys \
         change its end"
    );
    assert_eq!(
        description(&harness, "Sketches"),
        "Mar 5, 2026 to Mar 10, 2026. Depends on Interviews. Starts before an item it depends \
         on ends. Arrow keys move it; Shift and arrow keys change its end"
    );
    assert_eq!(
        description(&harness, "Release"),
        "Milestone on Mar 16, 2026. Depends on Sketches. Arrow keys move it"
    );
    assert_eq!(
        description(&harness, "Notes"),
        "Mar 18, 2026 to Mar 19, 2026"
    );
}

#[test]
fn collapsing_a_group_hides_its_rows_and_items() {
    // RC-TIMELINE-1.4
    let mut harness = timeline(plan());
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Design")
        .click();
    harness.run();
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Interviews")
            .is_none()
    );
    harness.get_by_role_and_label(Role::Button, "Release");
    harness
        .get_by_role_and_label(Role::Button, "Design")
        .click();
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Interviews");
}

#[test]
fn arrows_move_items_by_a_unit_and_shift_moves_a_bars_end() {
    // RC-TIMELINE-2.2
    let mut harness = timeline(Plan {
        scale: TimelineScale::Week,
        ..plan()
    });
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Interviews")
        .focus();
    harness.run();
    harness.key_press(Key::ArrowRight);
    harness.run();
    assert_eq!(
        days(&harness, "interviews"),
        (day("2026-03-09"), day("2026-03-13"))
    );
    harness.key_press_modifiers(Modifiers::SHIFT, Key::ArrowLeft);
    harness.run();
    assert_eq!(
        days(&harness, "interviews"),
        (day("2026-03-09"), day("2026-03-09"))
    );
    // The end never goes before the start.
    harness.key_press_modifiers(Modifiers::SHIFT, Key::ArrowLeft);
    harness.run();
    assert_eq!(harness.state().changes.len(), 2);

    // A milestone moves but has no end to change.
    harness
        .get_by_role_and_label(Role::Button, "Release")
        .focus();
    harness.run();
    harness.key_press_modifiers(Modifiers::SHIFT, Key::ArrowRight);
    harness.run();
    assert_eq!(harness.state().changes.len(), 2);
    harness.key_press(Key::ArrowLeft);
    harness.run();
    assert_eq!(
        days(&harness, "release"),
        (day("2026-03-09"), day("2026-03-09"))
    );
}

#[test]
fn read_only_items_and_refused_resizes_stay_put() {
    // RC-TIMELINE-2.3
    let mut harness = timeline(Plan {
        refuse_resize: true,
        ..plan()
    });
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Notes").focus();
    harness.run();
    harness.key_press(Key::ArrowRight);
    harness.run();
    assert_eq!(harness.state().changes, Vec::<TimelineChange>::new());
    harness
        .get_by_role_and_label(Role::Button, "Interviews")
        .focus();
    harness.run();
    harness.key_press_modifiers(Modifiers::SHIFT, Key::ArrowRight);
    harness.run();
    assert_eq!(harness.state().changes, Vec::<TimelineChange>::new());
    harness.key_press(Key::ArrowRight);
    harness.run();
    assert_eq!(
        days(&harness, "interviews"),
        (day("2026-03-03"), day("2026-03-07"))
    );
}

fn press(harness: &Harness<'_, Plan>, at: Pos2, pressed: bool) {
    harness.event(Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    });
}

fn drag(harness: &mut Harness<'_, Plan>, from: Pos2, to: Pos2) {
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
fn dragging_moves_by_whole_days_and_reports_once() {
    // RC-TIMELINE-2.1
    let mut harness = timeline(plan());
    harness.run();
    let rect = harness
        .get_by_role_and_label(Role::Button, "Sketches")
        .rect();
    let from = rect.center();
    drag(&mut harness, from, from + egui::vec2(64.0, 0.0));
    assert_eq!(harness.state().changes.len(), 1);
    assert_eq!(
        days(&harness, "sketches"),
        (day("2026-03-07"), day("2026-03-12"))
    );
    assert_eq!(
        harness.state().selection,
        BTreeSet::new(),
        "a drag does not select"
    );

    // The end handle moves the last day only.
    let rect = harness
        .get_by_role_and_label(Role::Button, "Sketches")
        .rect();
    let end = pos2(rect.max.x - 2.0, rect.center().y);
    drag(&mut harness, end, end + egui::vec2(32.0, 0.0));
    assert_eq!(
        days(&harness, "sketches"),
        (day("2026-03-07"), day("2026-03-13"))
    );

    // A quick press that barely moves is a press.
    let from = harness
        .get_by_role_and_label(Role::Button, "Sketches")
        .rect()
        .center();
    harness.event(Event::PointerMoved(from));
    harness.run();
    press(&harness, from, true);
    harness.event(Event::PointerMoved(from + egui::vec2(1.0, 0.0)));
    press(&harness, from + egui::vec2(1.0, 0.0), false);
    harness.run();
    assert_eq!(harness.state().changes.len(), 2);
    assert_eq!(
        harness.state().selection,
        BTreeSet::from(["sketches".to_owned()])
    );
}

#[test]
fn presses_select_one_item_or_several() {
    // RC-TIMELINE-2.4
    let mut harness = timeline(plan());
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Interviews")
        .click();
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Release")
        .click();
    harness.run();
    assert_eq!(
        harness.state().selection,
        BTreeSet::from(["release".to_owned()])
    );
    harness
        .get_by_role_and_label(Role::Button, "Release")
        .click();
    harness.run();
    assert_eq!(harness.state().selection, BTreeSet::new());

    harness.state_mut().mode = SelectionMode::Multiple;
    harness
        .get_by_role_and_label(Role::Button, "Interviews")
        .click();
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Release")
        .click();
    harness.run();
    assert_eq!(
        harness.state().selection,
        BTreeSet::from(["interviews".to_owned(), "release".to_owned()])
    );
}

fn table_plan() -> Harness<'static, Plan> {
    let mut plan = plan();
    plan.view = TimelineView::Table;
    // An item in a row the timeline does not have is not listed.
    plan.items.push(TimelineItem::milestone(
        "stray",
        "elsewhere",
        "Stray",
        day("2026-03-01"),
    ));
    timeline(plan)
}

fn row_headers(harness: &Harness<'_, Plan>) -> Vec<String> {
    let mut headers: Vec<(f32, String)> = harness
        .query_all_by_role(Role::RowHeader)
        .map(|node| {
            (
                node.rect().top(),
                node.accesskit_node().label().unwrap_or_default(),
            )
        })
        .collect();
    headers.sort_by(|a, b| a.0.total_cmp(&b.0));
    headers.into_iter().map(|(_, label)| label).collect()
}

#[test]
fn the_table_view_lists_items_in_row_order_with_their_days() {
    // RC-TIMELINE-3.1
    let mut harness = table_plan();
    harness.run();
    assert_eq!(
        row_headers(&harness),
        ["Interviews", "Sketches", "Release", "Notes"]
    );
    for header in ["Item", "Row", "Start", "End", "Progress"] {
        harness.get_by_role_and_label(Role::ColumnHeader, header);
    }
    harness.get_by_label("Mar 2, 2026");
    harness.get_by_label("Mar 10, 2026");
    harness.get_by_role_and_label(Role::Cell, "50%");
    harness.get_by_role_and_label(Role::Cell, "Research");
    // Item sorts.
    harness
        .get_by_role_and_label(Role::ColumnHeader, "Item")
        .click();
    harness.run();
    harness.run();
    assert_eq!(
        row_headers(&harness),
        ["Interviews", "Notes", "Release", "Sketches"]
    );
}

#[test]
fn the_table_view_shares_the_selection() {
    // RC-TIMELINE-3.1, RC-TIMELINE-2.4
    let mut harness = table_plan();
    harness.state_mut().selection.insert("sketches".to_owned());
    harness.run();
    harness.run();
    let selected = |harness: &Harness<'_, Plan>, name: &str| {
        harness
            .get_by_role_and_label(Role::Row, name)
            .accesskit_node()
            .is_selected()
    };
    assert_eq!(selected(&harness, "Sketches"), Some(true));
    harness
        .get_by_role_and_label(Role::RowHeader, "Release")
        .click();
    harness.run();
    harness.run();
    let only: BTreeSet<String> = ["release".to_owned()].into();
    assert_eq!(harness.state().selection, only, "single selection replaces");
    harness.state_mut().view = TimelineView::Chart;
    harness.run();
    harness.run();
    assert_eq!(
        harness
            .get_by_role_and_label(Role::Button, "Release")
            .accesskit_node()
            .toggled(),
        Some(egui::accesskit::Toggled::True),
        "the chart shows the table's selection"
    );
}

// RC-FOCUS-3.1, 3.2
#[test]
fn only_the_primary_button_moves_a_bar() {
    super::drags::assert_only_the_primary_button_drags(
        "timeline",
        || timeline(plan()),
        |harness| {
            let bar = harness.get_by_role_and_label(Role::Button, "Interviews");
            let from = bar.rect().center();
            (from, from + egui::vec2(64.0, 0.0))
        },
        |harness| format!("{:?}", days(harness, "interviews")),
    );
}

#[test]
fn items_far_apart_draw_what_shows() {
    // RC-TIMELINE-1.2, 1.7: over all the supported days, an item to the last supported day, another before it ends (so its
    // connector is dashed across the whole axis), at every scale.
    let mut plan = plan();
    plan.items[0].end = Some(day("9998-12-31"));
    plan.items[1].start = day("0002-01-01");
    plan.range = Some((day("0002-01-01"), day("9998-12-31")));
    let mut harness = timeline(plan);
    for scale in TimelineScale::ALL {
        harness.state_mut().scale = scale;
        harness.step();
        harness.step();
        harness.get_by_role_and_label(Role::Button, "Interviews");
        assert!(harness.output().shapes.len() < 2_000);
        harness.get_by_role_and_label(Role::Button, "Sketches");
    }
}

#[test]
fn items_on_days_out_of_range_are_left_out() {
    // RC-TIMELINE-1.2
    let mut plan = plan();
    plan.items[0].end = Some(day("9999-12-31"));
    plan.items[1].start = Date::from_days(i64::MIN);
    plan.items[2].start = Date::from_days(i64::MAX);
    let mut harness = timeline(plan);
    harness.step();
    for label in ["Interviews", "Sketches", "Release"] {
        assert!(
            harness
                .query_by_role_and_label(Role::Button, label)
                .is_none()
        );
    }
    let notes = harness.get_by_role_and_label(Role::Button, "Notes").rect();
    assert!(notes.left() < 1200.0, "the axis fits the items that show");
}

#[test]
fn an_unreadable_range_shows_the_items() {
    // RC-TIMELINE-1.2, 2.1: a range that ends before it starts, or out of the supported days,
    // counts for nothing, for the drags too.
    for range in [
        (day("2026-05-01"), day("2026-01-01")),
        (day("2026-01-01"), Date::from_days(i64::MAX)),
    ] {
        let mut harness = timeline(Plan {
            range: Some(range),
            ..plan()
        });
        harness.run();
        let from = harness
            .get_by_role_and_label(Role::Button, "Interviews")
            .rect()
            .center();
        drag(&mut harness, from, from + egui::vec2(64.0, 0.0));
        assert_eq!(
            days(&harness, "interviews"),
            (day("2026-03-04"), day("2026-03-08"))
        );
    }
}

/// Presses the middle of `label` and moves it 96 px on, leaving the button down.
fn hold_drag(harness: &mut Harness<'_, Plan>, label: &str) -> Pos2 {
    let from = harness
        .get_by_role_and_label(Role::Button, label)
        .rect()
        .center();
    let to = from + egui::vec2(96.0, 0.0);
    harness.event(Event::PointerMoved(from));
    harness.run();
    press(harness, from, true);
    harness.run();
    for t in [0.5, 1.0] {
        harness.event(Event::PointerMoved(from.lerp(to, t)));
        harness.run();
    }
    to
}

#[test]
fn a_drag_given_up_does_not_start_again() {
    // RC-TIMELINE-2.1: the item's days, the scale, the range or editing change under the drag.
    type Change = fn(&mut Plan);
    let range = Some((day("2026-02-20"), day("2026-04-20")));
    let cases: [(&str, Change); 4] = [
        ("days", |plan| {
            plan.items[1].start = day("2026-03-10");
            plan.items[1].end = Some(day("2026-03-12"));
        }),
        ("scale", |plan| plan.scale = TimelineScale::Week),
        ("range", |plan| {
            plan.range = Some((day("2026-02-20"), day("2026-05-20")));
        }),
        ("editing", |plan| plan.editable = false),
    ];
    for (case, change) in cases {
        let mut harness = timeline(Plan { range, ..plan() });
        harness.run();
        let at = hold_drag(&mut harness, "Sketches");
        change(harness.state_mut());
        harness.run();
        harness.state_mut().editable = true;
        harness.run();
        harness.event(Event::PointerMoved(at + egui::vec2(10.0, 0.0)));
        harness.run();
        press(&harness, at, false);
        harness.run();
        assert_eq!(harness.state().changes, [], "{case}");
        // The next press drags again.
        hold_drag(&mut harness, "Sketches");
        press(&harness, at, false);
        harness.run();
        assert_eq!(harness.state().changes.len(), 1, "{case}");
    }
}

#[test]
fn a_drag_ends_with_the_chart() {
    // RC-TIMELINE-2.1: let go while the table shows, the drag leaves nothing behind.
    let mut harness = timeline(plan());
    harness.run();
    let before = harness
        .get_by_role_and_label(Role::Button, "Sketches")
        .rect();
    let at = hold_drag(&mut harness, "Sketches");
    harness.state_mut().view = TimelineView::Table;
    harness.run();
    press(&harness, at, false);
    harness.run();
    harness.state_mut().view = TimelineView::Chart;
    harness.run();
    harness.run();
    assert_eq!(
        harness
            .get_by_role_and_label(Role::Button, "Sketches")
            .rect(),
        before
    );
    assert_eq!(harness.state().changes, []);
}

#[test]
fn an_item_that_starts_on_the_day_the_other_ends_is_no_conflict() {
    // RC-TIMELINE-1.7
    let mut plan = plan();
    plan.items[1].start = day("2026-03-06");
    let mut harness = timeline(plan);
    harness.run();
    assert!(!description(&harness, "Sketches").contains("Starts before"));
    harness.state_mut().items[1].start = day("2026-03-05");
    harness.run();
    assert!(description(&harness, "Sketches").contains("Starts before"));
}

#[test]
fn a_press_gives_an_item_focus_for_its_keys() {
    // RC-TIMELINE-2.4
    let mut harness = timeline(plan());
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Interviews")
        .click();
    harness.run();
    assert!(
        harness
            .get_by_role_and_label(Role::Button, "Interviews")
            .is_focused()
    );
    harness.key_press(Key::ArrowRight);
    harness.run();
    assert_eq!(
        days(&harness, "interviews"),
        (day("2026-03-03"), day("2026-03-07"))
    );
}

// RC-LAYOUT-1.6: a row height or a tallest height that is no length counts as not given.
#[test]
fn a_timeline_keeps_its_heights_without_a_length() {
    let height = |given: Option<f32>| {
        let mut harness = Harness::new_ui_state(
            move |ui, height: &mut f32| {
                let rows = [TimelineRow::new("a", "Alpha")];
                let items = [TimelineItem::bar(
                    "one",
                    "a",
                    "One",
                    day("2026-03-02"),
                    day("2026-03-04"),
                )];
                let mut timeline = Timeline::new("Plan", &rows, &items);
                if let Some(given) = given {
                    timeline = timeline.row_height(given).max_height(given);
                }
                *height = ui.scope(|ui| timeline.show(ui)).response.rect.height();
            },
            0.0,
        );
        harness.run();
        *harness.state()
    };
    let default = height(None);
    for bad in [f32::NAN, -5.0, f32::NEG_INFINITY] {
        assert!((height(Some(bad)) - default).abs() < 0.5, "{bad}");
    }
    assert!(height(Some(f32::INFINITY)).is_finite());
}

// RC-TIMELINE-1.2: an item on a placeholder date far from the others neither stretches the axis
// nor opens the chart on it: the axis spans at most 2,000 units, where the most items start.
#[test]
fn a_placeholder_date_does_not_stretch_the_axis() {
    let left = |far: Option<&str>| {
        let mut plan = plan();
        if let Some(far) = far {
            plan.items
                .push(TimelineItem::milestone("far", "launch", "Far", day(far)));
        }
        let mut harness = timeline(plan);
        harness.run();
        assert!(
            harness
                .query_by_role_and_label(Role::Button, "Far")
                .is_none()
        );
        harness
            .get_by_role_and_label(Role::Button, "Interviews")
            .rect()
            .left()
    };
    let near = left(None);
    for far in ["0002-02-01", "9998-11-30"] {
        assert!((left(Some(far)) - near).abs() < 0.5, "{far}");
    }
}

// RC-TIMELINE-2.1: a drag under way when the timeline is disabled is given up: its release
// reports nothing.
#[test]
fn a_drag_in_a_timeline_disabled_under_it_reports_nothing() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1200.0, 600.0))
        .build_ui_state(
            |ui, (plan, enabled): &mut (Plan, bool)| {
                ui.add_enabled_ui(*enabled, |ui| {
                    let response = Timeline::new("Plan", &plan.rows, &plan.items)
                        .scale(plan.scale)
                        .editable(true)
                        .show(ui);
                    plan.changes.extend(response.change);
                });
            },
            (plan(), true),
        );
    harness.run();
    let from = harness
        .get_by_role_and_label(Role::Button, "Sketches")
        .rect()
        .center();
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    harness.event(Event::PointerMoved(from));
    harness.run();
    harness.event(button(from, true));
    harness.run();
    let to = from + egui::vec2(64.0, 0.0);
    for at in [from.lerp(to, 0.5), to] {
        harness.event(Event::PointerMoved(at));
        harness.run();
    }
    harness.state_mut().1 = false;
    harness.run();
    harness.event(button(to, false));
    harness.run();
    assert_eq!(harness.state().0.changes, []);
    harness.state_mut().1 = true;
    harness.run();
    let after = harness
        .get_by_role_and_label(Role::Button, "Sketches")
        .rect();
    assert!((after.center().x - from.x).abs() < 0.5);
}

/// A plan of `count` rows, each with an item that starts before the item it depends on ends.
fn long_plan(count: usize) -> (Vec<TimelineRow>, Vec<TimelineItem>, Vec<TimelineDependency>) {
    let rows = (0..count)
        .map(|at| TimelineRow::new(format!("r{at}"), format!("Row {at}")))
        .collect();
    let items = (0..count)
        .map(|at| {
            let row = format!("r{at}");
            let id = format!("i{at}");
            if at % 2 == 0 {
                TimelineItem::bar(
                    id,
                    row,
                    format!("Task {at}"),
                    day("2026-03-03"),
                    day("2026-03-06"),
                )
            } else {
                TimelineItem::milestone(id, row, format!("Task {at}"), day("2026-03-04"))
            }
        })
        .collect();
    let dependencies = (1..count)
        .map(|at| TimelineDependency::new(format!("i{}", at - 1), format!("i{at}")))
        .collect();
    (rows, items, dependencies)
}

/// The shapes of the chart of [`long_plan`] that `keep` picks.
fn drawn(count: usize, keep: impl Fn(&Shape) -> bool) -> usize {
    let (rows, items, dependencies) = long_plan(count);
    let mut harness = timeline(Plan {
        rows,
        items,
        dependencies,
        ..plan()
    });
    harness.run();
    let shapes = &harness.output().shapes;
    shapes.iter().filter(|clipped| keep(&clipped.shape)).count()
}

// RC-TIMELINE-1.7: a dependency out of view costs no shapes.
#[test]
fn only_the_dependencies_in_view_are_drawn() {
    let dash = |shape: &Shape| matches!(shape, Shape::LineSegment { points: [a, b], .. } if a.distance(*b) <= 4.5);
    let few = drawn(60, dash);
    assert!(few > 20, "the lines in view are dashed");
    assert_eq!(drawn(400, dash), few);
}

// RC-TIMELINE-1.5, 4.2: an item out of view costs no shapes, and is still there for a screen
// reader.
#[test]
fn only_the_items_in_view_are_drawn() {
    let label = |shape: &Shape| matches!(shape, Shape::Text(text) if text.galley.text().starts_with("Task"));
    let few = drawn(60, label);
    assert!(few > 5, "the items in view are drawn");
    assert_eq!(drawn(400, label), few);

    let (rows, items, dependencies) = long_plan(400);
    let mut harness = timeline(Plan {
        rows,
        items,
        dependencies,
        ..plan()
    });
    harness.run();
    let text = description(&harness, "Task 399");
    assert!(text.contains("Task 398"), "{text}");
}

/// The vertical lines painted in `color`, with their width.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "egui's shapes: only line segments are read"
)]
fn vertical_lines(harness: &Harness<'_, Plan>, color: egui::Color32) -> Vec<(f32, f32)> {
    harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            Shape::LineSegment {
                points: [a, b],
                stroke,
            } if stroke.color == color && (a.x - b.x).abs() < 0.01 => Some((a.x, stroke.width)),
            _ => None,
        })
        .collect()
}

#[test]
fn rc_timeline_1_8_today_is_a_line_in_the_middle_of_its_day() {
    // RC-TIMELINE-1.8: today, in the range, is a 2 px danger line in the middle of its day.
    let mut harness = timeline(plan());
    harness.run();
    let danger = rusty_theme::Theme::of_ctx(&harness.ctx)
        .tokens
        .danger
        .color();
    let interviews = harness
        .get_by_role_and_label(Role::Button, "Interviews")
        .rect();
    // Interviews runs over the five days from Mar 2; today is Mar 4, its third.
    let day_width = interviews.width() / 5.0;
    // A connector into an item that starts too early is drawn in the danger tone too, thinner.
    let lines: Vec<(f32, f32)> = vertical_lines(&harness, danger)
        .into_iter()
        .filter(|(_, width)| *width >= 2.0)
        .collect();
    assert_eq!(lines.len(), 1, "{lines:?}");
    let (x, width) = lines.first().copied().unwrap_or_default();
    assert!((width - 2.0).abs() < 0.01, "2 px: {width}");
    let middle = interviews.left() + 2.5 * day_width;
    assert!(
        (x - middle).abs() < 1.5,
        "the middle of Mar 4: {x} against {middle}"
    );

    let mut later = plan();
    later.range = Some((day("2026-03-10"), day("2026-03-20")));
    let mut outside = timeline(later);
    outside.run();
    assert!(
        vertical_lines(&outside, danger)
            .iter()
            .all(|(_, width)| *width < 2.0),
        "outside the range: no today line"
    );
}

#[test]
fn rc_timeline_3_2_the_table_view_builds_no_chart() {
    // RC-TIMELINE-3.2: the table view draws none of the chart: no items as bars, no today line,
    // no connectors (the plan's conflicting one is drawn in the danger tone, as today is).
    let mut chart = timeline(plan());
    chart.run();
    let danger = rusty_theme::Theme::of_ctx(&chart.ctx).tokens.danger.color();
    assert!(
        !vertical_lines(&chart, danger).is_empty(),
        "the chart draws them"
    );
    let mut harness = table_plan();
    harness.run();
    assert_eq!(
        vertical_lines(&harness, danger),
        Vec::new(),
        "no today line"
    );
    assert_eq!(
        crate::drawing::points_in(&harness.output().shapes, danger),
        Vec::new(),
        "no connectors"
    );
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Interviews")
            .is_none(),
        "no bars"
    );
}

#[test]
fn rc_timeline_4_3_drawn_parts_are_not_read() {
    // RC-TIMELINE-4.3: the scale, gridlines, connectors and today marker are drawn only: the
    // tree names the timeline, its rows and its items, and no date.
    let mut harness = timeline(plan());
    harness.run();
    let labels: Vec<String> = harness
        .query_all_by(|node| node.label().is_some())
        .filter_map(|node| node.accesskit_node().label())
        .collect();
    for name in ["Plan", "Design", "Interviews", "Release"] {
        assert!(
            labels.iter().any(|label| label == name),
            "{name} in {labels:?}"
        );
    }
    assert!(
        labels.iter().all(|label| !label.contains("Mar")
            && !label.contains("Today")
            && label.parse::<u32>().is_err()),
        "no scale, day or today node: {labels:?}"
    );
}
