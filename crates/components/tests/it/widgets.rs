//! Behaviour of the widgets, driven through their accessibility tree as a user would: by role and
//! label, with clicks and keys.

use egui::accesskit::Toggled;
use egui::{Key, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    Badge, Button, Carousel, Checkbox, Choice, ChoiceGroup, DropdownMenu, MenuItem,
    MultiChoiceGroup, Outline, OutlineHeading, ProgressBar, Radio, SegmentedChoice, Select,
    Shortcut, SkeletonText, Switch, Tabs, ToggleButton, Tone, Wizard, WizardStep,
};

use super::drawing::{assert_painted, circles_in, dash_ends_in};
use super::support::Drive as _;

/// A harness whose state counts the clicks on `button`.
fn clicks(button: fn() -> Button) -> Harness<'static, u32> {
    Harness::new_ui_state(
        move |ui, clicks: &mut u32| *clicks += u32::from(ui.add(button()).clicked()),
        0,
    )
}

// RC-BUTTON-1.1: a button reports a click, and is named by its label.
#[test]
fn button_reports_clicks() {
    let mut harness = clicks(|| Button::new("Save"));
    harness.click(Role::Button, "Save").run();
    assert_eq!(*harness.state(), 1);
}

// RC-BUTTON-1.5: a pending button ignores clicks.
#[test]
fn pending_button_ignores_clicks() {
    let mut harness = clicks(|| Button::new("Save").pending(true));
    harness.click_label("Save");
    // The spinner keeps repainting, so step instead of running until the ui settles.
    harness.run_steps(4);
    assert_eq!(*harness.state(), 0);
}

// RC-BUTTON-1.6: a disabled button ignores clicks.
#[test]
fn disabled_button_ignores_clicks() {
    let mut harness = clicks(|| Button::new("Save").enabled(false));
    harness.click_label("Save").run();
    assert_eq!(*harness.state(), 0);
}

// RC-BUTTON-1.4: an icon-only button is named by its label.
#[test]
fn icon_button_is_named_by_its_label() {
    let harness = Harness::new_ui(|ui| {
        let _ = ui.add(Button::icon(rusty_components::Glyph::Trash, "Delete"));
    });
    let _ = harness.get_by_role_and_label(Role::Button, "Delete");
}

// RC-BUTTON-2.1: a toggle button flips its value on click.
#[test]
fn toggle_button_flips() {
    let mut harness = Harness::new_ui_state(
        |ui, on: &mut bool| {
            let _ = ui.add(ToggleButton::new(on, "Bold"));
        },
        false,
    );
    harness.click_label("Bold").run();
    assert!(*harness.state());
    harness.click_label("Bold").run();
    assert!(!*harness.state());
}

// RC-CHECKBOX-1.1: a checkbox flips on click and on Space once focused.
#[test]
fn checkbox_flips_on_click_and_space() {
    let mut harness = Harness::new_ui_state(
        |ui, checked: &mut bool| {
            let _ = ui.add(Checkbox::new(checked, "Remember me"));
        },
        false,
    );
    harness.click(Role::CheckBox, "Remember me").run();
    assert!(*harness.state());
    harness.focus_label("Remember me").run();
    harness.press(Key::Space).run();
    assert!(!*harness.state());
}

// RC-SWITCH-1.1: a switch flips on click.
#[test]
fn switch_flips() {
    let mut harness = Harness::new_ui_state(
        |ui, on: &mut bool| {
            let _ = ui.add(Switch::new(on, "Wi-Fi"));
        },
        false,
    );
    harness.click(Role::Switch, "Wi-Fi").run();
    assert!(*harness.state());
}

// RC-CHOICE-1.1: a radio picks its value.
#[test]
fn radio_picks_its_value() {
    let mut harness = Harness::new_ui_state(
        |ui, current: &mut u8| {
            for (value, label) in [(0, "Never"), (1, "Daily"), (2, "Weekly")] {
                let _ = ui.add(Radio::new(current, value, label));
            }
        },
        0,
    );
    harness.click(Role::RadioButton, "Weekly").run();
    assert_eq!(*harness.state(), 2);
}

// RC-SEGMENTED-1.1, 1.2: a click picks a segment; arrow keys move the choice and wrap.
#[test]
fn segmented_choice_picks_by_click_and_arrows() {
    let mut harness = Harness::new_ui_state(
        |ui, current: &mut u8| {
            let _ = ui.add(SegmentedChoice::new(
                current,
                [(0, "List"), (1, "Board"), (2, "Calendar")],
            ));
        },
        0,
    );
    harness.click_label("Board").run();
    assert_eq!(*harness.state(), 1);
    harness.focus_label("Board").run();
    harness.press(Key::ArrowRight).run();
    assert_eq!(*harness.state(), 2);
    harness.press(Key::ArrowRight).run();
    assert_eq!(*harness.state(), 0);
}

// RC-TABS-1.1: a click selects a tab; arrow keys move between tabs.
#[test]
fn tabs_select_by_click_and_arrows() {
    let mut harness = Harness::new_ui_state(
        |ui, current: &mut u8| {
            let _ = ui.add(Tabs::new(
                current,
                [(0, "Code"), (1, "Issues"), (2, "Pulls")],
            ));
        },
        0,
    );
    harness.click(Role::Tab, "Issues").run();
    assert_eq!(*harness.state(), 1);
    harness.focus_label("Issues").run();
    harness.press(Key::ArrowLeft).run();
    assert_eq!(*harness.state(), 0);
}

#[derive(Default)]
struct MenuState {
    chosen: Option<&'static str>,
}

// RC-MENU-3.1, 3.2: the trigger opens the menu; choosing a row reports it and closes the menu.
#[test]
fn dropdown_menu_opens_reports_and_closes() {
    let mut harness = Harness::new_ui_state(
        |ui, state: &mut MenuState| {
            let _ = DropdownMenu::new("Edit").show(ui, |menu| {
                if menu.item("Undo").clicked() {
                    state.chosen = Some("Undo");
                }
                let _ = menu.item("Redo");
            });
        },
        MenuState::default(),
    );
    assert!(!harness.shows_label("Undo"));
    harness.click_label("Edit").run();
    harness.click(Role::MenuItem, "Undo").run();
    assert_eq!(harness.state().chosen, Some("Undo"));
    assert!(!harness.shows_label("Undo"));
}

// RC-MENU-1.2, 3.3: a tall submenu near the right edge flips to the left, keeps 8 px from the
// window edge and scrolls.
#[test]
fn long_submenu_stays_beside_its_parent_and_scrolls_to_the_last_item() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1000.0, 800.0))
        .build_ui_state(
            |ui, picked: &mut usize| {
                ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
                    ui.add_space(640.0);
                    let _ = DropdownMenu::new("View").show(ui, |menu| {
                        let _ = menu.submenu(MenuItem::new("Go to page"), |menu| {
                            for page in 1..=60 {
                                if menu.item(format!("Page {page}")).clicked() {
                                    *picked = page;
                                }
                            }
                        });
                    });
                });
            },
            0,
        );
    harness.click_label("View").run();
    harness
        .get_by_role_and_label(Role::MenuItem, "Go to page")
        .hover();
    harness.run();
    let parent = harness.rect_of_label("Go to page");
    let first = harness.rect_of(Role::MenuItem, "Page 1");
    assert!(first.right() <= parent.left());
    // The popup opens upward and its frame (4 px padding, 1 px border) stops 8 px below the
    // window's top edge, as `.ui-menu-popover` does.
    assert!((first.top() - (8.0 + 5.0)).abs() < 0.5);
    let last = harness.get_by_role_and_label(Role::MenuItem, "Page 60");
    assert!(last.rect().bottom() > 800.0);
    last.scroll_to_me();
    harness.run();
    let last = harness.get_by_role_and_label(Role::MenuItem, "Page 60");
    assert!(last.rect().bottom() <= parent.bottom());
    last.click();
    harness.run();
    assert_eq!(*harness.state(), 60);
    assert!(!harness.shows_label("Go to page"));
}

