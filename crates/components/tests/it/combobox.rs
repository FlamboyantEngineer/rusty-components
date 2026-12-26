//! Behaviour of the combobox and the combobox field, driven through their accessibility tree by
//! role and label, with keys and clicks as a user would.

use egui::{Event, ImeEvent, Key, Modifiers, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    Combobox, ComboboxChangeReason, ComboboxField, ComboboxInputChangeReason,
    ComboboxOpenChangeReason, PickerEntry, PickerOption, PickerSection, ValidationStatus,
    filter_picker_entries,
};

use super::drawing::painted_rects;
use super::support::{Drive as _, fruits, names_of, preedit};

#[derive(Default)]
struct Picks {
    value: Option<String>,
    values: Vec<String>,
    changes: Vec<ComboboxChangeReason>,
    inputs: Vec<ComboboxInputChangeReason>,
    opens: Vec<(bool, ComboboxOpenChangeReason)>,
    created: Vec<String>,
    text: String,
    open: bool,
    status: ValidationStatus,
}

fn record(picks: &mut Picks, response: &rusty_components::ComboboxResponse) {
    picks.changes.extend(response.changed);
    picks.inputs.extend(response.input_changed);
    picks.opens.extend(response.open_changed);
    picks.created.extend(response.created.clone());
    picks.text.clone_from(&response.input);
    picks.open = response.open;
}

fn single(build: impl Fn(Combobox<'_>) -> Combobox<'_> + 'static) -> Harness<'static, Picks> {
    Harness::new_ui_state(
        move |ui, picks: &mut Picks| {
            let response = build(
                Combobox::single("fruit", &mut picks.value)
                    .label("Fruit")
                    .default_items(fruits()),
            )
            .show(ui);
            record(picks, &response);
        },
        Picks::default(),
    )
}

fn type_into(harness: &mut Harness<'_, Picks>, text: &str) {
    harness.focus(Role::EditableComboBox, "Fruit").run();
    harness.type_in(Role::EditableComboBox, "Fruit", text).run();
}

// RC-COMBOBOX-1.1, RC-COMBOBOX-2.2: the input is a combobox named by its label; typing opens a
// list of the options whose labels contain the text, ignoring case.
#[test]
fn typing_filters_the_options() {
    let mut harness = single(|combobox| combobox);
    let input = harness.get_by_role_and_label(Role::EditableComboBox, "Fruit");
    assert_eq!(input.accesskit_node().data().is_expanded(), Some(false));
    type_into(&mut harness, "AP");
    assert_eq!(
        names_of(&harness, Role::ListBoxOption),
        ["Apple", "Apricot"]
    );
    let input = harness.get_by_role_and_label(Role::EditableComboBox, "Fruit");
    assert_eq!(input.accesskit_node().data().is_expanded(), Some(true));
    assert_eq!(
        harness.state().opens,
        [(true, ComboboxOpenChangeReason::Input)]
    );
}

// RC-COMBOBOX-2.4, RC-COMBOBOX-6.2: the arrow keys move the highlight past disabled options and
// Enter picks it: onChange, then the list closes, then the label is written.
#[test]
fn arrows_and_enter_pick_an_option() {
    let mut harness = single(|combobox| combobox);
    type_into(&mut harness, "e");
    assert_eq!(
        names_of(&harness, Role::ListBoxOption),
        ["Apple", "Cherry", "Pear", "Quince"]
    );
    harness.press(Key::ArrowDown).run();
    harness.press(Key::ArrowDown).run();
    harness.press(Key::ArrowDown).run();
    harness.press(Key::ArrowDown).run();
    harness.press(Key::Enter).run();
    let picks = harness.state();
    assert_eq!(picks.value.as_deref(), Some("pear"));
    assert_eq!(picks.text, "Pear");
    assert!(!picks.open);
    assert_eq!(picks.changes, [ComboboxChangeReason::Select]);
    assert_eq!(
        picks.opens,
        [
            (true, ComboboxOpenChangeReason::Input),
            (false, ComboboxOpenChangeReason::Select)
        ]
    );
    assert_eq!(picks.inputs.last(), Some(&ComboboxInputChangeReason::Sync));
}

// RC-COMBOBOX-2.4: a press on an option picks it.
#[test]
fn a_press_picks_an_option() {
    let mut harness = single(|combobox| combobox);
    type_into(&mut harness, "ban");
    harness.click(Role::ListBoxOption, "Banana").run();
    assert_eq!(harness.state().value.as_deref(), Some("banana"));
    assert_eq!(harness.state().text, "Banana");
}

// RC-COMBOBOX-2.5: without custom values, Escape puts back the chosen label; with them, the typed
// text stays and no option is chosen.
#[test]
fn escape_reverts_or_keeps_the_text() {
    let mut harness = single(|combobox| combobox);
    type_into(&mut harness, "che");
    harness.press(Key::Escape).run();
    assert_eq!(harness.state().text, "");
    assert!(!harness.state().open);

    let mut harness = single(|combobox| combobox.allows_custom_value(true));
    type_into(&mut harness, "Durian");
    harness.press(Key::Escape).run();
    assert_eq!(harness.state().text, "Durian");
    assert_eq!(harness.state().value, None);
}

// RC-COMBOBOX-2.6, RC-COMBOBOX-5.4: an empty list says so.
#[test]
fn empty_list_says_no_results() {
    let mut harness = single(|combobox| combobox);
    type_into(&mut harness, "zz");
    harness.get_by_label("No results");
    let mut harness = single(|combobox| combobox.empty_state("Nothing grows here"));
    type_into(&mut harness, "zz");
    harness.get_by_label("Nothing grows here");
}

// RC-COMBOBOX-1.4: the clear button empties the text and the value.
#[test]
fn clear_button_empties_the_value() {
    let mut harness = single(|combobox| combobox);
    type_into(&mut harness, "mango");
    harness.press(Key::ArrowDown).run();
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().value.as_deref(), Some("mango"));
    harness.click(Role::Button, "Clear").run();
    assert_eq!(harness.state().value, None);
    assert_eq!(harness.state().text, "");
    assert_eq!(
        harness.state().changes.last(),
        Some(&ComboboxChangeReason::Clear)
    );
    assert_eq!(
        harness.state().inputs.last(),
        Some(&ComboboxInputChangeReason::Clear)
    );
}

// RC-COMBOBOX-2.3: the list button opens the list with every option.
#[test]
fn list_button_opens_every_option() {
    let mut harness = single(|combobox| combobox);
    harness.click(Role::Button, "Show suggestions").run();
    assert_eq!(names_of(&harness, Role::ListBoxOption).len(), 7);
    assert_eq!(
        harness.state().opens,
        [(true, ComboboxOpenChangeReason::Manual)]
    );
}

// RC-COMBOBOX-1.3: a disabled combobox opens nothing.
#[test]
fn disabled_combobox_stays_closed() {
    let mut harness = single(|combobox| combobox.enabled(false));
    harness.click(Role::Button, "Show suggestions").run();
    assert_eq!(
        names_of(&harness, Role::ListBoxOption),
        Vec::<String>::new()
    );
}

// RC-COMBOBOX-3.2: the add row offers typed text no option has, and reports it.
#[test]
fn add_row_reports_new_text() {
    let mut harness = single(|combobox| combobox.allows_create(true));
    type_into(&mut harness, "apple");
    assert!(!harness.shows_label("Add “apple”"));
    let mut harness = single(|combobox| combobox.allows_create(true));
    type_into(&mut harness, "Kiwi");
    harness.click_label("Add “Kiwi”").run();
    assert_eq!(harness.state().created, ["Kiwi"]);
    assert!(!harness.state().open);
}

// RC-COMBOBOX-3.3: auto highlight lets Enter pick the first match.
#[test]
fn auto_highlight_picks_the_first_match() {
    let mut harness = single(|combobox| combobox.auto_highlight(true));
    type_into(&mut harness, "an");
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().value.as_deref(), Some("banana"));
}

