//! Behaviour of the card and the card grid, driven through their accessibility tree as a user
//! would: by role and label, with clicks and keys.

use std::collections::BTreeSet;

use egui::{Key, Role, accesskit::Toggled};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    Button, Card, CardGrid, CardGridItem, Presentation, PresentationStep, PresentationSteps,
    SelectionMode,
};

fn focused_label(harness: &Harness<'_, impl Sized>) -> Option<String> {
    harness
        .query_by(|node| node.is_focused() && node.label().is_some())
        .and_then(|node| node.accesskit_node().label())
}

// RC-CARD-1.1, RC-CARD-1.2, RC-CARD-1.3: a card is a region named by its title, a heading, with
// its description, actions, body and footer.
#[test]
fn a_card_is_a_region_named_by_its_title() {
    let harness = Harness::new_ui(|ui| {
        Card::new("row")
            .title("Orchard row")
            .description("Twelve trees")
            .heading_level(2)
            .actions(|ui| {
                ui.add(Button::new("Water"));
            })
            .footer(|ui| {
                ui.label("Updated Monday");
            })
            .show(ui, |ui| {
                ui.label("Body text");
            });
    });
    assert!(
        harness
            .query_by_role_and_label(Role::Region, "Orchard row")
            .is_some()
    );
    let heading = harness.get_by_role_and_label(Role::Heading, "Orchard row");
    assert_eq!(heading.accesskit_node().level(), Some(2));
    for text in ["Twelve trees", "Body text", "Updated Monday"] {
        assert!(harness.query_by_label(text).is_some(), "{text}");
    }
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Water")
            .is_some()
    );
}

// RC-CARD-3.1, RC-CARD-3.2: an action card's title is a button, and a press anywhere on the card
// that no inner control takes runs the action.
#[test]
fn a_press_on_an_action_card_activates_it() {
    let mut harness = Harness::new_ui_state(
        |ui, presses: &mut usize| {
            let response = Card::new("open")
                .title("Catalogue")
                .action()
                .actions(|ui| {
                    ui.add(Button::new("Inner"));
                })
                .show(ui, |ui| {
                    ui.label("Body text");
                });
            *presses += usize::from(response.activated);
        },
        0,
    );
    harness
        .get_by_role_and_label(Role::Button, "Catalogue")
        .click();
    harness.run();
    assert_eq!(*harness.state(), 1);
    // A pointer press on plain text in the body reaches the card.
    let at = harness.get_by_label("Body text").rect().center();
    let pos = egui::pos2(at.x, at.y);
    harness.event(egui::Event::PointerMoved(pos));
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run();
    }
    assert_eq!(*harness.state(), 2);
    harness.get_by_role_and_label(Role::Button, "Inner").click();
    harness.run();
    assert_eq!(*harness.state(), 2);
}

// RC-CARD-6.1, RC-CARD-6.2: the toggle, named Details and the title, hides the body and shows the
// summary; a controlled card reports the request and follows its owner.
#[test]
fn the_toggle_collapses_the_card() {
    let mut harness = Harness::new_ui_state(
        |ui, expanded: &mut bool| {
            let response = Card::new("harvest")
                .title("Harvest")
                .collapsible(true)
                .expanded(*expanded)
                .summary(|ui| {
                    ui.label("Forty percent");
                })
                .show(ui, |ui| {
                    ui.label("Body text");
                });
            if let Some(state) = response.expand_requested {
                *expanded = state;
            }
        },
        true,
    );
    let toggle = harness.get_by_role_and_label(Role::Button, "Details Harvest");
    assert_eq!(toggle.accesskit_node().data().is_expanded(), Some(true));
    assert!(harness.query_by_label("Forty percent").is_none());
    toggle.click();
    harness.run();
    assert!(!*harness.state());
    assert!(harness.query_by_label("Body text").is_none());
    assert!(harness.query_by_label("Forty percent").is_some());
}

// RC-CARD-4.2: a loading card draws placeholders in place of its body and is busy.
#[test]
fn a_loading_card_hides_its_body() {
    let harness = Harness::new_ui(|ui| {
        Card::new("weather")
            .title("Weather")
            .loading(true)
            .show(ui, |ui| {
                ui.label("Body text");
            });
    });
    assert!(harness.query_by_label("Body text").is_none());
    assert!(
        harness
            .get_by_role_and_label(Role::Region, "Weather")
            .accesskit_node()
            .is_busy()
    );
}

