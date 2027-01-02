//! Behaviour of the chat tool call, driven by role and label with keys and clicks as a user
//! would.

use egui::{Key, Modifiers, accesskit::Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{
    ApprovalDecision, ChatToolCall, ChatToolKind, ToolApproval, ToolCallData, ToolCallStatus,
    ToolCallVariant,
};

use super::drawing::painted_texts;
use super::support::{Drive as _, copied_texts, window, window_of};

struct Host {
    call: ToolCallData,
    variant: ToolCallVariant,
    approved: usize,
    denied: Vec<Option<String>>,
    always: usize,
}

fn host(call: ToolCallData) -> Host {
    Host {
        call,
        variant: ToolCallVariant::Card,
        approved: 0,
        denied: Vec::new(),
        always: 0,
    }
}

fn search() -> ToolCallData {
    ToolCallData {
        kind: ChatToolKind::Search,
        status: ToolCallStatus::Succeeded,
        args: Some(r#"{"query":"rye","limit":3}"#.to_owned()),
        result: Some("[]".to_owned()),
        duration_ms: Some(1_240),
        ..ToolCallData::new("c1", "search_recipes")
    }
}

fn asking() -> ToolCallData {
    ToolCallData {
        status: ToolCallStatus::ApprovalRequested,
        args: Some(r#"{"celsius":250}"#.to_owned()),
        approval: Some(ToolApproval {
            scope_label: Some("this conversation".to_owned()),
            ..ToolApproval::default()
        }),
        ..ToolCallData::new("c2", "set_oven_temperature")
    }
}

fn harness(host: Host) -> Harness<'static, Host> {
    window_of(egui::vec2(640.0, 700.0), host, |ui, host: &mut Host| {
        rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
        let call = host.call.clone();
        let response = ChatToolCall::new(&call)
            .variant(host.variant)
            .approvable(true)
            .deniable(true)
            .always_allowable(true)
            .show(ui);
        if response.approved {
            host.approved += 1;
        }
        if let Some(denial) = response.denied {
            host.denied.push(denial.reason);
        }
        if response.always_allowed {
            host.always += 1;
        }
    })
}

/// A card of `call`, settled.
fn shown(call: ToolCallData) -> Harness<'static, Host> {
    let mut harness = harness(host(call));
    harness.run_steps(2);
    harness
}

// RC-CHAT-TOOL-CALL-1.1 to RC-CHAT-TOOL-CALL-1.4, RC-CHAT-TOOL-CALL-2.1, RC-CHAT-TOOL-CALL-3.1: the trigger reads the
// label derived from the name, the status and the long duration; a finished call starts closed
// and opens to its arguments and result as indented JSON.
#[test]
fn opens_to_its_arguments_and_result() {
    let mut harness = shown(search());
    let name = "Search recipes Done 1.2 seconds";
    assert_eq!(harness.is_expanded(Role::Button, name), Some(false));
    assert!(!harness.shows_label("Arguments"));
    harness.click(Role::Button, name).run_steps(2);
    assert_eq!(harness.is_expanded(Role::Button, name), Some(true));
    harness.get_by_role_and_label(Role::Group, "Arguments");
    harness.get_by_label("{\n  \"query\": \"rye\",\n  \"limit\": 3\n}");
    harness.get_by_role_and_label(Role::Button, "Copy result");
}

// RC-CHAT-TOOL-CALL-2.4, RC-CHAT-TOOL-CALL-2.5: a failed call keeps its error in the body;
// without arguments or result the body says there are no details.
#[test]
fn shows_the_error_and_no_details() {
    let failed = ToolCallData {
        kind: ChatToolKind::Read,
        status: ToolCallStatus::Failed,
        error: Some("No such file".to_owned()),
        target: Some("notes.txt".to_owned()),
        ..ToolCallData::new("c3", "read_file")
    };
    let mut harness = shown(failed);
    let name = "Read file notes.txt Failed";
    assert_eq!(harness.is_expanded(Role::Button, name), Some(false));
    assert!(!harness.shows_label("No such file"));
    harness.click(Role::Button, name).run_steps(2);
    harness.get_by_label("No such file");
    harness.get_by_label("No details");
}

// RC-CHAT-TOOL-CALL-4.1, RC-CHAT-TOOL-CALL-4.4: a pending approval is open, asks, and reports
// Approve and Always allow; once decided the group shows the decision.
#[test]
fn approves_and_shows_the_decision() {
    let mut harness = shown(asking());
    assert_eq!(
        harness.is_expanded(Role::Button, "Set oven temperature Needs approval"),
        Some(true)
    );
    harness.get_by_role_and_label(Role::Group, "Allow \u{201c}Set oven temperature\u{201d}?");
    harness.click(Role::Button, "Approve").run_steps(2);
    assert_eq!(harness.state().approved, 1);
    harness
        .click(Role::Button, "Always allow in this conversation")
        .run_steps(2);
    assert_eq!(harness.state().always, 1);
    {
        let call = &mut harness.state_mut().call;
        call.status = ToolCallStatus::Running;
        if let Some(approval) = call.approval.as_mut() {
            approval.decision = Some(ApprovalDecision::Always);
        }
    }
    harness.run_steps(2);
    harness.get_by_role_and_label(Role::Status, "Always allowed");
    assert!(!harness.shows(Role::Button, "Approve"));
}

// RC-CHAT-TOOL-CALL-4.2: Deny opens the reason form; Send reports the trimmed reason; Cancel
// closes it without denying.
#[test]
fn denies_with_a_reason() {
    let mut harness = shown(asking());
    harness.click(Role::Button, "Deny").run_steps(3);
    harness.click(Role::Button, "Cancel").run_steps(3);
    assert_eq!(harness.state().denied, Vec::<Option<String>>::new());
    harness.click(Role::Button, "Deny").run_steps(3);
    harness
        .get_by_label("Reason (optional)")
        .type_text("  too hot  ");
    harness.run_steps(2);
    harness.click(Role::Button, "Send").run_steps(3);
    assert_eq!(harness.state().denied, vec![Some("too hot".to_owned())]);
}

// RC-CHAT-TOOL-CALL-4.3: with focus in the card, Ctrl+Enter approves and Escape moves focus to
// Deny.
#[test]
fn keys_approve_and_move_to_deny() {
    let mut harness = shown(asking());
    harness
        .focus(Role::Button, "Set oven temperature Needs approval")
        .run_steps(2);
    harness.press(Key::Escape).run_steps(3);
    assert!(harness.has_focus(Role::Button, "Deny"));
    harness
        .press_with(Modifiers::COMMAND, Key::Enter)
        .run_steps(2);
    assert_eq!(harness.state().approved, 1);
}

// RC-CHAT-TOOL-CALL-1.6: a row hides a finished call's status from sight but keeps it in its
// name, and a call that succeeded shows its kind.
#[test]
fn rows_keep_the_status_in_their_name() {
    let mut host = host(search());
    host.variant = ToolCallVariant::Row;
    let mut harness = harness(host);
    harness.run_steps(2);
    harness.get_by_role_and_label(Role::Button, "Search recipes Done 1.2 seconds");
}

// RC-CHAT-TOOL-CALL-4.3: Approve names the platform's keys, and Control+Enter approves on a Mac
// as Command+Enter does.
#[test]
fn approve_keys_follow_the_platform() {
    for modifiers in [Modifiers::CTRL, Modifiers::MAC_CMD | Modifiers::COMMAND] {
        let mut harness = harness(host(asking()));
        harness.ctx.set_os(egui::os::OperatingSystem::Mac);
        harness.run_steps(2);
        let submit = egui::KeyboardShortcut::new(Modifiers::COMMAND, Key::Enter);
        let approve = harness.get_by_role_and_label(Role::Button, "Approve");
        assert_eq!(
            approve.accesskit_node().data().keyboard_shortcut(),
            Some(harness.ctx.format_shortcut(&submit).as_str())
        );
        approve.focus();
        harness.run_steps(2);
        harness.press_with(modifiers, Key::Enter).run_steps(2);
        assert_eq!(harness.state().approved, 1, "{modifiers:?}");
    }
}

// RC-CHAT-TOOL-CALL-2.2: the copy buttons copy the arguments and the result as shown.
#[test]
fn copy_buttons_copy_what_they_show() {
    let mut harness = shown(search());
    harness
        .click(Role::Button, "Search recipes Done 1.2 seconds")
        .run_steps(2);
    harness.click(Role::Button, "Copy arguments").step();
    assert_eq!(
        copied_texts(&harness),
        ["{\n  \"query\": \"rye\",\n  \"limit\": 3\n}"]
    );
    harness.run_steps(2);
    harness.click(Role::Button, "Copy result").step();
    assert_eq!(copied_texts(&harness), ["[]"]);
}

// RC-CHAT-TOOL-CALL-2.3: a custom body takes the place of the arguments and the result.
#[test]
fn a_custom_body_replaces_the_details() {
    let mut harness = window(egui::vec2(640.0, 500.0), |ui| {
        let call = search();
        let _ = ChatToolCall::new(&call)
            .default_expanded(true)
            .body(|ui| {
                ui.label("Three loaves found");
            })
            .show(ui);
    });
    harness.run_steps(2);
    harness.get_by_label("Three loaves found");
    assert!(!harness.shows_label("Arguments"));
    assert!(!harness.shows_label("Copy result"));
}

// RC-CHAT-TOOL-CALL-1.5: an auto-approved call carries a small Auto-approved badge; others none.
#[test]
fn auto_approved_calls_carry_a_badge() {
    let call = |auto_approved: bool| ToolCallData {
        approval: Some(ToolApproval {
            decision: Some(ApprovalDecision::Approved),
            auto_approved,
            ..ToolApproval::default()
        }),
        ..search()
    };
    let mut badged = harness(host(call(true)));
    badged.run_steps(2);
    assert!(badged.query_all_by_label_contains("Auto-approved").count() > 0);
    let mut plain = harness(host(call(false)));
    plain.run_steps(2);
    assert_eq!(
        plain.query_all_by_label_contains("Auto-approved").count(),
        0
    );
}

// RC-CHAT-TOOL-CALL-4.1: a call that asks for approval without telling more about it still shows
// its buttons, so the reader can answer.
#[test]
fn asks_without_approval_data() {
    let call = ToolCallData {
        approval: None,
        ..asking()
    };
    let mut harness = shown(call);
    harness.get_by_role_and_label(Role::Button, "Deny");
    harness.click(Role::Button, "Approve").run_steps(2);
    assert_eq!(harness.state().approved, 1);
}

// RC-CHAT-TOOL-CALL-4.1: the buttons keep one row's height, in a tall window and in a message,
// whose content has no height of its own to give.
#[test]
fn the_approval_buttons_take_one_row() {
    for in_message in [false, true] {
        let mut harness = window(egui::vec2(640.0, 900.0), move |ui| {
            let call = asking();
            let card = |ui: &mut egui::Ui| {
                let _ = ChatToolCall::new(&call)
                    .approvable(true)
                    .deniable(true)
                    .show(ui);
                ui.label("After the call");
            };
            if in_message {
                let _ = rusty_components::ChatMessage::new("m").show(ui, card);
            } else {
                card(ui);
            }
        });
        harness.run_steps(3);
        let approve = harness.rect_of(Role::Button, "Approve");
        let after = harness.rect_of_label("After the call");
        let gap = after.top() - approve.bottom();
        assert!((0.0..40.0).contains(&gap), "{in_message} {approve} {after}");
    }
}

// RC-CHAT-TOOL-CALL-4.3: Escape goes to Deny, and from Deny on to what is around the card.
#[test]
fn escape_on_deny_goes_on_to_the_dialog() {
    let mut harness = window_of(egui::vec2(640.0, 700.0), true, |ui, open: &mut bool| {
        rusty_components::Dialog::new("d")
            .title("Kitchen")
            .show(ui.ctx(), open, |ui, _| {
                let _ = ChatToolCall::new(&asking())
                    .approvable(true)
                    .deniable(true)
                    .show(ui);
            });
    });
    harness.run_steps(6);
    harness.focus(Role::Button, "Approve").run_steps(2);
    harness.press(Key::Escape).run_steps(3);
    assert!(harness.has_focus(Role::Button, "Deny"));
    // The form's Escape is the form's.
    harness.press(Key::Enter).run_steps(3);
    harness.press(Key::Escape).run_steps(3);
    assert!(harness.has_focus(Role::Button, "Deny"));
    assert!(*harness.state());
    // Deny's tooltip, shown by the keyboard's focus, may take one of its own.
    harness.press(Key::Escape).run_steps(3);
    if *harness.state() {
        harness.press(Key::Escape).run_steps(3);
    }
    assert!(!*harness.state(), "the dialog closes");
}

// RC-CHAT-TOOL-CALL-1.1: the label is strong and muted at the page's size, 8 px stand before the
// status, and the body begins under the label's glyph.
#[test]
fn a_card_reads_at_the_page_text_size() {
    let mut harness = harness(host(search()));
    harness.run();
    harness
        .click(Role::Button, "Search recipes Done 1.2 seconds")
        .run_steps(10);
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let line = crate::drawing::painted_texts(&harness)
        .into_iter()
        .find(|painted| painted.text.starts_with("Search recipes"))
        .expect("the summary");
    assert_eq!(
        line.format.font_id,
        theme.font(theme.tokens.font_size, rusty_theme::Weight::Strong)
    );
    assert_eq!(line.color, theme.muted());
    let card = harness
        .get_by_role_and_label(Role::Button, "Search recipes Done 1.2 seconds")
        .rect();
    let arguments = crate::drawing::painted_text(&harness, "Arguments").rect;
    assert!((arguments.left() - card.left() - 28.0).abs() < 0.5);
}

// RC-CHAT-TOOL-CALL-1.3: each status reads its own word, and only a running call is busy.
#[test]
fn every_status_reads_its_word() {
    for (status, word) in [
        (ToolCallStatus::Pending, "Pending"),
        (ToolCallStatus::Running, "Running"),
        (ToolCallStatus::ApprovalRequested, "Needs approval"),
        (ToolCallStatus::Succeeded, "Done"),
        (ToolCallStatus::Failed, "Failed"),
        (ToolCallStatus::Denied, "Denied"),
        (ToolCallStatus::Cancelled, "Cancelled"),
    ] {
        let call = ToolCallData {
            status,
            ..ToolCallData::new("c", "search_recipes")
        };
        let harness = shown(call);
        let name = format!("Search recipes {word}");
        let trigger = harness.get_by_role_and_label(Role::Button, &name);
        assert_eq!(
            trigger.accesskit_node().data().is_busy(),
            status == ToolCallStatus::Running,
            "{word}"
        );
    }
}

// RC-CHAT-TOOL-CALL-1.4: a duration takes the unit of its rounded value.
#[test]
fn a_duration_near_a_minute_reads_as_one() {
    let harness = shown(ToolCallData {
        duration_ms: Some(59_950),
        ..search()
    });
    assert!(harness.shows(Role::Button, "Search recipes Done 1 minute"));
}

// RC-CHAT-TOOL-CALL-3.1: the card opens and closes with its status until the reader toggles it;
// from then on the reader's choice holds.
#[test]
fn a_card_follows_its_status_until_it_is_pressed() {
    let mut harness = harness(host(asking()));
    let expanded = |harness: &Harness<'_, Host>, word: &str| {
        harness.is_expanded(Role::Button, &format!("Set oven temperature {word}"))
    };
    harness.run_steps(2);
    assert_eq!(expanded(&harness, "Needs approval"), Some(true));
    harness.state_mut().call.status = ToolCallStatus::Succeeded;
    harness.run_steps(4);
    assert_eq!(expanded(&harness, "Done"), Some(false));
    harness
        .click(Role::Button, "Set oven temperature Done")
        .run_steps(4);
    harness.state_mut().call.status = ToolCallStatus::Failed;
    harness.run_steps(4);
    assert_eq!(
        expanded(&harness, "Failed"),
        Some(true),
        "the reader's choice"
    );
}

