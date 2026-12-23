//! Behaviour of the navigation widgets, driven through their accessibility tree as a user would:
//! by role and label, with clicks and keys.

use egui::{Key, Role, accesskit::Toggled, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    ActionOverflow, ActionRow, Badge, Breadcrumb, BreadcrumbOverflow, Crumb, DragHandle, Glyph,
    MenuEntry, NavigationLink, NavigationMenu, OverflowList, Reaction, ReactionBar,
    ReactionPresentation, RowAction, Trace, TraceLine, ZoomControl,
};

fn trail() -> Vec<Crumb> {
    vec![
        Crumb::new("Home").id("home"),
        Crumb::new("Garden").id("garden"),
        Crumb::new("Orchard").id("orchard"),
        Crumb::new("South wall").id("south"),
        Crumb::new("Row four"),
    ]
}

fn focused_label(harness: &Harness<'_, impl Sized>) -> Option<String> {
    harness
        .query_by(|node| node.is_focused() && node.label().is_some())
        .and_then(|node| node.accesskit_node().label())
}

// RC-BREADCRUMB-1.2, RC-BREADCRUMB-1.3: crumbs before the current one are links that report
// their id; the current one is not activatable.
#[test]
fn breadcrumb_links_report_their_crumb() {
    let mut harness = Harness::new_ui_state(
        |ui, actions: &mut Vec<String>| {
            if let Some(id) = Breadcrumb::new(trail()).show(ui).action {
                actions.push(id);
            }
        },
        Vec::new(),
    );
    harness.get_by_role_and_label(Role::Link, "Garden").click();
    harness.run();
    harness
        .get_by_role_and_label(Role::Link, "Row four")
        .click();
    harness.run();
    assert_eq!(harness.state(), &vec!["garden".to_owned()]);
    assert!(
        harness
            .get_by_label("Row four")
            .accesskit_node()
            .is_disabled()
    );
}

// RC-BREADCRUMB-2.2: the arrow keys move between crumbs other than the current one, stopping at
// both ends; Home and End reach the first and last.
#[test]
fn breadcrumb_arrow_keys_move_between_crumbs() {
    let mut harness = Harness::new_ui(|ui| {
        let _ = Breadcrumb::new(trail()).show(ui);
    });
    harness.get_by_label("Home").focus();
    harness.run();
    harness.key_press(Key::ArrowRight);
    harness.run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Garden"));
    harness.key_press(Key::End);
    harness.run();
    assert_eq!(focused_label(&harness).as_deref(), Some("South wall"));
    harness.key_press(Key::ArrowRight);
    harness.run();
    assert_eq!(focused_label(&harness).as_deref(), Some("South wall"));
    harness.key_press(Key::Home);
    harness.run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Home"));
}

// RC-BREADCRUMB-2.6: two trails with one name and the same crumbs in one place are two sets of
// links: Tab reaches each, and each reports its own press.
#[test]
fn two_breadcrumbs_in_one_place_keep_apart() {
    let mut harness = Harness::new_ui_state(
        |ui, pressed: &mut Vec<usize>| {
            for index in 0..2 {
                let crumbs = vec![Crumb::new("Home"), Crumb::new("Garden")];
                if Breadcrumb::new(crumbs).show(ui).action.is_some() {
                    pressed.push(index);
                }
            }
            ui.add(rusty_components::Button::new("after"));
        },
        Vec::new(),
    );
    let mut stops = Vec::new();
    for _ in 0..3 {
        harness.key_press(Key::Tab);
        harness.run();
        stops.push(focused_label(&harness).unwrap_or_default());
        if stops.len() < 3 {
            harness.key_press(Key::Enter);
            harness.run();
        }
    }
    assert_eq!(stops, ["Home", "Home", "after"]);
    assert_eq!(harness.state(), &vec![0, 1]);
}

