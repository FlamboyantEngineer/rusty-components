//! Behaviour of the color field, driven through its accessibility tree by role and label, with
//! keys and clicks as a user would.

use egui::{Key, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{ColorField, ColorFormat, ValidationStatus, Validity};

#[derive(Default)]
struct State {
    value: Option<String>,
    changes: usize,
    commits: usize,
    open: bool,
    format: Option<ColorFormat>,
    status: ValidationStatus,
    message: Option<String>,
    validity: Vec<Validity>,
}

fn field(
    value: Option<&str>,
    build: impl Fn(ColorField<'_>) -> ColorField<'_> + 'static,
) -> Harness<'static, State> {
    Harness::new_ui_state(
        move |ui, state: &mut State| {
            let response = build(ColorField::new("Accent", &mut state.value)).show(ui);
            state.changes += usize::from(response.changed);
            state.commits += usize::from(response.committed);
            state.open = response.open;
            if response.format_changed.is_some() {
                state.format = response.format_changed;
            }
            state.status = response.validation.status;
            state.message.clone_from(&response.validation.message);
            state.validity = response
                .validation
                .issues
                .iter()
                .filter_map(|issue| issue.validity)
                .collect();
        },
        State {
            value: value.map(str::to_owned),
            ..State::default()
        },
    )
}

fn trigger_text(harness: &Harness<'_, State>) -> String {
    harness
        .get_by_role_and_label(Role::Button, "Accent")
        .accesskit_node()
        .value()
        .unwrap_or_default()
}

fn open(harness: &mut Harness<'_, State>) {
    harness
        .get_by_role_and_label(Role::Button, "Accent")
        .click();
    harness.run();
    harness.run();
}

fn input_text(harness: &Harness<'_, State>, name: &str) -> String {
    harness
        .get_by_role_and_label(Role::TextInput, name)
        .accesskit_node()
        .value()
        .unwrap_or_default()
}

fn type_into(harness: &mut Harness<'_, State>, name: &str, text: &str) {
    harness.get_by_role_and_label(Role::TextInput, name).focus();
    harness.run();
    harness.key_press_modifiers(egui::Modifiers::COMMAND, Key::A);
    harness.run();
    harness
        .get_by_role_and_label(Role::TextInput, name)
        .type_text(text);
    harness.run();
}

/// RC-COLOR-FIELD-1.2: the trigger is named by the label and shows the color text in the format,
/// or the placeholder.
#[test]
fn trigger_shows_the_color_text() {
    let harness = field(Some("#3366ff"), |field| field);
    assert_eq!(trigger_text(&harness), "#3366FF");
    let harness = field(Some("#336699"), |field| {
        field.default_format(ColorFormat::Hsb)
    });
    assert_eq!(trigger_text(&harness), "hsb(210, 66.67%, 60%)");
    let harness = field(None, |field| field);
    assert_eq!(trigger_text(&harness), "No color");
    let harness = field(Some("#3366ff"), |field| field.allows_transparency(true));
    assert_eq!(trigger_text(&harness), "#3366FFFF");
}

/// RC-COLOR-FIELD-1.3: the picker is a dialog named by the label with the area, the hue slider,
/// the hex input and Clear; Escape closes it and returns focus to the trigger.
#[test]
fn opens_the_picker_and_closes_on_escape() {
    let mut harness = field(Some("#3366ff"), |field| field);
    open(&mut harness);
    assert!(harness.state().open);
    harness.get_by_role_and_label(Role::Dialog, "Accent");
    let area = harness.get_by_role_and_label(Role::Slider, "Saturation and brightness");
    assert!(area.is_focused());
    harness.get_by_role_and_label(Role::Slider, "Hue");
    assert!(harness.query_by_label("Alpha").is_none());
    assert_eq!(input_text(&harness, "Hex color"), "#3366FF");
    harness.get_by_role_and_label(Role::Button, "Clear");
    harness.key_press(Key::Escape);
    harness.run();
    harness.run();
    assert!(!harness.state().open);
    assert!(
        harness
            .get_by_role_and_label(Role::Button, "Accent")
            .is_focused()
    );
}

/// RC-COLOR-FIELD-1.3, RC-COLOR-FIELD-2.1: the arrow keys move the area's and the hue's thumbs;
/// each step sets the value and closing commits once.
#[test]
fn keys_move_the_thumbs_and_closing_commits() {
    let mut harness = field(Some("#ff0000"), |field| field);
    open(&mut harness);
    harness.key_press(Key::ArrowDown);
    harness.run();
    // Brightness 99%: 252.45 rounds to 252.
    assert_eq!(harness.state().value.as_deref(), Some("#fc0000"));
    assert_eq!(harness.state().commits, 0);
    harness.key_press(Key::Tab);
    harness.run();
    let hue = harness.get_by_role_and_label(Role::Slider, "Hue");
    assert!(hue.is_focused());
    harness.key_press(Key::End);
    harness.run();
    harness.key_press(Key::PageDown);
    harness.run();
    assert_eq!(
        harness
            .get_by_role_and_label(Role::Slider, "Hue")
            .accesskit_node()
            .value()
            .as_deref(),
        Some("350°")
    );
    harness.key_press(Key::Escape);
    harness.run();
    assert_eq!(harness.state().commits, 1);
    assert!(harness.state().changes >= 2);
}

/// RC-COLOR-FIELD-2.2: Clear empties the value and closes; Delete on the trigger clears too, but
/// not in a required field, which has no Clear.
#[test]
fn clears_an_optional_color() {
    let mut harness = field(Some("#3366ff"), |field| field);
    open(&mut harness);
    harness.get_by_role_and_label(Role::Button, "Clear").click();
    harness.run();
    harness.run();
    assert_eq!(harness.state().value, None);
    assert!(!harness.state().open);
    assert_eq!(harness.state().commits, 1);

    let mut harness = field(Some("#3366ff"), |field| field);
    harness
        .get_by_role_and_label(Role::Button, "Accent")
        .focus();
    harness.run();
    harness.key_press(Key::Delete);
    harness.run();
    assert_eq!(harness.state().value, None);

    let mut harness = field(Some("#3366ff"), |field| field.required(true));
    harness
        .get_by_role_and_label(Role::Button, "Accent")
        .focus();
    harness.run();
    harness.key_press(Key::Backspace);
    harness.run();
    assert_eq!(harness.state().value.as_deref(), Some("#3366ff"));
    open(&mut harness);
    assert!(harness.query_by_label("Clear").is_none());
}

/// RC-COLOR-FIELD-2.3: a value that is no color is invalid with bad input.
#[test]
fn an_unreadable_value_is_invalid() {
    let harness = field(Some("not a color"), |field| field);
    assert_eq!(harness.state().status, ValidationStatus::Invalid);
    assert_eq!(
        harness.state().message.as_deref(),
        Some("Enter a color, such as #3366ff.")
    );
    assert_eq!(harness.state().validity, vec![Validity::BadInput]);
}

/// RC-COLOR-FIELD-2.4: the hex input reads any color text and keeps the alpha; text that is no
/// color stays and is reported.
#[test]
fn the_hex_input_reads_color_text() {
    let mut harness = field(Some("#33669980"), |field| field);
    open(&mut harness);
    // A translucent color offers opacity, and the hex input gets its `#` label.
    harness.get_by_role_and_label(Role::Slider, "Alpha");
    type_into(&mut harness, "Hex color", "rgb(1, 2, 3)");
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().value.as_deref(), Some("#01020380"));
    type_into(&mut harness, "Hex color", "nope");
    harness.key_press(Key::Enter);
    harness.run();
    harness.run();
    assert_eq!(harness.state().value.as_deref(), Some("#01020380"));
    assert_eq!(input_text(&harness, "Hex color"), "nope");
    assert_eq!(
        harness.state().message.as_deref(),
        Some("Enter a color, such as #3366ff.")
    );
    type_into(&mut harness, "Hex color", "rebeccapurple");
    harness.key_press(Key::Enter);
    harness.run();
    harness.run();
    assert_eq!(harness.state().value.as_deref(), Some("#66339980"));
    assert_eq!(harness.state().message, None);
}