// RC-MENU-1.2: a menu in a window taller than egui's 400 px default area fills the room below
// its trigger, down to 8 px above the window's edge, before it scrolls.
#[test]
fn long_menu_uses_the_whole_room_below_its_trigger() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(400.0, 900.0))
        .build_ui(|ui| {
            let _ = DropdownMenu::new("Pages").show(ui, |menu| {
                for page in 1..=60 {
                    let _ = menu.item(format!("Page {page}"));
                }
            });
        });
    harness.click_label("Pages").run();
    let last = harness.get_by_role_and_label(Role::MenuItem, "Page 60");
    last.scroll_to_me();
    harness.run();
    // The rows end above the frame's 4 px padding and 1 px border.
    let bottom = harness.rect_of(Role::MenuItem, "Page 60").bottom();
    assert!(
        (bottom - (900.0 - 8.0 - 5.0)).abs() < 0.5,
        "rows end at {bottom}"
    );
}

// RC-MENU-2.7, 2.8, 2.9: chips follow the label, a check may sit at the row's end, and info
// text leads a section as a label.
#[test]
fn menu_chips_end_checks_and_info_text() {
    let mut harness = Harness::new_ui(|ui| {
        let _ = DropdownMenu::new("Effort").show(ui, |menu| {
            menu.section("Effort");
            menu.description("More effort takes longer.");
            let _ = menu.add(
                MenuItem::new("Low")
                    .checked(false)
                    .check_at_end(true)
                    .chip(Badge::new("Fast")),
            );
            let _ = menu.add(
                MenuItem::new("Medium")
                    .checked(true)
                    .check_at_end(true)
                    .chip(Badge::new("Recommended"))
                    .chip(Badge::new("2× usage").tone(Tone::Warning)),
            );
            let _ = menu.add(MenuItem::new("Plain"));
        });
    });
    harness.click_label("Effort").run();
    harness.get_by_role_and_label(Role::Label, "More effort takes longer.");
    let low = harness.get_by_role_and_label(Role::MenuItemCheckBox, "Low");
    assert_eq!(low.accesskit_node().toggled(), Some(Toggled::False));
    let medium = harness.get_by_role_and_label(Role::MenuItemCheckBox, "Medium");
    assert_eq!(medium.accesskit_node().toggled(), Some(Toggled::True));
    harness.get_by_role_and_label(Role::MenuItem, "Plain");
}

// RC-SELECT-1.1, 1.2: the select shows the current option and picks another from its list.
#[test]
fn select_picks_an_option() {
    let mut harness = Harness::new_ui_state(
        |ui, fruit: &mut &'static str| {
            let _ = ui.add(Select::new(fruit, [("apple", "Apple"), ("pear", "Pear")]));
        },
        "apple",
    );
    let _ = harness.get_by_role_and_label(Role::ComboBox, "Apple");
    harness.get_by_role(Role::ComboBox).click();
    harness.run();
    harness.click(Role::ListBoxOption, "Pear").run();
    assert_eq!(*harness.state(), "pear");
}

// RC-MENU-1.2: a list taller than the room below its trigger scrolls, so its last option can
// be reached and picked.
#[test]
fn long_select_scrolls_to_its_last_option() {
    let options: Vec<(usize, String)> = (0..40).map(|n| (n, format!("Option {n}"))).collect();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(400.0, 300.0))
        .build_ui_state(
            move |ui, picked: &mut usize| {
                let _ = ui.add(Select::new(picked, options.clone()));
            },
            0,
        );
    harness.get_by_role(Role::ComboBox).click();
    harness.run();
    let last = harness.get_by_role_and_label(Role::ListBoxOption, "Option 39");
    assert!(
        last.rect().bottom() > 300.0,
        "the last option starts out of view"
    );
    last.scroll_to_me();
    harness.run();
    let last = harness.get_by_role_and_label(Role::ListBoxOption, "Option 39");
    assert!(
        last.rect().bottom() <= 300.0,
        "scrolling brings it into view"
    );
    last.click();
    harness.run();
    assert_eq!(*harness.state(), 39);
}

// RC-TOOLTIP-1.1, 1.3: a tooltip shows while the keyboard focuses its widget, and a press or
// Escape hides it until the focus leaves, as `shouldCloseOnPress` does in ui-components.
#[test]
fn tooltip_hides_on_press_and_escape() {
    let mut harness = Harness::new_ui(|ui| {
        let _save = ui.add(Button::new("Save").tooltip("Saves the draft"));
        let _other = ui.add(Button::new("Other"));
    });
    harness.press(Key::Tab).run();
    harness.get_by_label("Saves the draft");
    harness.press(Key::Enter).run();
    assert!(!harness.shows_label("Saves the draft"));

    harness.press(Key::Tab).run();
    harness.press_with(egui::Modifiers::SHIFT, Key::Tab).run();
    harness.get_by_label("Saves the draft");
    harness.press(Key::Escape).run();
    assert!(!harness.shows_label("Saves the draft"));
}

// RC-PROGRESS-2.1: a measured bar shows its percentage above the track by default
// (`showValueLabel`); one that turns it off, and an indeterminate bar, draw the track alone.
#[test]
fn progress_bar_shows_its_percentage_by_default() {
    let mut harness = Harness::new_ui_state(
        |ui, heights: &mut Vec<f32>| {
            heights.clear();
            for bar in [
                rusty_components::ProgressBar::new(0.4),
                rusty_components::ProgressBar::new(0.4).show_value(false),
                rusty_components::ProgressBar::indeterminate(),
            ] {
                heights.push(ui.add(bar).rect.height());
            }
        },
        Vec::new(),
    );
    // The indeterminate bar keeps repainting, so step instead of waiting to settle.
    harness.step();
    let heights = harness.state();
    assert!(heights[0] > 6.0, "the percentage takes a line: {heights:?}");
    assert!((heights[1] - 6.0).abs() < 0.01, "{heights:?}");
    assert!((heights[2] - 6.0).abs() < 0.01, "{heights:?}");
}

// RC-BADGE-2.2, 2.3: a count badge caps at max and reads the uncapped count; more reads "n or
// more"; a zero count shows by default and draws nothing with show_zero(false).
#[test]
fn count_badges_cap_read_and_show_zero() {
    let mut harness = Harness::new_ui_state(
        |ui, hidden_width: &mut f32| {
            let _ = ui.add(rusty_components::Badge::count(240).max(99));
            let _ = ui.add(rusty_components::Badge::count(40).more(true));
            let _ = ui.add(rusty_components::Badge::count(0));
            *hidden_width = ui
                .add(rusty_components::Badge::count(0).show_zero(false))
                .rect
                .width();
        },
        1.0,
    );
    harness.run();
    harness.get_by_role_and_label(Role::Label, "240");
    harness.get_by_role_and_label(Role::Label, "40 or more");
    assert_eq!(harness.get_all_by_label("0").count(), 1);
    assert!(harness.state().abs() < f32::EPSILON);
}

// RC-CHECKBOX-1.3: in a row, a checkbox right after a checkbox starts 16 px further on, as does a
// switch after a switch; a switch after a checkbox does not.
#[test]
fn checkboxes_in_a_row_keep_apart() {
    let harness = Harness::new_ui_state(
        |ui, gap: &mut f32| {
            *gap = ui.spacing().item_spacing.x;
            ui.horizontal(|ui| {
                let (mut a, mut b, mut c, mut d) = (false, false, false, false);
                let _ = ui.add(Checkbox::new(&mut a, "First"));
                let _ = ui.add(Checkbox::new(&mut b, "Second"));
                let _ = ui.add(Switch::new(&mut c, "Third"));
                let _ = ui.add(Switch::new(&mut d, "Fourth"));
            });
        },
        0.0,
    );
    let gap = *harness.state();
    let left = |label: &str| harness.rect_of_label(label).left();
    let right = |label: &str| harness.rect_of_label(label).right();
    let near = |actual: f32, expected: f32| (actual - expected).abs() < 0.01;
    assert!(near(left("Second") - right("First"), gap + 16.0));
    assert!(near(left("Third") - right("Second"), gap));
    assert!(near(left("Fourth") - right("Third"), gap + 16.0));
}

