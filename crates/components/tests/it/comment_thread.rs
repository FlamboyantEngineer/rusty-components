//! Behaviour of the comment thread, driven by role and label with keys and clicks as a user
//! would.

use egui::{Key, Modifiers, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{
    ActivityKind, CommentAuthor, CommentThread, MenuEntry, ReplyOptions, ThreadAction,
    ThreadActivity, ThreadComment,
};

use super::support::{Drive as _, focused_label};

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

fn articles(harness: &Harness<'_, impl Sized>) -> usize {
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
    harness.focus(Role::MultilineTextInput, "Reply").run();
    harness
        .type_in(Role::MultilineTextInput, "Reply", "On it")
        .run();
    harness.press_with(Modifiers::COMMAND, Key::Enter).run();
    assert_eq!(harness.state().replies, vec!["On it".to_owned()]);
    assert_eq!(articles(&harness), 3);
}

// RC-COMMENT-THREAD-1.3, 1.4: Resolve asks for the resolved state, and a resolved thread offers
// Reopen and shows its status.
#[test]
fn resolve_and_reopen() {
    let mut harness = harness(Host::default());
    harness.run();
    harness.click(Role::Button, "Resolve").run();
    assert!(harness.state().resolved);
    harness.get_by_label("Resolved");
    harness.click(Role::Button, "Reopen").run();
    assert!(!harness.state().resolved);
}

// RC-COMMENT-THREAD-2.2, 2.3: Edit in a comment's menu opens an editor in place; Save reports the
// new text and the editor closes once the host shows it.
#[test]
fn edits_a_comment_in_place() {
    let mut harness = harness(Host::default());
    harness.run();
    harness.click(Role::Button, "Comment actions").run();
    harness.click_label("Edit").run();
    let editor = harness.get_by_role_and_label(Role::MultilineTextInput, "Edit comment");
    editor.focus();
    harness.run();
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    harness
        .type_in(Role::MultilineTextInput, "Edit comment", "Moved it.")
        .run();
    harness.click(Role::Button, "Save").run();
    harness.run();
    assert_eq!(harness.state().comments[1].text, "Moved it.");
    assert!(harness.state().comments[1].edited);
    assert!(!harness.shows(Role::MultilineTextInput, "Edit comment"));
    harness.get_by_label_contains("Edited");
}

// RC-COMMENT-THREAD-2.4: Delete asks for confirmation before it reports the deletion.
#[test]
fn deletes_after_confirmation() {
    let mut harness = harness(Host::default());
    harness.run();
    harness.click(Role::Button, "Comment actions").run();
    harness.click_label("Delete").run();
    assert_eq!(harness.state().comments.len(), 2);
    harness.click(Role::Button, "Delete");
    // The deleted comment's menu button hands focus to the next control (RC-OVERLAY-3.3).
    harness.run_steps(8);
    assert_eq!(harness.state().comments.len(), 1);
    assert_eq!(articles(&harness), 1);
    assert!(harness.ctx.memory(egui::Memory::focused).is_some());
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
    harness.click(Role::Button, "Show 3 more replies").run();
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
    harness.click(Role::Button, "Cancel").run_steps(2);
    harness.click(Role::Button, "Retry").run_steps(2);
    harness.click(Role::Button, "Close").run_steps(2);
    let state = harness.state();
    assert_eq!(state.cancelled, vec!["draft".to_owned()]);
    assert_eq!(state.retried, vec!["failed".to_owned()]);
    assert_eq!(state.closed, 1);
}

/// A long title, to fold.
const LONG_TITLE: &str = "Rename the second section to Shaping and proofing, and move the oven note under it so the bake reads in order";

/// The height of the node named `label`.
fn height_of(harness: &Harness<'_, bool>, label: &str) -> f32 {
    let rect = harness.rect_of_label(label);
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
    assert!(!harness.shows(Role::Button, "Bakers"));
    harness.click(Role::Button, "Ana Lopez").run_steps(3);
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
    assert!(!harness.shows(Role::MultilineTextInput, "Reply"));
    *harness.state_mut() = true;
    harness.run();
    assert!(!harness.shows_label("Host composer"));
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
        harness.press(Key::Tab).run();
        stops.push(focused_label(&harness).unwrap_or_default());
    }
    assert_eq!(stops, ["before", "Collapse", "after"]);
    harness.click_label("the second step").run();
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
    harness.focus(Role::Button, "Comment actions").run();
    harness.press(Key::Enter).run();
    harness.press(Key::ArrowDown).run();
    if focused_label(&harness).as_deref() != Some("Edit") {
        harness.press(Key::ArrowUp).run();
    }
    assert_eq!(focused_label(&harness).as_deref(), Some("Edit"));
    harness.press(Key::Enter).run();
    assert_eq!(editor_text(&harness).as_deref(), Some("Yes, moving it."));
    assert_eq!(focused_label(&harness).as_deref(), Some("Edit comment"));
}

