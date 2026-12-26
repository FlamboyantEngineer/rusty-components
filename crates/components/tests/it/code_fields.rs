//! Behaviour of the code and format fields (pin input, masked text field) and the pickers beside
//! them (color swatches, grid size picker), driven by role and label with keys,
//! typing and pastes as a user would.

use egui::{Event, Key, Modifiers, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    ColorSwatch, ColorSwatchButton, ColorSwatchPicker, Glyph, GridSize, GridSizePicker,
    MaskedTextField, PinInput, PinInputType, SwatchItem, SwatchSize, Textarea, ValidationStatus,
};

use super::drawing::painted_rects;
use super::support::{Drive as _, key_event};

#[derive(Default)]
struct Pin {
    value: String,
    commits: Vec<String>,
    completions: Vec<String>,
    status: ValidationStatus,
    message: Option<String>,
}

fn pin_harness(
    value: &str,
    length: usize,
    build: impl for<'a> Fn(PinInput<'a>) -> PinInput<'a> + 'static,
) -> Harness<'static, Pin> {
    Harness::new_ui_state(
        move |ui, state: &mut Pin| {
            let edit = build(PinInput::new("Code", &mut state.value, length)).show(ui);
            if let Some(code) = edit.committed {
                state.commits.push(code);
            }
            if let Some(code) = edit.completed {
                state.completions.push(code);
            }
            state.status = edit.validation.status;
            state.message = edit.validation.message;
            ui.add(Textarea::new(&mut String::new()).label("Other"));
        },
        Pin {
            value: value.to_owned(),
            ..Pin::default()
        },
    )
}

fn cell(length: usize, position: usize) -> String {
    format!("Character {position} of {length}")
}

fn focus_cell(harness: &mut Harness<'_, Pin>, length: usize, position: usize) {
    harness.click_label(&cell(length, position)).run();
    harness.run();
}

fn send(harness: &mut Harness<'_, Pin>, event: Event) {
    harness.input_mut().events.push(event);
    harness.run();
    harness.run();
}

fn type_text(harness: &mut Harness<'_, Pin>, text: &str) {
    for character in text.chars() {
        send(harness, Event::Text(character.to_string()));
    }
}

fn is_focused(harness: &Harness<'_, Pin>, label: &str) -> bool {
    harness.get_by_label(label).is_focused()
}

// RC-PIN-INPUT-1.2, RC-PIN-INPUT-2.1, RC-PIN-INPUT-2.5: the cells are named by position; typing
// advances a cell at a time, and filling the last cell commits and completes the code.
#[test]
fn typing_advances_and_completes() {
    let mut harness = pin_harness("", 4, |pin| pin);
    assert_eq!(
        harness
            .get_by_role_and_label(Role::Group, "Code")
            .accesskit_node()
            .role(),
        Role::Group
    );
    focus_cell(&mut harness, 4, 1);
    type_text(&mut harness, "12");
    assert!(is_focused(&harness, &cell(4, 3)));
    assert_eq!(
        harness.state().commits.len(),
        0,
        "a partial code commits nothing"
    );
    type_text(&mut harness, "34");
    assert_eq!(harness.state().value, "1234");
    assert_eq!(harness.state().completions, ["1234"]);
    assert_eq!(harness.state().commits, ["1234"]);
    assert!(is_focused(&harness, &cell(4, 4)));
    assert_eq!(
        harness
            .get_by_label(&cell(4, 2))
            .accesskit_node()
            .value()
            .as_deref(),
        Some("2")
    );
}

// RC-PIN-INPUT-1.3: a numeric cell drops letters and reads digits of other scripts as ASCII.
#[test]
fn numeric_cells_take_digits_only() {
    let mut harness = pin_harness("", 4, |pin| pin);
    focus_cell(&mut harness, 4, 1);
    type_text(&mut harness, "a٤");
    assert_eq!(harness.state().value, "4");
}

// RC-PIN-INPUT-2.5: overwriting a cell of a full code commits it without completing it again;
// Enter on a full code completes it.
#[test]
fn overwriting_a_full_code_commits_without_completing() {
    let mut harness = pin_harness("1234", 4, |pin| pin);
    focus_cell(&mut harness, 4, 2);
    type_text(&mut harness, "9");
    assert_eq!(harness.state().value, "1934");
    assert_eq!(harness.state().commits, ["1934"]);
    assert_eq!(harness.state().completions.len(), 0, "no completion");
    send(&mut harness, key_event(Key::Enter, Modifiers::NONE));
    assert_eq!(harness.state().completions, ["1934"]);
}

// RC-PIN-INPUT-2.2, RC-PIN-INPUT-2.8: Backspace erases and moves back, in an empty cell the
// previous cell's character; Delete closes up and keeps focus.
#[test]
fn backspace_and_delete_keep_no_gap() {
    let mut harness = pin_harness("123", 4, |pin| pin);
    focus_cell(&mut harness, 4, 4);
    harness.press(Key::Backspace).run();
    harness.run();
    assert_eq!(harness.state().value, "12");
    assert!(is_focused(&harness, &cell(4, 3)));
    harness.press(Key::ArrowLeft).run();
    harness.run();
    harness.press(Key::ArrowLeft).run();
    harness.run();
    harness.press(Key::Delete).run();
    harness.run();
    assert_eq!(harness.state().value, "2");
    assert!(is_focused(&harness, &cell(4, 1)));
}

