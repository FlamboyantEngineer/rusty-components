//! Behaviour of a message's actions, driven by role and label as a user would.

use egui::{
    Key, Modifiers, PointerButton,
    accesskit::{Role, Toggled},
};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{
    ChatFeedback, ChatFeedbackRating, ChatMessageActions, ChatMessageActionsResponse, Submission,
};

#[derive(Default)]
struct Host {
    reasons: Option<Vec<&'static str>>,
    controlled: bool,
    rating: Option<ChatFeedbackRating>,
    delete_request: Submission,
    react: bool,
    menu: bool,
    events: Vec<String>,
    feedback: Vec<ChatFeedback>,
    open: bool,
    no_ratings: bool,
}

fn record(host: &mut Host, out: ChatMessageActionsResponse) {
    if out.copied {
        host.events.push("copied".to_owned());
    }
    if let Some(feedback) = out.feedback {
        host.feedback.push(feedback);
    }
    if out.replied {
        host.events.push("reply".to_owned());
    }
    if out.edited {
        host.events.push("edit".to_owned());
    }
    if let Some(emoji) = out.reacted {
        host.events.push(format!("react {emoji}"));
    }
    if out.deleted {
        host.events.push("delete".to_owned());
    }
    host.open = out.open;
}

fn harness(host: Host) -> Harness<'static, Host> {
    Harness::builder()
        .with_size(egui::vec2(700.0, 600.0))
        .build_ui_state(
            |ui, host: &mut Host| {
                rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
                let mut actions = ChatMessageActions::new("m1")
                    .copy_text("Proof the dough overnight.")
                    .ratings(!host.no_ratings)
                    .reply(true)
                    .react(host.react)
                    .quick_emoji(["\u{1F44D}", "\u{1F389}"])
                    .edit(true)
                    .delete(true)
                    .delete_request(host.delete_request);
                if let Some(reasons) = &host.reasons {
                    actions = actions.feedback_reasons(reasons.iter().copied());
                }
                if host.controlled {
                    actions = actions.feedback(host.rating);
                }
                let mut out = if host.menu {
                    actions.bar(ui)
                } else {
                    actions.show(ui)
                };
                ui.add_space(40.0);
                let target = ui.add(
                    egui::Label::new("A message to act on")
                        .sense(egui::Sense::click() | egui::Sense::FOCUSABLE),
                );
                if host.menu {
                    out.merge(actions.menu(&target));
                }
                record(host, out);
            },
            host,
        )
}

fn toggled(harness: &Harness<'_, Host>, label: &str) -> Option<Toggled> {
    harness
        .get_by_role_and_label(Role::Button, label)
        .accesskit_node()
        .data()
        .toggled()
}

/// RC-CHAT-MESSAGE-ACTIONS-1.1, RC-CHAT-MESSAGE-ACTIONS-2.1, RC-CHAT-MESSAGE-ACTIONS-2.3
#[test]
fn bar_offers_commands_and_copies() {
    let mut harness = harness(Host::default());
    harness.run();
    harness.get_by_role_and_label(Role::Toolbar, "Message actions");
    for label in ["Good response", "Bad response", "Reply", "Edit", "Delete"] {
        harness.get_by_role_and_label(Role::Button, label);
    }
    assert!(harness.query_by_label("Add reaction").is_none());
    harness.get_by_role_and_label(Role::Button, "Copy").click();
    harness.run_steps(2);
    assert_eq!(harness.state().events, ["copied"]);
    harness.get_by_role_and_label(Role::Status, "Copied\u{200B}");
    harness.get_by_role_and_label(Role::Button, "Reply").click();
    harness.run_steps(2);
    harness.get_by_role_and_label(Role::Button, "Edit").click();
    harness.run_steps(2);
    assert_eq!(harness.state().events, ["copied", "reply", "edit"]);
}

/// RC-CHAT-MESSAGE-ACTIONS-2.2
#[test]
fn ratings_report_at_once_and_clear() {
    let mut harness = harness(Host::default());
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Good response")
        .click();
    harness.run_steps(2);
    assert_eq!(toggled(&harness, "Good response"), Some(Toggled::True));
    harness
        .get_by_role_and_label(Role::Button, "Good response")
        .click();
    harness.run_steps(2);
    assert_eq!(toggled(&harness, "Good response"), Some(Toggled::False));
    let ratings: Vec<_> = harness.state().feedback.iter().map(|f| f.rating).collect();
    assert_eq!(ratings, [Some(ChatFeedbackRating::Up), None]);
}