// RC-COMMENT-THREAD-2.3: Edit chosen with the pointer focuses the editor, the second time too.
#[test]
fn edit_by_pointer_focuses_the_editor() {
    let mut harness = harness(Host::default());
    harness.run();
    for _ in 0..2 {
        harness.click(Role::Button, "Comment actions").run();
        harness.click_label("Edit").run();
        assert_eq!(focused_label(&harness).as_deref(), Some("Edit comment"));
        harness.press(Key::Escape).run();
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

/// What a configured thread reported.
#[derive(Default)]
struct Reported {
    actions: Vec<ThreadAction>,
    resolve: Vec<bool>,
}

type Build = for<'a> fn(CommentThread<'a>) -> CommentThread<'a>;

/// A thread of `comments` with `build` setting its options.
fn built(comments: Vec<ThreadComment>, build: Build) -> Harness<'static, Reported> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(600.0, 900.0))
        .build_ui_state(
            move |ui, reported: &mut Reported| {
                let thread = CommentThread::new("thread", &comments)
                    .resolvable(true)
                    .now(1_765_800_000.0)
                    .reply(ReplyOptions::default())
                    .width(480.0);
                let out = build(thread).show(ui);
                reported.actions.extend(out.action);
                reported.resolve.extend(out.resolve);
            },
            Reported::default(),
        );
    harness.run();
    harness
}

fn two_comments() -> Vec<ThreadComment> {
    Host::default().comments
}

// RC-COMMENT-THREAD-1.6: a read-only thread draws no composer, no Resolve and no comment menus.
#[test]
fn read_only_thread_offers_no_changes() {
    let harness = built(two_comments(), |thread| thread.read_only(true));
    assert_eq!(articles(&harness), 2);
    assert!(!harness.shows(Role::MultilineTextInput, "Reply"));
    assert!(!harness.shows(Role::Button, "Resolve"));
    assert!(!harness.shows(Role::Button, "Comment actions"));
}

// RC-COMMENT-THREAD-1.7: `error` shows after the comments.
#[test]
fn error_shows_after_the_comments() {
    let harness = built(two_comments(), |thread| {
        thread.error(Some("The reply did not send."))
    });
    let error = harness
        .get_by_label_contains("The reply did not send.")
        .rect();
    let last = harness.get_by_label_contains("Yes, moving it.").rect();
    assert!(error.top() >= last.bottom(), "{error:?} {last:?}");
}

// RC-COMMENT-THREAD-1.9: a new thread's composer reads "Add a comment" and "Comment", a thread
// with comments "Reply"; the reply options rename both.
#[test]
fn composer_labels_follow_the_thread() {
    let harness = built(Vec::new(), |thread| thread);
    harness.get_by_role_and_label(Role::MultilineTextInput, "Add a comment");
    harness.get_by_role_and_label(Role::Button, "Comment");
    let harness = built(two_comments(), |thread| thread);
    harness.get_by_role_and_label(Role::MultilineTextInput, "Reply");
    harness.get_by_role_and_label(Role::Button, "Reply");
    let harness = built(two_comments(), |thread| {
        thread.reply(ReplyOptions {
            label: Some("Answer".to_owned()),
            submit_label: Some("Send".to_owned()),
            ..ReplyOptions::default()
        })
    });
    harness.get_by_role_and_label(Role::MultilineTextInput, "Answer");
    harness.get_by_role_and_label(Role::Button, "Send");
}

