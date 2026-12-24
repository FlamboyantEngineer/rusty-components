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
    Harness::builder()
        .with_size(egui::vec2(640.0, 700.0))
        .build_ui_state(
            |ui, host: &mut Host| {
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
            },
            host,
        )
}

fn expanded(harness: &Harness<'_, Host>, label: &str) -> Option<bool> {
    harness
        .get_by_role_and_label(Role::Button, label)
        .accesskit_node()
        .data()
        .is_expanded()
}

// RC-CHAT-TOOL-CALL-1.1 to RC-CHAT-TOOL-CALL-1.4, RC-CHAT-TOOL-CALL-2.1, RC-CHAT-TOOL-CALL-3.1: the trigger reads the
// label derived from the name, the status and the long duration; a finished call starts closed
// and opens to its arguments and result as indented JSON.
#[test]
fn opens_to_its_arguments_and_result() {
    let mut harness = harness(host(search()));
    harness.run_steps(2);
    let name = "Search recipes Done 1.2 seconds";
    assert_eq!(expanded(&harness, name), Some(false));
    assert!(harness.query_by_label("Arguments").is_none());
    harness.get_by_role_and_label(Role::Button, name).click();
    harness.run_steps(2);
    assert_eq!(expanded(&harness, name), Some(true));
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
    let mut harness = harness(host(failed));
    harness.run_steps(2);
    let name = "Read file notes.txt Failed";
    assert_eq!(expanded(&harness, name), Some(false));
    assert!(harness.query_by_label("No such file").is_none());
    harness.get_by_role_and_label(Role::Button, name).click();
    harness.run_steps(2);
    harness.get_by_label("No such file");
    harness.get_by_label("No details");
}

// RC-CHAT-TOOL-CALL-4.1, RC-CHAT-TOOL-CALL-4.4: a pending approval is open, asks, and reports
// Approve and Always allow; once decided the group shows the decision.
#[test]
fn approves_and_shows_the_decision() {
    let mut harness = harness(host(asking()));
    harness.run_steps(2);
    assert_eq!(
        expanded(&harness, "Set oven temperature Needs approval"),
        Some(true)
    );
    harness.get_by_role_and_label(Role::Group, "Allow \u{201c}Set oven temperature\u{201d}?");
    harness
        .get_by_role_and_label(Role::Button, "Approve")
        .click();
    harness.run_steps(2);
    assert_eq!(harness.state().approved, 1);
    harness
        .get_by_role_and_label(Role::Button, "Always allow in this conversation")
        .click();
    harness.run_steps(2);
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
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Approve")
            .is_none()
    );
}

// RC-CHAT-TOOL-CALL-4.2: Deny opens the reason form; Send reports the trimmed reason; Cancel
// closes it without denying.
#[test]
fn denies_with_a_reason() {
    let mut harness = harness(host(asking()));
    harness.run_steps(2);
    harness.get_by_role_and_label(Role::Button, "Deny").click();
    harness.run_steps(3);
    harness
        .get_by_role_and_label(Role::Button, "Cancel")
        .click();
    harness.run_steps(3);
    assert_eq!(harness.state().denied, Vec::<Option<String>>::new());
    harness.get_by_role_and_label(Role::Button, "Deny").click();
    harness.run_steps(3);
    harness
        .get_by_label("Reason (optional)")
        .type_text("  too hot  ");
    harness.run_steps(2);
    harness.get_by_role_and_label(Role::Button, "Send").click();
    harness.run_steps(3);
    assert_eq!(harness.state().denied, vec![Some("too hot".to_owned())]);
}

// RC-CHAT-TOOL-CALL-4.3: with focus in the card, Ctrl+Enter approves and Escape moves focus to
// Deny.
#[test]
fn keys_approve_and_move_to_deny() {
    let mut harness = harness(host(asking()));
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::Button, "Set oven temperature Needs approval")
        .focus();
    harness.run_steps(2);
    harness.key_press(Key::Escape);
    harness.run_steps(3);
    assert!(
        harness
            .get_by_role_and_label(Role::Button, "Deny")
            .is_focused()
    );
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Enter);
    harness.run_steps(2);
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
        harness.key_press_modifiers(modifiers, Key::Enter);
        harness.run_steps(2);
        assert_eq!(harness.state().approved, 1, "{modifiers:?}");
    }
}

/// The texts the last pass copied.
fn copied(harness: &Harness<'_, Host>) -> Vec<String> {
    harness
        .output()
        .platform_output
        .commands
        .iter()
        .filter_map(|command| match command {
            egui::OutputCommand::CopyText(text) => Some(text.clone()),
            egui::OutputCommand::TextSelectionSettled(_)
            | egui::OutputCommand::CopyImage(_)
            | egui::OutputCommand::OpenUrl(_) => None,
        })
        .collect()
}

// RC-CHAT-TOOL-CALL-2.2: the copy buttons copy the arguments and the result as shown.
#[test]
fn copy_buttons_copy_what_they_show() {
    let mut harness = harness(host(search()));
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::Button, "Search recipes Done 1.2 seconds")
        .click();
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::Button, "Copy arguments")
        .click();
    harness.step();
    assert_eq!(
        copied(&harness),
        ["{\n  \"query\": \"rye\",\n  \"limit\": 3\n}"]
    );
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::Button, "Copy result")
        .click();
    harness.step();
    assert_eq!(copied(&harness), ["[]"]);
}

// RC-CHAT-TOOL-CALL-2.3: a custom body takes the place of the arguments and the result.
#[test]
fn a_custom_body_replaces_the_details() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(640.0, 500.0))
        .build_ui(|ui| {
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
    assert!(harness.query_by_label("Arguments").is_none());
    assert!(harness.query_by_label("Copy result").is_none());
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
    let mut harness = harness(host(call));
    harness.run_steps(2);
    harness.get_by_role_and_label(Role::Button, "Deny");
    harness
        .get_by_role_and_label(Role::Button, "Approve")
        .click();
    harness.run_steps(2);
    assert_eq!(harness.state().approved, 1);
}
