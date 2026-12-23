//! Behaviour of the chat model picker, driven by role and label as a user would.

use egui::accesskit::Role;
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{
    Chat, ChatEffortDisplay, ChatEffortOption, ChatEffortSliderFill, ChatModelChip, ChatModelGroup,
    ChatModelMenuStyle, ChatModelOption, ChatModelPicker, ChatModelPickerPart, ChatParticipant,
    ChatPreset, Glyph, Tone,
};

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
            .chip(ChatModelChip::new("New").tone(Tone::Info))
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

/// How the grouped picker is set up.
#[derive(Default)]
struct Grouped {
    style: Option<ChatModelMenuStyle>,
    slider: bool,
    order: Vec<ChatModelPickerPart>,
    model: Option<&'static str>,
    models: Vec<String>,
    efforts: Vec<String>,
}

fn grouped_models() -> Vec<ChatModelOption> {
    vec![
        ChatModelOption::new("swift", "Swift").shortcut("Ctrl+1"),
        ChatModelOption::new("balanced", "Balanced")
            .shortcut("Ctrl+2")
            .default_effort("medium"),
        ChatModelOption::new("classic", "Classic")
            .group(ChatModelGroup::More)
            .efforts(Vec::<String>::new()),
        ChatModelOption::new("single", "Single")
            .group(ChatModelGroup::More)
            .efforts(["low"]),
    ]
}

fn ladder() -> Vec<ChatEffortOption> {
    vec![
        ChatEffortOption::new("low", "Low"),
        ChatEffortOption::new("medium", "Medium").chip(ChatModelChip::new("Recommended")),
        ChatEffortOption::new("high", "High").chip(
            ChatModelChip::new("2× usage")
                .tone(Tone::Warning)
                .glyph(Glyph::WarningTriangle),
        ),
    ]
}

fn grouped(setup: Grouped) -> Harness<'static, Grouped> {
    let models = grouped_models();
    let efforts = ladder();
    Harness::builder()
        .with_size(egui::vec2(700.0, 700.0))
        .build_ui_state(
            move |ui, host: &mut Grouped| {
                rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
                ui.add_space(450.0);
                let mut picker = ChatModelPicker::new("grouped", &models)
                    .efforts(&efforts)
                    .default_model(host.model.unwrap_or("balanced"))
                    .order(&host.order)
                    .models_info("Pick per message.")
                    .effort_info("More effort takes longer.")
                    .more_models_info("Older models.");
                if let Some(style) = host.style {
                    picker = picker.menu_style(style);
                }
                if host.slider {
                    picker = picker.effort_display(ChatEffortDisplay::Slider);
                }
                let out = picker.show(ui);
                host.models.extend(out.model_changed);
                host.efforts.extend(out.effort_changed);
            },
            setup,
        )
}

fn top(harness: &Harness<'_, Grouped>, role: Role, label: &str) -> f32 {
    let node = harness.get_by_role_and_label(role, label);
    node.accesskit_node().bounding_box().expect("drawn").y0 as f32
}

