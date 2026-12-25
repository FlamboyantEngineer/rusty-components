//! Behaviour of the merge view, driven by role and label as a user would.

use egui::Role;
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{MergeConflictResolution, MergeView, MergeViewResult};

use super::support::{Drive as _, focused_label, names_of, wheel_event};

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

// RC-MERGE-VIEW-1.1, 1.2, 3.1, 4.1: named panes, rows that read their change, and the count of
// unresolved conflicts.
#[test]
fn panes_rows_and_count() {
    let mut harness = harness();
    harness.run();
    assert!(harness.shows(Role::Group, "Plan merge"));
    for pane in ["Ours", "Base", "Theirs"] {
        assert!(harness.shows(Role::Group, pane), "{pane}");
    }
    assert!(harness.shows(Role::Status, "2 of 2 conflicts unresolved"));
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
    assert!(!harness.shows(Role::Group, "Base"));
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
    assert!(harness.shows(Role::Status, "All 2 conflicts resolved"));
}

// RC-MERGE-VIEW-2.4: typing in a conflict's editor resolves it as edited.
#[test]
fn editing_resolves() {
    let mut harness = harness();
    harness.run();
    harness.focus_label("Result of conflict 1").run();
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
    harness.click_label("Next conflict").run();
    assert_eq!(
        focused_label(&harness).as_deref(),
        Some("Result of conflict 1")
    );
    harness.click_label("Next conflict").run();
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

/// Where every painted run of `text` stands, with its clip.
fn runs_of<S>(harness: &Harness<'_, S>, text: &str) -> Vec<(egui::Pos2, egui::Rect)> {
    harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| {
            if let egui::Shape::Text(shape) = &clipped.shape
                && shape.galley.text() == text
            {
                Some((shape.pos, clipped.clip_rect))
            } else {
                None
            }
        })
        .collect()
}

// RC-MERGE-VIEW-2.1: a clean chunk's block shows the lines it merges to, tinted when a side
// changed them.
#[test]
fn clean_blocks_show_their_merged_lines() {
    let mut harness = harness();
    harness.run();
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let tint = theme.tint(theme.tokens.info.color(), theme.tokens.tint_subtle);
    let tinted: Vec<egui::Rect> = harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| {
            if let egui::Shape::Rect(rect) = &clipped.shape
                && rect.fill == tint
            {
                Some(rect.rect)
            } else {
                None
            }
        })
        .collect();
    let block = |label: &str| harness.rect_of(Role::Label, label);
    // Only theirs changed the soil: the block takes their line, tinted.
    let sand = block("soil: sand");
    assert!(
        tinted
            .iter()
            .any(|rect| rect.contains_rect(sand.shrink(1.0))),
        "{sand:?} {tinted:?}"
    );
    // Nobody changed the title: the base line, untinted.
    let title = harness
        .get_all_by_role_and_label(Role::Label, "title: plan")
        .last()
        .expect("the result's title")
        .rect();
    assert!(
        !tinted.iter().any(|rect| rect.intersects(title.shrink(1.0))),
        "{title:?}"
    );
    assert!(!harness.shows(Role::Label, "soil: loam"));
}

fn long_lines(changed: Option<(usize, &str)>) -> String {
    (1..=40)
        .map(|n| match changed {
            Some((at, text)) if at == n => format!("{text}\n"),
            Some(_) | None => format!("line {n:02}: {}\n", "a long tail of words ".repeat(6)),
        })
        .collect()
}