// RC-SEGMENTED-1.3: equal segments in a column fill its width.
#[test]
fn equal_segments_fill_a_column() {
    let harness = Harness::new_ui_state(
        |ui, width: &mut f32| {
            *width = ui.available_width();
            let mut current = 0u8;
            let _ = ui.add(SegmentedChoice::new(
                &mut current,
                [(0, "List"), (1, "Board")],
            ));
        },
        0.0,
    );
    let width = *harness.state();
    let list = harness.rect_of_label("List");
    let board = harness.rect_of_label("Board");
    // Two equal segments inside the 1 px frame span the column.
    assert!((list.width() - board.width()).abs() < 0.01);
    assert!((board.right() - list.left() - (width - 2.0)).abs() < 0.5);
}

// RC-SHORTCUT-1.1: keys read as ui-components reads them.
#[test]
fn shortcut_reads_key_names() {
    let harness = Harness::new_ui(|ui| {
        let _ = ui.add(Shortcut::new(["Ctrl", "esc", "k"]));
        let _ = ui.add(Shortcut::new(["Shift", "up"]).keycaps(true));
    });
    let _ = harness.get_by_label("Ctrl+Escape+K");
    let _ = harness.get_by_label("Shift+ArrowUp");
}

// RC-SHORTCUT-1.2: `Ctrl` is Command on a Mac, and `Control` the Control key everywhere.
#[test]
fn shortcuts_follow_the_platform() {
    use egui::os::OperatingSystem;
    for (os, name) in [
        (OperatingSystem::Mac, "Cmd"),
        (OperatingSystem::Windows, "Ctrl"),
    ] {
        for keycaps in [false, true] {
            let mut harness = Harness::new_ui(move |ui| {
                ui.ctx().set_os(os);
                let _ = ui.add(Shortcut::new(["Ctrl", "k"]).keycaps(keycaps));
                let _ = ui.add(Shortcut::new(["Control", "j"]).keycaps(keycaps));
            });
            harness.run();
            let save = egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, Key::K);
            let shown = harness.ctx.format_shortcut(&save);
            assert!(shown.contains(name) || shown.contains('⌘'), "{shown}");
            let _ = harness.get_by_label(&shown);
            let control = harness
                .query_by_label("Ctrl+J")
                .or(harness.query_by_label("⌃J"));
            assert!(control.is_some(), "{os:?}");
        }
    }
}

// RC-SEPARATOR-1.2: a rule is decoration, not a splitter between panes; its label is text.
// Running the harness fails on any nameless node.
#[test]
fn a_separator_is_no_splitter() {
    let mut harness = Harness::new_ui(|ui| {
        ui.add(rusty_components::Separator::horizontal());
        ui.add(rusty_components::Separator::horizontal().label("Older"));
        ui.horizontal(|ui| ui.add(rusty_components::Separator::vertical()));
    });
    harness.run();
    assert_eq!(harness.query_all_by_role(Role::Splitter).count(), 0);
    harness.get_by_role_and_label(Role::Label, "Older");
}

// RC-CHECKBOX-1.2, RC-CHECKBOX-1.3: assistive technology hears that a box is mixed or invalid.
#[test]
fn a_checkbox_tells_mixed_and_invalid() {
    let harness = Harness::new_ui_state(
        |ui, on: &mut bool| {
            ui.add(Checkbox::new(on, "All").indeterminate(true).invalid(true));
            ui.add(Checkbox::new(on, "One"));
        },
        false,
    );
    let all = harness.get_by_role_and_label(Role::CheckBox, "All");
    assert_eq!(all.accesskit_node().toggled(), Some(Toggled::Mixed));
    assert!(all.accesskit_node().data().invalid().is_some());
    let one = harness.get_by_role_and_label(Role::CheckBox, "One");
    assert_eq!(one.accesskit_node().toggled(), Some(Toggled::False));
    assert!(one.accesskit_node().data().invalid().is_none());
}

// RC-PROGRESS-2.1: an amount that is no number reads as nothing done and comes to rest.
#[test]
fn a_progress_bar_of_no_number_is_empty() {
    let mut harness = Harness::new_ui(|ui| {
        ui.add(ProgressBar::new(f32::NAN).label("Import"));
    });
    harness.run();
    let bar = harness.get_by_role_and_label(Role::ProgressIndicator, "Import");
    assert_eq!(bar.accesskit_node().numeric_value(), Some(0.0));
}

// RC-PROGRESS-2.5: a long label wraps in the room the percentage leaves, 8 px from it.
#[test]
fn a_long_progress_label_wraps_before_the_percentage() {
    const LABEL: &str = "Uploading the quarterly report";
    let harness = Harness::new_ui(|ui| {
        ui.add(ProgressBar::new(0.4).label(LABEL).width(150.0));
    });
    let bar = harness.rect_of(Role::ProgressIndicator, LABEL);
    let (label, value) = (
        assert_painted(&harness, LABEL),
        assert_painted(&harness, "40%"),
    );
    assert!(
        label.max.x + 8.0 <= value.min.x + 0.5,
        "{label:?} {value:?}"
    );
    assert!(
        label.max.y <= bar.max.y - 6.0,
        "the track is under the label"
    );
}

// RC-SEGMENTED-1.7: Tab enters a group once, on its selected segment, and then leaves it.
#[test]
fn a_segmented_choice_is_one_tab_stop() {
    let mut harness = Harness::new_ui_state(
        |ui, value: &mut Option<u8>| {
            let options = [1, 2, 3].map(|n| (Some(n), format!("Part {n}")));
            ui.add(SegmentedChoice::new(value, options));
            ui.add(Button::new("After"));
        },
        Some(2),
    );
    let focused = |harness: &mut Harness<'_, Option<u8>>, role, label: &str| {
        harness.run();
        harness.has_focus(role, label)
    };
    harness.key_press(Key::Tab);
    assert!(focused(&mut harness, Role::RadioButton, "Part 2"));
    harness.key_press(Key::ArrowRight);
    assert!(focused(&mut harness, Role::RadioButton, "Part 3"));
    harness.key_press(Key::Tab);
    assert!(focused(&mut harness, Role::Button, "After"));
    *harness.state_mut() = None;
    harness.key_press_modifiers(egui::Modifiers::SHIFT, Key::Tab);
    assert!(focused(&mut harness, Role::RadioButton, "Part 1"));
}

// RC-PROGRESS-2.1: a half percent rounds up, as a reader rounds the digits.
#[test]
fn a_half_percent_rounds_up() {
    let harness = Harness::new_ui(|ui| {
        ui.add(ProgressBar::new(0.125));
        ui.add(ProgressBar::new(0.025));
    });
    assert_painted(&harness, "13%");
    assert_painted(&harness, "3%");
}

const CONSENT: &str = "I agree that the notes of this meeting may be shared with every member of \
                       the team";

// RC-CHECKBOX-1.4, RC-CHOICE-GROUP-1.6: a long label wraps within a column, and what follows
// keeps the column's width; in a row it stays on one line.
#[test]
fn long_choice_labels_wrap_in_a_column() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(220.0, 900.0))
        .build_ui_state(
            |ui, (after, row): &mut (f32, f32)| {
                let start = ui.available_width();
                ui.add(Checkbox::new(&mut false, CONSENT));
                ui.add(Switch::new(&mut false, CONSENT));
                ui.add(Radio::new(&mut 0, 1, CONSENT));
                let _ = ChoiceGroup::new("Pick", &mut None)
                    .width(150.0)
                    .choice(Choice::new(1, CONSENT))
                    .show(ui);
                let _ = MultiChoiceGroup::new("Mark", &mut Vec::new())
                    .width(150.0)
                    .choice(Choice::new(1, CONSENT))
                    .show(ui);
                *after = ui.available_width() - start;
                egui::ScrollArea::horizontal().show(ui, |ui| {
                    *row = ui
                        .horizontal(|ui| {
                            ui.add(Checkbox::new(&mut false, "A longer label in a row"))
                        })
                        .inner
                        .rect
                        .height();
                });
            },
            (0.0, 0.0),
        );
    harness.run();
    for role in [Role::CheckBox, Role::Switch, Role::RadioButton] {
        for node in harness.get_all_by_role_and_label(role, CONSENT) {
            assert!(node.rect().max.x <= 220.0, "{role:?} {:?}", node.rect());
            assert!(node.rect().height() > 40.0, "{role:?} {:?}", node.rect());
        }
    }
    assert!(harness.state().0.abs() < 0.5, "the column keeps its width");
    assert!(harness.state().1 < 40.0, "a row keeps one line");
}

