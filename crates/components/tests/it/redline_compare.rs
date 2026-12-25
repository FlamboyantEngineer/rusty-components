//! Behaviour of the redline compare, driven by role and label as a user would
//! (specs/REDLINE-COMPARE.md).

use egui::{Key, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{
    DocumentBlock, DocumentMark, DocumentMarkType, RedlineCompare, RedlineCompareLayout,
    RedlineDecision, RedlineDecisions, RedlineResolution,
};

use super::support::{Drive as _, focused_label, wheel_event};

struct Host {
    old: Vec<DocumentBlock>,
    new: Vec<DocumentBlock>,
    layout: RedlineCompareLayout,
    decide: bool,
    decisions: RedlineDecisions,
    resolved: Vec<RedlineResolution>,
    current: Option<String>,
}

fn host(layout: RedlineCompareLayout, decide: bool) -> Host {
    Host {
        old: vec![
            DocumentBlock::heading(1, "Handbook").id("title"),
            DocumentBlock::paragraph("Meet on the first Saturday.").id("meet"),
            DocumentBlock::paragraph("Water before noon.").id("water"),
            DocumentBlock::paragraph("Bring gloves.")
                .id("gloves")
                .mark(DocumentMark::new(DocumentMarkType::Bold, 0, 5)),
            DocumentBlock::paragraph("Old rule.").id("old"),
        ],
        new: vec![
            DocumentBlock::heading(1, "Handbook").id("title"),
            DocumentBlock::paragraph("Meet on the second Saturday.").id("meet"),
            DocumentBlock::paragraph("Bring gloves.")
                .id("gloves")
                .mark(DocumentMark::new(DocumentMarkType::Italic, 0, 5)),
            DocumentBlock::paragraph("New rule.").id("new"),
            DocumentBlock::paragraph("Water before noon.").id("water"),
        ],
        layout,
        decide,
        decisions: RedlineDecisions::new(),
        resolved: Vec::new(),
        current: None,
    }
}

fn harness(host: Host) -> Harness<'static, Host> {
    Harness::builder()
        .with_size(egui::vec2(720.0, 900.0))
        .build_ui_state(
            |ui, host: &mut Host| {
                let mut compare = RedlineCompare::new("compare", &host.old, &host.new)
                    .layout(host.layout)
                    .label("Handbook changes");
                if host.decide {
                    compare = compare.decisions(&mut host.decisions);
                }
                let response = compare.show(ui);
                host.current = response.current;
                host.resolved.extend(response.resolved);
            },
            host,
        )
}

// RC-REDLINE-COMPARE-2.1, 2.4, 3.1, 4.1: a named group with a summary and one list item per
// row, named by its change and kind.
#[test]
fn rows_read_their_changes() {
    let mut harness = harness(host(RedlineCompareLayout::Inline, false));
    harness.run();
    assert!(harness.shows(Role::Group, "Handbook changes"));
    assert!(
        harness
            .query_all_by_label("1 added, 1 removed, 2 changed, 1 moved")
            .next()
            .is_some()
    );
    for label in [
        "Unchanged: Heading 1",
        "Changed: Paragraph",
        "Moved away: Paragraph",
        "Moved here: Paragraph",
        "Removed: Paragraph",
        "Added: Paragraph",
    ] {
        assert!(
            harness
                .query_all_by_role_and_label(Role::ListItem, label)
                .next()
                .is_some(),
            "{label}"
        );
    }
    assert!(
        harness
            .query_all_by_label("\u{2022} Formatting changed")
            .next()
            .is_some()
    );
    // Without decisions no buttons draw (RC-REDLINE-COMPARE-3.2).
    assert_eq!(harness.query_all_by_label("Accept").count(), 0);
}

// RC-REDLINE-COMPARE-3.1: Next reaches the first change, n and p step between changes, and
// Previous is disabled at the first.
#[test]
fn steps_between_changes() {
    let mut harness = harness(host(RedlineCompareLayout::Inline, false));
    harness.run();
    let previous = harness.get_by_label("Previous change");
    assert!(previous.accesskit_node().is_disabled());
    harness.click_label("Next change").run();
    assert_eq!(
        focused_label(&harness).as_deref(),
        Some("Changed: Paragraph")
    );
    assert_eq!(harness.state().current.as_deref(), Some("id:s:meet"));
    harness.press(Key::N).run();
    // The second change is the formatting change of "gloves"; the moved block's old position
    // is skipped.
    assert_eq!(harness.state().current.as_deref(), Some("id:s:gloves"));
    harness.press(Key::P).run();
    assert_eq!(harness.state().current.as_deref(), Some("id:s:meet"));
}

