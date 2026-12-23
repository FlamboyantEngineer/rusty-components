//! Behaviour of the comment thread, driven by role and label with keys and clicks as a user
//! would.

use egui::{Key, Modifiers, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{
    ActivityKind, CommentAuthor, CommentThread, ReplyOptions, ThreadActivity, ThreadComment,
};

/// A host that applies every reported change at once.
struct Host {
    comments: Vec<ThreadComment>,
    resolved: bool,
    visible_replies: Option<usize>,
    activity: Vec<ThreadActivity>,
    closable: bool,
    replies: Vec<String>,
    closed: u32,
    cancelled: Vec<String>,
    retried: Vec<String>,
}

fn comment(id: &str, who: &str, text: &str) -> ThreadComment {
    ThreadComment::new(id, CommentAuthor::new(who), text).time("2025-12-15T10:00:00Z")
}

impl Default for Host {
    fn default() -> Self {
        Self {
            comments: vec![
                comment("1", "Ben Okafor", "Move the bake time?"),
                comment("2", "Ana Lopez", "Yes, moving it.").editable(true, true),
            ],
            resolved: false,
            visible_replies: None,
            activity: Vec::new(),
            closable: false,
            replies: Vec::new(),
            closed: 0,
            cancelled: Vec::new(),
            retried: Vec::new(),
        }
    }
}

fn harness(host: Host) -> Harness<'static, Host> {
    Harness::builder()
        .with_size(egui::vec2(600.0, 900.0))
        .build_ui_state(
            |ui, host: &mut Host| {
                let mut thread = CommentThread::new("thread", &host.comments)
                    .quote("the second step")
                    .resolvable(true)
                    .resolved(host.resolved)
                    .activity(&host.activity)
                    .closable(host.closable)
                    .now(1_765_800_000.0)
                    .reply(ReplyOptions::default())
                    .width(480.0);
                if let Some(count) = host.visible_replies {
                    thread = thread.visible_replies(count);
                }
                let out = thread.show(ui);
                if let Some(text) = out.replied {
                    host.replies.push(text.clone());
                    let id = format!("r{}", host.comments.len());
                    host.comments.push(comment(&id, "Ana Lopez", &text));
                }
                if let Some(resolved) = out.resolve {
                    host.resolved = resolved;
                }
                if let Some((id, text)) = out.edited
                    && let Some(found) = host.comments.iter_mut().find(|c| c.id == id)
                {
                    found.text = text;
                    found.edited = true;
                }
                if let Some(id) = out.deleted {
                    host.comments.retain(|c| c.id != id);
                }
                if out.closed {
                    host.closed += 1;
                }
                host.cancelled.extend(out.cancel_activity);
                host.retried.extend(out.retry_activity);
            },
            host,
        )
}

fn articles(harness: &Harness<'_, Host>) -> usize {
    harness.query_all_by_role(Role::Article).count()
}

// RC-COMMENT-THREAD-1.1, 1.2: each comment is an article named by its author, and the reply box
// posts its draft with Ctrl+Enter.
#[test]
fn replies_post_from_the_reply_box() {
    let mut harness = harness(Host::default());
    harness.run();
    assert_eq!(articles(&harness), 2);
    harness.get_by_role_and_label(Role::Article, "Ben Okafor");
    harness
        .get_by_role_and_label(Role::MultilineTextInput, "Reply")
        .focus();
    harness.run();
    harness
        .get_by_role_and_label(Role::MultilineTextInput, "Reply")
        .type_text("On it");
    harness.run();
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Enter);
    harness.run();
    assert_eq!(harness.state().replies, vec!["On it".to_owned()]);
    assert_eq!(articles(&harness), 3);
}

// RC-COMMENT-THREAD-1.3, 1.4: Resolve asks for the resolved state, and a resolved thread offers
// Reopen and shows its status.
#[test]
fn resolve_and_reopen() {
    let mut harness = harness(Host::default());
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Resolve")
        .click();
    harness.run();
    assert!(harness.state().resolved);
    harness.get_by_label("Resolved");
    harness
        .get_by_role_and_label(Role::Button, "Reopen")
        .click();
    harness.run();
    assert!(!harness.state().resolved);
}

// RC-COMMENT-THREAD-2.2, 2.3: Edit in a comment's menu opens an editor in place; Save reports the
// new text and the editor closes once the host shows it.
#[test]
fn edits_a_comment_in_place() {
    let mut harness = harness(Host::default());
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Comment actions")
        .click();
    harness.run();
    harness.get_by_label("Edit").click();
    harness.run();
    let editor = harness.get_by_role_and_label(Role::MultilineTextInput, "Edit comment");
    editor.focus();
    harness.run();
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    harness
        .get_by_role_and_label(Role::MultilineTextInput, "Edit comment")
        .type_text("Moved it.");
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Save").click();
    harness.run();
    harness.run();
    assert_eq!(harness.state().comments[1].text, "Moved it.");
    assert!(harness.state().comments[1].edited);
    assert!(
        harness
            .query_by_role_and_label(Role::MultilineTextInput, "Edit comment")
            .is_none()
    );
    harness.get_by_label_contains("Edited");
}