// RC-COMMENT-THREAD-1.8: `only_when_selected` shows the composer only on a selected thread.
#[test]
fn composer_shows_only_when_selected() {
    fn only_selected(thread: CommentThread<'_>, selected: bool) -> CommentThread<'_> {
        thread.selected(selected).reply(ReplyOptions {
            only_when_selected: true,
            ..ReplyOptions::default()
        })
    }
    let harness = built(two_comments(), |thread| only_selected(thread, false));
    assert!(!harness.shows(Role::MultilineTextInput, "Reply"));
    let harness = built(two_comments(), |thread| only_selected(thread, true));
    harness.get_by_role_and_label(Role::MultilineTextInput, "Reply");
}

// RC-COMMENT-THREAD-1.15: the thread's menu entries go in "More actions" and report no comment;
// `first_in_menu` moves the opening comment's entries there.
#[test]
fn thread_menu_reports_its_entries() {
    let comments = || {
        let mut comments = two_comments();
        if let Some(first) = comments.first_mut() {
            first.editable = true;
            first.deletable = true;
        }
        comments
    };
    let mut harness = built(comments(), |thread| {
        thread.menu(vec![MenuEntry::Item(MenuEntry::item("pin", "Pin thread"))])
    });
    assert_eq!(
        harness
            .query_all_by_role_and_label(Role::Button, "Comment actions")
            .count(),
        2
    );
    harness.click(Role::Button, "More actions").run();
    harness.click_label("Pin thread").run();
    assert_eq!(
        harness.state().actions,
        [ThreadAction {
            comment: None,
            id: "pin".to_owned()
        }]
    );
    let mut harness = built(comments(), |thread| {
        thread
            .menu(vec![MenuEntry::Item(MenuEntry::item("pin", "Pin thread"))])
            .first_in_menu(true)
    });
    assert_eq!(
        harness
            .query_all_by_role_and_label(Role::Button, "Comment actions")
            .count(),
        1,
        "the opener's entries moved to the header"
    );
    harness.click(Role::Button, "More actions").run();
    harness.get_by_label("Edit");
    harness.get_by_label("Pin thread");
}

// RC-COMMENT-THREAD-1.16: `resolve_in_menu` offers Reopen in the header menu, not as a button.
#[test]
fn reopen_in_the_menu() {
    let mut harness = built(two_comments(), |thread| {
        thread.resolved(true).resolve_in_menu(true)
    });
    assert!(!harness.shows(Role::Button, "Reopen"));
    harness.click(Role::Button, "More actions").run();
    harness.click_label("Reopen").run();
    assert_eq!(harness.state().resolve, [false]);
}

// RC-COMMENT-THREAD-1.17: a new thread shows who starts it above its composer.
#[test]
fn a_new_thread_shows_its_author() {
    let harness = built(Vec::new(), |thread| {
        thread.author(CommentAuthor::new("Ana Lopez"), None)
    });
    let name = harness.rect_of_label("Ana Lopez");
    let input = harness.rect_of(Role::MultilineTextInput, "Add a comment");
    assert!(name.bottom() <= input.top(), "{name:?} {input:?}");
}

// RC-COMMENT-THREAD-1.10: `indent_replies` indents replies 32 px under the opening comment.
#[test]
fn replies_indent_under_the_opener() {
    let left = |build: Build| {
        let harness = built(two_comments(), build);
        let opener = harness.get_by_label_contains("Move the bake time?").rect();
        let reply = harness.get_by_label_contains("Yes, moving it.").rect();
        reply.left() - opener.left()
    };
    let flat = left(|thread| thread);
    let indented = left(|thread| thread.indent_replies(true));
    assert!((indented - flat - 32.0).abs() < 0.5, "{flat} {indented}");
}

// RC-COMMENT-THREAD-1.11: `status_icon_only` shows Resolved as a focusable image.
#[test]
fn resolved_status_as_an_icon() {
    let mut harness = built(two_comments(), |thread| {
        thread.resolved(true).status_icon_only(true)
    });
    harness.focus(Role::Image, "Resolved").run();
    assert!(
        harness.has_focus(Role::Image, "Resolved"),
        "a focusable badge"
    );
}

// RC-COMMENT-THREAD-2.5: `body` draws a comment in place of its text, and `reactions` after it.
#[test]
fn body_and_reactions_draw_for_each_comment() {
    let harness = built(two_comments(), |thread| {
        thread
            .body(|ui, comment| {
                if comment.id == "1" {
                    ui.label("Drawn by the host");
                    true
                } else {
                    false
                }
            })
            .reactions(|ui, comment| {
                ui.label(format!("Reactions of {}", comment.id));
            })
    });
    harness.get_by_label("Drawn by the host");
    assert!(
        harness
            .query_by_label_contains("Move the bake time?")
            .is_none()
    );
    harness.get_by_label_contains("Yes, moving it.");
    let text = harness.rect_of_label("Drawn by the host");
    let reactions = harness.rect_of_label("Reactions of 1");
    assert!(reactions.top() >= text.bottom());
    harness.get_by_label("Reactions of 2");
}

/// The smallest filled rectangle painted around `at`.
fn field_frame<S>(harness: &Harness<'_, S>, at: egui::Pos2) -> egui::Rect {
    fn walk(shape: &egui::Shape, at: egui::Pos2, found: &mut Vec<egui::Rect>) {
        if let egui::Shape::Vec(shapes) = shape {
            for shape in shapes {
                walk(shape, at, found);
            }
        } else if let egui::Shape::Rect(rect) = shape
            && rect.fill.a() > 0
            && rect.rect.contains(at)
        {
            found.push(rect.rect);
        }
    }
    let mut found = Vec::new();
    for clipped in &harness.output().shapes {
        walk(&clipped.shape, at, &mut found);
    }
    found
        .into_iter()
        .min_by(|a, b| a.area().total_cmp(&b.area()))
        .unwrap_or(egui::Rect::NOTHING)
}

/// A thread of `comments` drawn on its own, `highlighted` tinting one of them.
fn plain_thread(
    comments: Vec<ThreadComment>,
    highlighted: Option<&'static str>,
    height: f32,
) -> Harness<'static, Option<&'static str>> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(600.0, height))
        .build_ui_state(
            move |ui, highlighted: &mut Option<&'static str>| {
                rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let _ = CommentThread::new("thread", &comments)
                        .now(1_765_800_000.0)
                        .reply(ReplyOptions::default())
                        .highlighted(*highlighted)
                        .width(480.0)
                        .show(ui);
                });
            },
            highlighted,
        );
    harness.run_steps(3);
    harness
}

