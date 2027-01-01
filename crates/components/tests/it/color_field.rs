//! Behaviour of the color field, driven through its accessibility tree by role and label, with
//! keys and clicks as a user would.

use egui::{Key, Modifiers, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{ColorField, ColorFormat, ValidationStatus, Validity};

use super::drawing::segments;
use super::support::{Drive as _, Seen, page_of, window_of};

#[derive(Default)]
struct State {
    value: Option<String>,
    format: Option<ColorFormat>,
    seen: Seen,
}

fn field(
    value: Option<&str>,
    build: impl Fn(ColorField<'_>) -> ColorField<'_> + 'static,
) -> Harness<'static, State> {
    page_of(
        State {
            value: value.map(str::to_owned),
            ..State::default()
        },
        move |ui, state| {
            let response = build(ColorField::new("Accent", &mut state.value)).show(ui);
            state.seen.changes += usize::from(response.changed);
            state.seen.commits += usize::from(response.committed);
            state.seen.open = response.open;
            if response.format_changed.is_some() {
                state.format = response.format_changed;
            }
            state.seen.validation(&response.validation);
        },
    )
}

fn trigger_text(harness: &Harness<'_, State>) -> String {
    harness.value_of(Role::Button, "Accent").unwrap_or_default()
}

fn open(harness: &mut Harness<'_, State>) {
    harness.click(Role::Button, "Accent").run();
    harness.run();
}

fn input_text(harness: &Harness<'_, State>, name: &str) -> String {
    harness.value_of(Role::TextInput, name).unwrap_or_default()
}

fn type_into(harness: &mut Harness<'_, State>, name: &str, text: &str) {
    harness.focus(Role::TextInput, name).run();
    harness.press_with(egui::Modifiers::COMMAND, Key::A).run();
    harness.type_in(Role::TextInput, name, text).run();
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
    assert!(harness.state().seen.open);
    harness.get_by_role_and_label(Role::Dialog, "Accent");
    let area = harness.get_by_role_and_label(Role::Slider, "Saturation and brightness");
    assert!(area.is_focused());
    harness.get_by_role_and_label(Role::Slider, "Hue");
    assert!(!harness.shows_label("Alpha"));
    assert_eq!(input_text(&harness, "Hex color"), "#3366FF");
    harness.get_by_role_and_label(Role::Button, "Clear");
    harness.press(Key::Escape).run();
    harness.run();
    assert!(!harness.state().seen.open);
    assert!(harness.has_focus(Role::Button, "Accent"));
}

/// RC-COLOR-FIELD-1.3, RC-COLOR-FIELD-2.1: the arrow keys move the area's and the hue's thumbs;
/// each step sets the value and closing commits once.
#[test]
fn keys_move_the_thumbs_and_closing_commits() {
    let mut harness = field(Some("#ff0000"), |field| field);
    open(&mut harness);
    harness.press(Key::ArrowDown).run();
    // Brightness 99%: 252.45 rounds to 252.
    assert_eq!(harness.state().value.as_deref(), Some("#fc0000"));
    assert_eq!(harness.state().seen.commits, 0);
    harness.press(Key::Tab).run();
    let hue = harness.get_by_role_and_label(Role::Slider, "Hue");
    assert!(hue.is_focused());
    harness.press(Key::End).run();
    harness.press(Key::PageDown).run();
    assert_eq!(
        harness.value_of(Role::Slider, "Hue").as_deref(),
        Some("350°")
    );
    harness.press(Key::Escape).run();
    assert_eq!(harness.state().seen.commits, 1);
    assert!(harness.state().seen.changes >= 2);
}

/// RC-COLOR-FIELD-2.2: Clear empties the value and closes; Delete on the trigger clears too, but
/// not with Alt or Control held, nor in a required field, which has no Clear.
#[test]
fn clears_an_optional_color() {
    let mut harness = field(Some("#3366ff"), |field| field);
    open(&mut harness);
    harness.click(Role::Button, "Clear").run();
    harness.run();
    assert_eq!(harness.state().value, None);
    assert!(!harness.state().seen.open);
    assert_eq!(harness.state().seen.commits, 1);

    let mut harness = field(Some("#3366ff"), |field| field);
    harness.focus(Role::Button, "Accent").run();
    // A chord with Alt or Control is the system's (UIC-FIELD isRemovalKey).
    harness.press_with(Modifiers::ALT, Key::Backspace).run();
    harness.press_with(Modifiers::CTRL, Key::Delete).run();
    assert_eq!(harness.state().value.as_deref(), Some("#3366ff"));
    harness.press(Key::Delete).run();
    assert_eq!(harness.state().value, None);
    assert_eq!(harness.state().seen.changes, 1);
    assert_eq!(harness.state().seen.commits, 1);

    let mut harness = field(Some("#3366ff"), |field| field.required(true));
    harness.focus(Role::Button, "Accent").run();
    harness.press(Key::Backspace).run();
    assert_eq!(harness.state().value.as_deref(), Some("#3366ff"));
    open(&mut harness);
    assert!(!harness.shows_label("Clear"));
}

/// RC-COLOR-FIELD-2.3: a value that is no color is invalid with bad input.
#[test]
fn an_unreadable_value_is_invalid() {
    let harness = field(Some("not a color"), |field| field);
    assert_eq!(harness.state().seen.status, ValidationStatus::Invalid);
    assert_eq!(
        harness.state().seen.message.as_deref(),
        Some("Enter a color, such as #3366ff.")
    );
    assert_eq!(harness.state().seen.validity, vec![Validity::BadInput]);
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
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().value.as_deref(), Some("#01020380"));
    type_into(&mut harness, "Hex color", "nope");
    harness.press(Key::Enter).run();
    harness.run();
    assert_eq!(harness.state().value.as_deref(), Some("#01020380"));
    assert_eq!(input_text(&harness, "Hex color"), "nope");
    assert_eq!(
        harness.state().seen.message.as_deref(),
        Some("Enter a color, such as #3366ff.")
    );
    type_into(&mut harness, "Hex color", "rebeccapurple");
    harness.press(Key::Enter).run();
    harness.run();
    assert_eq!(harness.state().value.as_deref(), Some("#66339980"));
    assert_eq!(harness.state().seen.message, None);
}

