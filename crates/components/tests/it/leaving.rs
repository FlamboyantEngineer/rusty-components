//! Lists, calendars and menus close by themselves when the keyboard leaves them (Tab) or their
//! trigger scrolls out of sight. One table for every widget that opens one.

use egui::{Key, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    CascaderField, CascaderOption, ColorField, Combobox, ComboboxValue, DateRange, DateTimeField,
    DropdownMenu, PeriodField, PickerEntry, PickerOption, Popover, RelativeDateField, Select,
    SelectField,
};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Opener {
    SelectField,
    FilteredSelect,
    #[cfg(feature = "data-views")]
    TimeZone,
    Cascader,
    Date,
    DateRange,
    Period,
    Color,
    TypedColor,
    RelativeDate,
    RelativeCalendar,
    DropdownMenu,
    Submenu,
    Select,
    Combobox,
    Popover,
}

const OPENERS: &[Opener] = &[
    Opener::SelectField,
    Opener::FilteredSelect,
    #[cfg(feature = "data-views")]
    Opener::TimeZone,
    Opener::Cascader,
    Opener::Date,
    Opener::DateRange,
    Opener::Period,
    Opener::Color,
    Opener::TypedColor,
    Opener::RelativeDate,
    Opener::RelativeCalendar,
    Opener::DropdownMenu,
    Opener::Submenu,
    Opener::Select,
    Opener::Combobox,
    Opener::Popover,
];

#[derive(Default)]
struct State {
    text: Option<String>,
    range: Option<DateRange>,
    path: Option<Vec<String>>,
    pick: usize,
    open: bool,
    scroll: f32,
}

fn fruits() -> Vec<PickerEntry> {
    ["Apple", "Banana", "Cherry"]
        .into_iter()
        .map(|label| PickerOption::new(label.to_lowercase(), label).into())
        .collect()
}

fn show(opener: Opener, ui: &mut egui::Ui, state: &mut State) {
    let options =
        [CascaderOption::new("north", "North").children([CascaderOption::new("moor", "Moor")])];
    state.open = match opener {
        Opener::SelectField | Opener::FilteredSelect => {
            SelectField::single("Opener", &mut state.text)
                .filterable(opener == Opener::FilteredSelect)
                .options(fruits())
                .show(ui)
                .open
        }
        #[cfg(feature = "data-views")]
        Opener::TimeZone => {
            rusty_components::TimeZoneField::new("Opener", &mut state.text)
                .show(ui)
                .open
        }
        Opener::Cascader => {
            CascaderField::new("Opener", &mut state.path)
                .options(&options)
                .show(ui)
                .open
        }
        Opener::Date => DateTimeField::date("Opener", &mut state.text).show(ui).open,
        Opener::DateRange => {
            DateTimeField::date_range("Opener", &mut state.range)
                .show(ui)
                .open
        }
        Opener::Period => PeriodField::month("Opener", &mut state.text).show(ui).open,
        Opener::Color | Opener::TypedColor => {
            ColorField::new("Opener", &mut state.text)
                .allows_typing(opener == Opener::TypedColor)
                .show(ui)
                .open
        }
        Opener::RelativeDate | Opener::RelativeCalendar => {
            RelativeDateField::date("Opener", &mut state.text)
                .now(1_772_703_000.0)
                .show_calendar(opener == Opener::RelativeCalendar)
                .show(ui)
                .open
        }
        Opener::DropdownMenu | Opener::Submenu => {
            DropdownMenu::new("Opener").show(ui, |menu| {
                menu.item("Rename");
                if opener == Opener::Submenu {
                    menu.submenu(rusty_components::MenuItem::new("More"), |menu| {
                        menu.item("Archive");
                        menu.item("Share");
                    });
                }
            });
            egui::Popup::is_any_open(ui.ctx())
        }
        Opener::Select => {
            ui.add(Select::new(
                &mut state.pick,
                [(0, "Opener"), (1, "Second"), (2, "Third")],
            ));
            egui::Popup::is_any_open(ui.ctx())
        }
        Opener::Combobox => {
            Combobox::new("opener", ComboboxValue::Single(&mut state.text))
                .label("Opener")
                .items(fruits())
                .show(ui)
                .open
        }
        Opener::Popover => {
            let trigger = ui.button("Opener");
            Popover::new("popover")
                .label("Panel")
                .non_modal(true)
                .show(&trigger, |ui, _| {
                    let _inside = ui.button("Inside");
                })
                .open
        }
    };
}