/// RC-CHAT-MODEL-PICKER-5.1, RC-CHAT-MODEL-PICKER-3.2, RC-MENU-2.5: the submenus style lists the
/// common models, then Effort and More models rows that open their submenus.
#[test]
fn submenus_style_opens_the_efforts_and_more_models() {
    let mut harness = grouped(Grouped {
        style: Some(ChatModelMenuStyle::Submenus),
        ..Grouped::default()
    });
    harness.run_steps(2);
    harness
        .get_by_role_and_label(
            egui::accesskit::Role::Button,
            "Model: Balanced, Medium effort",
        )
        .click();
    harness.run_steps(3);
    // No "Model" heading in this style; the models' info text leads them.
    assert!(
        harness
            .query_by_role_and_label(Role::Heading, "Model")
            .is_none()
    );
    harness.get_by_label("Pick per message.");
    let balanced = harness.get_by_role_and_label(Role::MenuItemCheckBox, "Balanced");
    assert_eq!(
        balanced.accesskit_node().toggled(),
        Some(egui::accesskit::Toggled::True)
    );
    let swift = top(&harness, Role::MenuItemCheckBox, "Swift");
    let effort = top(&harness, Role::MenuItem, "Effort");
    let more = top(&harness, Role::MenuItem, "More models");
    assert!(swift < effort && effort < more);
    harness
        .get_by_role_and_label(Role::MenuItem, "Effort")
        .click();
    harness.run_steps(4);
    harness.get_by_label("More effort takes longer.");
    harness.get_by_role_and_label(Role::MenuItemCheckBox, "Medium");
    harness
        .get_by_role_and_label(Role::MenuItemCheckBox, "High")
        .click();
    harness.run_steps(3);
    assert_eq!(harness.state().efforts, ["high"]);
    assert!(
        harness
            .query_by_role_and_label(Role::MenuItem, "Effort")
            .is_none()
    );
    harness
        .get_by_role_and_label(
            egui::accesskit::Role::Button,
            "Model: Balanced, High effort",
        )
        .click();
    harness.run_steps(3);
    harness
        .get_by_role_and_label(Role::MenuItem, "More models")
        .click();
    harness.run_steps(4);
    harness.get_by_label("Older models.");
    harness
        .get_by_role_and_label(Role::MenuItemCheckBox, "Classic")
        .click();
    harness.run_steps(3);
    assert_eq!(harness.state().models, ["classic"]);
    harness.get_by_role_and_label(egui::accesskit::Role::Button, "Model: Classic");
}

/// RC-CHAT-MODEL-PICKER-5.1: the sections style heads its sections and keeps More models a row.
#[test]
fn sections_style_keeps_more_models_a_row() {
    let mut harness = grouped(Grouped::default());
    harness.run_steps(2);
    harness
        .get_by_role_and_label(
            egui::accesskit::Role::Button,
            "Model: Balanced, Medium effort",
        )
        .click();
    harness.run_steps(3);
    harness.get_by_role_and_label(Role::Heading, "Model");
    harness.get_by_role_and_label(Role::Heading, "Effort");
    harness.get_by_role_and_label(Role::MenuItemCheckBox, "Low");
    let high = top(&harness, Role::MenuItemCheckBox, "High");
    let more = top(&harness, Role::MenuItem, "More models");
    assert!(high < more);
    assert!(
        harness
            .query_by_role_and_label(Role::MenuItemCheckBox, "Classic")
            .is_none()
    );
}

/// RC-CHAT-MODEL-PICKER-5.2: the parts follow the caller's order, then those it leaves out.
#[test]
fn parts_follow_the_order() {
    let mut harness = grouped(Grouped {
        style: Some(ChatModelMenuStyle::Submenus),
        order: vec![ChatModelPickerPart::More, ChatModelPickerPart::Effort],
        ..Grouped::default()
    });
    harness.run_steps(2);
    harness
        .get_by_role_and_label(
            egui::accesskit::Role::Button,
            "Model: Balanced, Medium effort",
        )
        .click();
    harness.run_steps(3);
    let more = top(&harness, Role::MenuItem, "More models");
    let effort = top(&harness, Role::MenuItem, "Effort");
    let swift = top(&harness, Role::MenuItemCheckBox, "Swift");
    assert!(more < effort && effort < swift);
}