// RC-COMMENT-THREAD-2.4: Delete asks for confirmation before it reports the deletion.
#[test]
fn deletes_after_confirmation() {
    let mut harness = harness(Host::default());
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Comment actions")
        .click();
    harness.run();
    harness.get_by_label("Delete").click();
    harness.run();
    assert_eq!(harness.state().comments.len(), 2);
    harness
        .get_by_role_and_label(Role::Button, "Delete")
        .click();
    harness.run();
    harness.run();
    assert_eq!(harness.state().comments.len(), 1);
    assert_eq!(articles(&harness), 1);
}

// RC-COMMENT-THREAD-1.5: with visible replies set, the opener and the last replies show, and
// Show more reveals the rest.
#[test]
fn folds_older_replies() {
    let host = Host {
        comments: (1..=6)
            .map(|n| comment(&n.to_string(), "Ben Okafor", &format!("Note {n}")))
            .collect(),
        visible_replies: Some(2),
        ..Host::default()
    };
    let mut harness = harness(host);
    harness.run();
    assert_eq!(articles(&harness), 3);
    harness
        .get_by_role_and_label(Role::Button, "Show 3 more replies")
        .click();
    harness.run();
    assert_eq!(articles(&harness), 6);
}

// RC-COMMENT-THREAD-1.12, 1.14: activity rows offer Cancel and Retry, and the close button reports
// a close.
#[test]
fn activity_actions_and_close() {
    let host = Host {
        activity: vec![
            ThreadActivity::new("draft", ActivityKind::Pending, "Drafting").actions(true, false),
            ThreadActivity::new("failed", ActivityKind::Error, "Could not write")
                .actions(false, true),
        ],
        closable: true,
        ..Host::default()
    };
    let mut harness = harness(host);
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::Button, "Cancel")
        .click();
    harness.run_steps(2);
    harness.get_by_role_and_label(Role::Button, "Retry").click();
    harness.run_steps(2);
    harness.get_by_role_and_label(Role::Button, "Close").click();
    harness.run_steps(2);
    let state = harness.state();
    assert_eq!(state.cancelled, vec!["draft".to_owned()]);
    assert_eq!(state.retried, vec!["failed".to_owned()]);
    assert_eq!(state.closed, 1);
}

/// A long title, to fold.
const LONG_TITLE: &str = "Rename the second section to Shaping and proofing, and move the oven note under it so the bake reads in order";

/// The height of the node named `label`.
fn height_of(harness: &Harness<'_, bool>, label: &str) -> f32 {
    let rect = harness.get_by_label(label).rect();
    rect.height()
}

fn folding_harness(expanded: bool) -> Harness<'static, bool> {
    Harness::builder()
        .with_size(egui::vec2(600.0, 600.0))
        .build_ui_state(
            |ui, expanded: &mut bool| {
                let comments = [comment("1", "Ben Okafor", "Done.")];
                let _ = CommentThread::new("folding", &comments)
                    .quote(LONG_TITLE)
                    .collapsible(true)
                    .expanded(expanded)
                    .width(320.0)
                    .show(ui);
            },
            expanded,
        )
}

// RC-COMMENT-THREAD-1.20: folded, a long title keeps to one line; expanded, it wraps.
#[test]
fn folded_title_keeps_to_one_line() {
    let mut folded = folding_harness(false);
    folded.run();
    let one_line = height_of(&folded, LONG_TITLE);
    let mut open = folding_harness(true);
    open.run();
    let wrapped = height_of(&open, LONG_TITLE);
    assert!(one_line < 24.0, "folded title is one line, {one_line} high");
    assert!(
        wrapped > 2.0 * one_line,
        "expanded title wraps, {wrapped} high"
    );
}

/// Whether the card closure saw a mention, and what it drew.
#[derive(Default)]
struct Cards {
    asked: Vec<String>,
}

// RC-COMMENT-THREAD-3.4: a mention with a card is a button that holds its card open after a
// press; one without a card stays plain.
#[test]
fn mention_chip_opens_its_card() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(600.0, 600.0))
        .build_ui_state(
            |ui, cards: &mut Cards| {
                let comments = [comment(
                    "1",
                    "Ben Okafor",
                    "Ask @[Ana Lopez](1) and @[Bakers](bakers) today",
                )];
                let _ = CommentThread::new("cards", &comments)
                    .mention_card(|ui, mention| {
                        cards.asked.push(mention.name.clone());
                        if mention.name != "Ana Lopez" {
                            return false;
                        }
                        if let Some(ui) = ui {
                            ui.label("Designer");
                        }
                        true
                    })
                    .width(480.0)
                    .show(ui);
            },
            Cards::default(),
        );
    harness.run();
    assert!(harness.state().asked.contains(&"Bakers".to_owned()));
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Bakers")
            .is_none()
    );
    harness
        .get_by_role_and_label(Role::Button, "Ana Lopez")
        .click();
    harness.run_steps(3);
    harness.get_by_label("Designer");
}