// RC-PIN-INPUT-2.3: pressing a cell past the active one focuses the active one; End goes to the
// active cell and Home to the first.
#[test]
fn focus_never_passes_the_active_cell() {
    let mut harness = pin_harness("12", 6, |pin| pin);
    focus_cell(&mut harness, 6, 6);
    assert!(is_focused(&harness, &cell(6, 3)));
    harness.press(Key::Home).run();
    harness.run();
    assert!(is_focused(&harness, &cell(6, 1)));
    harness.press(Key::End).run();
    harness.run();
    assert!(is_focused(&harness, &cell(6, 3)));
    harness.press(Key::ArrowRight).run();
    harness.run();
    assert!(is_focused(&harness, &cell(6, 3)));
}

// RC-PIN-INPUT-2.4, RC-PIN-INPUT-2.5: a paste fills from the focused cell, keeping what it takes,
// and a whole code pasted completes even over a full code.
#[test]
fn paste_fills_from_the_cell() {
    let mut harness = pin_harness("", 6, |pin| pin);
    focus_cell(&mut harness, 6, 1);
    send(&mut harness, Event::Paste("12-34".to_owned()));
    assert_eq!(harness.state().value, "1234");
    assert!(is_focused(&harness, &cell(6, 5)));
    send(&mut harness, Event::Paste("567890".to_owned()));
    assert_eq!(harness.state().value, "123456");
    assert_eq!(harness.state().completions, ["123456"]);
    focus_cell(&mut harness, 6, 1);
    send(&mut harness, Event::Paste("654321".to_owned()));
    assert_eq!(harness.state().completions, ["123456", "654321"]);
}

// RC-PIN-INPUT-2.9: Ctrl+A selects the whole code; Backspace then empties it and focuses the
// first cell, and typing replaces it from the first cell.
#[test]
fn select_all_acts_on_the_whole_code() {
    let mut harness = pin_harness("1234", 4, |pin| pin);
    focus_cell(&mut harness, 4, 3);
    harness.press_with(Modifiers::COMMAND, Key::A).run();
    type_text(&mut harness, "7");
    assert_eq!(harness.state().value, "7");
    assert!(is_focused(&harness, &cell(4, 2)));
    harness.press_with(Modifiers::COMMAND, Key::A).run();
    harness.press(Key::Backspace).run();
    harness.run();
    assert_eq!(harness.state().value, "");
    assert!(is_focused(&harness, &cell(4, 1)));
}

// RC-PIN-INPUT-2.6: a partly filled code is too short, a character its cells do not take is a
// pattern mismatch, and leaving a changed code commits it.
#[test]
fn partial_and_mismatched_codes_are_invalid() {
    let mut harness = pin_harness("12", 4, |pin| pin);
    harness.run();
    assert_eq!(harness.state().status, ValidationStatus::Invalid);
    assert_eq!(
        harness.state().message.as_deref(),
        Some("Use at least 4 characters.")
    );
    focus_cell(&mut harness, 4, 3);
    type_text(&mut harness, "3");
    harness.focus_label("Other").run();
    harness.run();
    assert_eq!(harness.state().commits, ["123"]);

    let mut harness = pin_harness("12ab", 4, |pin| pin.kind(PinInputType::Numeric));
    harness.run();
    assert_eq!(
        harness.state().message.as_deref(),
        Some("Enter a value in the expected format.")
    );
}

// RC-PIN-INPUT-1.4: concealed cells are password inputs that never expose their characters.
#[test]
fn concealed_cells_hide_the_code() {
    let mut harness = pin_harness("12", 4, |pin| pin.concealed(true));
    harness.run();
    let label = cell(4, 1);
    let node = harness.get_by_label(&label);
    assert_eq!(node.accesskit_node().role(), Role::PasswordInput);
    assert_eq!(node.accesskit_node().value(), None);
}

// RC-PIN-INPUT-1.7: a read-only code refuses typing and Backspace while the arrows still move.
#[test]
fn read_only_refuses_edits() {
    let mut harness = pin_harness("12", 4, |pin| pin.read_only(true));
    focus_cell(&mut harness, 4, 3);
    type_text(&mut harness, "5");
    harness.press(Key::Backspace).run();
    harness.press(Key::ArrowLeft).run();
    harness.run();
    assert_eq!(harness.state().value, "12");
    assert!(is_focused(&harness, &cell(4, 2)));
}

#[derive(Default)]
struct Masked {
    value: String,
    commits: Vec<String>,
    refused: bool,
    complete: bool,
    message: Option<String>,
}