fn many_comments() -> Vec<ThreadComment> {
    (0..12)
        .map(|n| comment(&n.to_string(), "Ben Okafor", &format!("Step {n} is done.")))
        .collect()
}

// RC-COMMENT-THREAD-1.13: `highlighted` tints that comment with the highlight token over the
// thread's width at the radius, and scrolls it into view when it changes.
#[test]
fn a_highlighted_comment_is_tinted_and_scrolled_to() {
    let mut harness = plain_thread(many_comments(), None, 300.0);
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let tints = |harness: &Harness<'_, Option<&'static str>>| {
        harness
            .output()
            .shapes
            .iter()
            .filter_map(|clipped| {
                if let egui::Shape::Rect(rect) = &clipped.shape
                    && rect.fill == theme.tokens.highlight.color()
                {
                    Some(rect.clone())
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(tints(&harness).len(), 0);
    assert!(
        harness
            .query_by_label("Step 10 is done.")
            .is_none_or(|node| node.rect().top() > 300.0)
    );
    *harness.state_mut() = Some("10");
    harness.run_steps(6);
    let text = crate::drawing::painted_text(&harness, "Step 10 is done.").rect;
    assert!(
        text.top() >= 0.0 && text.bottom() <= 300.0,
        "scrolled into view: {text:?}"
    );
    let [tint] = &tints(&harness)[..] else {
        panic!("one tint: {:?}", tints(&harness));
    };
    assert!(tint.rect.contains_rect(text), "{tint:?} {text:?}");
    assert!(
        tint.rect.width() >= 480.0 * 0.95,
        "across the thread: {:?}",
        tint.rect
    );
    assert_eq!(tint.corner_radius, rusty_theme::radius(theme.tokens.radius));
}

// RC-COMMENT-THREAD-1.18: the composer stands under a 1 px border line, 8 px above it.
#[test]
fn the_reply_box_sits_under_a_border() {
    let harness = plain_thread(
        vec![comment("1", "Ben Okafor", "Move the bake time?")],
        None,
        600.0,
    );
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let reply = harness.rect_of(Role::MultilineTextInput, "Reply");
    let line = harness.output().shapes.iter().find_map(|clipped| {
        if let egui::Shape::LineSegment { points, stroke } = &clipped.shape
            && *stroke == egui::Stroke::new(1.0, theme.border())
            && (points[0].y - points[1].y).abs() < 0.01
            && points[0].y < reply.top()
        {
            Some(points[0].y)
        } else {
            None
        }
    });
    let line = line.expect("a border line over the reply box");
    let frame = field_frame(&harness, reply.center());
    assert!(
        (frame.top() - line - 8.0).abs() <= 1.0,
        "8 px between the line and the composer: {line} {frame:?}"
    );
}

// RC-COMMENT-THREAD-2.1: a comment shows its author's avatar and name in the strong weight, its
// relative time, "· Edited" when edited, then its text and reactions.
#[test]
fn a_comment_shows_its_author_time_and_edit() {
    let comments = vec![
        comment("1", "Ben Okafor", "Move the bake time?").edited(true),
        ThreadComment::new("2", CommentAuthor::new("Ana Lopez"), "Done."),
    ];
    let mut harness = Harness::builder()
        .with_size(egui::vec2(600.0, 600.0))
        .build_ui(move |ui| {
            rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
            let _ = CommentThread::new("thread", &comments)
                .now(1_765_800_000.0)
                .reactions(|ui, comment| {
                    if comment.id == "1" {
                        ui.label("Reaction row");
                    }
                })
                .width(480.0)
                .show(ui);
        });
    harness.run_steps(3);
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let name = crate::drawing::painted_text(&harness, "Ben Okafor");
    assert_eq!(
        name.format.font_id,
        theme.font(theme.tokens.font_size_md, rusty_theme::Weight::Strong)
    );
    let initials = crate::drawing::painted_text(&harness, "BO").rect;
    assert!(
        initials.right() < name.rect.left(),
        "the avatar before the name"
    );
    let time = crate::drawing::painted_text(&harness, "2 hours ago").rect;
    let edited = crate::drawing::painted_text(&harness, " \u{b7} Edited");
    assert_eq!(edited.color, theme.muted());
    assert!(time.top() >= name.rect.bottom() - 0.5 && edited.rect.left() >= time.right() - 0.5);
    let text = crate::drawing::painted_text(&harness, "Move the bake time?").rect;
    let reactions = crate::drawing::painted_text(&harness, "Reaction row").rect;
    assert!(
        text.top() > time.bottom() && reactions.top() > text.bottom(),
        "text, then reactions"
    );
    // No time, no edit: the name stands alone.
    assert_eq!(
        crate::drawing::painted_texts(&harness)
            .iter()
            .filter(|text| text.text.contains("Edited"))
            .count(),
        1
    );
}

// RC-COMMENT-THREAD-3.1: `mentions` lets `@` mention people in the reply box.
#[test]
fn the_reply_box_mentions_people() {
    let comments = vec![comment("1", "Ben Okafor", "Move the bake time?")];
    let mut harness = Harness::builder()
        .with_size(egui::vec2(600.0, 600.0))
        .build_ui_state(
            move |ui, replies: &mut Vec<String>| {
                let mut search = |query: &str| {
                    rusty_components::MentionSearch::Ready(
                        [rusty_components::MentionCandidate::new("1", "Ana Lopez")]
                            .into_iter()
                            .filter(|c| c.name.to_lowercase().starts_with(&query.to_lowercase()))
                            .collect(),
                    )
                };
                let out = CommentThread::new("thread", &comments)
                    .reply(ReplyOptions::default())
                    .mentions(&mut search)
                    .width(480.0)
                    .show(ui);
                replies.extend(out.replied);
            },
            Vec::new(),
        );
    harness.run();
    harness.focus(Role::MultilineTextInput, "Reply").run();
    harness
        .type_in(Role::MultilineTextInput, "Reply", "Ask @an")
        .run();
    harness.run();
    assert!(
        harness.query_by_label_contains("Ana Lopez").is_some(),
        "the suggestion shows"
    );
    harness.press(Key::Enter).run();
    harness.run();
    harness.press_with(Modifiers::COMMAND, Key::Enter).run();
    harness.run();
    assert_eq!(harness.state(), &["Ask @[Ana Lopez](1) ".to_owned()]);
}

// RC-COMMENT-THREAD-3.5: emoji in comments and in the reply box draw in color.
#[test]
#[cfg(any(feature = "color-emoji", feature = "system-emoji"))]
fn emoji_in_comments_draw_in_color() {
    let comments = vec![comment("1", "Ben Okafor", "Looks good \u{1F44D}")];
    let mut harness = Harness::builder()
        .with_size(egui::vec2(600.0, 600.0))
        .build_ui(move |ui| {
            let _ = CommentThread::new("thread", &comments)
                .reply(ReplyOptions::default())
                .width(480.0)
                .show(ui);
        });
    harness.run_steps(3);
    let colored: Vec<bool> = harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| {
            if let egui::Shape::Text(text) = &clipped.shape
                && text.galley.text().contains('\u{1F44D}')
            {
                Some(
                    text.galley
                        .rows
                        .iter()
                        .flat_map(|row| row.glyphs.iter())
                        .any(|glyph| glyph.is_color),
                )
            } else {
                None
            }
        })
        .collect();
    assert_eq!(colored, [true], "the comment's thumb is a color glyph");
}

// RC-COMMENT-THREAD-1.5: any count of visible replies is safe, "all of them" included.
#[test]
fn every_reply_shows_when_the_limit_is_the_largest() {
    for limit in [usize::MAX, usize::MAX - 1, 5] {
        let mut harness = harness(Host {
            comments: (1..=6)
                .map(|n| comment(&n.to_string(), "Ben Okafor", &format!("Note {n}")))
                .collect(),
            visible_replies: Some(limit),
            ..Host::default()
        });
        harness.run();
        assert_eq!(articles(&harness), 6, "{limit}");
    }
}

// RC-COMMENT-THREAD-2.5: controls of the same name in two comments are two controls.
#[test]
fn a_reaction_is_recorded_on_its_own_comment() {
    let comments = two_comments();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(600.0, 900.0))
        .build_ui_state(
            move |ui, presses: &mut Vec<String>| {
                let mut pressed = Vec::new();
                let _ = CommentThread::new("thread", &comments)
                    .now(1_765_800_000.0)
                    .reactions(|ui, comment| {
                        let id = ui.scope_id().with("like");
                        let (_, rect) = ui.allocate_space(egui::vec2(60.0, 20.0));
                        let like = ui.interact(rect, id, egui::Sense::click());
                        let label = format!("Like {}", comment.id);
                        like.widget_info(|| {
                            egui::WidgetInfo::labeled(Role::Button, true, label.as_str())
                        });
                        if like.clicked() {
                            pressed.push(comment.id.clone());
                        }
                    })
                    .show(ui);
                presses.extend(pressed);
            },
            Vec::new(),
        );
    harness.run();
    harness.click(Role::Button, "Like 1").run();
    harness.click(Role::Button, "Like 2").run();
    assert_eq!(*harness.state(), ["1", "2"]);
}

/// A thread of two comments the reader may change until `locked`, by the thread or by comment.
struct Rights {
    read_only: bool,
    refused: bool,
    changes: Vec<String>,
}

fn rights_harness() -> Harness<'static, Rights> {
    Harness::builder()
        .with_size(egui::vec2(600.0, 900.0))
        .build_ui_state(
            |ui, rights: &mut Rights| {
                let allowed = !rights.refused;
                let comments = [
                    comment("1", "Ben Okafor", "Move the bake time?"),
                    comment("2", "Ana Lopez", "Yes, moving it.").editable(allowed, allowed),
                ];
                ui.button("Before").clicked();
                let out = CommentThread::new("thread", &comments)
                    .now(1_765_800_000.0)
                    .read_only(rights.read_only)
                    .reply(ReplyOptions::default())
                    .show(ui);
                rights.changes.extend(out.edited.map(|(id, _)| id));
                rights.changes.extend(out.deleted);
            },
            Rights {
                read_only: false,
                refused: false,
                changes: Vec::new(),
            },
        )
}

// RC-COMMENT-THREAD-2.6: an editor and a delete confirmation go with the right to them, and the
// keyboard stays near.
#[test]
fn withdrawn_rights_close_the_editor_and_the_confirmation() {
    for by_thread in [true, false] {
        for action in ["Edit", "Delete"] {
            let mut harness = rights_harness();
            harness.run();
            harness.click(Role::Button, "Comment actions").run();
            harness.click_label(action).run_steps(8);
            let rights = harness.state_mut();
            rights.read_only = by_thread;
            rights.refused = !by_thread;
            harness.run_steps(8);
            assert!(!harness.shows(Role::MultilineTextInput, "Edit comment"));
            assert!(!harness.shows(Role::AlertDialog, "Delete comment"));
            assert!(harness.query_by_role(Role::AlertDialog).is_none());
            assert_eq!(harness.state().changes, Vec::<String>::new());
            // A read-only thread has no control left to hold it.
            assert!(
                by_thread || harness.ctx.memory(egui::Memory::focused).is_some(),
                "{action}"
            );
        }
    }
}

// RC-COMMENT-THREAD-2.1: the time stands on the line below the name, as close as its text.
#[test]
fn the_time_follows_the_name_closely() {
    let mut harness = harness(Host::default());
    harness.run();
    let texts = crate::drawing::painted_texts(&harness);
    let name = texts
        .iter()
        .position(|painted| painted.text == "Ben Okafor");
    let mut from_name = texts.iter().skip(name.expect("the author"));
    let (name, time) = (from_name.next(), from_name.next());
    let (name, time) = (name.expect("a name"), time.expect("a time"));
    assert!(
        time.rect.top() - name.rect.bottom() < 1.5 && time.rect.top() > name.rect.top(),
        "{} at {:?} under {:?}",
        time.text,
        time.rect,
        name.rect
    );
}

// RC-COMMENT-THREAD-1.5, RC-COMMENT-THREAD-2.1: the button for hidden replies is in the accent ink,
// a comment's text has the page's size, and its time is muted.
#[test]
fn a_threads_parts_draw_in_their_own_ink() {
    let mut harness = harness(Host {
        comments: (0..5)
            .map(|at| comment(&at.to_string(), "Ben Okafor", &format!("Comment {at}")))
            .collect(),
        visible_replies: Some(1),
        ..Host::default()
    });
    harness.run();
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let more = crate::drawing::painted_text(&harness, "Show 3 more replies");
    assert_eq!(more.color, theme.accent_ink());
    let texts = crate::drawing::painted_texts(&harness);
    let body = texts.iter().find(|painted| painted.text == "Comment 0");
    assert_eq!(
        body.map(|body| body.format.font_id.size),
        Some(theme.tokens.font_size)
    );
    let name = texts
        .iter()
        .position(|painted| painted.text == "Ben Okafor");
    let time = name.and_then(|name| texts.get(name + 1));
    assert_eq!(time.map(|time| time.color), Some(theme.muted()));
}

// RC-COMMENT-THREAD-1.11: the Resolved chip without its word is round, the check in its middle.
#[test]
fn a_resolved_check_is_round() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(600.0, 600.0))
        .build_ui(|ui| {
            let comments = [comment("1", "Ben Okafor", "Move the bake time?")];
            let _ = CommentThread::new("round", &comments)
                .resolvable(true)
                .resolved(true)
                .status_icon_only(true)
                .width(480.0)
                .show(ui);
        });
    harness.run();
    let chip = harness.rect_of(Role::Image, "Resolved");
    assert_eq!(chip.size(), egui::vec2(18.0, 18.0));
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let mark = crate::drawing::points_in(&harness.output().shapes, theme.text())
        .into_iter()
        .filter(|at| chip.contains(*at));
    let mark = egui::Rect::from_points(&mark.collect::<Vec<_>>());
    assert!(
        (mark.center() - chip.center()).length() < 1.0,
        "{mark:?} in {chip:?}"
    );
}