// RC-BREADCRUMB-1.7: a narrow menu trail keeps the first and current crumbs and lists the
// hidden ones in a menu named by their count.
#[test]
fn breadcrumb_menu_keeps_first_and_current() {
    let mut harness = Harness::builder()
        .with_size(vec2(260.0, 80.0))
        .build_ui(|ui| {
            let _ = Breadcrumb::new(trail())
                .overflow(BreadcrumbOverflow::Menu)
                .show(ui);
        });
    harness.run();
    let _ = harness.get_by_label("Home");
    let _ = harness.get_by_label("Row four");
    assert!(harness.query_by_label("Garden").is_none());
    harness.get_by_label_contains("more item").click();
    harness.run();
    let _ = harness.get_by_label("Garden");
}

// RC-BREADCRUMB-1.8: a crumb's menu of nearby places reports the chosen place.
#[test]
fn breadcrumb_places_menu_reports_the_place() {
    let mut harness = Harness::new_ui_state(
        |ui, actions: &mut Vec<String>| {
            let crumbs = vec![
                Crumb::new("Home").id("home"),
                Crumb::new("South wall")
                    .id("south")
                    .places(vec![MenuEntry::item("north", "North wall").into()]),
                Crumb::new("Row four"),
            ];
            if let Some(id) = Breadcrumb::new(crumbs).show(ui).action {
                actions.push(id);
            }
        },
        Vec::new(),
    );
    harness.get_by_label("Places beside South wall").click();
    harness.run();
    harness.get_by_label("North wall").click();
    harness.run();
    assert_eq!(harness.state(), &vec!["north".to_owned()]);
}

// RC-OVERFLOW-LIST-1.1: a narrow row draws the items that fit and leaves the rest to the
// indicator.
#[test]
fn overflow_list_hides_what_does_not_fit() {
    let fruit = ["Apple", "Banana", "Cherry", "Damson", "Elderberry", "Fig"];
    let mut harness = Harness::builder()
        .with_size(vec2(220.0, 60.0))
        .build_ui_state(
            |ui, hidden: &mut usize| {
                let response = OverflowList::new("fruit").show(
                    ui,
                    &fruit,
                    |fruit| *fruit,
                    |ui, fruit, _| {
                        ui.add(Badge::new(*fruit));
                    },
                    |ui, rest| {
                        ui.add(Badge::new(format!("+{}", rest.len())));
                    },
                );
                *hidden = response.hidden.len();
            },
            0,
        );
    harness.run();
    let hidden = *harness.state();
    assert!(hidden > 0 && hidden < fruit.len(), "hid {hidden}");
    let _ = harness.get_by_label(&format!("+{hidden}"));
    assert!(harness.query_by_label("Fig").is_none());
    let _ = harness.get_by_label("Apple");
}

// RC-NAVIGATION-MENU-2.2, RC-NAVIGATION-MENU-2.4: a press opens an item's panel and Escape
// closes it; a press on another item opens that one instead.
#[test]
fn navigation_menu_opens_by_press_and_closes_on_escape() {
    let mut harness = Harness::new_ui(|ui| {
        let _ = NavigationMenu::new("Main")
            .open_on_hover(false)
            .show(ui, |nav| {
                nav.link(NavigationLink::new("Home").current(true));
                nav.item("guides", "Guides", |panel| {
                    panel.link(NavigationLink::new("Planting"));
                });
                nav.item("tools", "Tools", |panel| {
                    panel.link(NavigationLink::new("Planner"));
                });
            });
    });
    assert!(harness.query_by_label("Planting").is_none());
    harness
        .get_by_role_and_label(Role::Button, "Guides")
        .click();
    harness.run();
    let _ = harness.get_by_role_and_label(Role::Link, "Planting");
    harness.get_by_role_and_label(Role::Button, "Tools").click();
    harness.run();
    assert!(harness.query_by_label("Planting").is_none());
    let _ = harness.get_by_role_and_label(Role::Link, "Planner");
    harness.get_by_role_and_label(Role::Button, "Tools").focus();
    harness.run();
    harness.key_press(Key::Escape);
    harness.run();
    assert!(harness.query_by_label("Planner").is_none());
}