// RC-MERGE-VIEW-1.3: the input panes scroll vertically together (at most 240 points) and
// sideways each on its own; the result pane (at most 320) follows them, and they follow it.
#[test]
fn panes_scroll_together_and_the_result_follows() {
    let base = long_lines(None);
    let ours = long_lines(Some((30, "ours changed this")));
    let theirs = long_lines(Some((5, "theirs changed this")));
    let mut harness = Harness::builder()
        .with_size(egui::vec2(900.0, 900.0))
        .build_ui(move |ui| {
            let _ = MergeView::new("long", &base, &ours, &theirs)
                .show_base(true)
                .label("Long merge")
                .show(ui);
        });
    harness.run();
    let line = format!("line 08: {}", "a long tail of words ".repeat(6));
    let before = runs_of(&harness, &line);
    // The panes clip each row to their column; the result clips to its whole pane.
    let in_result = |clip: &egui::Rect| clip.width() > 600.0;
    let result_clip = before
        .iter()
        .find(|(_, clip)| in_result(clip))
        .map(|(_, clip)| *clip)
        .expect("the result draws the line");
    assert!(result_clip.height() <= 320.5, "{result_clip:?}");
    let base_title = harness.rect_of(Role::Group, "Base");
    assert!(
        (base_title.height() - 240.0).abs() < 2.5,
        "the panes stop at 240: {base_title:?}"
    );
    harness.hover_at(base_title.center());
    harness.event(wheel_event(egui::vec2(0.0, -100.0)));
    harness.run();
    let after = runs_of(&harness, &line);
    let sides: Vec<f32> = after
        .iter()
        .filter(|(_, clip)| !in_result(clip))
        .map(|(pos, _)| pos.y)
        .collect();
    assert_eq!(sides.len(), 3, "base, ours and theirs: {after:?}");
    assert!(
        sides.iter().all(|y| (y - sides[0]).abs() < 0.5),
        "together: {sides:?}"
    );
    let moved = before
        .iter()
        .find(|(_, clip)| !in_result(clip))
        .map_or(0.0, |(pos, _)| pos.y)
        - sides[0];
    assert!(moved > 50.0, "the sides scrolled: {moved}");
    let result = after
        .iter()
        .find(|(_, clip)| in_result(clip))
        .expect("the result draws the line");
    let result_moved = before
        .iter()
        .find(|(_, clip)| in_result(clip))
        .map_or(0.0, |(pos, _)| pos.y)
        - result.0.y;
    // The result keeps the same share of the same chunk, whose rows differ in height.
    assert!(
        (result_moved - moved).abs() < 10.0,
        "the result follows: {moved} {result_moved}"
    );
    // Scrolled back from the result, the panes follow it.
    let sides_before = sides[0];
    harness.hover_at(result.1.center());
    harness.event(wheel_event(egui::vec2(0.0, 60.0)));
    harness.run();
    let back = runs_of(&harness, &line)
        .iter()
        .find(|(_, clip)| !in_result(clip))
        .map_or(sides_before, |(pos, _)| pos.y);
    assert!(
        back > sides_before + 30.0,
        "the panes follow the result: {sides_before} {back}"
    );
    harness.hover_at(base_title.center());
    // Sideways, the pane under the pointer moves alone.
    let xs = |harness: &Harness<'_>| -> Vec<f32> {
        let mut xs: Vec<f32> = runs_of(harness, &line)
            .iter()
            .filter(|(_, clip)| !in_result(clip))
            .map(|(pos, _)| pos.x)
            .collect();
        xs.sort_by(f32::total_cmp);
        xs
    };
    let left = xs(&harness);
    harness.event(wheel_event(egui::vec2(-80.0, 0.0)));
    harness.run();
    let right = xs(&harness);
    let shifted: Vec<bool> = left
        .iter()
        .zip(&right)
        .map(|(a, b)| (a - b).abs() > 1.0)
        .collect();
    assert_eq!(
        shifted.iter().filter(|moved| **moved).count(),
        1,
        "{left:?} {right:?}"
    );
}

// RC-MERGE-VIEW-3.2: the current conflict doubles its frame in its own tone: the warning, and
// the success tone once it is resolved.
#[test]
fn the_current_conflict_doubles_its_frame_in_its_tone() {
    let mut harness = harness();
    harness.run();
    harness.click_label("Next conflict").run();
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
    let pane = |harness: &Harness<'_>| harness.rect_of(Role::Group, "Ours");
    let seen = |harness: &Harness<'_>, line: usize| {
        let name = format!("Line {line}");
        let view = pane(harness);
        harness
            .query_all_by_role_and_label(Role::Row, &name)
            .any(|row| view.intersects(row.rect()))
    };
    harness.focus(Role::Group, "Ours").run();
    assert!(seen(&harness, 1), "the first line shows");
    harness.press(egui::Key::PageDown).run_steps(60);
    assert!(!seen(&harness, 1), "a page down leaves the first line");
    assert!(seen(&harness, 14), "it goes one page, not further");
    assert!(harness.has_focus(Role::Group, "Ours"));
    harness.press(egui::Key::PageUp).run_steps(60);
    assert!(seen(&harness, 1), "a page up comes back");
}