fn masked_harness(value: &str, mask: &'static str) -> Harness<'static, Masked> {
    Harness::new_ui_state(
        move |ui, state: &mut Masked| {
            let edit = MaskedTextField::new("Phone", &mut state.value, mask).show(ui);
            if let Some(raw) = edit.committed {
                state.commits.push(raw);
            }
            state.refused = edit.refused;
            state.complete = edit.complete;
            state.message = edit.text.validation.message;
            ui.add(Textarea::new(&mut String::new()).label("Other"));
        },
        Masked {
            value: value.to_owned(),
            ..Masked::default()
        },
    )
}

fn masked_text(harness: &Harness<'_, Masked>) -> Option<String> {
    harness.value_of(Role::TextInput, "Phone")
}

fn masked_send(harness: &mut Harness<'_, Masked>, event: Event) {
    harness.input_mut().events.push(event);
    harness.run();
    harness.run();
}

// RC-MASKED-TEXT-FIELD-1.1, RC-MASKED-TEXT-FIELD-1.2: typing keeps only what each slot accepts;
// the value is the raw characters and the text shows them formatted; leaving commits the raw value.
#[test]
fn masked_typing_formats_the_raw_value() {
    let mut harness = masked_harness("", "(999) 999-9999");
    harness.focus(Role::TextInput, "Phone").run();
    for character in "555x1".chars() {
        masked_send(&mut harness, Event::Text(character.to_string()));
    }
    assert_eq!(harness.state().value, "5551");
    assert_eq!(masked_text(&harness).as_deref(), Some("(555) 1"));
    assert_eq!(
        harness.state().message.as_deref(),
        Some("Enter the complete value.")
    );
    harness.focus_label("Other").run();
    harness.run();
    assert_eq!(harness.state().commits, ["5551"]);
}

// RC-MASKED-TEXT-FIELD-1.3: a letter slot written in upper case rewrites what it takes.
#[test]
fn masked_upper_case_slots_rewrite_letters() {
    let mut harness = masked_harness("", "AAA-9999");
    harness.focus(Role::TextInput, "Phone").run();
    masked_send(&mut harness, Event::Paste("abc12".to_owned()));
    assert_eq!(harness.state().value, "ABC12");
    assert_eq!(masked_text(&harness).as_deref(), Some("ABC-12"));
}

// RC-MASKED-TEXT-FIELD-2.1: a paste too long for the mask is refused whole, and the field says so.
#[test]
fn masked_too_long_paste_is_refused() {
    let mut harness = masked_harness("5551234", "(999) 999-9999");
    harness.focus(Role::TextInput, "Phone").run();
    masked_send(&mut harness, key_event(Key::End, Modifiers::NONE));
    masked_send(&mut harness, Event::Paste("98765".to_owned()));
    assert_eq!(harness.state().value, "5551234");
    assert!(harness.state().refused);
    masked_send(&mut harness, Event::Paste("987".to_owned()));
    assert_eq!(harness.state().value, "5551234987");
    assert!(harness.state().complete);
    assert!(!harness.state().refused);
}

// RC-MASKED-TEXT-FIELD-2.2: Backspace after a separator removes the slot character before it.
#[test]
fn masked_backspace_skips_separators() {
    let mut harness = masked_harness("5551", "(999) 999-9999");
    harness.focus(Role::TextInput, "Phone").run();
    masked_send(&mut harness, key_event(Key::End, Modifiers::NONE));
    for _ in 0..2 {
        masked_send(&mut harness, key_event(Key::Backspace, Modifiers::NONE));
    }
    assert_eq!(harness.state().value, "55");
    assert_eq!(masked_text(&harness).as_deref(), Some("(55"));
}

// RC-COLOR-SWATCH-1.1, RC-COLOR-SWATCH-1.2: a swatch is an image named by its color's name or by
// a given name; text it cannot read draws an empty swatch named No color.
#[test]
fn swatches_are_named_by_their_color() {
    let harness = Harness::new_ui(|ui| {
        ui.add(ColorSwatch::new(Some("#336699")));
        ui.add(ColorSwatch::new(Some("#16a34a")).color_name("Done"));
        ui.add(ColorSwatch::new(Some("red")));
    });
    for name in ["dark grayish cyan blue", "Done", "No color"] {
        assert_eq!(
            harness.get_by_label(name).accesskit_node().role(),
            Role::Image
        );
    }
}

fn swatch_harness(value: Option<&str>) -> Harness<'static, (Option<String>, Vec<String>)> {
    Harness::new_ui_state(
        |ui, (value, picks): &mut (Option<String>, Vec<String>)| {
            let response = ColorSwatchPicker::new(value)
                .item(SwatchItem::new("#dc2626").color_name("Red"))
                .item(
                    SwatchItem::new("#ca8a04")
                        .color_name("Amber")
                        .disabled(true),
                )
                .item(SwatchItem::new("#2563eb").color_name("Blue"))
                .item(SwatchItem::new("rgb(37, 99, 235)").color_name("Ocean"))
                .show(ui);
            picks.extend(response.picked);
        },
        (value.map(str::to_owned), Vec::new()),
    )
}

// RC-COLOR-SWATCH-2.1, RC-COLOR-SWATCH-2.2: the picker is a list box of options; every item of
// the picked color is selected whatever its spelling, and a press picks the item's color as it
// spells it.
#[test]
fn swatch_picker_selects_every_spelling() {
    let mut harness = swatch_harness(Some("#2563EB"));
    harness.run();
    assert_eq!(
        harness
            .get_by_label("Color swatches")
            .accesskit_node()
            .role(),
        Role::ListBox
    );
    for name in ["Blue", "Ocean"] {
        assert_eq!(
            harness.get_by_label(name).accesskit_node().is_selected(),
            Some(true)
        );
    }
    harness.click_label("Red").run();
    assert_eq!(harness.state().1, ["#dc2626"]);
    assert_eq!(harness.state().0.as_deref(), Some("#dc2626"));
}

// RC-COLOR-SWATCH-2.2: the arrows move between swatches past a disabled one, and Enter picks the
// focused swatch.
#[test]
fn swatch_picker_arrows_skip_disabled() {
    let mut harness = swatch_harness(Some("#dc2626"));
    harness.run();
    harness.focus_label("Red").run();
    harness.press(Key::ArrowRight).run();
    harness.run();
    assert!(harness.get_by_label("Blue").is_focused());
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().1, ["#2563eb"]);
}

// RC-COLOR-SWATCH-3.1: the button is named by its label and described by its color's name.
#[test]
fn swatch_button_describes_its_color() {
    let harness = Harness::new_ui(|ui| {
        ui.add(ColorSwatchButton::new(Glyph::Bold, "Text color").color(Some("#ff0000")));
    });
    let node = harness.get_by_role_and_label(Role::Button, "Text color");
    assert_eq!(
        node.accesskit_node().description().as_deref(),
        Some("vibrant red")
    );
}