// RC-CHAT-TOOL-CALL-1.7: the letter is a whole one: with its accent, and as it is where its
// capital is two letters.
#[test]
fn a_letter_mark_shows_a_whole_letter() {
    for (source, letter) in [
        ("e\u{301}cole", "E\u{301}"),
        ("\u{df}eta", "\u{df}"),
        ("--notes", "N"),
    ] {
        let call = ToolCallData {
            status: ToolCallStatus::Succeeded,
            source: Some(source.to_owned()),
            ..ToolCallData::new("1", "lookup")
        };
        let harness = Harness::new_ui(move |ui| {
            let _ = ChatToolCall::new(&call).show(ui);
        });
        crate::drawing::assert_painted(&harness, letter);
    }
}

// RC-CHAT-TOOL-CALL-2.1: a call that asks for approval shows its whole long argument, wrapped
// inside the card, also in a row of a conversation, whose content has no height of its own to give.
#[test]
fn a_call_to_approve_shows_all_of_a_long_command() {
    let mut harness = window(egui::vec2(480.0, 900.0), |ui| {
        rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
        let words = ["sift the flour and fold it in"; 8].join(" and then ");
        let mut call = asking();
        call.args = Some(format!("{{\"steps\":\"{words} and serve at last\"}}"));
        let _ = rusty_components::ChatMessage::new("m").show(ui, |ui| {
            let _ = ChatToolCall::new(&call)
                .approvable(true)
                .deniable(true)
                .show(ui);
        });
    });
    harness.run_steps(4);
    let drawn: Vec<_> = painted_texts(&harness)
        .into_iter()
        .filter(|run| run.text.contains("sift the flour"))
        .collect();
    let [args] = drawn.as_slice() else {
        panic!("the arguments are drawn once: {}", drawn.len());
    };
    assert!(args.text.contains("serve at last"));
    assert!(args.rect.right() <= 480.0, "{:?}", args.rect);
    assert!(args.rect.height() > 60.0, "{:?}", args.rect);
    let approve = harness.rect_of(Role::Button, "Approve");
    assert!(args.rect.bottom() < approve.top(), "nothing of it is cut");
}