// RC-REDLINE-COMPARE-2.4: a moved block's jump button focuses its other position.
#[test]
fn jumps_between_moved_positions() {
    let mut harness = harness(host(RedlineCompareLayout::Split, false));
    harness.run();
    harness.click_label("Go to new position").run();
    harness.run();
    assert_eq!(
        focused_label(&harness).as_deref(),
        Some("Moved here: Paragraph")
    );
    harness.click_label("Go to old position").run();
    harness.run();
    assert_eq!(
        focused_label(&harness).as_deref(),
        Some("Moved away: Paragraph")
    );
}

// RC-REDLINE-COMPARE-3.2: accept and reject report each decision once, with the row.
#[test]
fn decides_changes() {
    let mut harness = harness(host(RedlineCompareLayout::Inline, true));
    harness.run();
    // Five changes: changed, format, removed, added, moved here.
    assert_eq!(harness.query_all_by_label("Accept").count(), 5);
    harness
        .query_all_by_label("Accept")
        .next()
        .expect("a change")
        .click();
    harness.run();
    let state = harness.state();
    assert_eq!(state.resolved.len(), 1);
    assert_eq!(state.resolved[0].decision, RedlineDecision::Accepted);
    assert_eq!(state.resolved[0].row.key, "id:s:meet");
    assert_eq!(
        state.decisions.get("id:s:meet"),
        Some(&RedlineDecision::Accepted)
    );
    harness
        .query_all_by_label("Accept")
        .next()
        .expect("a change")
        .click();
    harness.run();
    assert_eq!(harness.state().resolved.len(), 1);
    harness
        .query_all_by_label("Reject")
        .next()
        .expect("a change")
        .click();
    harness.run();
    assert_eq!(
        harness.state().decisions.get("id:s:meet"),
        Some(&RedlineDecision::Rejected)
    );
}

/// `count` paragraphs, the one at `changed` reworded in the new document.
fn paragraphs(count: usize, changed: usize) -> Host {
    let block = |n: usize, text: String| DocumentBlock::paragraph(text).id(format!("p{n}"));
    Host {
        old: (0..count)
            .map(|n| block(n, format!("Paragraph {n} as written.")))
            .collect(),
        new: (0..count)
            .map(|n| {
                if n == changed {
                    block(n, format!("Paragraph {n} reworded."))
                } else {
                    block(n, format!("Paragraph {n} as written."))
                }
            })
            .collect(),
        ..host(RedlineCompareLayout::Inline, false)
    }
}

fn scrolled(host: Host) -> Harness<'static, Host> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(720.0, 600.0))
        .build_ui_state(
            |ui, host: &mut Host| {
                egui::ScrollArea::vertical()
                    .max_height(400.0)
                    .show(ui, |ui| {
                        let mut compare =
                            RedlineCompare::new("long", &host.old, &host.new).label("Long changes");
                        if host.decide {
                            compare = compare.decisions(&mut host.decisions);
                        }
                        let response = compare.show(ui);
                        host.current = response.current;
                    });
            },
            host,
        );
    harness.run();
    harness.run();
    harness
}