// RC-COMMENT-THREAD-3.4, RC-FOCUS-1.1: a mention with a card shows that it has the focus.
#[test]
fn a_focused_mention_chip_draws_a_ring() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(600.0, 600.0))
        .build_ui(|ui| {
            let comments = [comment("1", "Ben Okafor", "Ask @[Ana Lopez](1) today")];
            let _ = CommentThread::new("ring", &comments)
                .mention_card(|ui, _| {
                    if let Some(ui) = ui {
                        ui.label("Designer");
                    }
                    true
                })
                .width(480.0)
                .show(ui);
        });
    harness.run();
    for _ in 0..12 {
        if harness.has_focus(Role::Button, "Ana Lopez") {
            break;
        }
        harness.press(egui::Key::Tab).run_steps(3);
    }
    assert!(harness.has_focus(Role::Button, "Ana Lopez"));
    let chip = harness.rect_of(Role::Button, "Ana Lopez");
    let focus = rusty_theme::Theme::of_ctx(&harness.ctx).focus();
    let rings = super::drawing::rings_in(&harness.output().shapes, focus);
    assert!(
        rings.iter().any(|(ring, _)| ring.contains_rect(chip)),
        "{chip:?}: {rings:?}"
    );
}

// RC-COMMENT-THREAD-1.1: the avatar stands at the middle of the name, with or without the time
// under it.
#[test]
fn a_comments_avatar_stands_at_the_middle_of_its_header() {
    for time in [None, Some("2026-03-03T02:30:00Z")] {
        let mut harness = Harness::new_ui(move |ui| {
            let mut note = ThreadComment::new("1", CommentAuthor::new("Ben Okafor"), "Note");
            if let Some(time) = time {
                note = note.time(time);
            }
            let _ = CommentThread::new("thread", &[note])
                .now(1_775_000_000.0)
                .show(ui);
        });
        harness.run_steps(3);
        let mut texts = crate::drawing::assert_painted(&harness, "Ben Okafor");
        for painted in crate::drawing::painted_texts(&harness) {
            if painted.text.contains("2026") {
                texts = texts.union(painted.rect);
            }
        }
        // Two lines with a time under the name, one without.
        assert_eq!(texts.height() > 24.0, time.is_some(), "{texts:?}");
        let avatar = crate::drawing::assert_painted(&harness, "BO");
        let offset = avatar.center().y - texts.center().y;
        assert!(offset.abs() < 1.6, "{time:?}: {offset}");
    }
}