fn grid_harness() -> Harness<'static, (Vec<GridSize>, GridSize)> {
    Harness::new_ui_state(
        |ui, (chosen, preview): &mut (Vec<GridSize>, GridSize)| {
            let response = GridSizePicker::new().max(6, 6).min(3, 3).show(ui);
            chosen.extend(response.selected);
            *preview = response.preview;
        },
        (Vec::new(), GridSize::new(1, 1)),
    )
}

// RC-GRID-SIZE-PICKER-1.1, RC-GRID-SIZE-PICKER-1.3: the cells are named by their size and a press
// chooses the pressed cell's size.
#[test]
fn grid_press_chooses_a_size() {
    let mut harness = grid_harness();
    harness.run();
    assert_eq!(
        harness.get_by_label("Table size").accesskit_node().role(),
        Role::Grid
    );
    harness.click_label("2 rows by 3 columns").run();
    assert_eq!(harness.state().0, [GridSize::new(2, 3)]);
}

// RC-GRID-SIZE-PICKER-1.2, RC-GRID-SIZE-PICKER-2.1: the arrows move focus and the preview, the
// grid grows one past the preview, End reaches the row's end, and Enter chooses the focused cell.
#[test]
fn grid_keys_move_grow_and_choose() {
    let mut harness = grid_harness();
    harness.run();
    harness.focus_label("1 row by 1 column").run();
    for key in [Key::ArrowDown, Key::ArrowDown, Key::ArrowRight] {
        harness.press(key).run();
        harness.run();
    }
    assert_eq!(harness.state().1, GridSize::new(3, 2));
    assert!(harness.get_by_label("3 rows by 2 columns").is_focused());
    // Three rows previewed: a fourth shows.
    assert!(harness.shows_label("4 rows by 1 column"));
    harness.press(Key::End).run();
    harness.run();
    assert_eq!(harness.state().1, GridSize::new(3, 6));
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().0, [GridSize::new(3, 6)]);
}

// RC-MASKED-TEXT-FIELD-2.3: text an input method composes stays as it stands until the
// composition ends; then the mask reads it once.
#[test]
fn masked_composition_is_read_once() {
    let preedit = |text: &str| {
        Event::Ime(egui::ImeEvent::Preedit {
            text: text.to_owned(),
            active_range_chars: None,
        })
    };
    let commit = |text: &str| Event::Ime(egui::ImeEvent::Commit(text.to_owned()));
    let mut harness = masked_harness("", "aaaa-99");
    harness.focus(Role::TextInput, "Phone").run();
    masked_send(&mut harness, preedit("k"));
    masked_send(&mut harness, preedit("ka"));
    assert_eq!(masked_text(&harness).as_deref(), Some("ka"));
    masked_send(&mut harness, commit("ka"));
    assert_eq!(harness.state().value, "ka");
    masked_send(&mut harness, preedit("n1"));
    masked_send(&mut harness, commit("n1t"));
    assert_eq!(harness.state().value, "kant");
    masked_send(&mut harness, Event::Text("7".to_owned()));
    assert_eq!(masked_text(&harness).as_deref(), Some("kant-7"));
    // A cancelled composition leaves what was there.
    masked_send(&mut harness, preedit("8"));
    masked_send(&mut harness, preedit(""));
    assert_eq!(harness.state().value, "kant7");
}

// RC-PIN-INPUT-2.10: a focused cell asks for the on-screen keyboard, hidden from its suggestions
// when concealed, and takes text and deletions the keyboard sends as input method events.
#[test]
fn a_focused_cell_takes_an_on_screen_keyboard() {
    let mut harness = pin_harness("", 4, |field| field);
    harness.run();
    assert!(harness.output().platform_output.ime.is_none());
    focus_cell(&mut harness, 4, 1);
    let cell = harness.rect_of_label("Character 1 of 4");
    let ime = harness.output().platform_output.ime;
    assert_eq!(ime.map(|ime| ime.rect), Some(cell));
    assert_eq!(ime.map(|ime| ime.purpose), Some(egui::IMEPurpose::Normal));
    send(
        &mut harness,
        Event::Ime(egui::ImeEvent::Commit("12".to_owned())),
    );
    assert_eq!(harness.state().value, "12");
    send(
        &mut harness,
        Event::Ime(egui::ImeEvent::DeleteSurrounding {
            before_chars: 1,
            after_chars: 0,
        }),
    );
    assert_eq!(harness.state().value, "1");

    let mut harness = pin_harness("", 4, |field| field.concealed(true));
    focus_cell(&mut harness, 4, 1);
    assert_eq!(
        harness.output().platform_output.ime.map(|ime| ime.purpose),
        Some(egui::IMEPurpose::Password)
    );

    let mut harness = pin_harness("", 4, |field| field.read_only(true));
    focus_cell(&mut harness, 4, 1);
    assert!(harness.output().platform_output.ime.is_none(), "read only");
}

// RC-COLOR-SWATCH-2.1: two colors that differ only a little, or only under full transparency,
// are two colors.
#[test]
fn translucent_swatches_are_told_apart() {
    for colors in [["#0077FF22", "#0078FF22"], ["#FFFFFF00", "#00000000"]] {
        let harness = Harness::new_ui(move |ui| {
            ColorSwatchPicker::new(&mut Some(colors[0].to_owned()))
                .item(SwatchItem::new(colors[0]).color_name("First"))
                .item(SwatchItem::new(colors[1]).color_name("Second"))
                .show(ui);
        });
        let selected = |name: &str| {
            harness
                .get_by_role_and_label(Role::ListBoxOption, name)
                .accesskit_node()
                .is_selected()
        };
        assert_eq!(selected("First"), Some(true), "{colors:?}");
        assert_eq!(selected("Second"), Some(false), "{colors:?}");
    }
}