// RC-SEGMENTED-1.3: a column narrower than its labels shares its width; the names stay whole.
#[test]
fn a_segmented_choice_fits_a_narrow_column() {
    for equal in [true, false] {
        let mut harness = Harness::builder()
            .with_size(egui::vec2(300.0, 200.0))
            .build_ui_state(
                move |ui, (value, room): &mut (u8, f32)| {
                    ui.add(
                        SegmentedChoice::new(
                            value,
                            [(1, "Quarterly overview"), (2, "Activity"), (3, "Settings")],
                        )
                        .equal(equal),
                    );
                    *room = ui.available_width();
                },
                (1, 0.0),
            );
        harness.run();
        assert!(
            harness.state().1 < 300.0,
            "equal {equal}: {}",
            harness.state().1
        );
        harness.get_by_role_and_label(Role::RadioButton, "Quarterly overview");
        let last = harness.get_by_role_and_label(Role::RadioButton, "Settings");
        assert!(
            last.rect().max.x <= 292.5,
            "equal {equal}: {:?}",
            last.rect()
        );
        last.click();
        harness.run();
        assert_eq!(harness.state().0, 3, "equal {equal}");
    }
}

// RC-SKELETON-3.2, RC-OUTLINE-1.5, RC-WIZARD-1.5, RC-CAROUSEL-1.7: in a grid cell the parts
// stand below each other and the cell keeps its width.
#[test]
fn block_widgets_keep_their_width_in_a_grid() {
    type Draw = fn(&mut egui::Ui);
    let widgets: [(&str, Draw); 4] = [
        ("skeleton", |ui| {
            ui.add(SkeletonText::new(3));
        }),
        ("outline", |ui| {
            let headings = ["One", "Two", "Three", "Four", "Five"]
                .map(|text| OutlineHeading::new(text, text, 1));
            let _ = Outline::new("outline", &headings).show(ui);
        }),
        ("wizard", |ui| {
            let steps = ["A", "B", "C", "D"].map(|step| WizardStep::new(step, step));
            let _ = Wizard::new("wizard", &steps).show(ui, |ui, _| ui.label("Panel"));
        }),
        ("carousel", |ui| {
            let _ = Carousel::new("pictures", "Pictures", 3).show(ui, |ui, _| {
                ui.label("Slide");
            });
        }),
    ];
    for (name, draw) in widgets {
        let mut harness = Harness::builder()
            .with_size(egui::vec2(600.0, 500.0))
            .build_ui_state(
                move |ui, size: &mut egui::Vec2| {
                    *size = egui::Grid::new("grid")
                        .show(ui, |ui| {
                            ui.label("a");
                            draw(ui);
                            ui.end_row();
                        })
                        .response
                        .rect
                        .size();
                },
                egui::Vec2::ZERO,
            );
        harness.run_steps(10);
        let early = *harness.state();
        harness.run_steps(40);
        let late = *harness.state();
        assert!((late.x - early.x).abs() < 0.5, "{name}: {early:?} {late:?}");
        assert!(late.x <= 600.0, "{name}: {late:?}");
    }
    let lines = |in_row: bool| {
        let mut harness = Harness::new_ui_state(
            move |ui, height: &mut f32| {
                *height = if in_row {
                    ui.horizontal(|ui| ui.add(SkeletonText::new(3))).inner
                } else {
                    ui.add(SkeletonText::new(3))
                }
                .rect
                .height();
            },
            0.0,
        );
        harness.run_steps(3);
        *harness.state()
    };
    assert!(
        (lines(true) - lines(false)).abs() < 0.5,
        "lines stack in a row"
    );
}

/// The lines the frame painted.
fn painted_lines<S>(harness: &Harness<'_, S>) -> Vec<(Vec<egui::Pos2>, egui::Stroke)> {
    harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| {
            let egui::Shape::Path(path) = &clipped.shape else {
                return None;
            };
            let color = match path.stroke.color {
                egui::epaint::ColorMode::Solid(color) => color,
                egui::epaint::ColorMode::UV(_) => egui::Color32::TRANSPARENT,
            };
            Some((
                path.points.clone(),
                egui::Stroke::new(path.stroke.width, color),
            ))
        })
        .collect()
}

// RC-PROGRESS-1.2: a spinner takes the spinner size and the text color unless told otherwise,
// and reads as a progress indicator named "Loading".
#[test]
fn spinner_size_color_and_name() {
    let mut harness = Harness::new_ui_state(
        |ui, rects: &mut Vec<egui::Rect>| {
            rects.clear();
            rects.push(ui.add(rusty_components::Spinner::new().still(true)).rect);
            rects.push(
                ui.add(
                    rusty_components::Spinner::new()
                        .size(20.0)
                        .color(egui::Color32::RED)
                        .still(true),
                )
                .rect,
            );
        },
        Vec::new(),
    );
    harness.run();
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let rects = harness.state().clone();
    assert!(
        (rects[0].width() - theme.tokens.spinner_size).abs() < 0.01,
        "{rects:?}"
    );
    assert!((rects[1].width() - 20.0).abs() < 0.01, "{rects:?}");
    assert_eq!(
        harness
            .query_all_by_role_and_label(Role::ProgressIndicator, "Loading")
            .count(),
        2
    );
    let colors: Vec<egui::Color32> = painted_lines(&harness)
        .into_iter()
        .map(|(_, stroke)| stroke.color)
        .collect();
    assert_eq!(colors, [theme.text(), egui::Color32::RED]);
}

// RC-PROGRESS-2.4: a bar is a progress indicator named by its label whose value is the
// percentage; an indeterminate bar reports no value.
#[test]
fn progress_bar_reports_its_percentage() {
    let mut harness = Harness::new_ui(|ui| {
        ui.add(ProgressBar::new(0.25).label("Upload"));
        ui.add(ProgressBar::indeterminate().label("Sync"));
    });
    harness.step();
    let value = |label: &str| {
        harness
            .get_by_role_and_label(Role::ProgressIndicator, label)
            .accesskit_node()
            .numeric_value()
    };
    assert_eq!(value("Upload"), Some(25.0));
    assert_eq!(value("Sync"), None);
}

// RC-TABS-1.2: Home and End select the first and last tab, and the arrows wrap at the ends.
#[test]
fn tabs_home_end_and_wrapping() {
    let mut harness = Harness::new_ui_state(
        |ui, current: &mut u8| {
            let _ = ui.add(Tabs::new(
                current,
                [(0, "Code"), (1, "Issues"), (2, "Pulls")],
            ));
        },
        1,
    );
    harness.run();
    harness.focus_label("Issues").run();
    harness.press(Key::End).run();
    assert_eq!(*harness.state(), 2);
    harness.press(Key::ArrowRight).run();
    assert_eq!(*harness.state(), 0, "the arrow wraps to the first");
    harness.press(Key::ArrowLeft).run();
    assert_eq!(*harness.state(), 2, "and back to the last");
    harness.press(Key::Home).run();
    assert_eq!(*harness.state(), 0);
}

