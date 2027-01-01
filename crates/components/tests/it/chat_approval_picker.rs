//! Behaviour of the chat approval picker, driven by role and label as a user would.

use egui::accesskit::Role;
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{ChatApprovalLevel, ChatApprovalPicker, Glyph, MessageComposer};

use super::support::{Drive as _, window, window_of};

struct Host {
    levels: Vec<ChatApprovalLevel>,
    level: Option<String>,
    label: Option<&'static str>,
    enabled: bool,
    changes: Vec<String>,
}

impl Host {
    fn new(levels: Vec<ChatApprovalLevel>) -> Self {
        Self {
            levels,
            level: None,
            label: None,
            enabled: true,
            changes: Vec::new(),
        }
    }
}

fn levels() -> Vec<ChatApprovalLevel> {
    vec![
        ChatApprovalLevel::new("ask", "Ask first")
            .glyph(Glyph::HandRaised)
            .description("You approve every change"),
        ChatApprovalLevel::new("edits", "Allow edits").description("Asks before deleting"),
        ChatApprovalLevel::new("all", "Automatic")
            .description("Never asks")
            .disabled(true, Some("Turned off by your team")),
    ]
}

fn harness(host: Host) -> Harness<'static, Host> {
    let mut harness = window_of(egui::vec2(600.0, 400.0), host, |ui, host: &mut Host| {
        rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
        let mut picker = ChatApprovalPicker::new("picker", &host.levels, host.level.as_deref())
            .enabled(host.enabled);
        if let Some(label) = host.label {
            picker = picker.label(label);
        }
        if let Some(level) = picker.show(ui).changed {
            host.changes.push(level.clone());
            host.level = Some(level);
        }
    });
    harness.run_steps(2);
    harness
}

fn description(harness: &Harness<'_, Host>, level: &str) -> String {
    let row = harness.get_by_role_and_label(Role::MenuItemCheckBox, level);
    let node = row.accesskit_node();
    node.data().description().unwrap_or_default().to_owned()
}

/// RC-CHAT-APPROVAL-PICKER-1.2, RC-CHAT-APPROVAL-PICKER-2.1, RC-CHAT-APPROVAL-PICKER-2.2
#[test]
fn chooses_a_level_and_reports_only_a_change() {
    let mut harness = harness(Host::new(levels()));
    harness
        .click(Role::Button, "Approval: Ask first")
        .run_steps(3);
    harness.get_by_label("Approval");
    assert_eq!(description(&harness, "Allow edits"), "Asks before deleting");
    harness
        .click(Role::MenuItemCheckBox, "Ask first")
        .run_steps(3);
    assert!(!harness.shows(Role::MenuItemCheckBox, "Ask first"));
    assert_eq!(harness.state().changes, Vec::<String>::new());
    harness
        .click(Role::Button, "Approval: Ask first")
        .run_steps(3);
    harness
        .click(Role::MenuItemCheckBox, "Allow edits")
        .run_steps(3);
    assert_eq!(harness.state().changes, ["edits"]);
    assert!(harness.shows(Role::Button, "Approval: Allow edits"));
    assert!(!harness.shows(Role::MenuItemCheckBox, "Allow edits"));
}

/// RC-CHAT-APPROVAL-PICKER-2.3
#[test]
fn an_unavailable_level_says_why_and_cannot_be_chosen() {
    let mut harness = harness(Host::new(levels()));
    harness
        .click(Role::Button, "Approval: Ask first")
        .run_steps(3);
    assert_eq!(
        description(&harness, "Automatic"),
        "Turned off by your team"
    );
    harness
        .click(Role::MenuItemCheckBox, "Automatic")
        .run_steps(3);
    assert_eq!(harness.state().changes, Vec::<String>::new());
    assert!(harness.shows(Role::Button, "Approval: Ask first"));
}