// RC-NAVIGATION-MENU-2.4: following a link in a panel closes it.
#[test]
fn navigation_menu_link_closes_the_panel() {
    let mut harness = Harness::new_ui_state(
        |ui, followed: &mut Option<String>| {
            let response = NavigationMenu::new("Main").show(ui, |nav| {
                nav.item("guides", "Guides", |panel| {
                    panel.link(NavigationLink::new("Planting"));
                });
            });
            if response.followed.is_some() {
                followed.clone_from(&response.followed);
            }
        },
        None,
    );
    harness.get_by_label("Guides").click();
    harness.run();
    harness.get_by_label("Planting").click();
    harness.run();
    assert_eq!(harness.state().as_deref(), Some("Planting"));
    assert!(harness.query_by_label("Planting").is_none());
}

fn actions() -> Vec<RowAction> {
    vec![
        RowAction::new("bold", "Bold")
            .glyph(Glyph::Bold)
            .selected(true),
        RowAction::new("italic", "Italic").glyph(Glyph::Italic),
        RowAction::new("link", "Link").glyph(Glyph::Link),
        RowAction::new("share", "Share")
            .glyph(Glyph::ArrowUpTray)
            .enabled(false)
            .tooltip("Save first"),
        RowAction::new("arrange", "Arrange")
            .glyph(Glyph::AdjustmentsHorizontal)
            .items(vec![MenuEntry::item("up", "Move up").into()]),
    ]
}

#[derive(Default)]
struct Pressed {
    pressed: Vec<String>,
    chosen: Vec<(String, String)>,
}

// RC-ACTION-ROW-1.2, RC-ACTION-ROW-1.6: actions report presses by id; a menu action reports
// the chosen item with its own id.
#[test]
fn action_row_reports_presses_and_menu_choices() {
    let mut harness = Harness::new_ui_state(
        |ui, pressed: &mut Pressed| {
            let response = ActionRow::new("row").show(ui, &actions());
            pressed.pressed.extend(response.pressed);
            pressed.chosen.extend(response.chosen);
        },
        Pressed::default(),
    );
    harness.get_by_label("Italic").click();
    harness.run();
    harness.get_by_label("Arrange").click();
    harness.run();
    harness.get_by_label("Move up").click();
    harness.run();
    assert_eq!(harness.state().pressed, vec!["italic".to_owned()]);
    assert_eq!(
        harness.state().chosen,
        vec![("arrange".to_owned(), "up".to_owned())]
    );
    assert_eq!(
        harness.get_by_label("Bold").accesskit_node().toggled(),
        Some(Toggled::True)
    );
}

// RC-ACTION-ROW-1.5, RC-BUTTON-1.8, RC-BUTTON-1.9: a disabled action with its own tooltip stays
// focusable but refuses presses.
#[test]
fn disabled_action_with_tooltip_stays_focusable() {
    let mut harness = Harness::new_ui_state(
        |ui, pressed: &mut Pressed| {
            let response = ActionRow::new("row").show(ui, &actions());
            pressed.pressed.extend(response.pressed);
        },
        Pressed::default(),
    );
    harness.get_by_label("Share").focus();
    harness.run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Share"));
    harness.get_by_label("Share").click();
    harness.run();
    assert_eq!(harness.state().pressed, Vec::<String>::new());
}

// RC-ACTION-ROW-2.4: in a toolbar the arrow keys move focus between the actions.
#[test]
fn action_toolbar_moves_focus_with_arrows() {
    let mut harness = Harness::new_ui(|ui| {
        let _ = ActionRow::new("row")
            .toolbar("Formatting")
            .show(ui, &actions());
    });
    let _ = harness.get_by_role_and_label(Role::Toolbar, "Formatting");
    harness.get_by_label("Bold").focus();
    harness.run();
    harness.key_press(Key::ArrowRight);
    harness.run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Italic"));
    harness.key_press(Key::ArrowLeft);
    harness.run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Bold"));
}

