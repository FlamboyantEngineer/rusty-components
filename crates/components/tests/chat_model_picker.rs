//! Behaviour of the chat model picker, driven by role and label as a user would.

use egui::accesskit::Role;
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{ChatEffortOption, ChatModelOption, ChatModelPicker, Glyph};

#[derive(Default)]
struct Host {
    controlled: Option<String>,
    enabled: bool,
    compact: bool,
    models: Vec<String>,
    efforts: Vec<String>,
    shown: (Option<String>, Option<String>),
}

fn models() -> Vec<ChatModelOption> {
    vec![
        ChatModelOption::new("swift", "Swift")
            .description("Quick answers")
            .efforts(Vec::<String>::new()),
        ChatModelOption::new("balanced", "Balanced")
            .description("Everyday work")
            .glyph(Glyph::Sparkles)
            .default_effort("medium"),
        ChatModelOption::new("deep", "Deep")
            .description("Long problems")
            .badge("New")
            .efforts(["medium", "high"])
            .default_effort("high"),
        ChatModelOption::new("legacy", "Legacy").disabled(Some("Retired last month")),
    ]
}

fn efforts() -> Vec<ChatEffortOption> {
    vec![
        ChatEffortOption::new("low", "Low").description("Fastest"),
        ChatEffortOption::new("medium", "Medium"),
        ChatEffortOption::new("high", "High").description("Most thorough"),
    ]
}

fn harness(host: Host) -> Harness<'static, Host> {
    let models = models();
    let efforts = efforts();
    Harness::builder()
        .with_size(egui::vec2(600.0, 600.0))
        .build_ui_state(
            move |ui, host: &mut Host| {
                rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
                ui.add_space(400.0);
                let out = ChatModelPicker::new("picker", &models)
                    .efforts(&efforts)
                    .default_model("balanced")
                    .model(host.controlled.as_deref())
                    .enabled(host.enabled)
                    .compact(host.compact)
                    .show(ui);
                host.models.extend(out.model_changed);
                host.efforts.extend(out.effort_changed);
                host.shown = (out.model, out.effort);
            },
            host,
        )
}

fn open(harness: &mut Harness<'_, Host>, name: &str) {
    harness.get_by_role_and_label(Role::Button, name).click();
    harness.run_steps(3);
}

fn pick(harness: &mut Harness<'_, Host>, label: &str) {
    harness
        .get_by_role_and_label(Role::MenuItemCheckBox, label)
        .click();
    harness.run_steps(3);
}

/// RC-CHAT-MODEL-PICKER-1.2, RC-CHAT-MODEL-PICKER-2.1, RC-CHAT-MODEL-PICKER-4.1, RC-CHAT-MODEL-PICKER-4.2
#[test]
fn chooses_models_and_moves_the_effort() {
    let mut harness = harness(Host {
        enabled: true,
        ..Host::default()
    });
    harness.run_steps(2);
    open(&mut harness, "Model: Balanced, Medium effort");
    harness.get_by_label("Model");
    harness.get_by_label("Effort");
    for label in [
        "Swift", "Balanced", "Deep", "Legacy", "Low", "Medium", "High",
    ] {
        harness.get_by_role_and_label(Role::MenuItemCheckBox, label);
    }
    pick(&mut harness, "High");
    assert_eq!(harness.state().efforts, ["high"]);
    // Deep takes High: the effort stays without a report.
    open(&mut harness, "Model: Balanced, High effort");
    pick(&mut harness, "Deep");
    assert_eq!(harness.state().models, ["deep"]);
    assert_eq!(harness.state().efforts, ["high"]);
    harness.get_by_role_and_label(Role::Button, "Model: Deep, High effort");
    // Swift takes none: no effort shows, and the held one waits for the next model.
    open(&mut harness, "Model: Deep, High effort");
    pick(&mut harness, "Swift");
    harness.get_by_role_and_label(Role::Button, "Model: Swift");
    assert_eq!(harness.state().shown, (Some("swift".to_owned()), None));
    assert!(harness.query_by_label("Effort").is_none());
}

/// RC-CHAT-MODEL-PICKER-3.2: an unavailable model shows why and cannot be chosen.
#[test]
fn unavailable_models_refuse() {
    let mut harness = harness(Host {
        enabled: true,
        ..Host::default()
    });
    harness.run_steps(2);
    open(&mut harness, "Model: Balanced, Medium effort");
    let legacy = harness.get_by_role_and_label(Role::MenuItemCheckBox, "Legacy");
    assert!(legacy.accesskit_node().is_disabled());
    assert_eq!(
        legacy.accesskit_node().data().description(),
        Some("Retired last month")
    );
    legacy.click();
    harness.run_steps(3);
    assert_eq!(harness.state().models.len(), 0);
    harness.get_by_role_and_label(Role::MenuItemCheckBox, "Deep");
}

/// RC-CHAT-MODEL-PICKER-4.2: a controlled model is requested, and the effort moves once the
/// host commits it.
#[test]
fn controlled_model_waits_for_the_host() {
    let mut harness = harness(Host {
        enabled: true,
        controlled: Some("balanced".to_owned()),
        ..Host::default()
    });
    harness.run_steps(2);
    open(&mut harness, "Model: Balanced, Medium effort");
    pick(&mut harness, "Low");
    open(&mut harness, "Model: Balanced, Low effort");
    pick(&mut harness, "Deep");
    assert_eq!(harness.state().models, ["deep"]);
    assert_eq!(harness.state().efforts, ["low"]);
    harness.get_by_role_and_label(Role::Button, "Model: Balanced, Low effort");
    // Deep does not take Low: once the host commits Deep, the effort moves to its default.
    harness.state_mut().controlled = Some("deep".to_owned());
    harness.run_steps(3);
    assert_eq!(harness.state().efforts, ["low", "high"]);
    harness.get_by_role_and_label(Role::Button, "Model: Deep, High effort");
}

/// RC-CHAT-MODEL-PICKER-1.3, RC-CHAT-MODEL-PICKER-1.4
#[test]
fn disabled_and_compact() {
    let mut harness = harness(Host {
        enabled: false,
        compact: true,
        ..Host::default()
    });
    harness.run_steps(2);
    let trigger = harness.get_by_role_and_label(Role::Button, "Model: Balanced, Medium effort");
    assert!(trigger.accesskit_node().is_disabled());
    trigger.click();
    harness.run_steps(3);
    assert!(harness.query_by_label("Effort").is_none());
}
