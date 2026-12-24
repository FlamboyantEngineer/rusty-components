//! Behaviour of the merge view, driven by role and label as a user would.

use egui::Role;
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{MergeConflictResolution, MergeView, MergeViewResult};

const BASE: &str = "title: plan\nbeds: 2\nwater: weekly\nsoil: loam\nrows: 6\nharvest: june\nend\n";
const OURS: &str = "title: plan\nbeds: 3\nwater: weekly\nsoil: loam\nrows: 6\nharvest: july\nend\n";
const THEIRS: &str =
    "title: plan\nbeds: 4\nwater: weekly\nsoil: sand\nrows: 6\nharvest: august\nend\n";

#[derive(Default)]
struct Host {
    base: String,
    show_base: bool,
    result: Option<MergeViewResult>,
    resolutions: Vec<MergeConflictResolution>,
}

fn harness() -> Harness<'static, Host> {
    Harness::builder()
        .with_size(egui::vec2(900.0, 900.0))
        .build_ui_state(
            |ui, host: &mut Host| {
                let response = MergeView::new("plan", &host.base, OURS, THEIRS)
                    .show_base(host.show_base)
                    .label("Plan merge")
                    .resolutions(&mut host.resolutions)
                    .show(ui);
                if let Some(result) = response.changed {
                    host.result = Some(result);
                }
            },
            Host {
                base: BASE.to_owned(),
                show_base: true,
                ..Host::default()
            },
        )
}

fn focused_label(harness: &Harness<'_, Host>) -> Option<String> {
    harness
        .query_by(|node| node.is_focused() && node.label().is_some())
        .and_then(|node| node.accesskit_node().label())
}

// RC-MERGE-VIEW-1.1, 1.2, 3.1, 4.1: named panes, rows that read their change, and the count of
// unresolved conflicts.
#[test]
fn panes_rows_and_count() {
    let mut harness = harness();
    harness.run();
    assert!(
        harness
            .query_by_role_and_label(Role::Group, "Plan merge")
            .is_some()
    );
    for pane in ["Ours", "Base", "Theirs"] {
        assert!(
            harness.query_by_role_and_label(Role::Group, pane).is_some(),
            "{pane}"
        );
    }
    assert!(
        harness
            .query_by_role_and_label(Role::Status, "2 of 2 conflicts unresolved")
            .is_some()
    );
    assert!(
        harness
            .query_all_by_role_and_label(Role::Row, "Conflict, line 2")
            .count()
            >= 3
    );
    // Only theirs changes the soil: a clean change, on the base and their side.
    assert_eq!(
        harness
            .query_all_by_role_and_label(Role::Row, "Changed, line 4")
            .count(),
        2
    );
    assert!(
        harness
            .query_all_by_role_and_label(Role::Row, "Line 1")
            .count()
            >= 3
    );
    harness.state_mut().show_base = false;
    harness.run();
    assert!(
        harness
            .query_by_role_and_label(Role::Group, "Base")
            .is_none()
    );
}

// RC-MERGE-VIEW-2.2, 2.3, 2.5, 2.6: take actions resolve a conflict and report the result.
#[test]
fn take_actions_resolve() {
    let mut harness = harness();
    harness.run();
    let first = harness.get_by_role_and_label(Role::Group, "Conflict 1 of 2");
    assert!(first.query_by_label("Unresolved").is_some());
    first.get_by_label("Take Ours").click();
    harness.run();
    let result = harness.state().result.clone().expect("a change");
    assert_eq!(result.unresolved, 1);
    assert_eq!(
        harness.state().resolutions,
        vec![
            MergeConflictResolution::Ours,
            MergeConflictResolution::Unresolved
        ]
    );
    assert_eq!(
        result.text,
        "title: plan\nbeds: 3\nwater: weekly\nsoil: sand\nrows: 6\n<<<<<<< Ours\nharvest: july\n\
         =======\nharvest: august\n>>>>>>> Theirs\nend\n"
    );
    harness
        .get_by_role_and_label(Role::Group, "Conflict 2 of 2")
        .get_by_label("Take both")
        .click();
    harness.run();
    let result = harness.state().result.clone().expect("a change");
    assert_eq!(result.unresolved, 0);
    assert!(
        result
            .text
            .ends_with("rows: 6\nharvest: july\nharvest: august\nend\n")
    );
    assert!(
        harness
            .query_by_role_and_label(Role::Status, "All 2 conflicts resolved")
            .is_some()
    );
}

