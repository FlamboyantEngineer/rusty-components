//! Behaviour of the comment thread, driven by role and label with keys and clicks as a user
//! would.

use egui::{Key, Modifiers, Role};
use egui_kittest::{Harness, kittest::Queryable as _};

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