// RC-REDLINE-COMPARE-2.5: past 100 rows only the rows in view, the current one and the one being
// focused draw; the others keep last frame's height.
#[test]
fn long_comparisons_draw_the_rows_in_view() {
    let rows = |harness: &Harness<'_, Host>| harness.query_all_by_role(Role::ListItem).count();
    let short = scrolled(paragraphs(100, 50));
    assert_eq!(rows(&short), 100, "100 rows all draw");
    let mut long = scrolled(paragraphs(140, 130));
    let drawn = rows(&long);
    assert!(drawn < 60, "only those in view: {drawn}");
    assert!(long.query_by_label_contains("Paragraph 139").is_none());
    long.click_label("Next change").run();
    long.run();
    assert_eq!(long.state().current.as_deref(), Some("id:s:p130"));
    assert_eq!(
        focused_label(&long).as_deref(),
        Some("Changed: Paragraph"),
        "the far row drew to take focus"
    );
    // The rows above kept their heights: the scrolled content still ends where it did.
    let near = long.rect_of(Role::ListItem, "Changed: Paragraph");
    assert!(
        near.top() > 0.0 && near.bottom() < 600.0,
        "brought into view: {near:?}"
    );
}
// RC-REDLINE-COMPARE-2.5: when the compare gets another width or layout, the rows out of view take
// the heights they have there, so the same scroll shows what it shows in a compare drawn so from
// the start.
#[test]
fn rows_out_of_view_take_their_new_heights() {
    type Shape = (f32, RedlineCompareLayout);
    let blocks: Vec<DocumentBlock> = (0..130)
        .map(|at| {
            let text = format!("Bed {at} {}", "needs water twice a week ".repeat(6));
            DocumentBlock::paragraph(text).id(format!("p{at}"))
        })
        .collect();
    let open = |shape: Shape| {
        let blocks = blocks.clone();
        let mut harness = Harness::builder()
            .with_size(egui::vec2(720.0, 400.0))
            .build_ui_state(
                move |ui, (width, layout): &mut Shape| {
                    ui.set_max_width(*width);
                    let _ = RedlineCompare::new("compare", &blocks, &blocks)
                        .layout(*layout)
                        .max_height(300.0)
                        .show(ui);
                },
                shape,
            );
        harness.run_steps(4);
        harness
    };
    // The rows in view after a turn of the wheel, with where they stand.
    let below = |harness: &mut Harness<'_, Shape>| {
        harness.event(egui::Event::PointerMoved(egui::pos2(100.0, 200.0)));
        harness.event(wheel_event(egui::vec2(0.0, -4000.0)));
        harness.run_steps(120);
        harness
            .query_all_by_role(Role::ListItem)
            .map(|row| {
                let label = row.accesskit_node().label().unwrap_or_default();
                let name: String = label.chars().take(24).collect();
                (name, row.rect().top().round() as i32)
            })
            .collect::<Vec<_>>()
    };
    let start = (700.0, RedlineCompareLayout::Inline);
    for shape in [
        (300.0, RedlineCompareLayout::Inline),
        (700.0, RedlineCompareLayout::Split),
    ] {
        let expected = below(&mut open(shape));
        assert!(!expected.is_empty(), "rows in view");
        let mut resized = open(start);
        *resized.state_mut() = shape;
        resized.run_steps(4);
        assert_eq!(below(&mut resized), expected);
    }
}

// RC-REDLINE-COMPARE-2.5, 4.1: Tab goes through the decisions of a long comparison one by one, also
// those out of view, and a button keeps the focus while its row is scrolled out of view.
#[test]
fn tab_reaches_every_decision_of_a_long_comparison() {
    let mut host = paragraphs(140, 20);
    for n in [60, 100, 130] {
        host.new[n].text = format!("Paragraph {n} reworded.");
    }
    host.decide = true;
    let is_focused = |node: &egui_kittest::Node<'_>| node.accesskit_node().is_focused();
    let mut long = scrolled(host);
    long.focus(Role::Button, "Next change").run();
    let mut seen = Vec::new();
    for _ in 0..8 {
        long.press(Key::Tab).run();
        long.run();
        let node = long.query_all_by(|_| true).find(is_focused);
        let node = node.expect("a button has the focus");
        let rect = node.rect();
        assert!(rect.top() > 0.0 && rect.bottom() <= 408.0, "{rect:?}");
        seen.push(node.accesskit_node().label().unwrap_or_default());
    }
    assert_eq!(seen, ["Accept", "Reject"].repeat(4));
    let focused = |long: &Harness<'_, Host>| {
        let node = long.query_all_by(|_| true).find(is_focused);
        node.and_then(|node| node.accesskit_node().label())
    };
    long.hover_at(egui::pos2(100.0, 200.0));
    for _ in 0..6 {
        long.event(wheel_event(egui::vec2(0.0, 600.0)));
        long.run();
    }
    assert_eq!(focused(&long).as_deref(), Some("Reject"));
    long.key_press_modifiers(egui::Modifiers::SHIFT, Key::Tab);
    long.run();
    assert_eq!(focused(&long).as_deref(), Some("Accept"));
}