// RC-ACTION-ROW-2.5: actions that do not fit move to a more menu that runs them.
#[test]
fn action_row_overflow_menu_lists_hidden_actions() {
    let mut harness = Harness::builder()
        .with_size(vec2(110.0, 60.0))
        .build_ui_state(
            |ui, pressed: &mut Pressed| {
                let response = ActionRow::new("row")
                    .overflow(ActionOverflow::Menu)
                    .show(ui, &actions());
                pressed.pressed.extend(response.pressed);
            },
            Pressed::default(),
        );
    harness.run();
    assert!(harness.query_by_label("Link").is_none());
    harness.get_by_label_contains("more item").click();
    harness.run();
    harness.get_by_label("Link").click();
    harness.run();
    assert_eq!(harness.state().pressed, vec!["link".to_owned()]);
}

// RC-ZOOM-CONTROL-1.3, RC-ZOOM-CONTROL-1.5: the step buttons request the neighbouring levels and
// the value shows the percentage; the last level disables zoom in but keeps it focusable.
#[test]
fn zoom_steps_between_levels() {
    let mut harness = Harness::new_ui_state(
        |ui, zoom: &mut f64| {
            let _ = ZoomControl::new(zoom)
                .levels(vec![50.0, 100.0, 200.0])
                .show(ui);
        },
        137.5,
    );
    let _ = harness.get_by_label("137.5%");
    harness.get_by_label("Zoom in").click();
    harness.run();
    assert!((*harness.state() - 200.0).abs() < 1e-9);
    let _ = harness.get_by_label("200%");
    let zoom_in = harness.get_by_label("Zoom in");
    assert!(zoom_in.accesskit_node().is_disabled());
    zoom_in.focus();
    harness.run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Zoom in"));
    harness.get_by_label("Zoom out").click();
    harness.run();
    assert!((*harness.state() - 100.0).abs() < 1e-9);
}

// RC-ZOOM-CONTROL-1.4: the arrow keys on the slider step one stop, Home and End reach the ends.
#[test]
fn zoom_slider_steps_with_keys() {
    let mut harness = Harness::new_ui_state(
        |ui, zoom: &mut f64| {
            let _ = ZoomControl::new(zoom)
                .levels(vec![50.0, 100.0, 200.0])
                .show(ui);
        },
        100.0,
    );
    harness
        .get_by_role_and_label(Role::Slider, "Zoom level")
        .focus();
    harness.run();
    harness.key_press(Key::ArrowRight);
    harness.run();
    assert!((*harness.state() - 200.0).abs() < 1e-9);
    harness.key_press(Key::Home);
    harness.run();
    assert!((*harness.state() - 50.0).abs() < 1e-9);
}

// RC-ZOOM-CONTROL-1.6: reset requests the reset value and is disabled at it.
#[test]
fn zoom_reset_requests_reset_value() {
    let mut harness = Harness::new_ui_state(
        |ui, zoom: &mut f64| {
            let _ = ZoomControl::new(zoom).reset(100.0).show(ui);
        },
        300.0,
    );
    harness.get_by_label("Reset zoom").click();
    harness.run();
    assert!((*harness.state() - 100.0).abs() < 1e-9);
    assert!(
        harness
            .get_by_label("Reset zoom")
            .accesskit_node()
            .is_disabled()
    );
}

// RC-DRAG-HANDLE-1.1, RC-DRAG-HANDLE-1.3: the handle is a button named after its row, disabled
// for a row that cannot move.
#[test]
fn drag_handle_is_named_and_disables() {
    let harness = Harness::new_ui(|ui| {
        let _ = ui.add(DragHandle::new("Drag Apples"));
        let _ = ui.add(DragHandle::new("Drag Pears").enabled(false));
    });
    assert!(
        !harness
            .get_by_role_and_label(Role::Button, "Drag Apples")
            .accesskit_node()
            .is_disabled()
    );
    assert!(
        harness
            .get_by_role_and_label(Role::Button, "Drag Pears")
            .accesskit_node()
            .is_disabled()
    );
}

