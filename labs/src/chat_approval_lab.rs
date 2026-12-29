//! The chat approval picker lab: a scripted assistant whose approval requests follow the level
//! chosen in the composer, and the picker alone with another host's levels.

use egui::Ui;
use rusty_components::{
    ChatApprovalLevel, ChatApprovalPicker, ChatMessageData, ChatPart, ChatParticipant, ChatPreset,
    ComposerToggle, Glyph, MessageComposer, Switch,
};

use crate::chat_controller_lab::{LAB_START, script};
use crate::chat_lab::agent::ScriptedAgent;
use crate::section::{caption, section};

/// The approval lab's state.
#[derive(Debug)]
pub struct ApprovalLab {
    agent: ScriptedAgent,
    locked: bool,
    permission: String,
    notes: bool,
}

/// The first host's levels.
fn levels() -> Vec<ChatApprovalLevel> {
    vec![
        ChatApprovalLevel::new("ask", "Ask first")
            .glyph(Glyph::HandRaised)
            .description("You approve every change"),
        ChatApprovalLevel::new("auto", "Automatic")
            .glyph(Glyph::Forward)
            .description("Changes files on its own")
            .auto_approves(true),
    ]
}

/// Another host's levels, one of them unavailable.
fn permissions() -> Vec<ChatApprovalLevel> {
    vec![
        ChatApprovalLevel::new("read", "Read only")
            .glyph(Glyph::Eye)
            .description("Answers questions, changes nothing"),
        ChatApprovalLevel::new("suggest", "Suggest edits")
            .glyph(Glyph::PencilSquare)
            .description("Proposes changes for you to accept"),
        ChatApprovalLevel::new("edit", "Edit")
            .glyph(Glyph::Check)
            .description("Changes pages, asks before deleting"),
        ChatApprovalLevel::new("full", "Full access")
            .glyph(Glyph::Forward)
            .description("Never asks")
            .disabled(true, Some("Turned off by your team")),
    ]
}

impl ApprovalLab {
    fn new() -> Self {
        let welcome = ChatMessageData::new(
            "welcome",
            Some("assistant"),
            "2026-03-02T10:00:00Z",
            vec![ChatPart::text(
                "Hello! Ask me to delete the old route, then choose Automatic and ask again.",
            )],
        );
        let mut agent = ScriptedAgent::new("me", "assistant", LAB_START, vec![welcome], script);
        agent.controller.set_approval_levels(levels());
        Self {
            agent,
            locked: false,
            permission: "suggest".to_owned(),
            notes: false,
        }
    }
}

/// The chat approval picker lab.
pub fn chat_approval_picker(ui: &mut Ui, lab: &mut Option<ApprovalLab>) {
    let lab = lab.get_or_insert_with(ApprovalLab::new);
    lab.agent.tick(ui);
    section(
        ui,
        "In a chat over a controller",
        "The controller keeps the host's levels and places the menu in the composer. At Ask first, “delete the old route” waits for your approval; at Automatic the controller approves it at once. A request already waiting still waits for you.",
        |ui| {
            let people = [
                ChatParticipant::new("me", "Sam Rivera"),
                ChatParticipant::assistant("assistant", "Trip planner"),
            ];
            let now = lab.agent.now();
            let controller = &mut lab.agent.controller;
            let response = controller
                .chat("lab-chat-approval", &people)
                .approval(controller.approval().enabled(!lab.locked))
                .conversation("route")
                .preset(ChatPreset::Assistant)
                .now(now)
                .height(420.0)
                .placeholder("Ask the planner")
                .label("Conversation about approvals")
                .show(ui);
            controller.apply(&response);
            ui.add(Switch::new(&mut lab.locked, "Lock the level"));
            let level = controller.approval_level().unwrap_or("none");
            caption(ui, &format!("Level in force: {level}"));
        },
    );
    section(
        ui,
        "Custom levels and label",
        "Any number of levels, each with its own name, description and glyph, under the host's name for the choice. An unavailable level says why. In a narrow composer the level keeps its name while the other controls shorten.",
        |ui| {
            let permissions = permissions();
            let ApprovalLab {
                permission, notes, ..
            } = lab;
            for (salt, width) in [("lab-approval-wide", 560.0), ("lab-approval-narrow", 230.0)] {
                let mut chosen = None;
                let _ = MessageComposer::new(salt)
                    .placeholder("Ask about the handbook")
                    .width(width)
                    .start_controls(|ui, controls| {
                        let picker =
                            ChatApprovalPicker::new(salt, &permissions, Some(permission.as_str()))
                                .label("Permissions");
                        chosen = controls
                            .approval_picker(ui, picker)
                            .changed
                            .or(chosen.take());
                        let toggle = ComposerToggle::new("Search notes", notes);
                        controls.toggle(ui, toggle.glyph(Glyph::MagnifyingGlass));
                    })
                    .show(ui);
                if let Some(level) = chosen {
                    *permission = level;
                }
            }
        },
    );
}