/// RC-CHAT-MODEL-PICKER-5.3, RC-CHAT-MODEL-PICKER-5.4: the slider steps through the efforts and
/// keeps the menu open; above the menu when the effort comes first.
#[test]
fn effort_slider_keeps_the_menu_open() {
    let mut harness = grouped(Grouped {
        style: Some(ChatModelMenuStyle::Submenus),
        slider: true,
        ..Grouped::default()
    });
    harness.run_steps(2);
    harness
        .get_by_role_and_label(
            egui::accesskit::Role::Button,
            "Model: Balanced, Medium effort",
        )
        .click();
    harness.run_steps(3);
    assert!(
        harness
            .query_by_role_and_label(Role::MenuItem, "Effort")
            .is_none()
    );
    harness.get_by_label("More effort takes longer.");
    let slider = harness.get_by_role_and_label(Role::Slider, "Effort");
    assert_eq!(slider.accesskit_node().value().as_deref(), Some("Medium"));
    assert!(
        top(&harness, Role::MenuItemCheckBox, "Balanced") < top(&harness, Role::Slider, "Effort")
    );
    slider.focus();
    harness.run_steps(2);
    harness.key_press(egui::Key::ArrowRight);
    harness.run_steps(3);
    assert_eq!(harness.state().efforts, ["high"]);
    let slider = harness.get_by_role_and_label(Role::Slider, "Effort");
    assert_eq!(slider.accesskit_node().value().as_deref(), Some("High"));
    // Still open.
    harness.get_by_role_and_label(Role::MenuItemCheckBox, "Swift");
    harness.get_by_role_and_label(
        egui::accesskit::Role::Button,
        "Model: Balanced, High effort",
    );
}

/// RC-CHAT-MODEL-PICKER-5.3: the effort first puts the slider above the menu; one effort only
/// shows it disabled.
#[test]
fn effort_slider_first_and_single() {
    let mut harness = grouped(Grouped {
        style: Some(ChatModelMenuStyle::Submenus),
        slider: true,
        order: vec![ChatModelPickerPart::Effort],
        model: Some("single"),
        ..Grouped::default()
    });
    harness.run_steps(2);
    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Model: Single, Low effort")
        .click();
    harness.run_steps(3);
    let slider = harness.get_by_role_and_label(Role::Slider, "Effort");
    assert!(slider.accesskit_node().is_disabled());
    assert!(top(&harness, Role::Slider, "Effort") < top(&harness, Role::MenuItemCheckBox, "Swift"));
}

/// RC-CHAT-MODEL-PICKER-5.1: a picker an assistant chat places takes the submenus style unless
/// the host sets one.
#[test]
fn assistant_chat_defaults_to_submenus() {
    for (preset, submenus) in [(ChatPreset::Assistant, true), (ChatPreset::None, false)] {
        let models = grouped_models();
        let efforts = ladder();
        let mut harness = Harness::builder()
            .with_size(egui::vec2(720.0, 640.0))
            .build_ui(move |ui| {
                rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
                let participants = vec![
                    ChatParticipant::new("me", "Sam Rivera"),
                    ChatParticipant::assistant("bot", "Planner"),
                ];
                let _ = Chat::new("chat", &[], &participants, "me")
                    .preset(preset)
                    .composer(true)
                    .composer_end_controls(|ui, controls| {
                        let _ = controls.model_picker(
                            ui,
                            ChatModelPicker::new("chat-picker", &models).efforts(&efforts),
                        );
                    })
                    .show(ui);
            });
        harness.run_steps(2);
        harness
            .get_by_role_and_label(egui::accesskit::Role::Button, "Model: Swift, Low effort")
            .click();
        harness.run_steps(3);
        assert_eq!(
            harness
                .query_by_role_and_label(Role::MenuItem, "Effort")
                .is_some(),
            submenus
        );
        assert_eq!(
            harness
                .query_by_role_and_label(Role::Heading, "Effort")
                .is_some(),
            !submenus
        );
    }
}

/// A picker over six stepped efforts whose top two have their own slider fills.
fn stepped(animated: bool) -> Harness<'static, Vec<String>> {
    stepped_with(
        animated,
        "ultra",
        vec![
            ChatEffortOption::new("light", "Light"),
            ChatEffortOption::new("medium", "Medium"),
            ChatEffortOption::new("high", "High"),
            ChatEffortOption::new("extra-high", "Extra High"),
            ChatEffortOption::new("max", "Max").slider_fill(ChatEffortSliderFill::Gradient),
            ChatEffortOption::new("ultra", "Ultra").slider_fill(ChatEffortSliderFill::Sparkles),
        ],
    )
}