// RC-COMBOBOX-3.4: inline completion fills in the first label that starts with the text.
#[test]
fn inline_completion_fills_the_label() {
    let mut harness = single(|combobox| combobox.completes_inline(true));
    type_into(&mut harness, "ma");
    assert_eq!(harness.state().text, "mango");
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().value.as_deref(), Some("mango"));
    assert_eq!(harness.state().text, "Mango");
}

// RC-COMBOBOX-3.1: a multiple combobox toggles options, keeps the list open, shows chips and
// removes one with its button.
#[test]
fn multiple_combobox_shows_chips() {
    let mut harness = Harness::new_ui_state(
        |ui, picks: &mut Picks| {
            let response = Combobox::multiple("fruits", &mut picks.values)
                .label("Fruit")
                .default_items(fruits())
                .show(ui);
            record(picks, &response);
        },
        Picks {
            values: vec!["pear".to_owned()],
            ..Picks::default()
        },
    );
    harness.run();
    harness.get_by_label("Pear");
    type_into(&mut harness, "ch");
    harness.press(Key::ArrowDown).run();
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().values, ["pear", "cherry"]);
    assert!(harness.state().open);
    assert_eq!(harness.state().changes, [ComboboxChangeReason::Select]);
    harness.click(Role::Button, "Remove Pear").run();
    assert_eq!(harness.state().values, ["cherry"]);
    assert_eq!(
        harness.state().changes.last(),
        Some(&ComboboxChangeReason::Remove)
    );
}

// RC-COMBOBOX-2.1: sections head their options.
#[test]
fn sections_head_their_options() {
    let mut harness = Harness::new_ui_state(
        |ui, picks: &mut Picks| {
            let entries: Vec<PickerEntry> = vec![
                PickerSection::new("trees", [PickerOption::new("fig", "Fig")])
                    .label("Trees")
                    .into(),
                PickerSection::new("herbs", [PickerOption::new("mint", "Mint")])
                    .label("Herbs")
                    .into(),
            ];
            let response = Combobox::single("plant", &mut picks.value)
                .label("Fruit")
                .default_items(entries)
                .show(ui);
            record(picks, &response);
        },
        Picks::default(),
    );
    type_into(&mut harness, "i");
    harness.get_by_role_and_label(Role::Heading, "Trees");
    harness.get_by_role_and_label(Role::Heading, "Herbs");
    type_into(&mut harness, "g");
    assert!(!harness.shows(Role::Heading, "Herbs"));
}