// RC-TRACE-1.1, RC-TRACE-2.1: lines read their title and description; a collapsible step shows
// its details on press.
#[test]
fn trace_step_shows_details_on_press() {
    let mut harness = Harness::new_ui(|ui| {
        Trace::new().show(ui, |trace| {
            trace.line(TraceLine::new("Read notes.txt").description("0.2s"));
            trace.collapsible(TraceLine::new("Thought for 3s"), |ui| {
                ui.label("Compared both lists");
            });
        });
    });
    let _ = harness.get_by_label("Read notes.txt 0.2s");
    assert!(harness.query_by_label("Compared both lists").is_none());
    harness
        .get_by_role_and_label(Role::Button, "Thought for 3s")
        .click();
    harness.run();
    let _ = harness.get_by_label("Compared both lists");
}

fn reactions() -> Vec<Reaction> {
    vec![
        Reaction::new("👍")
            .count(5)
            .people(["Ana Lima", "Ben Ode"])
            .reacted(true),
        Reaction::new("🎉").people(["Ana Lima"]),
        Reaction::new("👀").count(0),
    ]
}

// RC-REACTION-BAR-1.1, RC-REACTION-BAR-1.3: chips are toggles named by who reacted; pressing one
// asks for the opposite state, and a reaction counting nobody draws no chip.
#[test]
fn reaction_chips_toggle() {
    let mut harness = Harness::new_ui_state(
        |ui, toggled: &mut Vec<(String, bool)>| {
            let list = reactions();
            toggled.extend(ReactionBar::new(&list).show(ui).toggled);
        },
        Vec::new(),
    );
    let thumbs = harness.get_by_label("👍 5, reacted by Ana Lima, Ben Ode and 3 others");
    assert_eq!(thumbs.accesskit_node().toggled(), Some(Toggled::True));
    thumbs.click();
    harness.run();
    harness.get_by_label("🎉 1, reacted by Ana Lima").click();
    harness.run();
    assert_eq!(
        harness.state(),
        &vec![("👍".to_owned(), false), ("🎉".to_owned(), true)]
    );
    assert!(harness.query_by_label_contains("👀").is_none());
    let _ = harness.get_by_label("Add reaction");
}

// RC-REACTION-BAR-1.4: the add button opens the emoji picker; choosing an emoji the reader has not
// reacted with turns it on, and the picker closes.
#[test]
fn add_button_opens_the_emoji_picker() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(700.0, 700.0))
        .build_ui_state(
            |ui, toggled: &mut Vec<(String, bool)>| {
                let list = reactions();
                toggled.extend(ReactionBar::new(&list).show(ui).toggled);
            },
            Vec::new(),
        );
    harness.get_by_label("Add reaction").click();
    harness.run();
    harness.get_by_role_and_label(Role::Dialog, "Emoji picker");
    harness
        .get_by_role_and_label(Role::Row, "grinning face")
        .click();
    harness.run();
    assert_eq!(harness.state(), &vec![("\u{1F600}".to_owned(), true)]);
    assert!(
        harness
            .query_by_role_and_label(Role::Dialog, "Emoji picker")
            .is_none()
    );
}

// RC-REACTION-BAR-1.5: a read-only bar has no add button and its chips refuse presses.
#[test]
fn read_only_reactions_refuse_presses() {
    let mut harness = Harness::new_ui_state(
        |ui, toggled: &mut Vec<(String, bool)>| {
            let list = reactions();
            toggled.extend(ReactionBar::new(&list).toggles(false).show(ui).toggled);
        },
        Vec::new(),
    );
    assert!(harness.query_by_label("Add reaction").is_none());
    harness.get_by_label("🎉 1, reacted by Ana Lima").click();
    harness.run();
    assert_eq!(*harness.state(), Vec::<(String, bool)>::new());
}

// RC-REACTION-BAR-1.7: the summary chip names every reaction and the reader's own.
#[test]
fn reaction_summary_names_everything() {
    let harness = Harness::new_ui(|ui| {
        let list = reactions();
        let _ = ReactionBar::new(&list)
            .presentation(ReactionPresentation::Summary)
            .show(ui);
    });
    let _ = harness.get_by_label(
        "6 reactions: 👍 5, reacted by Ana Lima, Ben Ode and 3 others, 🎉 1, reacted by Ana Lima. \
         You reacted with 👍",
    );
}