/// One model taking the given efforts on a slider, starting on `start`.
fn stepped_with(
    animated: bool,
    start: &str,
    efforts: Vec<ChatEffortOption>,
) -> Harness<'static, Vec<String>> {
    let models = vec![ChatModelOption::new("one", "One").default_effort(start)];
    // Frames a 60th of a second apart, so a glide over the theme's duration takes several.
    Harness::builder()
        .with_size(egui::vec2(500.0, 500.0))
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(40)
        .build_ui_state(
            move |ui, chosen: &mut Vec<String>| {
                rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
                // The harness asks for reduced motion, which the theme keeps.
                ui.ctx().all_styles_mut(|style| style.animation_time = 0.1);
                ui.add_space(300.0);
                let out = ChatModelPicker::new("stepped", &models)
                    .efforts(&efforts)
                    .menu_style(ChatModelMenuStyle::Submenus)
                    .effort_display(ChatEffortDisplay::Slider)
                    .animated(animated)
                    .show(ui);
                chosen.extend(out.effort_changed);
            },
            Vec::new(),
        )
}

/// RC-CHAT-MODEL-PICKER-5.5: Ultra's sparkles keep floating (the slider keeps asking for frames)
/// until animation is off; Max's gradient and the plain fill rest.
#[test]
fn sparkle_fill_floats_unless_still() {
    for animated in [true, false] {
        let mut harness = stepped(animated);
        harness.run_steps(2);
        harness
            .get_by_role_and_label(egui::accesskit::Role::Button, "Model: One, Ultra effort")
            .click();
        harness.run_steps(3);
        let slider = harness.get_by_role_and_label(Role::Slider, "Effort");
        assert_eq!(slider.accesskit_node().value().as_deref(), Some("Ultra"));
        assert_eq!(harness.try_run().is_err(), animated, "animated: {animated}");
        harness
            .get_by_role_and_label(Role::Slider, "Effort")
            .focus();
        harness.run_steps(2);
        harness.key_press(egui::Key::ArrowLeft);
        harness.run_steps(2);
        assert_eq!(harness.state().as_slice(), ["max"]);
        assert!(harness.try_run().is_ok(), "a gradient rests");
    }
}

/// How many step dots (the slider's 2px circles) the last frame painted.
fn step_dots(harness: &Harness<'_, Vec<String>>) -> usize {
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "an egui enum: only the named variants act here, and egui adds more"
    )]
    fn count(shape: &egui::Shape) -> usize {
        match shape {
            egui::Shape::Vec(shapes) => shapes.iter().map(count).sum(),
            egui::Shape::Circle(circle) if (circle.radius - 2.0).abs() < f32::EPSILON => 1,
            _ => 0,
        }
    }
    harness
        .output()
        .shapes
        .iter()
        .map(|clipped| count(&clipped.shape))
        .sum()
}

/// RC-CHAT-MODEL-PICKER-5.5: the host's steps, as many as it lists with its names in its order,
/// take a fill at any step; a sparkles fill draws no step dots.
#[test]
fn any_steps_take_any_fill_and_sparkles_hide_dots() {
    let mut harness = stepped_with(
        false,
        "quick",
        vec![
            ChatEffortOption::new("quick", "Quick").slider_fill(ChatEffortSliderFill::Sparkles),
            ChatEffortOption::new("steady", "Steady"),
            ChatEffortOption::new("careful", "Careful").slider_fill(ChatEffortSliderFill::Gradient),
        ],
    );
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::Button, "Model: One, Quick effort")
        .click();
    harness.run_steps(3);
    let slider = harness.get_by_role_and_label(Role::Slider, "Effort");
    assert_eq!(slider.accesskit_node().value().as_deref(), Some("Quick"));
    assert_eq!(slider.accesskit_node().max_numeric_value(), Some(2.0));
    assert_eq!(step_dots(&harness), 0, "sparkles hide the dots");
    harness
        .get_by_role_and_label(Role::Slider, "Effort")
        .focus();
    harness.run_steps(2);
    harness.key_press(egui::Key::ArrowRight);
    harness.run_steps(2);
    assert_eq!(harness.state().as_slice(), ["steady"]);
    assert_eq!(step_dots(&harness), 3);
    harness.key_press(egui::Key::End);
    harness.run_steps(2);
    assert_eq!(harness.state().as_slice(), ["steady", "careful"]);
    assert_eq!(step_dots(&harness), 3, "a gradient keeps the dots");
}