/// `count` conflicts, each two changed lines after a shared one.
fn many_conflicts(count: usize) -> [String; 3] {
    ["base", "ours", "theirs"].map(|side| {
        (1..=count).fold(String::new(), |text, at| {
            text + &format!("shared {at}\n{side} {at}\n")
        })
    })
}

fn many(count: usize) -> Harness<'static, Vec<MergeConflictResolution>> {
    let [base, ours, theirs] = many_conflicts(count);
    Harness::builder()
        .with_size(egui::vec2(900.0, 700.0))
        .build_ui_state(
            move |ui, held: &mut Vec<MergeConflictResolution>| {
                let _ = MergeView::new("many", &base, &ours, &theirs)
                    .resolutions(held)
                    .show(ui);
            },
            Vec::new(),
        )
}

/// The conflicts whose blocks are drawn, by number.
fn drawn_conflicts(harness: &Harness<'_, Vec<MergeConflictResolution>>, of: usize) -> Vec<usize> {
    let found: Vec<String> = names_of(harness, Role::Group);
    (1..=of)
        .filter(|at| found.contains(&format!("Conflict {at} of {of}")))
        .collect()
}

// RC-MERGE-VIEW-2.7: only the conflicts in view are drawn, with the ones beside them, the first
// and the last, and the others keep their height.
#[test]
fn only_the_conflicts_in_view_are_drawn() {
    let mut harness = many(150);
    harness.run_steps(4);
    let drawn = drawn_conflicts(&harness, 150);
    assert!(drawn.len() <= 7, "{drawn:?}");
    assert!(
        drawn.starts_with(&[1, 2]) && drawn.ends_with(&[150]),
        "{drawn:?}"
    );
    let top = |harness: &Harness<'_, Vec<MergeConflictResolution>>, at: usize| {
        harness
            .rect_of(
                Role::MultilineTextInput,
                &format!("Result of conflict {at}"),
            )
            .top()
    };
    let far = top(&harness, 150) - top(&harness, 1);
    // Down the list by Tab: every conflict's editor in turn, drawn before it takes the focus.
    harness
        .focus(Role::MultilineTextInput, "Result of conflict 1")
        .run_steps(4);
    for at in 2..=8 {
        for _ in 0..5 {
            harness.press(egui::Key::Tab).run_steps(3);
        }
        let name = format!("Result of conflict {at}");
        assert!(harness.has_focus(Role::MultilineTextInput, &name), "{name}");
    }
    let kept = top(&harness, 150) - top(&harness, 1);
    assert!((kept - far).abs() < 0.5, "{far} became {kept}");
}

// RC-MERGE-VIEW-2.7, 3.2: Next conflict reaches a conflict that was not drawn and focuses its
// editor.
#[test]
fn next_conflict_reaches_one_out_of_view() {
    let mut harness = many(40);
    harness.run_steps(4);
    for _ in 0..12 {
        harness.click(Role::Button, "Next conflict").run_steps(4);
    }
    harness.run_steps(60);
    let editor = harness.get_by_role_and_label(Role::MultilineTextInput, "Result of conflict 12");
    assert!(editor.is_focused());
    assert!(editor.rect().top() > 340.0 && editor.rect().bottom() < 700.0);
    let drawn = drawn_conflicts(&harness, 40);
    assert!(drawn.contains(&12) && drawn.len() <= 8, "{drawn:?}");
}

// RC-MERGE-VIEW-2.7: a conflict the host resolves out of view takes its new height as it comes
// into view.
#[test]
fn a_conflict_resolved_out_of_view_takes_its_new_height() {
    let mut harness = many(40);
    harness.run_steps(4);
    let top = |harness: &Harness<'_, Vec<MergeConflictResolution>>| {
        harness
            .rect_of(Role::MultilineTextInput, "Result of conflict 40")
            .top()
    };
    let before = top(&harness);
    let long: String = (0..12).fold(String::new(), |text, at| text + &format!("line {at}\n"));
    let mut resolutions = vec![MergeConflictResolution::Unresolved; 40];
    resolutions[19] = MergeConflictResolution::Edited(long);
    *harness.state_mut() = resolutions;
    harness.run_steps(4);
    assert!(
        top(&harness) - before > 60.0,
        "the taller block moves the rest"
    );
}