// RC-TRACE-2.2: steps keep their own state by their place, whatever their titles, or by their key
// when steps come and go before them.
#[test]
fn trace_steps_keep_their_own_state() {
    #[derive(Default)]
    struct State {
        renamed: bool,
        first: bool,
    }
    let mut harness = Harness::new_ui_state(
        |ui, state: &mut State| {
            Trace::new().show(ui, |trace| {
                trace.collapsible(TraceLine::new("Read a file"), |ui| ui.label("one.txt"));
                trace.collapsible(TraceLine::new("Read a file"), |ui| ui.label("two.txt"));
                let title = if state.renamed {
                    "Ran for 3 s"
                } else {
                    "Running"
                };
                trace.collapsible(TraceLine::new(title), |ui| ui.label("output"));
            });
            Trace::new().show(ui, |trace| {
                if state.first {
                    trace.collapsible(TraceLine::new("Started").key("start"), |ui| {
                        ui.label("at noon")
                    });
                }
                trace.collapsible(TraceLine::new("Searched").key("search"), |ui| {
                    ui.label("3 results")
                });
            });
        },
        State::default(),
    );
    let press = |harness: &mut Harness<'_, State>, label: &str, nth: usize| {
        harness
            .get_all_by_role_and_label(Role::Button, label)
            .nth(nth)
            .expect("the step is there")
            .click();
        harness.run();
    };
    press(&mut harness, "Read a file", 0);
    harness.get_by_label("one.txt");
    assert!(harness.query_by_label("two.txt").is_none());
    press(&mut harness, "Running", 0);
    press(&mut harness, "Searched", 0);
    harness.state_mut().renamed = true;
    harness.state_mut().first = true;
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Ran for 3 s");
    harness.get_by_label("output");
    harness.get_by_label("3 results");
    assert!(harness.query_by_label("at noon").is_none());
}

// RC-REACTION-BAR-1.9: a chip is known by its emoji: when the focused one leaves, focus goes to
// the add button, not to the chip that takes its place.
#[test]
fn a_leaving_reaction_hands_focus_to_the_add_button() {
    let list = vec![
        Reaction::new("👍").people(["Ana Lima"]).reacted(true),
        Reaction::new("🎉").people(["Ben Ode", "Cleo Diaz"]),
    ];
    let mut harness = Harness::new_ui_state(
        |ui, list: &mut Vec<Reaction>| {
            if let Some((emoji, false)) = ReactionBar::new(list).show(ui).toggled {
                list.retain(|reaction| reaction.emoji() != emoji);
            }
        },
        list,
    );
    harness.run_steps(2);
    harness.get_by_label_contains("👍 1").focus();
    harness.run_steps(2);
    harness.key_press(egui::Key::Enter);
    harness.run_steps(3);
    assert_eq!(harness.state().len(), 1);
    assert_eq!(focused_label(&harness).as_deref(), Some("Add reaction"));
}

/// A menu of a home link, two items and a disabled one, its open item held by the caller.
fn site_menu(hover: bool) -> Harness<'static, (Option<String>, u32)> {
    Harness::builder()
        .with_size(vec2(700.0, 400.0))
        .with_step_dt(0.05)
        .build_ui_state(
            move |ui, (open, changes): &mut (Option<String>, u32)| {
                let response =
                    NavigationMenu::new("Main")
                        .open_on_hover(hover)
                        .show_with(ui, open, |nav| {
                            nav.link(NavigationLink::new("Home").current(true));
                            nav.item("guides", "Guides", |panel| {
                                panel.link(NavigationLink::new("Planting"));
                            });
                            nav.item("tools", "Tools", |panel| {
                                panel.link(NavigationLink::new("Planner"));
                            });
                            nav.item_enabled("shop", "Shop", false, |panel| {
                                panel.link(NavigationLink::new("Seeds"));
                            });
                        });
                *changes += u32::from(response.open_changed);
            },
            (None, 0),
        )
}