// RC-COMBOBOX-3.7: known options name a saved value the suggestions do not list.
#[test]
fn known_options_name_a_saved_value() {
    let mut harness = Harness::new_ui_state(
        |ui, picks: &mut Picks| {
            let response = Combobox::single("saved", &mut picks.value)
                .label("Fruit")
                .items(Vec::<PickerEntry>::new())
                .known_options([PickerOption::new("lime", "Lime")])
                .show(ui);
            record(picks, &response);
        },
        Picks {
            value: Some("lime".to_owned()),
            ..Picks::default()
        },
    );
    harness.run();
    assert_eq!(harness.state().text, "Lime");
}

// RC-COMBOBOX-8.1: the field's label names the combobox, and a required field left empty is
// invalid once left.
#[test]
fn field_validates_a_required_value() {
    let mut harness = Harness::new_ui_state(
        |ui, picks: &mut Picks| {
            let response = ComboboxField::new(
                "Fruit",
                Combobox::single("field", &mut picks.value).default_items(fruits()),
            )
            .required(true)
            .validation_mode(rusty_components::ValidationMode::Blur)
            .show(ui);
            picks.status = response.validation.status;
            record(picks, &response.combobox);
        },
        Picks::default(),
    );
    harness.run();
    assert_eq!(harness.state().status, ValidationStatus::Valid);
    type_into(&mut harness, "x");
    harness.press(Key::Escape).run();
    assert_eq!(harness.state().status, ValidationStatus::Invalid);
    harness.get_by_label("A value is required.");
}

/// A combobox `Fruit` of the given options, each its own id.
fn completing(labels: &'static [&'static str]) -> Harness<'static, Picks> {
    single(move |combobox| {
        combobox
            .default_items(labels.iter().map(|label| PickerOption::new(*label, *label)))
            .completes_inline(true)
    })
}

// RC-COMBOBOX-3.4: every letter typed over the completion completes again; a deletion does not.
#[test]
fn inline_completion_follows_every_key() {
    let mut harness = completing(&["Mango"]);
    for key in ["m", "a", "n", "g"] {
        type_into(&mut harness, key);
        assert_eq!(harness.state().text.to_lowercase(), "mango", "after {key}");
    }
    harness.press(Key::Backspace).run();
    assert_eq!(harness.state().text, "mang");
    harness.press(Key::Backspace).run();
    assert_eq!(harness.state().text, "man");
}

// RC-COMBOBOX-3.4: text being composed is left alone and completes once it is committed.
#[test]
fn inline_completion_waits_for_a_composition() {
    let mut harness = completing(&["kiwi"]);
    harness.focus(Role::EditableComboBox, "Fruit").run();
    for composed in ["k", "ki", "kiw"] {
        harness.event(preedit(composed));
        harness.run();
        assert_eq!(harness.state().text, composed);
    }
    harness.event(Event::Ime(ImeEvent::Commit("kiw".to_owned())));
    harness.run();
    assert_eq!(harness.state().text, "kiwi");
    type_into(&mut harness, "x");
    assert_eq!(harness.state().text, "kiwx");
}

// RC-COMBOBOX-3.4: the added part is the rest of the label after the letters typed, and an option
// with nothing to add gives way to a longer one.
#[test]
fn inline_completion_adds_the_rest_of_the_label() {
    let mut harness = completing(&["Go", "Google"]);
    type_into(&mut harness, "go");
    assert_eq!(harness.state().text, "google");
    // The caller filters: spaces, separators and accents reach the completion as they are.
    for (label, typed, text) in [
        ("Apple", "a ", "a "),
        ("Top-level", "top l", "top l"),
        ("E\u{301}clair", "é", "éclair"),
        ("Éclair", "e\u{301}c", "e\u{301}clair"),
        ("Go", "go", "go"),
    ] {
        let mut harness = single(move |combobox| {
            combobox
                .items([PickerOption::new("only", label)])
                .completes_inline(true)
        });
        type_into(&mut harness, typed);
        assert_eq!(harness.state().text, text, "{typed:?} over {label}");
    }
}

// RC-COMBOBOX-2.2: plain letters find accented labels, however either is composed; separators
// count as typed.
#[test]
fn typing_ignores_accents() {
    let labels = ["José", "Jose\u{301}phine", "Top-level"];
    let finds = |text: &str| -> Vec<String> {
        let entries = labels.map(|label| PickerOption::new(label, label).into());
        filter_picker_entries(&entries, text)
            .iter()
            .map(|entry| match entry {
                PickerEntry::Option(option) => option.id.clone(),
                PickerEntry::Section(section) => section.id.clone(),
            })
            .collect()
    };
    for text in ["jose", "JOSÉ", "jose\u{301}"] {
        assert_eq!(finds(text), labels[..2], "{text}");
    }
    assert_eq!(finds("top-"), ["Top-level"]);
    assert_eq!(finds("top level"), Vec::<String>::new());
}