/// RC-COLOR-FIELD-2.4, RC-COLOR-FIELD-2.5, RC-COLOR-FIELD-3.2: the format choice switches the
/// inputs to channels, which step and take typed values; the value keeps its stored format.
#[test]
fn channels_follow_the_format() {
    let mut harness = field(Some("#336699"), |field| {
        field.formats([ColorFormat::Hex, ColorFormat::Rgb, ColorFormat::Hsl])
    });
    open(&mut harness);
    harness.click_label("RGB").run();
    harness.run();
    assert_eq!(harness.state().format, Some(ColorFormat::Rgb));
    assert_eq!(trigger_text(&harness), "rgb(51, 102, 153)");
    assert_eq!(input_text(&harness, "Green"), "102");
    type_into(&mut harness, "Red", "255");
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().value.as_deref(), Some("#ff6699"));
    harness.press(Key::ArrowDown).run();
    assert_eq!(harness.state().value.as_deref(), Some("#fe6699"));
    harness.click_label("HSL").run();
    harness.run();
    harness.get_by_role_and_label(Role::TextInput, "Lightness");
    assert!(!harness.shows_label("Hex color"));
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
    harness.press(Key::Enter).run();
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
    harness.click_label("vibrant red").run();
    assert_eq!(harness.state().value.as_deref(), Some("#ff0000"));
    assert!(harness.state().seen.open);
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
    harness.press(Key::Enter).run();
    assert_eq!(input_text(&harness, "Accent"), "#00FF00");
    assert_eq!(harness.state().seen.commits, 1);
    type_into(&mut harness, "Accent", "blue-ish");
    assert_eq!(harness.state().value.as_deref(), Some("#00ff00"));
    assert_eq!(
        harness.state().seen.message.as_deref(),
        Some("Enter a color, such as #3366ff.")
    );
    harness.press(Key::Escape).run();
    harness.run();
    assert_eq!(input_text(&harness, "Accent"), "#00FF00");
    assert_eq!(harness.state().seen.message, None);
}

/// RC-COLOR-FIELD-4.2: Escape puts back the color typing started from without a commit, and the
/// input keeps focus; an Escape with nothing to put back is not the field's.
#[test]
fn escape_puts_back_the_typed_color() {
    let mut harness = field(Some("#112233"), |field| field.allows_typing(true));
    type_into(&mut harness, "Accent", "#ff0000");
    assert_eq!(harness.state().value.as_deref(), Some("#ff0000"));
    harness.press(Key::Escape).run();
    assert_eq!(harness.state().value.as_deref(), Some("#112233"));
    assert_eq!(harness.state().seen.commits, 0);
    assert_eq!(input_text(&harness, "Accent"), "#112233");
    let input = |harness: &Harness<'_, State>| harness.has_focus(Role::TextInput, "Accent");
    assert!(input(&harness));
    harness.press(Key::Escape).run();
    assert!(!input(&harness));
    assert_eq!(harness.state().seen.commits, 0);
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
        harness.press(Key::Enter).run();
        assert_eq!(harness.state().value.as_deref(), Some(value), "{typed}");
    }
}

