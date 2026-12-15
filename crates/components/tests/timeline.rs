//! Behaviour of the timeline, driven through its accessibility tree by role and label, with
//! keys and pointer drags as a user would. The harness state owns the items and applies each
//! change, as an owner does.

use std::collections::BTreeSet;

use egui::{Event, Key, Modifiers, PointerButton, Pos2, Role, pos2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    Date, SelectionMode, Timeline, TimelineChange, TimelineChangeKind, TimelineDependency,
    TimelineItem, TimelineRow, TimelineScale,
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
    }
}

fn timeline(plan: Plan) -> Harness<'static, Plan> {
    Harness::builder()
        .with_size(egui::vec2(1200.0, 600.0))
        .build_ui_state(
            |ui, plan: &mut Plan| {
                let refuse = plan.refuse_resize;
                let response = Timeline::new("Plan", &plan.rows, &plan.items)
                    .dependencies(&plan.dependencies)
                    .scale(plan.scale)
                    .today(day("2026-03-04"))
                    .selection(plan.mode, &mut plan.selection)
                    .editable(true)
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

fn press(harness: &mut Harness<'_, Plan>, at: Pos2, pressed: bool) {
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
    press(&mut harness, from, true);
    harness.event(Event::PointerMoved(from + egui::vec2(1.0, 0.0)));
    press(&mut harness, from + egui::vec2(1.0, 0.0), false);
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