// RC-COMMENT-THREAD-1.11: resting on the status icon shows its name.
#[test]
fn the_status_icon_has_a_tooltip() {
    let mut harness = built(two_comments(), |thread| {
        thread.resolved(true).status_icon_only(true)
    });
    let icon = harness.rect_of(Role::Image, "Resolved").center();
    let shown = |harness: &Harness<'_, Reported>| {
        let texts = super::drawing::painted_texts(harness);
        texts.iter().any(|text| text.text == "Resolved")
    };
    assert!(!shown(&harness), "the icon alone");
    harness.event(egui::Event::PointerMoved(icon));
    harness.run_steps(10);
    assert!(shown(&harness));
}

// RC-COMMENT-THREAD-3.1: `mentions` lets `@` mention people in a comment's editor too.
#[test]
fn a_comment_editor_mentions_people() {
    let comments = vec![comment("1", "Ben Okafor", "Move the bake time?").editable(true, false)];
    let mut harness = Harness::builder()
        .with_size(egui::vec2(600.0, 600.0))
        .build_ui(move |ui| {
            let mut search = |query: &str| {
                rusty_components::MentionSearch::Ready(
                    [rusty_components::MentionCandidate::new("1", "Ana Lopez")]
                        .into_iter()
                        .filter(|c| c.name.to_lowercase().starts_with(&query.to_lowercase()))
                        .collect(),
                )
            };
            let _ = CommentThread::new("thread", &comments)
                .mentions(&mut search)
                .width(480.0)
                .show(ui);
        });
    harness.run();
    harness.click(Role::Button, "Comment actions").run();
    harness.click_label("Edit").run();
    let (role, name) = (Role::MultilineTextInput, "Edit comment");
    harness.focus(role, name).run();
    harness.type_in(role, name, " Ask @an").run();
    harness.run();
    assert!(
        harness.query_by_label_contains("Ana Lopez").is_some(),
        "the suggestion shows"
    );
}