// RC-NAVIGATION-MENU-1.1, RC-NAVIGATION-MENU-1.2, RC-NAVIGATION-MENU-2.1, RC-NAVIGATION-MENU-2.5:
// a named navigation landmark of links and item triggers; the caller holds the open item and
// hears of each change; a disabled item stays closed; an open id naming no item opens nothing.
#[test]
fn navigation_menu_is_a_landmark_whose_open_item_the_caller_holds() {
    let mut harness = site_menu(false);
    harness.run();
    harness.get_by_role_and_label(Role::Navigation, "Main");
    harness.get_by_role_and_label(Role::Link, "Home");
    harness
        .get_by_role_and_label(Role::Button, "Guides")
        .click();
    harness.run();
    assert_eq!(harness.state().0.as_deref(), Some("guides"));
    assert_eq!(harness.state().1, 1);
    harness.get_by_role_and_label(Role::Link, "Planting");
    let shop = harness.get_by_role_and_label(Role::Button, "Shop");
    assert!(shop.accesskit_node().is_disabled());
    shop.click();
    harness.run();
    assert_eq!(harness.state().0.as_deref(), Some("guides"));
    assert!(harness.query_by_label("Seeds").is_none());
    harness.state_mut().0 = Some("tools".to_owned());
    harness.run();
    harness.get_by_role_and_label(Role::Link, "Planner");
    assert!(harness.query_by_label("Planting").is_none());
    harness.state_mut().0 = Some("nothing".to_owned());
    harness.run();
    assert!(harness.query_by_label("Planner").is_none());
    assert!(harness.query_by_label("Planting").is_none());
}

// RC-NAVIGATION-MENU-2.3: a resting mouse opens an item after 200 ms; the panel closes 300 ms
// after the pointer leaves the item and its panel.
#[test]
fn navigation_menu_opens_on_a_resting_mouse() {
    let mut harness = site_menu(true);
    harness.run_steps(2);
    let guides = harness.get_by_role_and_label(Role::Button, "Guides").rect();
    harness.event(egui::Event::PointerMoved(guides.center()));
    harness.run_steps(2);
    assert_eq!(harness.state().0, None, "not before 200 ms");
    harness.run_steps(6);
    assert_eq!(harness.state().0.as_deref(), Some("guides"));
    harness.event(egui::Event::PointerMoved(egui::pos2(690.0, 390.0)));
    harness.run_steps(3);
    assert_eq!(
        harness.state().0.as_deref(),
        Some("guides"),
        "not before 300 ms"
    );
    harness.run_steps(8);
    assert_eq!(harness.state().0, None);
}

// RC-BREADCRUMB-1.1, RC-BREADCRUMB-2.1, RC-BREADCRUMB-2.3: the crumbs run in order in a landmark
// named "Breadcrumbs" or by `label`; a disabled trail disables every crumb.
#[test]
fn breadcrumb_is_a_named_landmark_in_order() {
    let mut harness = Harness::new_ui(|ui| {
        let _ = Breadcrumb::new(trail()).show(ui);
        let _ = Breadcrumb::new(vec![Crumb::new("Shed").id("shed"), Crumb::new("Tools")])
            .label("Shed path")
            .enabled(false)
            .show(ui);
    });
    harness.run();
    harness.get_by_role_and_label(Role::Navigation, "Breadcrumbs");
    harness.get_by_role_and_label(Role::Navigation, "Shed path");
    let x = |label: &str| harness.get_by_label(label).rect().center().x;
    assert!(x("Home") < x("Garden") && x("Garden") < x("Orchard") && x("Orchard") < x("Row four"));
    assert!(harness.get_by_label("Shed").accesskit_node().is_disabled());
}