// RC-MERGE-VIEW-1.3, RC-FOCUS-1.3: Tab on to a conflict below the fold brings its button into the
// result pane, although the sides, which follow, stop at another place.
#[test]
fn tab_brings_the_next_conflict_into_the_result() {
    let mut harness = many(12);
    harness.run_steps(4);
    for at in 2..=9 {
        harness
            .focus(
                Role::MultilineTextInput,
                &format!("Result of conflict {}", at - 1),
            )
            .run_steps(40);
        harness.press(egui::Key::Tab).run_steps(40);
        assert_eq!(focused_label(&harness).as_deref(), Some("Take Ours"));
        let take = harness
            .query_all_by_role_and_label(Role::Button, "Take Ours")
            .find(egui_kittest::Node::is_focused)
            .map(|node| node.rect())
            .expect("a focused button");
        // The result pane, which cuts what it draws.
        let shapes = &harness.output().shapes;
        let pane = shapes.iter().find_map(|clipped| {
            if let egui::Shape::Text(shape) = &clipped.shape
                && shape.galley.text() == "Take Ours"
                && take.contains(clipped.shape.visual_bounding_rect().center())
            {
                Some(clipped.clip_rect)
            } else {
                None
            }
        });
        let pane = pane.expect("the button's text is drawn");
        assert!(
            pane.height() < 400.0 && pane.expand(1.0).contains_rect(take),
            "conflict {at}: {take:?} in {pane:?}"
        );
    }
}

// RC-MERGE-VIEW-2.2: the take actions stand at the right end of the conflict's line, below each
// other whatever each status says, and go to the next line as one group.
#[test]
fn take_actions_stand_at_the_end() {
    let actions = |harness: &Harness<'_, Host>, name: &str| -> Vec<egui::Rect> {
        harness
            .query_all_by_role_and_label(Role::Button, name)
            .map(|node| node.rect())
            .collect()
    };
    let mut harness = harness();
    harness.state_mut().resolutions = vec![MergeConflictResolution::Ours];
    harness.run();
    let ends = actions(&harness, "Take Base");
    let block = harness.rect_of(Role::MultilineTextInput, "Result of conflict 1");
    assert_eq!(ends.len(), 2);
    for end in &ends {
        assert!(
            (block.right() - end.right()).abs() < 14.0,
            "{end:?} over {block:?}"
        );
    }
    harness.set_size(egui::vec2(430.0, 900.0));
    harness.run();
    let (first, last) = (
        actions(&harness, "Take Ours"),
        actions(&harness, "Take Base"),
    );
    let title = crate::drawing::assert_painted(&harness, "Conflict 1 of 2");
    assert!((first[0].top() - last[0].top()).abs() < 0.5);
    assert!(first[0].top() > title.bottom() - 2.0, "{first:?} {title:?}");
}

// RC-MERGE-VIEW-1.2, 3.2: conflict lines take the warning fill's tint and a clean change the info
// tone's; the current conflict's lines take the selected color over theirs.
#[test]
fn conflict_changed_and_current_lines_are_tinted() {
    let mut harness = harness();
    harness.run();
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let tokens = theme.tokens;
    let fills = |harness: &Harness<'_, Host>, name: &str| {
        let rows = harness.query_all_by_role_and_label(Role::Row, name);
        let row = rows.map(|row| row.rect()).next().expect("a row");
        let rects = crate::drawing::painted_rects(&harness.output().shapes);
        rects
            .iter()
            .filter(|rect| (rect.rect.min - row.min).length() < 0.5)
            .filter(|rect| (rect.rect.height() - row.height()).abs() < 0.5)
            .map(|rect| rect.fill)
            .collect::<Vec<_>>()
    };
    let conflict = theme.tint(tokens.warning_fill.color(), tokens.tint);
    let changed = theme.tint(tokens.info.color(), tokens.tint_subtle);
    assert_eq!(fills(&harness, "Conflict, line 2"), [conflict]);
    assert_eq!(fills(&harness, "Changed, line 4"), [changed]);
    harness.click_label("Next conflict").run();
    assert_eq!(
        fills(&harness, "Conflict, line 2"),
        [conflict, theme.selected()]
    );
}