// RC-COMBOBOX-3.2: a separator makes another label, so it can be added.
#[test]
fn add_row_offers_a_label_with_another_separator() {
    for (typed, offered) in [("top level", true), ("a-b", true), ("TOP-LEVEL", false)] {
        let mut harness = single(|combobox| {
            combobox
                .default_items([
                    PickerOption::new("t", "Top-level"),
                    PickerOption::new("ab", "a_b"),
                ])
                .allows_create(true)
        });
        type_into(&mut harness, typed);
        let add = format!("Add “{typed}”");
        assert_eq!(harness.shows_label(&add), offered, "{typed}");
    }
}

/// A harness holding `value`, with something else to focus.
fn holding(
    value: &str,
    build: impl Fn(Combobox<'_>) -> Combobox<'_> + 'static,
) -> Harness<'static, Picks> {
    let mut harness = single(build);
    harness.state_mut().value = Some(value.to_owned());
    harness.run();
    harness
}

/// Replaces the input's text by `text`.
fn retype(harness: &mut Harness<'_, Picks>, text: &str) {
    harness.focus(Role::EditableComboBox, "Fruit").run();
    harness.press_with(Modifiers::COMMAND, Key::A).run();
    type_into(harness, text);
}

// RC-COMBOBOX-2.5: text of the reader's own takes the place of the chosen option.
#[test]
fn custom_text_replaces_the_choice() {
    for key in [Key::Tab, Key::Enter, Key::Escape] {
        let mut harness = holding("mango", |combobox| combobox.allows_custom_value(true));
        assert_eq!(harness.state().text, "Mango");
        retype(&mut harness, "zz");
        harness.press(key).run();
        harness.run();
        assert_eq!(harness.state().text, "zz", "{key:?}");
        assert_eq!(harness.state().value, None, "{key:?}");
        assert_eq!(harness.state().changes, [ComboboxChangeReason::Clear]);
    }
    // The chosen label typed again keeps the choice.
    let mut harness = holding("mango", |combobox| combobox.allows_custom_value(true));
    retype(&mut harness, "Mango");
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().value.as_deref(), Some("mango"));
    assert_eq!(harness.state().changes, []);
}

/// The option the focused input points at, which assistive technology reads as focused.
fn highlighted(harness: &Harness<'_, Picks>) -> Option<String> {
    harness
        .query_all_by_role(Role::ListBoxOption)
        .find(|node| node.accesskit_node().is_focused())
        .and_then(|node| node.accesskit_node().label())
}

// RC-COMBOBOX-2.3: opened without typing, the list starts at the chosen option, in view.
#[test]
fn opening_shows_the_chosen_option() {
    fn build(combobox: Combobox<'_>) -> Combobox<'_> {
        let options = (0..40).map(|at| PickerOption::new(format!("o{at}"), format!("Item {at}")));
        combobox.default_items(options)
    }
    let mut harness = holding("o30", build);
    harness.click(Role::Button, "Show suggestions").run();
    harness.run();
    assert_eq!(highlighted(&harness).as_deref(), Some("Item 30"));
    let input = harness.rect_of(Role::EditableComboBox, "Fruit");
    let row = harness.rect_of(Role::ListBoxOption, "Item 30");
    // The list scrolls within 320 px below the field.
    assert!(row.top() > input.bottom(), "{row:?} below {input:?}");
    assert!(
        row.bottom() < input.bottom() + 340.0,
        "{row:?} below {input:?}"
    );
    harness.press(Key::ArrowDown).run();
    assert_eq!(highlighted(&harness).as_deref(), Some("Item 31"));

    let mut harness = holding("o30", build);
    harness.focus(Role::EditableComboBox, "Fruit").run();
    harness.press(Key::ArrowDown).run();
    assert_eq!(highlighted(&harness).as_deref(), Some("Item 30"));
}

// RC-COMBOBOX-3.1: an id stored twice goes with one pick.
#[test]
fn a_repeated_id_is_switched_off_at_once() {
    let mut harness = Harness::new_ui_state(
        |ui, picks: &mut Picks| {
            let response = Combobox::multiple("fruits", &mut picks.values)
                .label("Fruit")
                .default_items(fruits())
                .show(ui);
            record(picks, &response);
        },
        Picks {
            values: ["pear", "apple", "pear", "apple"].map(str::to_owned).into(),
            ..Picks::default()
        },
    );
    harness.run();
    type_into(&mut harness, "pear");
    harness.press(Key::ArrowDown).run();
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().values, ["apple"]);
}