fn harness(opener: Opener) -> Harness<'static, State> {
    Harness::builder()
        .with_size(egui::vec2(700.0, 700.0))
        .build_ui_state(
            move |ui, state: &mut State| {
                let _before = ui.button("Before");
                egui::ScrollArea::vertical()
                    .max_height(500.0)
                    .vertical_scroll_offset(state.scroll)
                    .show(ui, |ui| {
                        ui.set_min_width(600.0);
                        show(opener, ui, state);
                        ui.add_space(1500.0);
                    });
                let _after = ui.button("After");
            },
            State::default(),
        )
}

/// The button or combo box labelled after the opener.
fn labelled_trigger<'h>(harness: &'h Harness<'_, State>) -> egui_kittest::Node<'h> {
    harness
        .query_all_by_label_contains("Opener")
        .find(|node| matches!(node.accesskit_node().role(), Role::Button | Role::ComboBox))
        .expect("a trigger")
}

/// The widget a press opens: the button of a field that has one beside its text.
fn trigger<'h>(harness: &'h Harness<'_, State>, opener: Opener) -> egui_kittest::Node<'h> {
    match opener {
        Opener::Date | Opener::DateRange => harness.get_by_role_and_label(Role::Button, "Calendar"),
        Opener::TypedColor => harness.get_by_role_and_label(Role::Button, "Opener picker"),
        Opener::Combobox => harness.get_by_role_and_label(Role::ComboBox, "Opener"),
        #[cfg(feature = "data-views")]
        Opener::TimeZone => labelled_trigger(harness),
        Opener::SelectField
        | Opener::FilteredSelect
        | Opener::Cascader
        | Opener::Period
        | Opener::Color
        | Opener::RelativeDate
        | Opener::RelativeCalendar
        | Opener::DropdownMenu
        | Opener::Submenu
        | Opener::Select
        | Opener::Popover => labelled_trigger(harness),
    }
}

fn open(harness: &mut Harness<'_, State>, opener: Opener) {
    if opener == Opener::Combobox {
        trigger(harness, opener).focus();
        harness.run();
        harness.key_press(Key::ArrowDown);
    } else {
        trigger(harness, opener).click();
    }
    harness.run();
    harness.run();
    assert!(harness.state().open, "{opener:?} opens");
}

fn focused(harness: &Harness<'_, State>, label: &str) -> bool {
    harness
        .get_by_role_and_label(Role::Button, label)
        .is_focused()
}

/// RC-OVERLAY-1.7: a list, calendar or menu stays open while Tab moves inside it and closes once
/// the keyboard is on another widget of the page, which keeps it.
#[test]
fn tab_leaves_nothing_open() {
    for &opener in OPENERS {
        let mut harness = harness(opener);
        harness.run();
        open(&mut harness, opener);
        let mut tabs = 0;
        while !focused(&harness, "After") && !focused(&harness, "Before") {
            tabs += 1;
            assert!(tabs < 120, "{opener:?}: Tab never leaves");
            harness.key_press(Key::Tab);
            harness.run();
        }
        harness.run();
        assert!(!harness.state().open, "{opener:?} stays open after Tab");
        assert!(
            focused(&harness, "After") || focused(&harness, "Before"),
            "{opener:?} pulls the keyboard back"
        );
    }
}

/// RC-OVERLAY-1.7: opening with the pointer while another widget has the keyboard stays open.
#[test]
fn a_press_opens_while_the_keyboard_is_elsewhere() {
    for &opener in OPENERS {
        if opener == Opener::Combobox {
            continue;
        }
        let mut harness = harness(opener);
        harness.run();
        harness
            .get_by_role_and_label(Role::Button, "Before")
            .focus();
        harness.run();
        open(&mut harness, opener);
        harness.run_steps(4);
        assert!(harness.state().open, "{opener:?}");
    }
}

/// RC-OVERLAY-1.7: a list, calendar or menu closes once its trigger has scrolled out of sight.
#[test]
fn scrolling_the_trigger_away_closes() {
    for &opener in OPENERS {
        let mut harness = harness(opener);
        harness.run();
        open(&mut harness, opener);
        // Partly in view, it stays.
        harness.state_mut().scroll = 8.0;
        harness.run();
        assert!(harness.state().open, "{opener:?} closes too early");
        harness.state_mut().scroll = 600.0;
        harness.run();
        harness.run();
        assert!(!harness.state().open, "{opener:?} stays open out of sight");
    }
}