// RC-COMMENT-THREAD-1.21: the host's composer takes the reply box's place, and a resolved thread
// draws none.
#[test]
fn host_composer_replaces_the_reply_box() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(600.0, 600.0))
        .build_ui_state(
            |ui, resolved: &mut bool| {
                let comments = [comment("1", "Ben Okafor", "Move the bake time?")];
                let _ = CommentThread::new("composer", &comments)
                    .resolved(*resolved)
                    .reply(ReplyOptions::default())
                    .composer(|ui| {
                        let _host_composer = ui.button("Host composer");
                    })
                    .width(480.0)
                    .show(ui);
            },
            false,
        );
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Host composer");
    assert!(
        harness
            .query_by_role_and_label(Role::MultilineTextInput, "Reply")
            .is_none()
    );
    *harness.state_mut() = true;
    harness.run();
    assert!(harness.query_by_label("Host composer").is_none());
}

fn focused_label(harness: &Harness<'_, impl Sized>) -> Option<String> {
    harness
        .query_by(|node| node.is_focused() && node.label().is_some())
        .and_then(|node| node.accesskit_node().label())
}

// RC-COMMENT-THREAD-1.19: Tab goes past a collapsible thread's quote, which only the pointer
// presses, on to its comments and what follows the thread.
#[test]
fn tab_walks_through_a_collapsible_thread() {
    let comments = [comment("1", "Ben Okafor", "Move the bake time?")];
    let mut harness = Harness::builder()
        .with_size(egui::vec2(600.0, 600.0))
        .build_ui_state(
            move |ui, open: &mut bool| {
                let _before = ui.button("before");
                CommentThread::new("thread", &comments)
                    .label("Section names")
                    .quote("the second step")
                    .collapsible(true)
                    .expanded(open)
                    .show(ui);
                let _after = ui.button("after");
            },
            true,
        );
    harness.run();
    let mut stops = Vec::new();
    for _ in 0..3 {
        harness.key_press(Key::Tab);
        harness.run();
        stops.push(focused_label(&harness).unwrap_or_default());
    }
    assert_eq!(stops, ["before", "Collapse", "after"]);
    harness.get_by_label("the second step").click();
    harness.run();
    assert!(!harness.state(), "a press on the quote folds the thread");
}

fn editor_text(harness: &Harness<'_, Host>) -> Option<String> {
    harness
        .query_by_role_and_label(Role::MultilineTextInput, "Edit comment")
        .and_then(|node| node.accesskit_node().value())
}

// RC-COMMENT-THREAD-2.3: Edit chosen with the keyboard opens the editor on the comment's own
// text, without the Enter that chose it.
#[test]
fn edit_by_keyboard_keeps_the_text() {
    let mut harness = harness(Host::default());
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Comment actions")
        .focus();
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    harness.key_press(Key::ArrowDown);
    harness.run();
    if focused_label(&harness).as_deref() != Some("Edit") {
        harness.key_press(Key::ArrowUp);
        harness.run();
    }
    assert_eq!(focused_label(&harness).as_deref(), Some("Edit"));
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(editor_text(&harness).as_deref(), Some("Yes, moving it."));
    assert_eq!(focused_label(&harness).as_deref(), Some("Edit comment"));
}

// RC-COMMENT-THREAD-2.3: Edit chosen with the pointer focuses the editor, the second time too.
#[test]
fn edit_by_pointer_focuses_the_editor() {
    let mut harness = harness(Host::default());
    harness.run();
    for _ in 0..2 {
        harness
            .get_by_role_and_label(Role::Button, "Comment actions")
            .click();
        harness.run();
        harness.get_by_label("Edit").click();
        harness.run();
        assert_eq!(focused_label(&harness).as_deref(), Some("Edit comment"));
        harness.key_press(Key::Escape);
        harness.run();
        assert_eq!(editor_text(&harness), None);
    }
}

// RC-COMMENT-THREAD-1.23: a thread in a panel dragged closed draws at every narrow width.
#[test]
fn narrow_widths_draw() {
    for width in [0.0, 1.0, 4.0, 10.0, 16.0, 22.0, 24.0, 32.0, 40.0] {
        let mut harness = Harness::new_ui(|ui| {
            let comments = [comment("1", "Ben Okafor", "Move the bake time?").editable(true, true)];
            let _ = CommentThread::new("thread", &comments)
                .label("Bake time")
                .quote("Bake at six")
                .width(width)
                .show(ui);
        });
        harness.run_steps(3);
        assert!(
            harness
                .query_by_label_contains("Move the bake time?")
                .is_some(),
            "the comment still reads at {width}"
        );
    }
}

// RC-COMMENT-THREAD-1.22: an old comment's day and time read on the reader's clock.
#[test]
fn times_read_on_the_readers_clock() {
    let mut harness = Harness::new_ui(|ui| {
        let comments = [comment("1", "Ben Okafor", "Late note").time("2026-03-03T02:30:00Z")];
        let _ = CommentThread::new("thread", &comments)
            .now(1_775_000_000.0)
            .utc_offset_minutes(-300)
            .show(ui);
    });
    harness.run_steps(3);
    harness.get_by_label_contains("Mar 2, 2026");
}