// RC-GRID-SIZE-PICKER-1.3: a picker shown again after it was away starts afresh, with
// `auto_focus` on its first cell.
#[test]
fn a_grid_size_picker_starts_afresh_when_shown_again() {
    let mut harness = Harness::new_ui_state(
        |ui, (shown, preview): &mut (bool, GridSize)| {
            if *shown {
                *preview = GridSizePicker::new().auto_focus(true).show(ui).preview;
            }
        },
        (true, GridSize::new(1, 1)),
    );
    harness.run();
    harness.press(Key::ArrowDown).run();
    harness.press(Key::ArrowRight).run();
    assert_eq!(harness.state().1, GridSize::new(2, 2));
    harness.state_mut().0 = false;
    harness.run_steps(4);
    harness.state_mut().0 = true;
    harness.run();
    assert_eq!(harness.state().1, GridSize::new(1, 1));
    assert!(
        harness
            .query_all_by_role(Role::Cell)
            .any(|cell| cell.is_focused())
    );
}

// RC-MASKED-TEXT-FIELD-2.3: focus leaving a composition the mask refuses commits the value the
// field keeps, not the text as composed.
#[test]
fn leaving_a_refused_composition_commits_the_value() {
    let mut harness = Harness::new_ui_state(
        |ui, (value, commits): &mut (String, Vec<String>)| {
            let edit = MaskedTextField::new("Phone", value, "aaaa-99").show(ui);
            commits.extend(edit.committed);
            let _elsewhere = ui.button("Elsewhere");
        },
        ("kant".to_owned(), Vec::new()),
    );
    harness.focus(Role::TextInput, "Phone").run();
    harness.press(Key::End).run();
    harness.event(Event::Text("7".to_owned()));
    harness.run();
    harness.event(Event::Ime(egui::ImeEvent::Preedit {
        text: "812".to_owned(),
        active_range_chars: None,
    }));
    harness.run();
    harness.focus(Role::Button, "Elsewhere").run();
    let (value, commits) = harness.state();
    assert_eq!(value, "kant7");
    assert_eq!(commits, &["kant7"]);
}

// RC-PIN-INPUT-1.1: the pin input is a group named by its label of `length` cells, 1 to 64.
#[test]
fn pin_input_cells() {
    for (length, cells) in [(6, 6), (0, 1), (100, 64)] {
        let mut harness = pin_harness("", length, |pin| pin);
        harness.run();
        harness.get_by_role_and_label(Role::Group, "Code");
        let count = harness
            .query_all_by_label_contains("Character ")
            .filter(|node| {
                node.accesskit_node()
                    .label()
                    .is_some_and(|name| name.ends_with(&format!(" of {cells}")))
            })
            .count();
        assert_eq!(count, cells, "{length} asked");
    }
}

// RC-PIN-INPUT-2.7: given a committed code, a different one offers a restore button that puts it
// back.
#[test]
fn pin_input_restores_the_committed_code() {
    let mut harness = pin_harness("123000", 6, |pin| {
        pin.committed("123456").show_restore_button(true)
    });
    harness.run();
    harness.click(Role::Button, "Restore Code").run();
    harness.run();
    assert_eq!(harness.state().value, "123456");
    assert!(!harness.shows(Role::Button, "Restore Code"));
}

/// The rectangles painted in the last frame: box, fill, stroke and corner radius.
fn swatch_rects<S>(
    harness: &Harness<'_, S>,
) -> Vec<(egui::Rect, egui::Color32, egui::Stroke, egui::CornerRadius)> {
    harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| {
            if let egui::Shape::Rect(rect) = &clipped.shape {
                Some((rect.rect, rect.fill, rect.stroke, rect.corner_radius))
            } else {
                None
            }
        })
        .collect()
}

// RC-COLOR-SWATCH-1.3: sizes xs to xl are 12, 16, 20, 24 and 32 pixel squares, rounded, with an
// inset strong border; the checkerboard's tile is 8 pixels, 6 at xs.
#[test]
fn swatch_sizes_draw_rounded_bordered_squares() {
    let sizes = [
        (SwatchSize::Xs, 12.0, 6.0),
        (SwatchSize::Sm, 16.0, 8.0),
        (SwatchSize::Md, 20.0, 8.0),
        (SwatchSize::Lg, 24.0, 8.0),
        (SwatchSize::Xl, 32.0, 8.0),
    ];
    for (size, side, tile) in sizes {
        let mut harness = Harness::new_ui(move |ui| {
            ui.add(ColorSwatch::new(None).size(size));
        });
        harness.run();
        let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
        let tokens = theme.tokens;
        let corner = match size {
            SwatchSize::Xs => tokens.radius_xs,
            SwatchSize::Sm | SwatchSize::Md | SwatchSize::Lg => tokens.radius_sm,
            SwatchSize::Xl => tokens.radius,
        };
        let swatch = harness.rect_of_label("No color");
        assert!(
            (swatch.width() - side).abs() < 0.01 && (swatch.height() - side).abs() < 0.01,
            "{size:?}: {swatch:?}"
        );
        let rects = swatch_rects(&harness);
        let border: Vec<_> = rects
            .iter()
            .filter(|rect| rect.2.width > 0.0)
            .map(|rect| (rect.0, rect.2, rect.3))
            .collect();
        assert_eq!(
            border,
            [(
                swatch,
                egui::Stroke::new(1.0, theme.border_strong()),
                egui::CornerRadius::same(corner.round() as u8)
            )],
            "{size:?}: one inset strong border"
        );
        // The checkerboard: squares of half a tile in the border color, the first one half a
        // tile in from the left on the top row.
        let squares: Vec<egui::Rect> = rects
            .iter()
            .filter(|rect| rect.1 == theme.border())
            .map(|rect| rect.0)
            .collect();
        let half = tile / 2.0;
        let first = squares.first().copied().unwrap_or(egui::Rect::NOTHING);
        assert!(
            (first.min.x - (swatch.min.x + half)).abs() < 0.01
                && (first.min.y - swatch.min.y).abs() < 0.01
                && (first.width() - half).abs() < 0.01,
            "{size:?}: the first square is {first:?} in {swatch:?}"
        );
        let expected = ((side / half).ceil() * (side / half).ceil() / 2.0).floor() as usize;
        assert_eq!(squares.len(), expected, "{size:?}: {half} px squares");
    }
}