// RC-CARD-7.1, RC-CARD-7.2: below its compact breakpoint the card moves its description behind
// More, which reveals it.
#[test]
fn a_narrow_card_moves_regions_behind_more() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(240.0, 400.0))
        .build_ui_state(
            |ui, presentation: &mut Option<Presentation>| {
                let response = Card::new("adaptive")
                    .title("Orchard row")
                    .description("Twelve trees")
                    .presentation_steps(PresentationSteps {
                        compact: Some(PresentationStep::width(360.0)),
                        minimal: None,
                    })
                    .show(ui, |ui| {
                        ui.label("Body text");
                    });
                *presentation = Some(response.presentation);
            },
            None,
        );
    harness.run();
    assert_eq!(*harness.state(), Some(Presentation::Compact));
    assert!(harness.query_by_label("Twelve trees").is_none());
    harness
        .get_by_role_and_label(Role::Button, "Show more Orchard row")
        .click();
    harness.run();
    assert!(harness.query_by_label("Twelve trees").is_some());
}

/// The card grid sample's state.
#[derive(Default)]
struct Grid {
    selection: BTreeSet<String>,
    actions: Vec<String>,
}

fn bed_grid(ui: &mut egui::Ui, grid: &mut Grid) {
    let items: Vec<CardGridItem> = ["North", "South", "East", "West"]
        .iter()
        .map(|title| CardGridItem::new(title.to_lowercase(), *title))
        .collect();
    let response = CardGrid::new("beds")
        .selection_mode(SelectionMode::Multiple)
        .actions(true)
        .min_item_width(150.0)
        .show(ui, &items, &mut grid.selection, |ui, item, slot| {
            let mut card = Card::new(item.key()).title(item.key());
            if let Some(selection) = slot.selection {
                card = card.grid_selection(selection);
            }
            card.show(ui, |_| ());
        });
    grid.actions.extend(response.action);
}

// RC-CARD-5.1: the arrow keys move between cards in two dimensions.
#[test]
fn arrows_move_through_the_grid() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(340.0, 400.0))
        .build_ui_state(bed_grid, Grid::default());
    harness.run();
    harness.get_by_role_and_label(Role::Row, "North").focus();
    harness.run();
    harness.key_press(Key::ArrowRight);
    harness.run();
    assert_eq!(focused_label(&harness).as_deref(), Some("South"));
    harness.key_press(Key::ArrowDown);
    harness.run();
    assert_eq!(focused_label(&harness).as_deref(), Some("West"));
    harness.key_press(Key::Home);
    harness.run();
    assert_eq!(focused_label(&harness).as_deref(), Some("North"));
}

// RC-CARD-5.1: Up in the first row has no card above and stays.
#[test]
fn up_in_the_first_row_stays() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(340.0, 400.0))
        .build_ui_state(bed_grid, Grid::default());
    harness.run();
    harness.get_by_role_and_label(Role::Row, "South").focus();
    harness.run();
    harness.key_press(Key::ArrowUp);
    harness.run();
    assert_eq!(focused_label(&harness).as_deref(), Some("South"));
}

// RC-CARD-5.1: a typed letter moves to the next card whose text starts with it.
#[test]
fn typed_letters_move_through_the_grid() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(340.0, 400.0))
        .build_ui_state(bed_grid, Grid::default());
    harness.run();
    harness.get_by_role_and_label(Role::Row, "North").focus();
    harness.run();
    harness
        .get_by_role_and_label(Role::Row, "North")
        .type_text("w");
    harness.run();
    assert_eq!(focused_label(&harness).as_deref(), Some("West"));
}

// RC-CARD-5.3, RC-CARD-5.4: a press opens a card while none is selected; the checkbox selects,
// and then presses select.
#[test]
fn cards_open_until_some_are_selected() {
    let mut harness = Harness::new_ui_state(bed_grid, Grid::default());
    harness.run();
    harness
        .get_by_role_and_label(Role::Heading, "north")
        .click();
    harness.run();
    assert_eq!(harness.state().actions, vec!["north".to_owned()]);
    harness
        .get_by_role_and_label(Role::CheckBox, "Select south")
        .click();
    harness.run();
    harness.get_by_role_and_label(Role::Heading, "east").click();
    harness.run();
    let selected: Vec<&str> = harness
        .state()
        .selection
        .iter()
        .map(String::as_str)
        .collect();
    assert_eq!(selected, ["east", "south"]);
    assert_eq!(
        harness
            .get_by_role_and_label(Role::Row, "South")
            .accesskit_node()
            .toggled(),
        Some(Toggled::True)
    );
}