// RC-COMBOBOX-2.7: the list floats 4 px below the field at the field's width, in the raised panel
// with the border and shadow, and scrolls within 320 px.
#[test]
fn the_list_floats_under_the_field_in_a_raised_panel() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(500.0, 800.0))
        .build_ui_state(
            |ui, picks: &mut Picks| {
                let many: Vec<PickerOption> = (0..40)
                    .map(|index| PickerOption::new(format!("o{index}"), format!("Option {index}")))
                    .collect();
                // Away from the window's edge, which the list keeps its distance from.
                egui::Frame::new().inner_margin(40).show(ui, |ui| {
                    let response = Combobox::single("many", &mut picks.value)
                        .label("Fruit")
                        .default_items(many)
                        .show(ui);
                    record(picks, &response);
                });
            },
            Picks::default(),
        );
    harness.run();
    harness.click(Role::Button, "Show suggestions").run();
    harness.run();
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let input = harness.rect_of(Role::EditableComboBox, "Fruit");
    let rects = painted_rects(&harness.output().shapes);
    let field = rects
        .iter()
        .filter(|rect| rect.stroke.width > 0.0 && rect.rect.contains_rect(input))
        .map(|rect| rect.rect)
        .min_by(|a, b| a.area().total_cmp(&b.area()))
        .unwrap_or(egui::Rect::NOTHING);
    let panel = rects
        .iter()
        .find(|rect| rect.fill == theme.raised() && rect.rect.top() > field.bottom())
        .cloned();
    let Some(panel) = panel else {
        panic!("a raised panel under {field:?}: {rects:?}");
    };
    assert!(
        (panel.rect.top() - field.bottom() - 4.0).abs() < 0.5,
        "4 px below the field: {:?} under {field:?}",
        panel.rect
    );
    assert!(
        (panel.rect.left() - field.left()).abs() < 0.5,
        "{:?} under {field:?}, input {input:?}",
        panel.rect
    );
    assert!(
        (panel.rect.width() - field.width()).abs() < 0.5,
        "the field's width"
    );
    assert_eq!(panel.stroke, egui::Stroke::new(1.0, theme.border()));
    assert!(
        rects
            .iter()
            .any(|rect| rect.blur_width > 0.0 && rect.rect.intersects(panel.rect)),
        "the panel casts its shadow"
    );
    assert!(
        // The list scrolls inside the panel's 1 px border.
        (panel.rect.height() - 2.0 - 320.0).abs() < 0.5,
        "it scrolls within 320 px: {:?}",
        panel.rect
    );
}

// RC-COMBOBOX-3.5: a chip draws its option's icon before its label.
#[test]
fn a_chip_draws_its_options_icon_before_its_label() {
    let mut harness = Harness::new_ui_state(
        |ui, picks: &mut Picks| {
            let response = Combobox::multiple("weather", &mut picks.values)
                .label("Weather")
                .default_items([
                    PickerOption::new("sun", "Sunny").icon(rusty_components::Glyph::Sun),
                    PickerOption::new("rain", "Rainy"),
                ])
                .show(ui);
            record(picks, &response);
        },
        Picks {
            values: vec!["sun".to_owned()],
            ..Picks::default()
        },
    );
    harness.run();
    harness.run();
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let chip = harness.rect_of(Role::Label, "Sunny");
    let label = crate::drawing::painted_text(&harness, "Sunny").rect;
    let before_label: Vec<egui::epaint::ClippedShape> = harness
        .output()
        .shapes
        .iter()
        .filter(|clipped| {
            let bounds = clipped.shape.visual_bounding_rect();
            chip.contains_rect(bounds) && bounds.right() <= label.left() + 0.5
        })
        .cloned()
        .collect();
    crate::drawing::assert_draws_glyph(
        &crate::drawing::outline(&before_label, theme.muted()),
        rusty_components::Glyph::Sun,
        14.0,
        theme.muted(),
        "the chip's icon",
    );
    assert!(
        crate::drawing::painted_texts(&harness)
            .iter()
            .all(|text| text.text != "Rainy"),
        "an option without a chip draws nothing"
    );
}

// RC-COMBOBOX-2.6: a list whose options are all disabled is not an empty one: it opens and shows
// them.
#[test]
fn a_list_of_disabled_options_is_not_empty() {
    let mut harness = Harness::new_ui_state(
        |ui, value: &mut Option<String>| {
            let quince = PickerOption::new("a", "Quince").disabled(true);
            let _ = Combobox::single("fruit", value)
                .label("Fruit")
                .items([quince])
                .allows_empty_collection(false)
                .show(ui);
        },
        None,
    );
    harness.run();
    harness.click_label("Show suggestions").run();
    assert!(harness.shows_label("Quince"));
    assert!(!harness.shows_label("No results"));
}