// RC-CHAT-TOOL-CALL-2.1: what waits for the reader's decision stands whole in the card, however
// long; once decided it scrolls in a low box again.
#[test]
fn a_call_to_approve_has_no_scroll_box_of_its_own() {
    let argument = |decided: bool| {
        let mut harness = window(egui::vec2(480.0, 2400.0), move |ui| {
            let mut call = asking();
            call.args = Some(format!("{}and serve", "sift the flour; ".repeat(120)));
            if decided {
                call.approval = Some(ToolApproval {
                    decision: Some(ApprovalDecision::Approved),
                    ..ToolApproval::default()
                });
            }
            let _ = ChatToolCall::new(&call)
                .approvable(true)
                .default_expanded(true)
                .show(ui);
        });
        harness.run_steps(4);
        let text = painted_texts(&harness)
            .into_iter()
            .find(|run| run.text.contains("and serve"))
            .expect("the argument is drawn");
        (text.rect, harness.rect_of(Role::Group, "Arguments"))
    };
    let (text, group) = argument(false);
    assert!(
        text.height() > 400.0 && group.contains_rect(text),
        "{text:?} in {group:?}"
    );
    let (_, group) = argument(true);
    assert!(group.height() < 250.0, "{group:?}");
}

// RC-CHAT-TOOL-CALL-4.6: the second press of a double click on Approve does not decide the call that
// took the first one's place; a moment later it can be decided, and so by Ctrl+Enter.
#[test]
fn a_double_click_approves_one_call() {
    let mut next = asking();
    next.id = "c3".to_owned();
    let size = egui::vec2(640.0, 700.0);
    let mut harness = Harness::builder()
        .with_size(size)
        .with_step_dt(0.05)
        .build_ui_state(
            |ui, calls: &mut Vec<ToolCallData>| {
                let waiting = calls.first().cloned();
                if let Some(call) = waiting
                    && ChatToolCall::new(&call)
                        .approvable(true)
                        .deniable(true)
                        .show(ui)
                        .approved
                {
                    calls.remove(0);
                }
            },
            vec![asking(), next],
        );
    harness.run_steps(4);
    let approve = harness.rect_of(Role::Button, "Approve").center();
    let click = |harness: &mut Harness<'_, Vec<ToolCallData>>| {
        harness.event(egui::Event::PointerMoved(approve));
        harness.event(super::support::primary(approve, true));
        harness.event(super::support::primary(approve, false));
        harness.step();
    };
    click(&mut harness);
    assert_eq!(harness.state().len(), 1);
    harness.step();
    assert!(harness.is_disabled(Role::Button, "Approve"));
    click(&mut harness);
    assert_eq!(harness.state().len(), 1, "the second call still asks");
    harness.run_steps(16);
    assert!(!harness.is_disabled(Role::Button, "Approve"));
    click(&mut harness);
    assert_eq!(harness.state().len(), 0);
}