// RC-TABS-1.3, 1.7: a tab's description describes it; counts follow the label, zero shows none
// and counts past the maximum read "<max>+".
#[test]
fn tabs_descriptions_and_counts() {
    let mut harness = Harness::new_ui_state(
        |ui, current: &mut u8| {
            let _ = Tabs::new(current, [(0, "Code"), (1, "Issues"), (2, "Pulls")])
                .descriptions(vec![None, Some("Open issues".to_owned()), None])
                .counts(vec![0, 7, 250])
                .show(ui);
        },
        0,
    );
    harness.run();
    let words: Vec<String> = harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| {
            if let egui::Shape::Text(text) = &clipped.shape {
                Some(text.galley.text().to_owned())
            } else {
                None
            }
        })
        .collect();
    assert!(words.iter().any(|word| word == "7"), "{words:?}");
    assert!(words.iter().any(|word| word == "99+"), "{words:?}");
    assert!(!words.iter().any(|word| word == "0"), "{words:?}");
    let issues = harness.get_by_label_contains("Issues");
    assert_eq!(
        issues.accesskit_node().description().as_deref(),
        Some("Open issues")
    );
}

// RC-SEGMENTED-1.5: icon-only segments keep their size's padding and are named by their label, shown in
// a tooltip.
#[test]
fn icon_only_segments() {
    let mut harness = Harness::new_ui_state(
        |ui, current: &mut u8| {
            let _ = ui.add(
                SegmentedChoice::new(current, [(0, "List"), (1, "Board")]).icon_only(vec![
                    rusty_components::Glyph::Bars3,
                    rusty_components::Glyph::ViewColumns,
                ]),
            );
        },
        0,
    );
    harness.run();
    let board = harness.rect_of(Role::RadioButton, "Board");
    assert!((board.width() - 36.0).abs() < 0.5, "{board:?}");
    harness
        .get_by_role_and_label(Role::RadioButton, "Board")
        .hover();
    harness.run();
    assert!(
        harness.query_all_by_label("Board").count() >= 2,
        "a tooltip names it"
    );
}

/// One button as drawn: its rectangle, its frame's fill, border and corners, and its label's
/// painted width and type size.
struct DrawnButton {
    rect: egui::Rect,
    frame: Option<(egui::Color32, egui::Color32, egui::CornerRadius)>,
    label: Option<(f32, f32)>,
    theme: rusty_components::Theme,
}

fn drawn_button(button: impl Fn() -> Button + 'static) -> DrawnButton {
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "an egui enum: only the named variants act here, and egui adds more"
    )]
    fn label(shape: &egui::Shape) -> Option<(f32, f32)> {
        match shape {
            egui::Shape::Text(run) if run.galley.job.text == "Save" => Some((
                run.galley.rect.width(),
                run.galley.job.sections.first()?.format.font_id.size,
            )),
            egui::Shape::Vec(shapes) => shapes.iter().find_map(label),
            _ => None,
        }
    }
    let mut harness = Harness::new_ui_state(
        move |ui, rect: &mut egui::Rect| *rect = ui.add(button()).rect,
        egui::Rect::NOTHING,
    );
    harness.run();
    let rect = *harness.state();
    let shapes = &harness.output().shapes;
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "an egui enum: only the named variants act here, and egui adds more"
    )]
    let frame = shapes.iter().find_map(|clipped| match &clipped.shape {
        // The frame is the stroked rectangle; egui paints an unstroked one under it.
        egui::Shape::Rect(frame) if frame.rect == rect && frame.stroke.width > 0.0 => {
            Some((frame.fill, frame.stroke.color, frame.corner_radius))
        }
        _ => None,
    });
    DrawnButton {
        rect,
        frame,
        label: shapes.iter().find_map(|clipped| label(&clipped.shape)),
        theme: rusty_components::Theme::of_ctx(&harness.ctx),
    }
}

// RC-BUTTON-1.3: each size takes its control height, padding and type; a chip pads 8 px and
// stays at the small type, fully rounded; a link has no frame or padding, as tall as its text.
#[test]
fn sizes_set_height_padding_and_type() {
    use rusty_components::{Size, Variant};
    let tokens = drawn_button(|| Button::new("Save")).theme.tokens;
    let sizes: [(Size, f32); 4] = [
        (Size::Xs, 6.0),
        (Size::Sm, 8.0),
        (Size::Md, 10.0),
        (Size::Lg, 12.0),
    ];
    for (size, padding) in sizes {
        let drawn = drawn_button(move || Button::new("Save").size(size));
        assert!((drawn.rect.height() - size.control_height(tokens)).abs() < 0.01);
        let (width, type_size) = drawn.label.expect("a label");
        assert!(
            (drawn.rect.width() - width - 2.0 * padding).abs() < 0.5,
            "{size:?}: {} for a {width} label",
            drawn.rect.width()
        );
        assert!(
            (type_size - size.font_size(tokens)).abs() < 0.01,
            "{size:?}"
        );

        let chip = drawn_button(move || Button::new("Save").size(size).variant(Variant::Chip));
        let (width, type_size) = chip.label.expect("a chip label");
        assert!(
            (chip.rect.width() - width - 16.0).abs() < 0.5,
            "{size:?} chip"
        );
        assert!(type_size <= Size::Sm.font_size(tokens) + 0.01);
        let (_, _, corner) = chip.frame.expect("a chip frame");
        assert!(f32::from(corner.nw) >= chip.rect.height() / 2.0 - 0.5);
    }
    let link = drawn_button(|| Button::new("Save").variant(Variant::Link));
    assert!(link.frame.is_none(), "a link draws a frame");
    let (width, _) = link.label.expect("a link label");
    assert!((link.rect.width() - width).abs() < 0.5);
    assert!(link.rect.height() < Size::Md.control_height(tokens));
}

// RC-BUTTON-1.7: selection fills secondary, destructive and chip buttons with the selected
// color; filled variants keep their own, and every variant its border.
#[test]
fn selected_buttons_fill_by_variant_and_keep_their_border() {
    use rusty_components::Variant;
    let theme = drawn_button(|| Button::new("Save")).theme;
    let frame = |variant: Variant| {
        drawn_button(move || Button::new("Save").variant(variant).selected(true))
            .frame
            .map(|(fill, border, _)| (fill, border))
    };
    for variant in [Variant::Secondary, Variant::Chip] {
        assert_eq!(
            frame(variant),
            Some((theme.selected(), theme.border())),
            "{variant:?}"
        );
    }
    let (fill, border) = frame(Variant::Destructive).expect("a destructive frame");
    assert_eq!(fill, theme.selected());
    assert_eq!(
        border,
        theme.tokens.danger.color(),
        "destructive keeps its danger border"
    );
    let (fill, border) = frame(Variant::Outline).expect("an outline frame");
    assert_ne!(fill, theme.selected());
    assert_eq!(border, theme.border());
    let (fill, _) = frame(Variant::Primary).expect("a primary frame");
    assert_eq!(fill, theme.accent(), "primary keeps its own fill");
}

// RC-BUTTON-3.1: a group lays its buttons 8 px apart; attached, they share their edges and
// only the outer corners are rounded.
#[test]
fn button_groups_space_or_attach() {
    let group = |attached: bool| {
        let mut harness = Harness::new_ui_state(
            move |ui, rects: &mut Vec<egui::Rect>| {
                *rects = rusty_components::ButtonGroup::new()
                    .attached(attached)
                    .button(Button::new("Left"))
                    .button(Button::new("Middle"))
                    .button(Button::new("Right"))
                    .show(ui)
                    .iter()
                    .map(|response| response.rect)
                    .collect();
            },
            Vec::new(),
        );
        harness.run();
        let rects = harness.state().clone();
        #[expect(
            clippy::wildcard_enum_match_arm,
            reason = "an egui enum: only the named variants act here, and egui adds more"
        )]
        let corners: Vec<egui::CornerRadius> = rects
            .iter()
            .filter_map(|rect| {
                harness
                    .output()
                    .shapes
                    .iter()
                    .find_map(|clipped| match &clipped.shape {
                        egui::Shape::Rect(frame)
                            if frame.rect == *rect && frame.stroke.width > 0.0 =>
                        {
                            Some(frame.corner_radius)
                        }
                        _ => None,
                    })
            })
            .collect();
        (rects, corners)
    };
    let (apart, _) = group(false);
    for pair in apart.windows(2) {
        if let [left, right] = pair {
            assert!((right.left() - left.right() - 8.0).abs() < 0.01, "{pair:?}");
        }
    }
    let (joined, corners) = group(true);
    for pair in joined.windows(2) {
        if let [left, right] = pair {
            assert!((left.right() - right.left() - 1.0).abs() < 0.01, "{pair:?}");
        }
    }
    let [first, middle, last] = corners.as_slice() else {
        panic!("three frames: {corners:?}");
    };
    assert!(first.nw > 0 && first.sw > 0 && first.ne == 0 && first.se == 0);
    assert_eq!(*middle, egui::CornerRadius::ZERO);
    assert!(last.ne > 0 && last.se > 0 && last.nw == 0 && last.sw == 0);
}