// RC-ACTION-ROW-1.1, RC-ACTION-ROW-1.3: the row draws the actions in the caller's order and
// reports a press by the action's id.
#[test]
fn action_row_keeps_the_callers_order() {
    let mut harness = Harness::new_ui_state(
        |ui, pressed: &mut Pressed| {
            let mut row = actions();
            row.reverse();
            let response = ActionRow::new("row").show(ui, &row);
            pressed.pressed.extend(response.pressed);
        },
        Pressed::default(),
    );
    harness.run();
    let x = |label: &str| harness.get_by_label(label).rect().center().x;
    assert!(x("Arrange") < x("Share") && x("Link") < x("Italic") && x("Italic") < x("Bold"));
    harness.get_by_label("Link").click();
    harness.run();
    assert_eq!(harness.state().pressed, vec!["link".to_owned()]);
}

// RC-ACTION-ROW-1.7: when the focused action leaves the row, focus moves to the next one still
// there.
#[test]
fn action_row_keeps_focus_when_an_action_leaves() {
    let mut harness = Harness::new_ui_state(
        |ui, without_italic: &mut bool| {
            let row: Vec<RowAction> = actions()
                .into_iter()
                .filter(|action| !*without_italic || action.id() != "italic")
                .collect();
            let _ = ActionRow::new("row").show(ui, &row);
        },
        false,
    );
    harness.get_by_label("Italic").focus();
    harness.run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Italic"));
    *harness.state_mut() = true;
    harness.run();
    harness.run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Link"));
}

// RC-NAVIGATION-MENU-2.3, 2.4: a field of the page that lies under the open panel is not in the
// panel: with focus there the panel still closes once the pointer left, while focus in the panel
// keeps it.
#[test]
fn a_page_field_under_the_panel_is_not_inside_it() {
    for (focused, stays) in [("Under", false), ("Planting", true)] {
        let mut harness = Harness::builder()
            .with_size(vec2(600.0, 400.0))
            .build_ui_state(
                |ui, text: &mut String| {
                    let _ = NavigationMenu::new("Main").show(ui, |nav| {
                        nav.item("guides", "Guides", |panel| {
                            panel.link(NavigationLink::new("Planting"));
                        });
                    });
                    ui.add_space(12.0);
                    ui.add(rusty_components::Input::new(text).label("Under"));
                },
                String::new(),
            );
        harness.run();
        if !stays {
            harness.get_by_label(focused).focus();
            harness.run();
        }
        let trigger = harness.get_by_label("Guides").rect().center();
        harness.hover_at(trigger);
        harness.run_steps(20);
        let panel = harness.get_by_label("Planting").rect();
        if stays {
            harness.get_by_label(focused).focus();
            harness.run_steps(4);
        } else {
            let under = harness.get_by_label("Under").rect();
            assert!(under.intersects(panel.expand(16.0)), "the panel covers it");
        }
        harness.hover_at(egui::pos2(590.0, 390.0));
        harness.run_steps(120);
        assert_eq!(
            harness.query_by_label("Planting").is_some(),
            stays,
            "with focus on {focused}"
        );
    }
}

// RC-TRACE-2.1: a step's long title wraps clear of its chevron, which stays inside the trace, and
// its trigger says whether it is expanded.
#[test]
fn a_long_trace_step_keeps_its_chevron_and_says_it_is_expanded() {
    let title = "Read the notes of every garden in the valley before planting the beds";
    let mut harness = Harness::builder()
        .with_size(vec2(300.0, 300.0))
        .build_ui(move |ui| {
            Trace::new().show(ui, |trace| {
                trace.collapsible(TraceLine::new(title), |ui| ui.label("Notes"));
            });
        });
    for expanded in [false, true] {
        harness.run();
        let trigger = harness.get_by_role_and_label(Role::Button, title);
        let node = trigger.accesskit_node();
        assert_eq!(node.data().is_expanded(), Some(expanded));
        assert_eq!(node.toggled(), None);
        let rect = trigger.rect();
        assert!(rect.right() <= 292.0, "{rect}");
        // The chevron is the only glyph: the lines drawn outside the text.
        for clipped in &harness.output().shapes {
            let bounds = clipped.shape.visual_bounding_rect();
            if bounds.is_positive() && bounds.width() < 290.0 {
                assert!(bounds.right() <= rect.right() + 1.0, "{bounds} past {rect}");
            }
        }
        trigger.click();
    }
}