// RC-OVERLAY-1.5, RC-COLOR-FIELD-1.3: a picker taller than its room opens at its top, with focus in
// it.
#[test]
fn the_picker_opens_at_its_top_in_a_short_window() {
    for space in [0.0, 100.0, 200.0, 300.0, 360.0] {
        for height in [260.0, 340.0, 420.0] {
            let mut harness = window_of(
                egui::vec2(600.0, height),
                Some("#336699".to_owned()),
                move |ui, value: &mut Option<String>| {
                    ui.add_space(f32::min(space, height - 60.0));
                    ColorField::new("Accent", value)
                        .formats([ColorFormat::Hex, ColorFormat::Rgb])
                        .swatches(["#7c4a00", "#0b57d0"])
                        .show(ui);
                },
            );
            harness.click(Role::Button, "Accent");
            for _ in 0..30 {
                harness.step();
            }
            // The first control stands under the panel's edge, which keeps 12 px off the window's.
            let first = harness.rect_of(Role::RadioButton, "HEX");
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
    assert!(harness.state().seen.open);
    harness.press(Key::Escape).run();
    harness.run();
    assert_eq!(harness.state().value, None, "looking does not pick a color");
    assert_eq!(harness.state().seen.changes, 0);
    assert_eq!(trigger_text(&harness), "No color");

    let mut harness = field(Some("#3366ff"), |field| field);
    open(&mut harness);
    harness.click(Role::Button, "Clear").run();
    harness.run();
    assert_eq!(harness.state().value, None);
    assert_eq!(
        trigger_text(&harness),
        "No color",
        "Clear returns to the empty field"
    );
}

/// RC-COLOR-FIELD-1.3: Shift with an arrow moves the area's thumb ten steps, not one.
#[test]
fn shift_takes_ten_steps_in_the_area() {
    let mut harness = field(Some("#808080"), |field| field);
    open(&mut harness);
    let area = |harness: &Harness<'_, State>| {
        let node = harness.get_by_role_and_label(Role::Slider, "Saturation and brightness");
        node.accesskit_node()
            .numeric_value()
            .unwrap_or_default()
            .round() as i32
    };
    assert_eq!(area(&harness), 0);
    harness.press(Key::ArrowRight).run();
    assert_eq!(area(&harness), 1);
    harness
        .press_with(egui::Modifiers::SHIFT, Key::ArrowRight)
        .run();
    assert_eq!(area(&harness), 11);
    harness
        .press_with(egui::Modifiers::SHIFT, Key::ArrowLeft)
        .run();
    assert_eq!(area(&harness), 1);
}

// RC-COLOR-FIELD-4.1: a line sets the swatch button apart from the text, and the group is as wide
// as ui-components'.
#[test]
fn a_line_stands_between_the_swatch_and_the_text() {
    let mut harness = field(Some("#336699"), |field| field.allows_typing(true));
    harness.run();
    let button = harness
        .get_by_role_and_label(Role::Button, "Accent picker")
        .rect();
    let border = rusty_components::Theme::of_ctx(&harness.ctx).border();
    let shapes = &harness.output().shapes;
    let line = segments(shapes)
        .find(|(points, stroke)| {
            stroke.color == border && points[0].x.to_bits() == points[1].x.to_bits()
        })
        .map(|(points, _)| points[0].x);
    let line = line.expect("a line after the swatch");
    assert!((line - button.right()).abs() < 1.0, "{line} {button}");
    let input = harness
        .get_by_role_and_label(Role::TextInput, "Accent")
        .rect();
    let text = crate::drawing::assert_painted(&harness, "#336699");
    assert!((text.left() - button.right() - 8.0).abs() < 1.0, "{text}");
    // The text ends 9 px before the group does, 126 px after its start.
    let width = input.right() + 9.0 - button.left();
    assert!((width - 126.0).abs() < 1.5, "{input} {button}");
}

/// RC-COLOR-FIELD-2.4: a lightness of 100 and back keeps the HSL saturation, so the color is not
/// left gray.
#[test]
fn rc_color_field_2_4_white_and_back_keeps_the_saturation() {
    let mut harness = field(Some("#336699"), |field| {
        field
            .formats([ColorFormat::Hsl])
            .default_format(ColorFormat::Hsl)
    });
    open(&mut harness);
    assert_eq!(input_text(&harness, "Saturation"), "50%");
    type_into(&mut harness, "Lightness", "100");
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().value.as_deref(), Some("#ffffff"));
    type_into(&mut harness, "Lightness", "40");
    harness.press(Key::Enter).run();
    assert_eq!(input_text(&harness, "Saturation"), "50%");
    assert_eq!(harness.state().value.as_deref(), Some("#336699"));
}