// RC-COLOR-SWATCH-2.3: `size` sizes every swatch; an item has 2 px of padding, a 2 px ring in the
// strong border color on hover and the text color while picked, and the focus ring outside it from
// the keyboard; a disabled item is dimmed.
#[test]
fn swatch_items_ring_on_hover_pick_and_focus() {
    let mut harness = Harness::new_ui_state(
        |ui, value: &mut Option<String>| {
            let _shown = ColorSwatchPicker::new(value)
                .size(SwatchSize::Lg)
                .item(SwatchItem::new("#dc2626").color_name("Red"))
                .item(
                    SwatchItem::new("#ca8a04")
                        .color_name("Amber")
                        .disabled(true),
                )
                .item(SwatchItem::new("#2563eb").color_name("Blue"))
                .show(ui);
        },
        Some("#2563eb".to_owned()),
    );
    harness.run();
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let red = harness.rect_of_label("Red");
    let blue = harness.rect_of_label("Blue");
    assert!(
        (red.width() - 28.0).abs() < 0.01,
        "a 24 px swatch and 2 px of padding: {red:?}"
    );
    let rings = |harness: &Harness<'_, Option<String>>| -> Vec<(egui::Rect, egui::Stroke)> {
        swatch_rects(harness)
            .into_iter()
            .filter(|rect| (rect.2.width - 2.0).abs() < 0.01)
            .map(|rect| (rect.0, rect.2))
            .collect()
    };
    assert_eq!(
        rings(&harness),
        [(blue, egui::Stroke::new(2.0, theme.text()))],
        "the picked item rings in the text color"
    );
    let swatch_fill = |harness: &Harness<'_, Option<String>>, color: egui::Color32| {
        swatch_rects(harness)
            .into_iter()
            .any(|rect| rect.1 == color)
    };
    assert!(swatch_fill(
        &harness,
        egui::Color32::from_rgb(0xdc, 0x26, 0x26)
    ));
    assert!(
        !swatch_fill(&harness, egui::Color32::from_rgb(0xca, 0x8a, 0x04)),
        "the disabled swatch is dimmed"
    );
    harness.get_by_label("Red").hover();
    harness.run();
    assert_eq!(
        rings(&harness),
        [
            (red, egui::Stroke::new(2.0, theme.border_strong())),
            (blue, egui::Stroke::new(2.0, theme.text())),
        ],
        "hover rings in the strong border color"
    );
    harness.press(Key::Tab).run();
    let focus: Vec<(egui::Rect, egui::Stroke)> = swatch_rects(&harness)
        .into_iter()
        .filter(|rect| rect.2.color == theme.focus())
        .map(|rect| (rect.0, rect.2))
        .collect();
    assert_eq!(
        focus,
        [(blue.expand(1.0), egui::Stroke::new(2.0, theme.focus()))],
        "the keyboard focus ring sits outside the picked item"
    );
}

/// What a masked field with a caller's rule reported this frame.
#[derive(Default)]
struct Checked {
    value: String,
    seen: Vec<String>,
    validity: Vec<rusty_components::Validity>,
    message: Option<String>,
    complete: bool,
    commits: Vec<String>,
}

// RC-MASKED-TEXT-FIELD-1.4: a value with empty slots is invalid ("Enter the complete value.",
// pattern mismatch) before the caller's rule, which reads the raw value; `committed` reports the
// raw value and `complete` says every slot is filled.
#[test]
fn masked_incomplete_value_is_a_pattern_mismatch() {
    let mut harness = Harness::new_ui_state(
        |ui, state: &mut Checked| {
            let seen = std::cell::RefCell::new(Vec::new());
            let edit = MaskedTextField::new("Code", &mut state.value, "999-999")
                .validate(|raw| {
                    seen.borrow_mut().push(raw.to_owned());
                    if raw.starts_with('0') {
                        vec![rusty_components::Issue::error("No leading zero.")]
                    } else {
                        Vec::new()
                    }
                })
                .show(ui);
            state.seen.extend(seen.take());
            state.validity = edit
                .text
                .validation
                .issues
                .iter()
                .filter_map(|issue| issue.validity)
                .collect();
            state.message.clone_from(&edit.text.validation.message);
            state.complete = edit.complete;
            state.commits.extend(edit.committed);
            ui.add(Textarea::new(&mut String::new()).label("Other"));
        },
        Checked::default(),
    );
    harness.run();
    harness.focus(Role::TextInput, "Code").run();
    for character in "123".chars() {
        harness
            .input_mut()
            .events
            .push(Event::Text(character.to_string()));
        harness.run();
        harness.run();
    }
    assert_eq!(
        harness.state().message.as_deref(),
        Some("Enter the complete value.")
    );
    assert_eq!(
        harness.state().validity,
        [rusty_components::Validity::PatternMismatch]
    );
    assert!(!harness.state().complete);
    assert!(
        harness.state().seen.iter().all(String::is_empty),
        "the caller's rule never sees a partly filled value: {:?}",
        harness.state().seen
    );
    harness.state_mut().seen.clear();
    for character in "456".chars() {
        harness
            .input_mut()
            .events
            .push(Event::Text(character.to_string()));
        harness.run();
        harness.run();
    }
    assert!(harness.state().complete);
    assert_eq!(harness.state().message, None);
    assert!(
        harness.state().seen.iter().all(|raw| raw == "123456"),
        "the rule reads the raw value: {:?}",
        harness.state().seen
    );
    assert!(
        harness.state().seen.iter().any(|raw| raw == "123456"),
        "the rule ran on the whole code"
    );
    harness.focus_label("Other").run();
    harness.run();
    assert_eq!(harness.state().commits, ["123456"]);
}