/// The x of the slider thumb's centre in the last frame (its 12px-radius circle).
fn thumb_x(harness: &Harness<'_, Vec<String>>) -> f32 {
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "an egui enum: only the named variants act here, and egui adds more"
    )]
    fn find(shape: &egui::Shape) -> Option<f32> {
        match shape {
            egui::Shape::Vec(shapes) => shapes.iter().find_map(find),
            egui::Shape::Circle(circle) if (circle.radius - 12.0).abs() < f32::EPSILON => {
                Some(circle.center.x)
            }
            _ => None,
        }
    }
    harness
        .output()
        .shapes
        .iter()
        .find_map(|clipped| find(&clipped.shape))
        .expect("the slider draws its thumb")
}

/// RC-CHAT-MODEL-PICKER-5.6: a new step glides the thumb (and the fill with it) over the theme's
/// duration while animated; with animation off it moves at once.
#[test]
fn thumb_glides_to_a_new_step_unless_still() {
    for animated in [true, false] {
        let mut harness = stepped_with(
            animated,
            "two",
            vec![
                ChatEffortOption::new("one", "One"),
                ChatEffortOption::new("two", "Two"),
            ],
        );
        harness.run_steps(2);
        harness
            .get_by_role_and_label(Role::Button, "Model: One, Two effort")
            .click();
        harness.run_steps(3);
        let end = thumb_x(&harness);
        harness
            .get_by_role_and_label(Role::Slider, "Effort")
            .focus();
        harness.run_steps(2);
        harness.key_press(egui::Key::Home);
        harness.step();
        let moving = thumb_x(&harness);
        assert_eq!(harness.state().as_slice(), ["one"]);
        harness.run_steps(20);
        let start = thumb_x(&harness);
        assert!(start < end, "the thumb ends on the first step");
        if animated {
            assert!(
                start < moving && moving < end,
                "mid-glide: {start} < {moving} < {end}"
            );
        } else {
            assert!((moving - start).abs() < f32::EPSILON, "moves at once");
        }
    }
}

// RC-FOCUS-2.1: assistive technology steps and sets the effort.
#[test]
fn assistive_technology_moves_the_effort() {
    use egui::accesskit::Action;

    let mut harness = stepped(false);
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::Button, "Model: One, Ultra effort")
        .click();
    harness.run_steps(3);
    for (action, value) in [(Action::Decrement, None), (Action::SetValue, Some(1.0))] {
        super::assistive::ask(&mut harness, Role::Slider, "Effort", action, value);
    }
    assert_eq!(harness.state().as_slice(), ["max", "medium"]);
}

// RC-CHAT-MODEL-PICKER-4.3: a kept choice is found under its key from any place; without a key
// each picker keeps its own.
#[test]
fn a_persist_key_is_shared_between_pickers() {
    for (key, second) in [
        (Some("trip"), "Model: Swift"),
        (None, "Model: Balanced, Medium effort"),
    ] {
        let models = models();
        let efforts = efforts();
        let mut harness = Harness::builder()
            .with_size(egui::vec2(600.0, 600.0))
            .build_ui_state(
                move |ui, place: &mut &'static str| {
                    rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
                    ui.add_space(400.0);
                    let mut picker = ChatModelPicker::new(*place, &models)
                        .efforts(&efforts)
                        .default_model("balanced");
                    if let Some(key) = key {
                        picker = picker.persist_key(key);
                    }
                    let _ = ui.push_id(*place, |ui| picker.show(ui));
                },
                "one",
            );
        harness.run_steps(2);
        harness
            .get_by_role_and_label(Role::Button, "Model: Balanced, Medium effort")
            .click();
        harness.run_steps(3);
        harness
            .get_by_role_and_label(Role::MenuItemCheckBox, "Swift")
            .click();
        harness.run_steps(3);
        *harness.state_mut() = "two";
        harness.run_steps(3);
        harness.get_by_role_and_label(Role::Button, second);
    }
}