const FRUIT: [&str; 3] = ["Apple", "Banana", "Cherry"];

fn fruit_group(
    orientation: rusty_components::ChoiceOrientation,
    size: rusty_components::Size,
) -> Harness<'static, Option<usize>> {
    let mut harness = Harness::builder().with_step_dt(0.01).build_ui_state(
        move |ui, picked: &mut Option<usize>| {
            let _ = ChoiceGroup::new("Fruit", picked)
                .orientation(orientation)
                .size(size)
                .choices(
                    FRUIT
                        .iter()
                        .enumerate()
                        .map(|(index, fruit)| Choice::new(index, *fruit)),
                )
                .show(ui);
        },
        None,
    );
    harness.run();
    harness
}

// RC-CHOICE-GROUP-1.4: choices stand in a column by default or run in a row; `size` sizes the
// rings, the rows and the type.
#[test]
fn choice_groups_lay_out_and_size_their_choices() {
    use rusty_components::{ChoiceOrientation, Size};
    let rects = |harness: &Harness<'_, Option<usize>>| -> Vec<egui::Rect> {
        FRUIT
            .iter()
            .map(|fruit| harness.rect_of(Role::RadioButton, fruit))
            .collect()
    };
    let column = rects(&fruit_group(ChoiceOrientation::Vertical, Size::Md));
    for pair in column.windows(2) {
        assert!(pair[1].top() >= pair[0].bottom() - 0.5, "{pair:?}");
        assert!((pair[1].left() - pair[0].left()).abs() < 0.5, "{pair:?}");
    }
    let row = rects(&fruit_group(ChoiceOrientation::Horizontal, Size::Md));
    for pair in row.windows(2) {
        assert!(pair[1].left() >= pair[0].right() - 0.5, "{pair:?}");
        assert!((pair[1].top() - pair[0].top()).abs() < 0.5, "{pair:?}");
    }
    for size in [Size::Sm, Size::Md, Size::Lg] {
        let harness = fruit_group(ChoiceOrientation::Vertical, size);
        let theme = rusty_components::Theme::of_ctx(&harness.ctx);
        let tokens = theme.tokens;
        let rings = circles_in(&harness, theme.canvas());
        assert_eq!(rings.len(), FRUIT.len(), "{size:?}: a ring each");
        for (_, radius) in rings {
            assert!(
                (radius * 2.0 - size.mark_size(tokens)).abs() < 0.01,
                "{size:?}: ring {radius}"
            );
        }
        let apple = harness.rect_of(Role::RadioButton, "Apple");
        assert!(
            apple.height() >= size.control_height(tokens) - 0.01,
            "{size:?}: row {apple:?}"
        );
        let label = crate::drawing::painted_text(&harness, "Apple");
        assert_eq!(
            label.format.font_id,
            theme.control_font(size, rusty_theme::Weight::Regular),
            "{size:?} type"
        );
    }
}

// RC-CHOICE-1.2: a radio on its own draws the group's ring, thickening to its dot as it is picked.
#[test]
fn a_radio_alone_thickens_its_ring() {
    let mut harness = Harness::new_ui_state(
        |ui, fruit: &mut u32| {
            ui.add(rusty_components::Radio::new(fruit, 1, "Apple"));
        },
        0,
    );
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let side = rusty_components::Size::Md.mark_size(theme.tokens);
    harness
        .ctx
        .all_styles_mut(|style| style.animation_time = theme.tokens.duration_fast);
    harness.click(Role::RadioButton, "Apple");
    let mut inner = Vec::new();
    for _ in 0..30 {
        harness.step();
        let dots = circles_in(&harness, theme.on_fill());
        inner.extend(dots.into_iter().map(|(_, radius)| radius));
    }
    assert_eq!(*harness.state(), 1);
    let rest = side / 2.0 - (side * 0.3).floor();
    assert!(
        inner.iter().any(|radius| *radius > rest + 0.5)
            && inner
                .last()
                .is_some_and(|radius| (radius - rest).abs() < 0.01),
        "thins from the whole mark to the dot: {inner:?}"
    );
}

// RC-CHOICE-GROUP-1.5: a picked ring thickens from 1 px to 30% of its size, over the fast duration.
#[test]
fn a_picked_ring_thickens() {
    use rusty_components::{ChoiceOrientation, Size};
    let mut harness = fruit_group(ChoiceOrientation::Vertical, Size::Md);
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let side = Size::Md.mark_size(theme.tokens);
    harness
        .ctx
        .all_styles_mut(|style| style.animation_time = theme.tokens.duration_fast);
    harness.click(Role::RadioButton, "Apple");
    let mut inner = Vec::new();
    for _ in 0..30 {
        harness.step();
        inner.extend(
            circles_in(&harness, theme.on_fill())
                .into_iter()
                .map(|(_, radius)| radius),
        );
    }
    assert_eq!(*harness.state(), Some(0));
    let rest = side / 2.0 - (side * 0.3).floor();
    assert!(
        inner
            .last()
            .is_some_and(|radius| (radius - rest).abs() < 0.01),
        "settles at 30%: {inner:?}"
    );
    assert!(
        inner
            .iter()
            .any(|radius| *radius < side / 2.0 - 1.0 - 0.01 && *radius > rest + 0.01),
        "passes between: {inner:?}"
    );
}

/// The outer width of every circle painted in `color`, filled or as a ring.
fn circle_widths<S>(harness: &Harness<'_, S>, color: egui::Color32) -> Vec<f32> {
    harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| {
            if let egui::Shape::Circle(circle) = &clipped.shape {
                if circle.fill == color {
                    Some(circle.radius * 2.0)
                } else if circle.stroke.color == color && circle.stroke.width > 0.0 {
                    // egui strokes a circle outside its radius.
                    Some((circle.radius + circle.stroke.width) * 2.0)
                } else {
                    None
                }
            } else {
                None
            }
        })
        .collect()
}

// RC-CHOICE-1.2: a picked radio's disc and an unpicked one's ring are both as wide as the mark, at
// every size.
#[test]
fn a_radio_is_as_wide_picked_as_not() {
    use rusty_components::Size;
    for size in Size::ALL {
        let mut harness = Harness::new_ui(move |ui| {
            let mut fruit = 0;
            ui.add(Radio::new(&mut fruit, 0, "Apple").size(size));
            ui.add(Radio::new(&mut fruit, 1, "Banana").size(size));
        });
        harness.run();
        let theme = rusty_components::Theme::of_ctx(&harness.ctx);
        let side = size.mark_size(theme.tokens);
        assert_eq!(circle_widths(&harness, theme.accent()), [side], "{size:?}");
        let ring = circle_widths(&harness, theme.border_strong());
        assert_eq!(ring, [side], "{size:?}");
    }
}

/// The rectangles painted within `track`, in order.
fn track_shapes<S>(harness: &Harness<'_, S>, track: egui::Rect) -> Vec<egui::epaint::RectShape> {
    harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| {
            if let egui::Shape::Rect(rect) = &clipped.shape
                && track.contains_rect(rect.rect)
            {
                Some(rect.clone())
            } else {
                None
            }
        })
        .collect()
}