/// RC-COLOR-FIELD-2.4, RC-COLOR-FIELD-2.5, RC-COLOR-FIELD-3.2: the format choice switches the
/// inputs to channels, which step and take typed values; the value keeps its stored format.
#[test]
fn channels_follow_the_format() {
    let mut harness = field(Some("#336699"), |field| {
        field.formats([ColorFormat::Hex, ColorFormat::Rgb, ColorFormat::Hsl])
    });
    open(&mut harness);
    harness.get_by_label("RGB").click();
    harness.run();
    harness.run();
    assert_eq!(harness.state().format, Some(ColorFormat::Rgb));
    assert_eq!(trigger_text(&harness), "rgb(51, 102, 153)");
    assert_eq!(input_text(&harness, "Green"), "102");
    type_into(&mut harness, "Red", "255");
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().value.as_deref(), Some("#ff6699"));
    harness.key_press(Key::ArrowDown);
    harness.run();
    assert_eq!(harness.state().value.as_deref(), Some("#fe6699"));
    harness.get_by_label("HSL").click();
    harness.run();
    harness.run();
    harness.get_by_role_and_label(Role::TextInput, "Lightness");
    assert!(harness.query_by_label("Hex color").is_none());
}

/// RC-COLOR-FIELD-2.5, RC-COLOR-FIELD-3.3: with transparency the picker always offers the alpha,
/// and the value is stored in its value format with alpha.
#[test]
fn transparency_and_value_format() {
    let mut harness = field(Some("#336699"), |field| {
        field
            .allows_transparency(true)
            .value_format(ColorFormat::Rgb)
    });
    open(&mut harness);
    type_into(&mut harness, "Alpha", "50");
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(
        harness.state().value.as_deref(),
        Some("rgba(51, 102, 153, 0.5)")
    );
}