/// RC-CHAT-MODEL-PICKER-1.1: without models the picker draws nothing.
#[test]
fn no_models_draw_nothing() {
    let mut harness = Harness::new_ui(|ui| {
        let out = ChatModelPicker::new("picker", &[])
            .efforts(&efforts())
            .show(ui);
        assert_eq!(out.model, None);
    });
    harness.run_steps(2);
    assert_eq!(harness.query_all_by_role(Role::Button).count(), 0);
    assert!(harness.query_by_label_contains("Model").is_none());
}

/// RC-CHAT-MODEL-PICKER-3.1: choosing closes the menu and gives focus back to the trigger;
/// Escape and a press outside close it too.
#[test]
fn choosing_or_leaving_closes_the_menu() {
    let mut harness = harness(Host {
        enabled: true,
        ..Host::default()
    });
    harness.run_steps(2);
    let menu_open =
        |harness: &Harness<'_, Host>| harness.query_all_by_role(Role::MenuItemCheckBox).count() > 0;
    open(&mut harness, "Model: Balanced, Medium effort");
    pick(&mut harness, "Deep");
    assert_eq!(harness.state().models, ["deep"]);
    assert!(!menu_open(&harness));
    assert!(
        harness
            .get_by_role_and_label(Role::Button, "Model: Deep, Medium effort")
            .is_focused()
    );
    open(&mut harness, "Model: Deep, Medium effort");
    pick(&mut harness, "High");
    assert_eq!(harness.state().efforts, ["high"]);
    assert!(!menu_open(&harness));

    open(&mut harness, "Model: Deep, High effort");
    assert!(menu_open(&harness));
    harness.key_press(egui::Key::Escape);
    harness.run_steps(3);
    assert!(!menu_open(&harness));
    open(&mut harness, "Model: Deep, High effort");
    let outside = egui::pos2(580.0, 20.0);
    harness.hover_at(outside);
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos: outside,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    }
    harness.run_steps(3);
    assert!(!menu_open(&harness));
    assert_eq!(harness.state().models, ["deep"], "leaving reports nothing");
}

/// RC-CHAT-MODEL-PICKER-3.3: a model takes the efforts it names in the picker's order, all of
/// them when it names none; each row shows its description.
#[test]
fn models_take_the_efforts_they_name() {
    let mut harness = harness(Host {
        enabled: true,
        ..Host::default()
    });
    harness.run_steps(2);
    let efforts_shown = |harness: &Harness<'_, Host>| -> Vec<String> {
        harness
            .query_all_by_role(Role::MenuItemCheckBox)
            .filter_map(|item| item.accesskit_node().label())
            .filter(|label| ["Low", "Medium", "High"].contains(&label.as_str()))
            .collect()
    };
    open(&mut harness, "Model: Balanced, Medium effort");
    assert_eq!(efforts_shown(&harness), ["Low", "Medium", "High"]);
    let low = harness.get_by_role_and_label(Role::MenuItemCheckBox, "Low");
    assert_eq!(low.accesskit_node().data().description(), Some("Fastest"));
    pick(&mut harness, "Deep");
    open(&mut harness, "Model: Deep, Medium effort");
    assert_eq!(efforts_shown(&harness), ["Medium", "High"]);
    pick(&mut harness, "Swift");
    open(&mut harness, "Model: Swift");
    assert_eq!(efforts_shown(&harness), Vec::<String>::new());

    // A picker without efforts gives no model one.
    let mut bare = Harness::builder()
        .with_size(egui::vec2(600.0, 600.0))
        .build_ui(|ui| {
            ui.add_space(400.0);
            let _ = ChatModelPicker::new("bare", &models())
                .default_model("deep")
                .show(ui);
        });
    bare.run_steps(2);
    bare.get_by_role_and_label(Role::Button, "Model: Deep")
        .click();
    bare.run_steps(3);
    assert!(bare.query_by_label("Effort").is_none());
    assert!(
        bare.query_by_role_and_label(Role::MenuItemCheckBox, "High")
            .is_none()
    );
}