// RC-SWITCH-1.2: a disabled track is one see-through shape, so its edge is no darker than its fill.
#[test]
fn a_disabled_switch_has_no_darker_edge() {
    let mut harness = Harness::new_ui(|ui| {
        ui.add_enabled(false, Switch::new(&mut true, "Alerts"));
    });
    harness.run();
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let row = harness.get_by_role_and_label(Role::Switch, "Alerts").rect();
    let shapes = track_shapes(&harness, row.shrink2(egui::vec2(0.0, 2.0)));
    assert_eq!(shapes.len(), 1, "no edge over the fill: {shapes:?}");
    assert_eq!(shapes[0].stroke.color, shapes[0].fill);
    assert!(shapes[0].fill.a() < theme.accent().a(), "{shapes:?}");
}

/// The lines painted in `color`: the points of each.
pub(crate) fn lines_in<S>(harness: &Harness<'_, S>, color: egui::Color32) -> Vec<Vec<egui::Pos2>> {
    harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| {
            if let egui::Shape::Path(path) = &clipped.shape
                && path.stroke.color == egui::epaint::ColorMode::Solid(color)
            {
                Some(path.points.clone())
            } else {
                None
            }
        })
        .collect()
}

// RC-SWITCH-1.3: a read-only switch is edged in dashes that follow its rounded ends, with a gap
// between them and the fill of one that is on.
#[test]
fn a_read_only_switch_dashes_along_its_pill() {
    use rusty_components::{BooleanField, BooleanVariant, Size};
    for size in Size::ALL {
        for on in [false, true] {
            let mut harness = Harness::new_ui(move |ui| {
                let _ = BooleanField::new("Alerts", &mut Some(on))
                    .variant(BooleanVariant::Switch)
                    .size(size)
                    .read_only(true)
                    .show(ui);
            });
            harness.run();
            let theme = rusty_components::Theme::of_ctx(&harness.ctx);
            let (edge, fill) = if on {
                (theme.accent(), theme.accent())
            } else {
                (theme.border_strong(), theme.surface())
            };
            let dashes = lines_in(&harness, edge);
            assert!(dashes.len() >= 8, "{size:?} {on}: {} dashes", dashes.len());
            let points: Vec<egui::Pos2> = dashes.iter().flatten().copied().collect();
            let middle = egui::Rect::from_points(&points);
            let radius = middle.height() / 2.0;
            for point in &points {
                let core = point
                    .x
                    .clamp(middle.left() + radius, middle.right() - radius);
                let away = point.distance(egui::pos2(core, middle.center().y));
                assert!(
                    (away - radius).abs() < 0.2,
                    "{size:?} {on}: {point:?} is on the pill {middle:?}"
                );
            }
            // Each dash is followed by a gap as long as itself.
            let first = dashes[0].last().copied().unwrap_or_default();
            let gap = first.distance(dashes[1][0]);
            assert!((2.0..4.0).contains(&gap), "{size:?} {on}: a gap of {gap}");
            let track = track_shapes(&harness, middle.expand(1.0));
            assert_eq!(track.len(), 1, "{size:?} {on}: {track:?}");
            assert_eq!(track[0].fill, fill);
            let inside = track[0].rect.left() - middle.left();
            assert_eq!(
                inside > 1.0,
                on,
                "{size:?} {on}: the fill starts {inside} in"
            );
        }
    }
}

// RC-CHECKBOX-1.5: a disabled box that is ticked is one see-through shape, so its edge is no darker
// than its fill.
#[test]
fn a_disabled_checkbox_has_no_darker_edge() {
    let mut harness = Harness::new_ui(|ui| {
        ui.add_enabled(false, Checkbox::new(&mut true, "Alerts"));
    });
    harness.run();
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let row = harness
        .get_by_role_and_label(Role::CheckBox, "Alerts")
        .rect();
    let shapes = track_shapes(&harness, row.shrink2(egui::vec2(0.0, 2.0)));
    assert_eq!(shapes.len(), 1, "no edge over the fill: {shapes:?}");
    assert_eq!(shapes[0].stroke.color, shapes[0].fill);
    assert!(shapes[0].fill.a() < theme.accent().a(), "{shapes:?}");
}

// RC-CHECKBOX-1.6: a read-only box is edged in dashes that follow its corners, with a gap between
// them and the fill of one that is ticked or mixed, in light and dark.
#[test]
fn a_read_only_checkbox_shows_its_dashes() {
    use rusty_components::{BooleanField, Size};
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        for size in Size::ALL {
            for value in [Some(false), Some(true), None] {
                let mut harness = Harness::new_ui(move |ui| {
                    let _ = BooleanField::new("Alerts", &mut value.clone())
                        .size(size)
                        .read_only(true)
                        .show(ui);
                });
                harness.ctx.set_theme(theme);
                harness.run();
                let theme = rusty_components::Theme::of_ctx(&harness.ctx);
                let on = value != Some(false);
                let (edge, fill) = if on {
                    (theme.accent(), theme.accent())
                } else {
                    (theme.border_strong(), theme.canvas())
                };
                let what = format!("{size:?} {value:?}");
                let ends = dash_ends_in(&harness, edge);
                assert!(ends.len() >= 16, "{what}: {} ends", ends.len());
                let edge = egui::Rect::from_points(&ends).expand(0.5);
                assert!((edge.width() - size.mark_size(theme.tokens)).abs() < 0.6);
                let boxes = track_shapes(&harness, edge.expand(0.5));
                assert_eq!(boxes.len(), 1, "{what}: {boxes:?}");
                assert_eq!(boxes[0].fill, fill, "{what}");
                let inside = boxes[0].rect.left() - edge.left();
                assert_eq!(inside > 1.5, on, "{what}: the fill starts {inside} in");
            }
        }
    }
}

// RC-CHOICE-1.3, RC-CHOICE-GROUP-1.5, RC-CHOICE-GROUP-2.3: a read-only radio is edged in dashes as wide as the mark,
// picked or not, with a gap between them and the ring of the picked one, in light and dark.
#[test]
fn a_read_only_radio_shows_its_dashes() {
    use rusty_components::{Choice, ChoiceGroup, Size};
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        for size in Size::ALL {
            for read_only in [true, false] {
                let mut harness = Harness::new_ui(move |ui| {
                    let _ = ChoiceGroup::new("Plan", &mut Some(1))
                        .choices([Choice::new(1, "Free"), Choice::new(2, "Team")])
                        .size(size)
                        .read_only(read_only)
                        .show(ui);
                });
                harness.ctx.set_theme(theme);
                harness.run();
                let theme = rusty_components::Theme::of_ctx(&harness.ctx);
                let side = size.mark_size(theme.tokens);
                let what = format!("{size:?}, read-only {read_only}");
                let discs = circles_in(&harness, theme.accent());
                assert_eq!(discs.len(), 1, "{what}: {discs:?}");
                let (center, disc) = discs[0];
                let dot = side / 2.0 - (side * 0.3).floor();
                if !read_only {
                    for edge in [theme.accent(), theme.border_strong()] {
                        assert_eq!(lines_in(&harness, edge).len(), 0, "{what}");
                    }
                    assert_eq!(disc, side / 2.0, "{what}");
                    assert!(has_dot(&harness, center, dot), "{what}");
                    continue;
                }
                for edge in [theme.accent(), theme.border_strong()] {
                    // Dashes 3 px long and 3 px apart, a whole number of them.
                    let dashes = lines_in(&harness, edge);
                    let around = std::f32::consts::PI * (side - 1.0);
                    assert_eq!(dashes.len(), (around / 6.0).round() as usize, "{what}");
                    let points: Vec<egui::Pos2> = dashes.into_iter().flatten().collect();
                    let edge = egui::Rect::from_points(&points).expand(0.5);
                    assert!((edge.width() - side).abs() < 0.6, "{what}: {edge:?}");
                }
                for end in lines_in(&harness, theme.accent()).into_iter().flatten() {
                    // The dashes reach half a pixel further in than their middle.
                    let gap = end.distance(center) - 0.5 - disc;
                    assert!((gap - 1.0).abs() < 0.1, "{what}: a gap of {gap}");
                }
                assert!(has_dot(&harness, center, dot - 1.0), "{what}");
            }
        }
    }
}