/// RC-CHAT-MESSAGE-ACTIONS-2.2: a controlled rating shows what the host passes.
#[test]
fn controlled_rating_follows_the_host() {
    let mut harness = harness(Host {
        controlled: true,
        rating: Some(ChatFeedbackRating::Down),
        ..Host::default()
    });
    harness.run();
    assert_eq!(toggled(&harness, "Bad response"), Some(Toggled::True));
    harness
        .get_by_role_and_label(Role::Button, "Good response")
        .click();
    harness.run_steps(2);
    // The host has not passed the new rating back yet.
    assert_eq!(toggled(&harness, "Bad response"), Some(Toggled::True));
    harness.state_mut().rating = Some(ChatFeedbackRating::Up);
    harness.run_steps(2);
    assert_eq!(toggled(&harness, "Good response"), Some(Toggled::True));
}

/// RC-CHAT-MESSAGE-ACTIONS-3.1
#[test]
fn feedback_details_send_reasons_and_comment() {
    let mut harness = harness(Host {
        reasons: Some(vec!["Accurate", "Clear", "Too long"]),
        ..Host::default()
    });
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Bad response")
        .click();
    harness.run_steps(4);
    assert_eq!(harness.state().feedback.len(), 0);
    assert!(harness.state().open);
    harness.get_by_role_and_label(Role::Dialog, "What went wrong?");
    assert_eq!(toggled(&harness, "Bad response"), Some(Toggled::True));
    harness
        .get_by_role_and_label(Role::Button, "Too long")
        .click();
    harness.run_steps(2);
    harness.get_by_role_and_label(Role::Button, "Clear").click();
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::MultilineTextInput, "Comment (optional)")
        .click();
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::MultilineTextInput, "Comment (optional)")
        .type_text("  Skip the history. ");
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::Button, "Submit")
        .click();
    harness.run_steps(4);
    assert_eq!(
        harness.state().feedback,
        [ChatFeedback {
            rating: Some(ChatFeedbackRating::Down),
            reasons: vec!["Clear".to_owned(), "Too long".to_owned()],
            comment: Some("Skip the history.".to_owned()),
        }]
    );
    assert!(harness.query_by_label("What went wrong?").is_none());
    assert!(!harness.state().open);
}

/// RC-CHAT-MESSAGE-ACTIONS-3.1: Skip and Escape report the rating alone.
#[test]
fn skipping_details_reports_the_rating() {
    let mut harness = harness(Host {
        reasons: Some(vec!["Accurate"]),
        ..Host::default()
    });
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Good response")
        .click();
    harness.run_steps(4);
    harness.get_by_role_and_label(Role::Button, "Skip").click();
    harness.run_steps(4);
    harness
        .get_by_role_and_label(Role::Button, "Bad response")
        .click();
    harness.run_steps(4);
    harness.key_press(Key::Escape);
    harness.run_steps(4);
    let ratings: Vec<_> = harness
        .state()
        .feedback
        .iter()
        .map(|f| (f.rating, f.reasons.len()))
        .collect();
    assert_eq!(
        ratings,
        [
            (Some(ChatFeedbackRating::Up), 0),
            (Some(ChatFeedbackRating::Down), 0)
        ]
    );
}

/// RC-CHAT-MESSAGE-ACTIONS-3.2
#[test]
fn react_offers_emoji() {
    let mut harness = harness(Host {
        react: true,
        ..Host::default()
    });
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Add reaction")
        .click();
    harness.run_steps(4);
    harness.get_by_role_and_label(Role::Dialog, "Add reaction");
    harness
        .get_by_role_and_label(Role::Button, "\u{1F389}")
        .click();
    harness.run_steps(4);
    assert_eq!(harness.state().events, ["react \u{1F389}"]);
    assert!(
        harness
            .query_by_role_and_label(Role::Dialog, "Add reaction")
            .is_none()
    );
}