// RC-MERGE-VIEW-2.4: typing in a conflict's editor resolves it as edited.
#[test]
fn editing_resolves() {
    let mut harness = harness();
    harness.run();
    harness.get_by_label("Result of conflict 1").focus();
    harness.run();
    harness.get_by_label("Result of conflict 1").type_text("!");
    harness.run();
    assert!(matches!(
        harness.state().resolutions.first(),
        Some(MergeConflictResolution::Edited(_))
    ));
}

// RC-MERGE-VIEW-3.2, 2.5: Next and Previous move between conflicts and focus their editors; new
// texts start over.
#[test]
fn moves_between_conflicts() {
    let mut harness = harness();
    harness.run();
    assert!(
        harness
            .get_by_label("Previous conflict")
            .accesskit_node()
            .is_disabled()
    );
    harness.get_by_label("Next conflict").click();
    harness.run();
    assert_eq!(
        focused_label(&harness).as_deref(),
        Some("Result of conflict 1")
    );
    harness.get_by_label("Next conflict").click();
    harness.run();
    assert_eq!(
        focused_label(&harness).as_deref(),
        Some("Result of conflict 2")
    );
    assert!(
        harness
            .get_by_label("Next conflict")
            .accesskit_node()
            .is_disabled()
    );
    harness
        .get_by_role_and_label(Role::Group, "Conflict 2 of 2")
        .get_by_label("Take Theirs")
        .click();
    harness.run();
    harness.state_mut().base = BASE.replace("loam", "clay");
    harness.state_mut().resolutions.clear();
    harness.run();
    assert!(
        harness
            .get_by_label("Previous conflict")
            .accesskit_node()
            .is_disabled()
    );
}

// RC-MERGE-VIEW-3.2: the current conflict doubles its frame in its own tone: the warning, and
// the success tone once it is resolved.
#[test]
fn the_current_conflict_doubles_its_frame_in_its_tone() {
    let mut harness = harness();
    harness.run();
    harness.get_by_label("Next conflict").click();
    harness.run();
    let frames = |harness: &Harness<'_, Host>| {
        let of = |color: egui::Color32| {
            let shapes = harness.output().shapes.iter();
            shapes
                .filter(|clipped| {
                    matches!(&clipped.shape, egui::Shape::Rect(rect)
                        if rect.stroke.color == color && rect.stroke_kind == egui::StrokeKind::Outside)
                })
                .count()
        };
        let tokens = rusty_components::Theme::of_ctx(&harness.ctx).tokens;
        [tokens.warning, tokens.success, tokens.accent].map(|token| of(token.color()))
    };
    assert_eq!(frames(&harness), [1, 0, 0]);
    harness
        .get_by_role_and_label(Role::Group, "Conflict 1 of 2")
        .get_by_label("Take Theirs")
        .click();
    harness.run();
    assert_eq!(frames(&harness), [0, 1, 0]);
}

// RC-MERGE-VIEW-1.3: Page Up and Page Down move a focused pane by its height, as they do a text
// diff's.
#[test]
fn page_keys_page_a_pane() {
    let lines: String = (1..=300).fold(String::new(), |text, n| text + &format!("line {n}\n"));
    let mut harness = Harness::builder()
        .with_size(egui::vec2(900.0, 500.0))
        .build_ui(move |ui| {
            let ours = lines.replacen("line 2\n", "line two\n", 1);
            let _ = MergeView::new("long", &lines, &ours, &lines).show(ui);
        });
    harness.run();
    let pane = |harness: &Harness<'_>| harness.get_by_role_and_label(Role::Group, "Ours").rect();
    let seen = |harness: &Harness<'_>, line: usize| {
        let name = format!("Line {line}");
        let view = pane(harness);
        harness
            .query_all_by_role_and_label(Role::Row, &name)
            .any(|row| view.intersects(row.rect()))
    };
    harness.get_by_role_and_label(Role::Group, "Ours").focus();
    harness.run();
    assert!(seen(&harness, 1), "the first line shows");
    harness.key_press(egui::Key::PageDown);
    harness.run_steps(60);
    assert!(!seen(&harness, 1), "a page down leaves the first line");
    assert!(seen(&harness, 14), "it goes one page, not further");
    assert!(
        harness
            .get_by_role_and_label(Role::Group, "Ours")
            .is_focused()
    );
    harness.key_press(egui::Key::PageUp);
    harness.run_steps(60);
    assert!(seen(&harness, 1), "a page up comes back");
}