/// RC-CHAT-APPROVAL-PICKER-1.2
#[test]
fn a_host_names_the_choice() {
    let mut host = Host::new(levels());
    host.label = Some("Permissions");
    let mut harness = harness(host);
    harness
        .click(Role::Button, "Permissions: Ask first")
        .run_steps(3);
    harness.get_by_label("Permissions");
}

/// RC-CHAT-APPROVAL-PICKER-1.1, RC-CHAT-APPROVAL-PICKER-3.1
#[test]
fn falls_back_to_the_first_available_level() {
    let empty = harness(Host::new(Vec::new()));
    assert!(empty.query_by_role(Role::Button).is_none());
    let mut host = Host::new(levels());
    host.levels.reverse();
    host.level = Some("gone".to_owned());
    assert!(harness(host).shows(Role::Button, "Approval: Allow edits"));
    let mut host = Host::new(levels());
    host.level = Some("all".to_owned());
    assert!(harness(host).shows(Role::Button, "Approval: Automatic"));
}

/// RC-CHAT-APPROVAL-PICKER-1.3
#[test]
fn disabling_it_closes_the_menu() {
    let mut harness = harness(Host::new(levels()));
    harness
        .click(Role::Button, "Approval: Ask first")
        .run_steps(3);
    assert!(harness.shows(Role::MenuItemCheckBox, "Allow edits"));
    harness.state_mut().enabled = false;
    harness.run_steps(3);
    assert!(!harness.shows(Role::MenuItemCheckBox, "Allow edits"));
    assert!(harness.is_disabled(Role::Button, "Approval: Ask first"));
}

/// RC-CHAT-APPROVAL-PICKER-1.4
#[test]
fn a_compact_row_keeps_the_label_and_drops_the_chevron() {
    let width = |composer: f32, enabled: bool| {
        let levels = levels();
        let mut harness = window(egui::vec2(700.0, 400.0), move |ui| {
            rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
            let _ = MessageComposer::new("composer")
                .width(composer)
                .enabled(enabled)
                .start_controls(|ui, controls| {
                    controls.emoji(ui);
                    let picker = ChatApprovalPicker::new("picker", &levels, None);
                    controls.approval_picker(ui, picker);
                })
                .show(ui);
        });
        harness.run_steps(6);
        assert_eq!(
            harness.is_disabled(Role::Button, "Approval: Ask first"),
            !enabled
        );
        harness.rect_of(Role::Button, "Approval: Ask first").width()
    };
    let (wide, narrow) = (width(600.0, true), width(170.0, true));
    assert!(narrow < wide, "the chevron goes: {narrow} against {wide}");
    assert!(narrow > 60.0, "the label stays: {narrow}");
    width(600.0, false);
}

/// RC-CHAT-APPROVAL-PICKER-1.4: in a row too narrow for the level's label and the controls at its
/// end, the level shows as its glyph, still under its full name, and overlaps none of them.
#[test]
fn a_label_without_room_gives_way_to_its_glyph() {
    for (width, labelled) in [(560.0, true), (200.0, false)] {
        let mut harness = window(egui::vec2(600.0, 400.0), move |ui| {
            rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
            ui.add_space(200.0);
            let levels = [
                ChatApprovalLevel::new("ask", "Ask before every single change")
                    .glyph(Glyph::HandRaised),
            ];
            let _ = MessageComposer::new("narrow")
                .width(width)
                .accepts_files(true)
                .start_controls(|ui, controls| {
                    let _ = controls
                        .approval_picker(ui, ChatApprovalPicker::new("picker", &levels, None));
                })
                .end_controls(|ui, controls| {
                    controls.attach(ui);
                })
                .show(ui);
        });
        harness.run_steps(6);
        let picker = harness.rect_of(Role::Button, "Approval: Ask before every single change");
        let end = harness.rect_of(Role::Button, "Attach files");
        assert!(picker.right() <= end.left(), "{width}: {picker} {end}");
        let drawn = crate::drawing::painted_texts(&harness);
        let shown = drawn.iter().any(|run| run.text.starts_with("Ask before"));
        assert_eq!(shown, labelled, "{width}");
    }
}