// RC-PIN-INPUT-1.9: `separators` puts a decorative dash between groups of cells. Reference: cells
// a step taller than the field's controls, 6 apart, a 10 by 2 muted dash. Shadcn: square cells
// sharing their borders, a focused cell drawn over its neighbours, a 9 by 1.5 dash in the text
// color.
#[test]
fn pin_separators_draw_a_dash_between_groups() {
    for flavor in [rusty_theme::Flavor::Reference, rusty_theme::Flavor::Shadcn] {
        let mut harness = pin_harness("", 6, |pin| pin.separators(&[3]));
        rusty_theme::set_flavor(&harness.ctx, flavor);
        harness.run();
        harness.run();
        let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
        let control = theme.tokens.control_height_md;
        let cells: Vec<egui::Rect> = (1..=6)
            .map(|position| harness.rect_of_label(&cell(6, position)))
            .collect();
        let shadcn = flavor == rusty_theme::Flavor::Shadcn;
        let (size, gap, between, dash, color) = if shadcn {
            (
                egui::vec2(control, control),
                0.0,
                32.0,
                egui::vec2(9.0, 1.5),
                theme.text(),
            )
        } else {
            (
                egui::vec2(control + 4.0, control + 8.0),
                6.0,
                6.0 + 16.0,
                egui::vec2(10.0, 2.0),
                theme.muted(),
            )
        };
        for (index, pair) in cells.windows(2).enumerate() {
            assert!(
                (pair[0].size() - size).length() < 0.01,
                "{flavor:?}: cell {} is {:?}",
                index + 1,
                pair[0].size()
            );
            let expected = if index == 2 { between } else { gap };
            assert!(
                (pair[1].left() - pair[0].right() - expected).abs() < 0.01,
                "{flavor:?}: {} px after cell {}",
                pair[1].left() - pair[0].right(),
                index + 1
            );
        }
        let dashes: Vec<egui::Rect> = painted_rects(&harness.output().shapes)
            .into_iter()
            .filter(|rect| rect.fill == color && rect.rect.height() < 3.0)
            .map(|rect| rect.rect)
            .collect();
        assert_eq!(dashes.len(), 1, "{flavor:?}: one dash: {dashes:?}");
        assert!(
            (dashes[0].size() - dash).length() < 0.01,
            "{flavor:?}: {dashes:?}"
        );
        assert!(
            (dashes[0].center().y - cells[2].center().y).abs() < 0.01
                && dashes[0].left() > cells[2].right()
                && dashes[0].right() < cells[3].left(),
            "{flavor:?}: the dash sits between the groups: {dashes:?}"
        );
        if shadcn {
            // Clicking an empty code focuses its first cell; the ring is drawn over the second.
            focus_cell(&mut harness, 6, 2);
            let Some(focused) = (1..=6).find_map(|position| {
                let name = cell(6, position);
                let node = harness.get_by_label(&name);
                node.is_focused().then(|| node.rect())
            }) else {
                panic!("a cell takes focus");
            };
            let last = painted_rects(&harness.output().shapes)
                .into_iter()
                .rfind(|rect| rect.stroke.width > 0.0 && rect.rect.intersects(focused.shrink(3.0)))
                .map(|rect| rect.rect);
            assert!(
                last.is_some_and(|rect| (rect.center().x - focused.center().x).abs() < 1.0),
                "the focused cell is drawn over its neighbours: {last:?} vs {focused:?}"
            );
        }
    }
}

// RC-MASKED-TEXT-FIELD-1.2: showing a value never changes it, whether the mask reads it whole or
// not; an edit writes what the mask kept.
#[test]
fn showing_a_masked_value_keeps_it() {
    for (value, mask) in [
        ("+1 (555) 123-4567", "(999) 999-9999"),
        ("twenty", "99"),
        ("AB-1234 (old)", "AA-9999"),
        ("(555) 123-4567", "(999) 999-9999"),
    ] {
        let mut harness = masked_harness(value, mask);
        harness.run();
        assert_eq!(harness.state().value, value, "shown");
        harness.focus(Role::TextInput, "Phone").run();
        harness.focus_label("Other").run();
        harness.run();
        assert_eq!(harness.state().value, value, "visited");
        assert_eq!(harness.state().commits, Vec::<String>::new());
    }
    let mut harness = masked_harness("(555) 123-4567", "(999) 999-9999");
    harness.focus(Role::TextInput, "Phone").run();
    harness.press(Key::End).run();
    harness.press(Key::Backspace).run();
    assert_eq!(harness.state().value, "555123456");
}