/// Whether a dot of `radius` in the color on a fill is painted at `center`.
fn has_dot<S>(harness: &Harness<'_, S>, center: egui::Pos2, radius: f32) -> bool {
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    circles_in(harness, theme.on_fill())
        .iter()
        .any(|(at, drawn)| *at == center && (drawn - radius).abs() < 0.01)
}

// RC-CAROUSEL-1.3: the current thumbnail, and it alone, stands over an accent bar as wide as it,
// which moves with the choice.
#[test]
fn an_accent_bar_marks_the_current_thumbnail() {
    let mut harness = Harness::new_ui_state(
        |ui, index: &mut usize| {
            let _ = Carousel::new("views", "Views", 3)
                .index(index)
                .thumbnails(|_, _| {})
                .show(ui, |ui, _| {
                    ui.label("View");
                });
        },
        0,
    );
    harness.run();
    let accent = rusty_components::Theme::of_ctx(&harness.ctx).accent();
    for slide in ["Slide 1", "Slide 3"] {
        harness.get_by_role_and_label(Role::Button, slide).click();
        harness.run();
        let picture = harness.get_by_role_and_label(Role::Button, slide).rect();
        let shapes = &harness.output().shapes;
        let bars: Vec<egui::Rect> = shapes
            .iter()
            .filter_map(|clipped| {
                if let egui::Shape::Rect(bar) = &clipped.shape
                    && bar.fill == accent
                {
                    Some(bar.rect)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(bars.len(), 1, "{slide}: {bars:?}");
        assert_eq!(bars[0].x_range(), picture.x_range(), "{slide}");
        assert!(bars[0].top() > picture.bottom(), "{slide}: under it");
    }
}

// RC-BUTTON-1.4, RC-BUTTON-1.5, RC-BUTTON-1.6: an icon button is a ghost square; a pending button
// keeps its size and its focus; a disabled one is dimmed.
#[test]
fn a_buttons_states_keep_its_box() {
    let mut harness = Harness::new_ui(|ui| {
        ui.add(Button::icon(rusty_components::Glyph::Trash, "Delete"));
        ui.add(Button::new("Save"));
        ui.add(Button::new("Save").pending(true));
        ui.add(Button::new("Close").enabled(false));
    });
    harness.run_steps(3);
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let icon = harness.rect_of(Role::Button, "Delete");
    assert_eq!(icon.width(), icon.height());
    let frame = crate::drawing::frame_over(&harness.output().shapes, icon);
    assert!(frame.is_none_or(|(fill, _)| fill == egui::Color32::TRANSPARENT));
    let saves: Vec<_> = harness
        .get_all_by_role_and_label(Role::Button, "Save")
        .collect();
    let [plain, pending] = &saves[..] else {
        panic!("two Save buttons");
    };
    assert_eq!(plain.rect().size(), pending.rect().size());
    pending.focus();
    harness.run_steps(2);
    assert!(
        harness
            .get_all_by_role_and_label(Role::Button, "Save")
            .last()
            .is_some_and(|save| save.is_focused())
    );
    let close = crate::drawing::painted_text(&harness, "Close");
    assert_ne!(close.color, theme.text(), "dimmed");
}

// RC-BUTTON-1.5: a pending button tells assistive technology that it is busy and takes no press,
// and keeps its name and the focus.
#[test]
fn a_pending_button_reads_as_busy() {
    let mut harness = Harness::new_ui(|ui| {
        ui.add(Button::new("Save").pending(true));
        ui.add(ToggleButton::new(&mut true, "Pin").button(|button| button.pending(true)));
        ui.add(Button::new("Send"));
    });
    harness.focus(Role::Button, "Save").run_steps(2);
    for (label, pending) in [("Save", true), ("Pin", true), ("Send", false)] {
        let node = harness.get_by_role_and_label(Role::Button, label);
        assert_eq!(node.accesskit_node().is_disabled(), pending, "{label}");
        assert_eq!(node.accesskit_node().data().is_busy(), pending, "{label}");
    }
    assert!(harness.has_focus(Role::Button, "Save"));
}

// RC-SEGMENTED-1.5: an icon-only segment is as wide as its icon and its size's padding.
#[test]
fn icon_only_segments_keep_their_padding() {
    use rusty_components::{Glyph, Size};
    for (size, width) in [
        (Size::Xs, 24.0),
        (Size::Sm, 28.0),
        (Size::Md, 36.0),
        (Size::Lg, 44.0),
    ] {
        let mut harness = Harness::new_ui(move |ui| {
            ui.add(
                SegmentedChoice::new(&mut 0, [(0, "List"), (1, "Board")])
                    .icon_only(vec![Glyph::Bars3, Glyph::ViewColumns])
                    .size(size),
            );
        });
        harness.run();
        let board = harness.rect_of(Role::RadioButton, "Board");
        assert!((board.width() - width).abs() < 0.5, "{size:?}: {board:?}");
    }
}

// RC-CHOICE-GROUP-1.3: a one-line description stands right under its choice, which is no taller
// for it than the line.
#[test]
fn a_short_description_stands_right_under_its_choice() {
    let tops = |description: Option<&'static str>| {
        let mut harness = Harness::new_ui(move |ui| {
            let mut basic = Choice::new(1, "Basic");
            if let Some(text) = description {
                basic = basic.description(text);
            }
            let _ = ChoiceGroup::new("Plan", &mut Some(1))
                .choices([basic, Choice::new(2, "Plus")])
                .show(ui);
        });
        harness.run();
        let text = description.map(|text| assert_painted(&harness, text));
        let rect = |label: &str| harness.rect_of(Role::RadioButton, label);
        (rect("Basic"), text, rect("Plus").top())
    };
    let (basic, text, under) = tops(Some("One workspace"));
    let text = text.expect("the description is painted");
    assert!(
        (text.top() - basic.bottom()).abs() < 1.5,
        "{text:?} under {basic:?}"
    );
    let (_, _, plain) = tops(None);
    let taller = under - plain;
    assert!(
        (taller - text.height()).abs() < 1.5,
        "{taller} for {text:?}"
    );
}

// RC-CHECKBOX-1.2: a box keeps square corners in the shadcn flavor, whose small radius is round.
#[test]
fn a_shadcn_checkbox_is_no_circle() {
    use rusty_components::Size;
    for size in Size::ALL {
        let mut harness = Harness::new_ui(move |ui| {
            ui.add(Checkbox::new(&mut true, "Notes").size(size));
        });
        rusty_theme::install(&harness.ctx, rusty_theme::Flavor::Shadcn);
        harness.run();
        let theme = rusty_components::Theme::of_ctx(&harness.ctx);
        let rects = super::drawing::painted_rects(&harness.output().shapes);
        let boxed = rects.iter().find(|rect| rect.fill == theme.accent());
        let corner = boxed.map(|rect| rect.corner_radius);
        assert_eq!(corner, Some(egui::CornerRadius::same(4)), "{size:?}");
    }
}

// RC-TABS-1.3: a tab's icon is drawn before its label, in the label's color.
#[test]
fn tabs_draw_their_icons() {
    let mut harness = Harness::new_ui_state(
        |ui, current: &mut u8| {
            let _ = Tabs::new(current, [(0, "Code"), (1, "Issues")])
                .icons(vec![Some(rusty_components::Glyph::Users), None])
                .show(ui);
        },
        0,
    );
    harness.run();
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let side = theme.tokens.icon_size_lg;
    let label = crate::drawing::painted_text(&harness, "Code");
    let icon = egui::Rect::from_center_size(
        egui::pos2(label.rect.left() - 6.0 - side / 2.0, label.rect.center().y),
        egui::Vec2::splat(side + 4.0),
    );
    let mut shapes = harness.output().shapes.clone();
    shapes.retain(|clipped| icon.contains_rect(clipped.shape.visual_bounding_rect()));
    crate::drawing::assert_draws_glyph(
        &crate::drawing::outline(&shapes, label.color),
        rusty_components::Glyph::Users,
        side,
        label.color,
        "the tab's icon",
    );
}