/// RC-COLOR-FIELD-3.1: a preset swatch sets the color, keeps the picker open and keeps the alpha
/// without opacity.
#[test]
fn swatches_pick_a_color() {
    let mut harness = field(Some("#336699"), |field| {
        field.swatches(["#ff0000", "#00ff00"])
    });
    open(&mut harness);
    harness.get_by_label("Color swatches");
    harness.get_by_label("vibrant red").click();
    harness.run();
    assert_eq!(harness.state().value.as_deref(), Some("#ff0000"));
    assert!(harness.state().open);
}

/// RC-COLOR-FIELD-4.1, RC-COLOR-FIELD-4.2: typed text applies as it is typed; unreadable text is
/// reported, and focus leaving puts back the value typing started from.
#[test]
fn typing_a_color() {
    let mut harness = field(Some("#3366ff"), |field| field.allows_typing(true));
    harness.get_by_role_and_label(Role::Button, "Accent picker");
    assert_eq!(input_text(&harness, "Accent"), "#3366FF");
    type_into(&mut harness, "Accent", "hsl(120deg 100% 50%)");
    assert_eq!(harness.state().value.as_deref(), Some("#00ff00"));
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(input_text(&harness, "Accent"), "#00FF00");
    assert_eq!(harness.state().commits, 1);
    type_into(&mut harness, "Accent", "blue-ish");
    assert_eq!(harness.state().value.as_deref(), Some("#00ff00"));
    assert_eq!(
        harness.state().message.as_deref(),
        Some("Enter a color, such as #3366ff.")
    );
    harness.key_press(Key::Escape);
    harness.run();
    harness.run();
    assert_eq!(input_text(&harness, "Accent"), "#00FF00");
    assert_eq!(harness.state().message, None);
}