// RC-COMBOBOX-1.3: a read-only combobox takes focus, so its text can be copied, and changes nothing.
#[test]
fn a_read_only_combobox_takes_focus_and_keeps_its_text() {
    let mut harness = single(|combobox| combobox.read_only(true));
    harness.state_mut().value = Some("pear".to_owned());
    harness.run();
    harness.focus(Role::EditableComboBox, "Fruit").run();
    let input = harness.get_by_role_and_label(Role::EditableComboBox, "Fruit");
    assert!(input.is_focused());
    harness.press_with(Modifiers::COMMAND, Key::A).run();
    harness.event(Event::Copy);
    harness.step();
    let copied =
        harness.output().platform_output.commands.iter().any(
            |command| matches!(command, egui::OutputCommand::CopyText(text) if text == "Pear"),
        );
    assert!(copied, "the text cannot be copied");
    for event in [Event::Text("x".to_owned()), Event::Paste("fig".to_owned())] {
        harness.event(event);
        harness.run();
    }
    harness.key_press(Key::Backspace);
    harness.key_press(Key::ArrowDown);
    harness.press(Key::Enter).run();
    let picks = harness.state();
    assert_eq!(picks.text, "Pear");
    assert_eq!(picks.value.as_deref(), Some("pear"));
    assert!(picks.changes.is_empty() && picks.opens.is_empty() && !picks.open);
}

/// A combobox whose enabled and read-only state the test sets.
#[derive(Default)]
struct Locked {
    picks: Picks,
    disabled: bool,
    read_only: bool,
}

fn lockable(trigger: rusty_components::MenuTrigger) -> Harness<'static, Locked> {
    let mut harness = Harness::new_ui_state(
        move |ui, locked: &mut Locked| {
            let response = Combobox::single("fruit", &mut locked.picks.value)
                .label("Fruit")
                .default_items(fruits())
                .menu_trigger(trigger)
                .enabled(!locked.disabled)
                .read_only(locked.read_only)
                .show(ui);
            record(&mut locked.picks, &response);
        },
        Locked::default(),
    );
    harness.run();
    harness
}

/// The smallest stroked frame painted around `inner`.
fn frame_around<S>(harness: &Harness<'_, S>, inner: egui::Rect) -> egui::Rect {
    painted_rects(&harness.output().shapes)
        .into_iter()
        .filter(|rect| rect.stroke.width > 0.0)
        .map(|rect| rect.rect)
        .filter(|frame| frame.contains(inner.center()) && frame.width() >= inner.width())
        .min_by(|a, b| a.area().total_cmp(&b.area()))
        .unwrap_or(inner)
}

// RC-COMBOBOX-1.2: `size` sets the frame's height and the type; the default width is 240 px and
// `width` changes it.
#[test]
fn rc_combobox_1_2_size_and_width() {
    use rusty_components::Size;
    let frame = |size: Option<Size>, width: Option<f32>| {
        let mut harness = Harness::new_ui_state(
            move |ui, picks: &mut Picks| {
                let mut combobox = Combobox::single("fruit", &mut picks.value)
                    .label("Fruit")
                    .default_items(fruits());
                if let Some(size) = size {
                    combobox = combobox.size(size);
                }
                if let Some(width) = width {
                    combobox = combobox.width(width);
                }
                let response = combobox.show(ui);
                record(picks, &response);
            },
            Picks::default(),
        );
        harness.run();
        let tokens = rusty_components::Theme::of_ctx(&harness.ctx).tokens;
        let input = harness.rect_of(Role::EditableComboBox, "Fruit");
        (frame_around(&harness, input), tokens)
    };
    let (md, tokens) = frame(None, None);
    assert!((md.width() - 240.0).abs() < 0.5, "{md:?}");
    assert!(
        (md.height() - Size::Md.control_height(tokens)).abs() < 0.5,
        "{md:?}"
    );
    let (lg, _) = frame(Some(Size::Lg), Some(300.0));
    assert!((lg.width() - 300.0).abs() < 0.5, "{lg:?}");
    assert!(
        (lg.height() - Size::Lg.control_height(tokens)).abs() < 0.5,
        "{lg:?}"
    );
}