/// RC-CHAT-MESSAGE-ACTIONS-3.3
#[test]
fn delete_asks_then_waits_for_the_host() {
    let mut harness = harness(Host::default());
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Delete")
        .click();
    harness.run_steps(6);
    harness.get_by_role_and_label(Role::AlertDialog, "Delete message?");
    harness
        .get_by_role_and_label(Role::Button, "Cancel")
        .click();
    harness.run_steps(6);
    assert!(
        harness
            .query_by_role_and_label(Role::AlertDialog, "Delete message?")
            .is_none()
    );
    assert_eq!(harness.state().events.len(), 0);

    harness
        .get_by_role_and_label(Role::Button, "Delete")
        .click();
    harness.run_steps(6);
    harness.state_mut().delete_request = Submission::Pending;
    harness
        .get_all_by_role_and_label(Role::Button, "Delete")
        .last()
        .unwrap()
        .click();
    harness.run_steps(6);
    assert_eq!(harness.state().events, ["delete"]);
    harness.get_by_role_and_label(Role::AlertDialog, "Delete message?");
    harness.state_mut().delete_request = Submission::Idle;
    harness.run_steps(6);
    assert!(
        harness
            .query_by_role_and_label(Role::AlertDialog, "Delete message?")
            .is_none()
    );
}