/// RC-COLOR-FIELD-4.2: Escape puts back the color typing started from without a commit, and the
/// input keeps focus; an Escape with nothing to put back is not the field's.
#[test]
fn escape_puts_back_the_typed_color() {
    let mut harness = field(Some("#112233"), |field| field.allows_typing(true));
    type_into(&mut harness, "Accent", "#ff0000");
    assert_eq!(harness.state().value.as_deref(), Some("#ff0000"));
    harness.key_press(Key::Escape);
    harness.run();
    assert_eq!(harness.state().value.as_deref(), Some("#112233"));
    assert_eq!(harness.state().commits, 0);
    assert_eq!(input_text(&harness, "Accent"), "#112233");
    let input = |harness: &Harness<'_, State>| {
        harness
            .get_by_role_and_label(Role::TextInput, "Accent")
            .is_focused()
    };
    assert!(input(&harness));
    harness.key_press(Key::Escape);
    harness.run();
    assert!(!input(&harness));
    assert_eq!(harness.state().commits, 0);
}

/// RC-COLOR-FIELD-2.4: the hue reads in degrees and is taken with or without its sign.
#[test]
fn the_hue_reads_in_degrees() {
    let mut harness = field(Some("#336699"), |field| {
        field
            .formats([ColorFormat::Hsl])
            .default_format(ColorFormat::Hsl)
    });
    open(&mut harness);
    assert_eq!(input_text(&harness, "Hue"), "210°");
    for (typed, value) in [("120°", "#339933"), ("240deg", "#333399"), ("0", "#993333")] {
        type_into(&mut harness, "Hue", typed);
        harness.key_press(Key::Enter);
        harness.run();
        assert_eq!(harness.state().value.as_deref(), Some(value), "{typed}");
    }
}

// RC-OVERLAY-1.5, RC-COLOR-FIELD-1.3: a picker taller than its room opens at its top, with focus in
// it.
#[test]
fn the_picker_opens_at_its_top_in_a_short_window() {
    for space in [0.0, 100.0, 200.0, 300.0, 360.0] {
        for height in [260.0, 340.0, 420.0] {
            let mut harness = Harness::builder()
                .with_size(egui::vec2(600.0, height))
                .build_ui_state(
                    move |ui, value: &mut Option<String>| {
                        ui.add_space(f32::min(space, height - 60.0));
                        ColorField::new("Accent", value)
                            .formats([ColorFormat::Hex, ColorFormat::Rgb])
                            .swatches(["#7c4a00", "#0b57d0"])
                            .show(ui);
                    },
                    Some("#336699".to_owned()),
                );
            harness
                .get_by_role_and_label(Role::Button, "Accent")
                .click();
            for _ in 0..30 {
                harness.step();
            }
            // The first control stands under the panel's edge, which keeps 12 px off the window's.
            let first = harness
                .get_by_role_and_label(Role::RadioButton, "HEX")
                .rect();
            assert!(first.top() >= 24.0, "{space} {height}: {first:?}");
            let area = harness.get_by_role_and_label(Role::Slider, "Saturation and brightness");
            assert!(area.accesskit_node().is_focused(), "{space} {height}");
        }
    }
}

/// RC-COLOR-FIELD-1.1: without a value the field holds nothing, opening and closing the picker
/// leaves it empty, and Clear returns to that empty state.
#[test]
fn an_empty_field_holds_nothing_and_clear_returns_to_it() {
    let mut harness = field(None, |field| field);
    harness.run();
    assert_eq!(harness.state().value, None);
    assert_eq!(trigger_text(&harness), "No color");
    open(&mut harness);
    assert!(harness.state().open);
    harness.key_press(Key::Escape);
    harness.run();
    harness.run();
    assert_eq!(harness.state().value, None, "looking does not pick a color");
    assert_eq!(harness.state().changes, 0);
    assert_eq!(trigger_text(&harness), "No color");

    let mut harness = field(Some("#3366ff"), |field| field);
    open(&mut harness);
    harness.get_by_role_and_label(Role::Button, "Clear").click();
    harness.run();
    harness.run();
    assert_eq!(harness.state().value, None);
    assert_eq!(
        trigger_text(&harness),
        "No color",
        "Clear returns to the empty field"
    );
}