// RC-COMBOBOX-4.3: `highlight_matches` marks the typed terms in the labels.
#[test]
fn rc_combobox_4_3_typed_terms_are_marked() {
    let marks = |highlight: bool, typed: &str| {
        let mut harness = single(move |combobox| combobox.highlight_matches(highlight));
        type_into(&mut harness, typed);
        harness
            .output()
            .shapes
            .iter()
            .filter_map(|clipped| {
                if let egui::Shape::Text(text) = &clipped.shape
                    && text.galley.text() == "Apple"
                {
                    Some(text.galley.clone())
                } else {
                    None
                }
            })
            .flat_map(|galley| {
                let text = galley.text().to_owned();
                galley
                    .job
                    .sections
                    .iter()
                    .filter(|section| section.format.background != egui::Color32::TRANSPARENT)
                    .map(|section| {
                        text.get(section.byte_range.start.0..section.byte_range.end.0)
                            .unwrap_or_default()
                            .to_owned()
                    })
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<String>>()
    };
    assert_eq!(marks(true, "ap"), ["Ap"]);
    assert_eq!(marks(false, "ap"), Vec::<String>::new());
    // Accents count no more than in the filter that kept the option.
    assert_eq!(marks(true, "äp"), ["Ap"]);
}

// RC-COMBOBOX-5.5: `list_header` draws controls above the list, above a rule.
#[test]
fn rc_combobox_5_5_the_list_header_sits_above_a_rule() {
    let mut harness = single(|combobox| {
        combobox.list_header(|ui| {
            let _ = ui.add(rusty_components::Button::new("Show all"));
        })
    });
    harness.click_label("Show suggestions").run();
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let header = harness.rect_of(Role::Button, "Show all");
    let first = harness.rect_of(Role::ListBoxOption, "Apple");
    assert!(header.bottom() < first.top(), "{header:?} {first:?}");
    let rule = harness.output().shapes.iter().any(|clipped| {
        if let egui::Shape::LineSegment { points, stroke } = &clipped.shape {
            stroke.color == theme.border()
                && points[0].y > header.bottom()
                && points[0].y < first.top()
        } else {
            false
        }
    });
    assert!(rule, "a rule between them");
}

// RC-COMBOBOX-5.6: a list open when the combobox turns disabled or read-only closes once, for
// `Lock`.
#[test]
fn rc_combobox_5_6_locking_closes_the_list_once() {
    for read_only in [false, true] {
        let mut harness = lockable(rusty_components::MenuTrigger::Input);
        harness.click_label("Show suggestions").run();
        assert!(harness.state().picks.open);
        if read_only {
            harness.state_mut().read_only = true;
        } else {
            harness.state_mut().disabled = true;
        }
        harness.run();
        harness.run();
        let closes: Vec<ComboboxOpenChangeReason> = harness
            .state()
            .picks
            .opens
            .iter()
            .filter(|(open, _)| !open)
            .map(|(_, reason)| *reason)
            .collect();
        assert_eq!(
            closes,
            [ComboboxOpenChangeReason::Lock],
            "read only: {read_only}"
        );
        assert!(!harness.state().picks.open);
    }
}

// RC-COMBOBOX-6.1: the response says why the list opened or closed: focus, the reader's
// dismissal, and the other reasons the tests above meet.
#[test]
fn rc_combobox_6_1_open_reasons_include_focus_and_dismiss() {
    let mut harness = lockable(rusty_components::MenuTrigger::Focus);
    harness.focus(Role::EditableComboBox, "Fruit").run();
    harness.press(Key::Escape).run();
    assert_eq!(
        harness.state().picks.opens,
        [
            (true, ComboboxOpenChangeReason::Focus),
            (false, ComboboxOpenChangeReason::Dismiss)
        ]
    );
}

// RC-COMBOBOX-3.1, RC-TAG-GROUP-1.3: a chip's remove button draws a disc while the pointer is over
// it, and a deeper one over that while it is held.
#[test]
fn a_held_remove_button_draws_its_disc() {
    let mut harness = Harness::new_ui_state(
        |ui, picks: &mut Picks| {
            let _ = Combobox::multiple("fruits", &mut picks.values)
                .label("Fruit")
                .default_items(fruits())
                .show(ui);
        },
        Picks {
            values: vec!["pear".to_owned()],
            ..Picks::default()
        },
    );
    harness.run();
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let button = harness
        .get_by_role_and_label(Role::Button, "Remove Pear")
        .rect();
    let discs = |harness: &Harness<'_, Picks>| -> Vec<egui::Color32> {
        let shapes = &harness.output().shapes;
        shapes
            .iter()
            .filter_map(|clipped| {
                // The cross ends in round caps, far smaller.
                if let egui::Shape::Circle(disc) = &clipped.shape
                    && button.contains(disc.center)
                    && disc.radius > button.width() / 4.0
                {
                    Some(disc.fill)
                } else {
                    None
                }
            })
            .collect()
    };
    assert!(discs(&harness).is_empty(), "none at rest");
    let at = button.center();
    harness.event(egui::Event::PointerMoved(at));
    harness.run();
    assert_eq!(discs(&harness), [theme.hover()]);
    let press = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    harness.event(press(true));
    harness.run_steps(3);
    assert_eq!(discs(&harness), [theme.hover(), theme.pressed()]);
    harness.event(press(false));
    harness.run();
    assert!(harness.state().values.is_empty(), "letting go removes it");
}

// RC-COMBOBOX-1.1: the input is a combobox one types into, whose text, caret and selection
// assistive technology reads as a text field's.
#[test]
fn assistive_technology_reads_the_typed_text() {
    let mut harness = single(|combobox| combobox);
    type_into(&mut harness, "pe");
    let input = harness.get_by_role_and_label(Role::EditableComboBox, "Fruit");
    let node = input.accesskit_node();
    assert!(node.is_text_input());
    assert!(node.supports_text_ranges());
    assert_eq!(node.value().as_deref(), Some("pe"));
}

// RC-COMBOBOX-2.5: custom text the host brings in stays when the reader only passes through the
// field, also when it is read-only.
#[test]
fn custom_text_of_the_host_stays_when_the_reader_passes_through() {
    for read_only in [false, true] {
        for key in [Key::Tab, Key::Escape] {
            let mut harness = Harness::new_ui_state(
                move |ui, picks: &mut Picks| {
                    let mut text = std::mem::take(&mut picks.text);
                    let response = Combobox::single("fruit", &mut picks.value)
                        .label("Fruit")
                        .default_items(fruits())
                        .allows_custom_value(true)
                        .read_only(read_only)
                        .input_value(&mut text)
                        .show(ui);
                    record(picks, &response);
                },
                Picks {
                    text: "Custom words".to_owned(),
                    ..Picks::default()
                },
            );
            harness.focus(Role::EditableComboBox, "Fruit").run();
            harness.press(key).run();
            let picks = harness.state();
            assert_eq!(picks.text, "Custom words", "{key:?}, {read_only}");
            assert_eq!(picks.inputs, [], "{key:?}, {read_only}");
        }
    }
}

// RC-COMBOBOX-3.7: a value that came from the host keeps its name once its option was listed, as
// a pick does, when a search no longer lists it.
#[test]
fn a_value_of_the_host_keeps_its_name_through_a_search() {
    let list = |text: &str| {
        let text = text.to_lowercase();
        let mut listed = fruits();
        listed.retain(|option| option.label.to_lowercase().contains(&text));
        listed
    };
    let mut harness = Harness::new_ui_state(
        move |ui, picks: &mut Picks| {
            let response = Combobox::single("fruit", &mut picks.value)
                .label("Fruit")
                .items(list(&picks.text))
                .show(ui);
            record(picks, &response);
        },
        Picks {
            value: Some("pear".to_owned()),
            ..Picks::default()
        },
    );
    harness.run();
    assert_eq!(harness.state().text, "Pear");
    retype(&mut harness, "ma");
    assert_eq!(names_of(&harness, Role::ListBoxOption), ["Mango"]);
    harness.press(Key::Escape).run();
    assert_eq!(harness.state().text, "Pear");
    assert_eq!(harness.state().value.as_deref(), Some("pear"));

    let mut harness = Harness::new_ui_state(
        move |ui, picks: &mut Picks| {
            let response = Combobox::multiple("fruit", &mut picks.values)
                .label("Fruit")
                .items(list(&picks.text))
                .show(ui);
            record(picks, &response);
        },
        Picks {
            values: vec!["pear".to_owned()],
            ..Picks::default()
        },
    );
    harness.run();
    type_into(&mut harness, "ma");
    assert_eq!(names_of(&harness, Role::ListBoxOption), ["Mango"]);
    assert!(harness.shows(Role::Button, "Remove Pear"));
}

// RC-COMBOBOX-2.5: a value the host sets after the reader left custom text shows its label, and
// stays when the reader passes through the field.
#[test]
fn a_value_the_host_sets_takes_the_place_of_custom_text() {
    let mut harness = single(|combobox| combobox.allows_custom_value(true));
    type_into(&mut harness, "zz");
    harness.press(Key::Tab).run();
    assert_eq!(harness.state().text, "zz");
    harness.state_mut().value = Some("pear".to_owned());
    harness.run();
    assert_eq!(harness.state().text, "Pear");
    harness.focus(Role::EditableComboBox, "Fruit").run();
    harness.press(Key::Tab).run();
    assert_eq!(harness.state().text, "Pear");
    assert_eq!(harness.state().value.as_deref(), Some("pear"));
    assert_eq!(harness.state().changes, []);
}

// RC-COMBOBOX-2.2, RC-COMBOBOX-6.1: deleting the whole text of a single combobox clears its
// choice, once.
#[test]
fn deleting_the_text_clears_the_choice() {
    let mut harness = holding("pear", |combobox| combobox);
    harness.focus(Role::EditableComboBox, "Fruit").run();
    harness.press(Key::End).run();
    for left in [Some("pear"), Some("pear"), Some("pear"), None] {
        harness.press(Key::Backspace).run();
        assert_eq!(harness.state().value.as_deref(), left);
    }
    assert_eq!(harness.state().text, "");
    assert_eq!(harness.state().changes, [ComboboxChangeReason::Clear]);
}

// RC-COMBOBOX-2.1: an option without a description is one line tall, also when the caller passes
// a blank one, and its name holds no stray space.
#[test]
fn a_blank_description_takes_no_line() {
    let mut harness = Harness::new_ui_state(
        |ui, picks: &mut Picks| {
            let response = Combobox::single("trees", &mut picks.value)
                .label("Tree")
                .default_items([
                    PickerOption::new("fig", "Fig").description("Two crops a year"),
                    PickerOption::new("plum", "Plum"),
                    PickerOption::new("medlar", "Medlar").description(""),
                    PickerOption::new("quince", "Quince").description("  "),
                ])
                .show(ui);
            record(picks, &response);
        },
        Picks::default(),
    );
    harness.run();
    harness.click(Role::Button, "Show suggestions").run();
    harness.run();
    let height = |name: &str| harness.rect_of(Role::ListBoxOption, name).height();
    let line = height("Plum");
    assert_eq!(height("Medlar"), line);
    assert_eq!(height("Quince"), line);
    assert!(height("Fig Two crops a year") > line);
}