/// RC-CHAT-MESSAGE-ACTIONS-4.1, RC-CHAT-MESSAGE-ACTIONS-4.2
#[test]
fn context_menu_shares_the_bar_state() {
    let mut harness = harness(Host {
        menu: true,
        ..Host::default()
    });
    harness.run();
    let target = harness.get_by_label("A message to act on").rect().center();
    harness.hover_at(target);
    harness.event(egui::Event::PointerButton {
        pos: target,
        button: PointerButton::Secondary,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    harness.event(egui::Event::PointerButton {
        pos: target,
        button: PointerButton::Secondary,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    harness.run_steps(3);
    for label in ["Copy", "Reply", "Edit", "Delete"] {
        harness.get_by_role_and_label(Role::MenuItem, label);
    }
    harness
        .get_by_role_and_label(Role::MenuItemCheckBox, "Good response")
        .click();
    harness.run_steps(3);
    assert_eq!(
        harness.state().feedback[0].rating,
        Some(ChatFeedbackRating::Up)
    );
    assert_eq!(toggled(&harness, "Good response"), Some(Toggled::True));

    // Shift+F10 with focus on the message opens it too.
    harness.get_by_label("A message to act on").focus();
    harness.run_steps(2);
    harness.key_press_modifiers(Modifiers::SHIFT, Key::F10);
    harness.run_steps(3);
    harness
        .get_by_role_and_label(Role::MenuItem, "Delete")
        .click();
    harness.run_steps(6);
    harness.get_by_role_and_label(Role::AlertDialog, "Delete message?");
}

// RC-CHAT-MESSAGE-ACTIONS-4.4: a message nothing was done with leaves no state behind, so a
// conversation that is only read costs nothing once it is closed.
#[test]
fn messages_only_read_leave_no_state() {
    let mut harness = Harness::new_ui_state(
        |ui, conversation: &mut usize| {
            for message in 0..5 {
                ChatMessageActions::new((*conversation, message))
                    .copy_text("Proof the dough overnight.")
                    .reply(true)
                    .show(ui);
            }
        },
        0_usize,
    );
    let mut kept = |conversations: usize| {
        for _ in 0..conversations {
            *harness.state_mut() += 1;
            harness.step();
        }
        harness.ctx.data(egui::util::IdTypeMap::len)
    };
    let before = kept(4);
    let after = kept(20);
    assert!(after - before < 20, "{before} to {after}");
}

fn popup(
    harness: &Harness<'_, Host>,
    label: &str,
) -> (Option<egui::accesskit::HasPopup>, Option<bool>) {
    let node = harness.get_by_role_and_label(Role::Button, label);
    let data = node.accesskit_node();
    (data.data().has_popup(), data.data().is_expanded())
}

/// RC-CHAT-MESSAGE-ACTIONS-3.4: the buttons that open an overlay report a dialog popup and whether
/// it is expanded; an open overlay whose command goes closes for good, dropping its pending
/// rating, and the command coming back does not reopen it.
#[test]
fn overlay_buttons_report_their_dialog_and_close_with_their_command() {
    let mut harness = harness(Host {
        reasons: Some(vec!["Accurate", "Too long"]),
        react: true,
        ..Host::default()
    });
    harness.run();
    for label in ["Bad response", "Add reaction", "Delete"] {
        assert_eq!(
            popup(&harness, label),
            (Some(egui::accesskit::HasPopup::Dialog), Some(false)),
            "{label}"
        );
    }
    harness
        .get_by_role_and_label(Role::Button, "Bad response")
        .click();
    harness.run_steps(4);
    harness.get_by_role_and_label(Role::Dialog, "What went wrong?");
    assert_eq!(
        popup(&harness, "Bad response"),
        (Some(egui::accesskit::HasPopup::Dialog), Some(true))
    );

    harness.state_mut().no_ratings = true;
    harness.run_steps(4);
    assert!(
        harness.query_by_label("What went wrong?").is_none(),
        "closed with its command"
    );
    assert!(!harness.state().open);
    harness.state_mut().no_ratings = false;
    harness.run_steps(4);
    assert!(
        harness.query_by_label("What went wrong?").is_none(),
        "not reopened"
    );
    assert_eq!(
        toggled(&harness, "Bad response"),
        Some(Toggled::False),
        "the rating dropped"
    );
    assert_eq!(harness.state().feedback, Vec::<ChatFeedback>::new());
}

/// RC-CHAT-MESSAGE-ACTIONS-1.2: in a message, `actions_held(actions.is_open(ctx))` keeps the bar
/// shown while one of its overlays is open, and the response's `open` says the same.
#[test]
fn an_open_overlay_holds_the_bar_in_a_message() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(700.0, 500.0))
        .build_ui_state(
            |ui, open: &mut bool| {
                rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
                ui.add_space(80.0);
                let actions = ChatMessageActions::new("m1")
                    .ratings(true)
                    .feedback_reasons(["Accurate", "Too long"]);
                let held = actions.is_open(ui.ctx());
                let mut shown = None;
                let _ = rusty_components::ChatMessage::new("m1")
                    .origin(rusty_components::ChatOrigin::Received)
                    .actions_held(held)
                    .actions(|ui| shown = Some(actions.show(ui)))
                    .show_text(ui, "Proof the dough overnight.");
                *open = shown.is_some_and(|out| out.open);
                ui.add_space(200.0);
                ui.label("Elsewhere");
            },
            false,
        );
    harness.run_steps(4);
    harness.get_by_label("Proof the dough overnight.").hover();
    harness.run_steps(4);
    harness
        .get_by_role_and_label(Role::Button, "Bad response")
        .click();
    harness.run_steps(4);
    harness.get_by_role_and_label(Role::Dialog, "What went wrong?");
    harness.get_by_label("Elsewhere").hover();
    harness.run_steps(4);
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Bad response")
            .is_some(),
        "the bar stays while its overlay is open"
    );
    assert!(*harness.state());
    harness.key_press(Key::Escape);
    harness.run_steps(4);
    assert!(
        harness.query_by_label("What went wrong?").is_none(),
        "Escape closes the overlay"
    );
    assert!(!*harness.state());
}

// RC-CHAT-MESSAGE-ACTIONS-1.1, RC-FOCUS-1.6: the actions of a message are one Tab stop, so Tab goes
// from one message to the next; the arrows walk its buttons.
#[test]
fn the_actions_of_a_message_are_one_tab_stop() {
    let mut harness = Harness::new_ui(|ui| {
        for id in ["m1", "m2"] {
            let _ = ChatMessageActions::new(id)
                .label(format!("Actions of {id}"))
                .copy_text("Proof the dough overnight.")
                .reply(true)
                .show(ui);
        }
    });
    harness.run();
    let mut focus_after = |key| {
        harness.key_press(key);
        harness.run();
        let place = |bar: &str| {
            let label = format!("Actions of {bar}");
            let bar = harness.get_by_role_and_label(Role::Toolbar, &label);
            ["Copy", "Reply"]
                .into_iter()
                .find(|name| bar.get_by_role_and_label(Role::Button, name).is_focused())
        };
        (place("m1"), place("m2"))
    };
    assert_eq!(focus_after(Key::Tab), (Some("Copy"), None));
    assert_eq!(focus_after(Key::ArrowRight), (Some("Reply"), None));
    assert_eq!(focus_after(Key::Tab), (None, Some("Copy")));
}

// RC-CHAT-MESSAGE-ACTIONS-4.1: the context menu is named as the bar is.
#[test]
fn the_context_menu_is_named() {
    let mut harness = harness(Host {
        menu: true,
        ..Host::default()
    });
    harness.run_steps(2);
    harness.get_by_label("A message to act on").focus();
    harness.run_steps(2);
    harness.key_press(Key::Menu);
    harness.run_steps(3);
    harness.get_by_role_and_label(Role::Menu, "Message actions");
}