/// A picker of up to `max` rows and columns, with its last answer.
fn sized_picker(max: usize) -> Harness<'static, (usize, GridSize, Option<GridSize>)> {
    let mut harness = Harness::new_ui_state(
        |ui, (max, preview, selected): &mut (usize, GridSize, Option<GridSize>)| {
            let response = GridSizePicker::new().max(*max, *max).show(ui);
            *preview = response.preview;
            *selected = selected.or(response.selected);
        },
        (max, GridSize::new(1, 1), None),
    );
    harness.run();
    harness
}

// RC-GRID-SIZE-PICKER-2.1: the keys move the preview also while the pointer rests on the grid, so
// that Enter gives the size shown.
#[test]
fn a_resting_pointer_leaves_the_grid_preview_to_the_keys() {
    let mut harness = sized_picker(8);
    let first = harness.get_all_by_role(Role::Cell).next();
    first.expect("the first cell").focus();
    harness.run();
    let rested = harness.rect_of(Role::Cell, "3 rows by 3 columns").center();
    harness.hover_at(rested);
    harness.run();
    assert_eq!(harness.state().1, GridSize::new(3, 3));
    harness.press(Key::ArrowRight).run();
    harness.press(Key::ArrowRight).run();
    assert_eq!(harness.state().1, GridSize::new(1, 3));
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().2, Some(GridSize::new(1, 3)));
}

// RC-GRID-SIZE-PICKER-2.1: bounds that shrink past the focused cell take its focus to the last cell
// left, and give none to a picker without it.
#[test]
fn shrinking_bounds_keep_the_grid_focus() {
    for holds in [true, false] {
        let mut harness = sized_picker(8);
        let first = harness.get_all_by_role(Role::Cell).next();
        first.expect("the first cell").focus();
        harness.run();
        for key in [Key::ArrowDown, Key::ArrowRight] {
            for _ in 0..5 {
                harness.press(key).run();
            }
        }
        assert!(harness.has_focus(Role::Cell, "6 rows by 6 columns"));
        if !holds {
            harness.ctx.memory_mut(|memory| {
                if let Some(id) = memory.focused() {
                    memory.surrender_focus(id);
                }
            });
            harness.run();
        }
        harness.state_mut().0 = 3;
        harness.run();
        assert_eq!(harness.has_focus(Role::Cell, "3 rows by 3 columns"), holds);
    }
}

/// Sends `events` in one frame.
fn send_together(harness: &mut Harness<'_, Pin>, events: impl IntoIterator<Item = Event>) {
    harness.input_mut().events.extend(events);
    harness.run();
}

// RC-PIN-INPUT-2.11, RC-PIN-INPUT-2.1, RC-PIN-INPUT-2.2: a slow frame that brings several keys, a
// scanner's or a fast reader's, loses none of them.
#[test]
fn every_key_of_a_frame_finds_its_cell() {
    let typed = ["1", "2", "3"].map(|digit| Event::Text(digit.to_owned()));
    let mut harness = pin_harness("", 6, |pin| pin);
    focus_cell(&mut harness, 6, 1);
    send_together(&mut harness, typed);
    assert_eq!(harness.state().value, "123");
    assert!(is_focused(&harness, &cell(6, 4)));

    let pressed = |key| key_event(key, egui::Modifiers::NONE);
    let mut harness = pin_harness("1234", 4, |pin| pin);
    focus_cell(&mut harness, 4, 4);
    send_together(&mut harness, [Key::Backspace; 3].map(pressed));
    assert_eq!(harness.state().value, "1");

    let mut harness = pin_harness("1234", 4, |pin| pin);
    focus_cell(&mut harness, 4, 1);
    send_together(&mut harness, [Key::ArrowRight; 2].map(pressed));
    assert!(is_focused(&harness, &cell(4, 3)));
}

// RC-PIN-INPUT-2.5, RC-FOCUS-1.4: a held Enter completes a full code once.
#[test]
fn a_held_enter_completes_once() {
    let mut harness = pin_harness("1234", 4, |pin| pin);
    focus_cell(&mut harness, 4, 4);
    for repeat in [false, true, true, true] {
        send(
            &mut harness,
            Event::Key {
                key: Key::Enter,
                physical_key: None,
                pressed: true,
                repeat,
                modifiers: egui::Modifiers::NONE,
            },
        );
    }
    assert_eq!(harness.state().completions, ["1234"]);
}

// RC-PIN-INPUT-1.2, RC-PIN-INPUT-1.7: assistive technology fills a code through its first cell; a cell that
// cannot be edited does not offer it.
#[test]
fn assistive_technology_fills_a_code() {
    use egui::accesskit::{Action, ActionData, ActionRequest};
    let set = |harness: &mut Harness<'_, Pin>, text: &str| {
        let first = cell(4, 1);
        let node = harness.get_by_label(&first).accesskit_node();
        let offered = node.data().supports_action(Action::SetValue);
        let (target_node, target_tree) = node.locate();
        let request = ActionRequest {
            action: Action::SetValue,
            target_node,
            target_tree,
            data: Some(ActionData::Value(text.into())),
        };
        send(harness, Event::AccessKitActionRequest(request));
        offered
    };
    let mut harness = pin_harness("", 4, |pin| pin);
    harness.run();
    assert!(set(&mut harness, "4821"));
    assert_eq!(harness.state().value, "4821");
    assert_eq!(harness.state().completions, ["4821"]);

    let mut harness = pin_harness("12", 4, |pin| pin.read_only(true));
    harness.run();
    assert!(!set(&mut harness, "4821"));
    assert_eq!(harness.state().value, "12");
}
