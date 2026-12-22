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

fn focused_label(harness: &Harness<'_, Host>) -> Option<String> {
    harness
        .query_by(|node| node.is_focused() && node.label().is_some())
        .and_then(|node| node.accesskit_node().label())
}

// RC-REDLINE-COMPARE-2.1, 2.4, 3.1, 4.1: a named group with a summary and one list item per
// row, named by its change and kind.
#[test]
fn rows_read_their_changes() {
    let mut harness = harness(host(RedlineCompareLayout::Inline, false));
    harness.run();
    assert!(
        harness
            .query_by_role_and_label(Role::Group, "Handbook changes")
            .is_some()
    );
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
    harness.get_by_label("Next change").click();
    harness.run();
    assert_eq!(
        focused_label(&harness).as_deref(),
        Some("Changed: Paragraph")
    );
    assert_eq!(harness.state().current.as_deref(), Some("id:s:meet"));
    harness.key_press(Key::N);
    harness.run();
    // The second change is the formatting change of "gloves"; the moved block's old position
    // is skipped.
    assert_eq!(harness.state().current.as_deref(), Some("id:s:gloves"));
    harness.key_press(Key::P);
    harness.run();
    assert_eq!(harness.state().current.as_deref(), Some("id:s:meet"));
}

// RC-REDLINE-COMPARE-2.4: a moved block's jump button focuses its other position.
#[test]
fn jumps_between_moved_positions() {
    let mut harness = harness(host(RedlineCompareLayout::Split, false));
    harness.run();
    harness.get_by_label("Go to new position").click();
    harness.run();
    harness.run();
    assert_eq!(
        focused_label(&harness).as_deref(),
        Some("Moved here: Paragraph")
    );
    harness.get_by_label("Go to old position").click();
    harness.run();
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
