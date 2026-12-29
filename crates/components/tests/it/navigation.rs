//! Behaviour of the navigation widgets, driven through their accessibility tree as a user would:
//! by role and label, with clicks and keys.

use egui::{Key, Modifiers, Role, accesskit::Toggled, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    ActionOverflow, ActionRow, Badge, Breadcrumb, BreadcrumbOverflow, Button, CollapseFrom, Crumb,
    DEFAULT_ZOOM_LEVELS, DragHandle, Glyph, MenuEntry, NavigationLink, NavigationMenu,
    NavigationRail, OverflowList, Reaction, ReactionBar, ReactionPresentation, RowAction, Size,
    Trace, TraceLine, ZoomControl, ZoomPreset,
};

use super::support::{Drive as _, focused_label, press_at, primary, wheel_event};

fn trail() -> Vec<Crumb> {
    vec![
        Crumb::new("Home").id("home"),
        Crumb::new("Garden").id("garden"),
        Crumb::new("Orchard").id("orchard"),
        Crumb::new("South wall").id("south"),
        Crumb::new("Row four"),
    ]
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
    harness.click(Role::Link, "Garden").run();
    harness.click(Role::Link, "Row four").run();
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
    harness.focus_label("Home").run();
    harness.press(Key::ArrowRight).run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Garden"));
    harness.press(Key::End).run();
    assert_eq!(focused_label(&harness).as_deref(), Some("South wall"));
    harness.press(Key::ArrowRight).run();
    assert_eq!(focused_label(&harness).as_deref(), Some("South wall"));
    harness.press(Key::Home).run();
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
        harness.press(Key::Tab).run();
        stops.push(focused_label(&harness).unwrap_or_default());
        if stops.len() < 3 {
            harness.press(Key::Enter).run();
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
    assert!(!harness.shows_label("Garden"));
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
    harness.click_label("Places beside South wall").run();
    harness.click_label("North wall").run();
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
    assert!(!harness.shows_label("Fig"));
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
    assert!(!harness.shows_label("Planting"));
    harness.click(Role::Button, "Guides").run();
    let _ = harness.get_by_role_and_label(Role::Link, "Planting");
    harness.click(Role::Button, "Tools").run();
    assert!(!harness.shows_label("Planting"));
    let _ = harness.get_by_role_and_label(Role::Link, "Planner");
    harness.focus(Role::Button, "Tools").run();
    harness.press(Key::Escape).run();
    assert!(!harness.shows_label("Planner"));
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
    harness.click_label("Guides").run();
    harness.click_label("Planting").run();
    assert_eq!(harness.state().as_deref(), Some("Planting"));
    assert!(!harness.shows_label("Planting"));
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
    harness.click_label("Italic").run();
    harness.click_label("Arrange").run();
    harness.click_label("Move up").run();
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
    harness.focus_label("Share").run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Share"));
    harness.click_label("Share").run();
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
    harness.focus_label("Bold").run();
    harness.press(Key::ArrowRight).run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Italic"));
    harness.press(Key::ArrowLeft).run();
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
    assert!(!harness.shows_label("Link"));
    harness.get_by_label_contains("more item").click();
    harness.run();
    harness.click_label("Link").run();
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
    harness.click_label("Zoom in").run();
    assert!((*harness.state() - 200.0).abs() < 1e-9);
    let _ = harness.get_by_label("200%");
    let zoom_in = harness.get_by_label("Zoom in");
    assert!(zoom_in.accesskit_node().is_disabled());
    zoom_in.focus();
    harness.run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Zoom in"));
    harness.click_label("Zoom out").run();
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
    harness.focus(Role::Slider, "Zoom level").run();
    harness.press(Key::ArrowRight).run();
    assert!((*harness.state() - 200.0).abs() < 1e-9);
    harness.press(Key::Home).run();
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
    harness.click_label("Reset zoom").run();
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
    assert!(!harness.is_disabled(Role::Button, "Drag Apples"));
    assert!(harness.is_disabled(Role::Button, "Drag Pears"));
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
    assert!(!harness.shows_label("Compared both lists"));
    harness.click(Role::Button, "Thought for 3s").run();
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
    harness.click_label("🎉 1, reacted by Ana Lima").run();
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
        // The picker's pictures come in over a few frames.
        .with_max_steps(16)
        .build_ui_state(
            |ui, toggled: &mut Vec<(String, bool)>| {
                let list = reactions();
                toggled.extend(ReactionBar::new(&list).show(ui).toggled);
            },
            Vec::new(),
        );
    harness.click_label("Add reaction").run();
    harness.get_by_role_and_label(Role::Dialog, "Emoji picker");
    harness.click(Role::Row, "grinning face").run();
    assert_eq!(harness.state(), &vec![("\u{1F600}".to_owned(), true)]);
    assert!(!harness.shows(Role::Dialog, "Emoji picker"));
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
    assert!(!harness.shows_label("Add reaction"));
    harness.click_label("🎉 1, reacted by Ana Lima").run();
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
    assert!(!harness.shows_label("two.txt"));
    press(&mut harness, "Running", 0);
    press(&mut harness, "Searched", 0);
    harness.state_mut().renamed = true;
    harness.state_mut().first = true;
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Ran for 3 s");
    harness.get_by_label("output");
    harness.get_by_label("3 results");
    assert!(!harness.shows_label("at noon"));
}

// RC-REACTION-BAR-1.9: when the focused chip leaves, focus goes to the next one, else the
// previous one, else the add button.
#[test]
fn a_leaving_reaction_hands_focus_to_the_next_one() {
    let list = ["👍", "🎉", "🚀"]
        .map(|emoji| Reaction::new(emoji).people(["Ana Lima"]).reacted(true))
        .to_vec();
    let mut harness = Harness::new_ui_state(
        |ui, list: &mut Vec<Reaction>| {
            if let Some((emoji, false)) = ReactionBar::new(list).show(ui).toggled {
                list.retain(|reaction| reaction.emoji() != emoji);
            }
        },
        list,
    );
    harness.run_steps(2);
    harness.get_by_label_contains("🎉 1").focus();
    harness.run_steps(2);
    for next in ["🚀 1", "👍 1", "Add reaction"] {
        harness.press(egui::Key::Enter).run_steps(3);
        let focused = focused_label(&harness).unwrap_or_default();
        assert!(focused.contains(next), "{focused:?} has focus, not {next}");
    }
    assert_eq!(harness.state().len(), 0);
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
    harness.click(Role::Button, "Guides").run();
    assert_eq!(harness.state().0.as_deref(), Some("guides"));
    assert_eq!(harness.state().1, 1);
    harness.get_by_role_and_label(Role::Link, "Planting");
    let shop = harness.get_by_role_and_label(Role::Button, "Shop");
    assert!(shop.accesskit_node().is_disabled());
    shop.click();
    harness.run();
    assert_eq!(harness.state().0.as_deref(), Some("guides"));
    assert!(!harness.shows_label("Seeds"));
    harness.state_mut().0 = Some("tools".to_owned());
    harness.run();
    harness.get_by_role_and_label(Role::Link, "Planner");
    assert!(!harness.shows_label("Planting"));
    harness.state_mut().0 = Some("nothing".to_owned());
    harness.run();
    assert!(!harness.shows_label("Planner"));
    assert!(!harness.shows_label("Planting"));
}

// RC-NAVIGATION-MENU-2.3: a resting mouse opens an item after 200 ms; the panel closes 300 ms
// after the pointer leaves the item and its panel.
#[test]
fn navigation_menu_opens_on_a_resting_mouse() {
    let mut harness = site_menu(true);
    harness.run_steps(2);
    let guides = harness.rect_of(Role::Button, "Guides");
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
    let x = |label: &str| harness.rect_of_label(label).center().x;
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
    let x = |label: &str| harness.rect_of_label(label).center().x;
    assert!(x("Arrange") < x("Share") && x("Link") < x("Italic") && x("Italic") < x("Bold"));
    harness.click_label("Link").run();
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
    harness.focus_label("Italic").run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Italic"));
    *harness.state_mut() = true;
    harness.run();
    harness.run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Link"));
}

// RC-ACTION-ROW-1.4: an action shows its tooltip, or else its label, on keyboard focus and hover.
#[test]
fn row_actions_show_their_tooltip_or_label() {
    let mut harness = Harness::new_ui(|ui| {
        let _ = ActionRow::new("row").show(ui, &actions());
    });
    harness.run();
    assert_eq!(harness.query_all_by_label("Bold").count(), 1);
    harness.press(Key::Tab).run();
    assert_eq!(
        harness.query_all_by_label("Bold").count(),
        2,
        "the focused action's label shows as its tooltip"
    );
    let share = harness.rect_of_label("Share").center();
    harness.key_press(Key::Escape);
    harness.hover_at(share);
    harness.run();
    for _ in 0..30 {
        harness.step();
    }
    harness.run();
    harness.get_by_label("Save first");
}

// RC-ACTION-ROW-2.2: the size sizes every button; they stand 2 px apart, 4 px at lg.
#[test]
fn row_action_sizes_and_gaps() {
    for (size, gap) in [
        (rusty_components::Size::Sm, 2.0),
        (rusty_components::Size::Lg, 4.0),
    ] {
        let mut harness = Harness::new_ui(move |ui| {
            let _ = ActionRow::new("row").size(size).show(ui, &actions());
        });
        harness.run();
        let bold = harness.rect_of_label("Bold");
        let italic = harness.rect_of_label("Italic");
        let tokens = rusty_components::Theme::of_ctx(&harness.ctx).tokens;
        assert!(
            (bold.height() - size.control_height(tokens)).abs() < 0.01,
            "{size:?}"
        );
        assert!((italic.height() - bold.height()).abs() < 0.01);
        assert!(
            (italic.left() - bold.right() - gap).abs() < 0.01,
            "{size:?}: {bold:?} {italic:?}"
        );
    }
}

/// The crumbs' rectangles in order and how many shapes paint right of the last one.
fn crumb_places(set: fn(Breadcrumb) -> Breadcrumb) -> (Vec<egui::Rect>, usize) {
    let mut harness = Harness::builder()
        .with_size(vec2(900.0, 120.0))
        .build_ui(move |ui| {
            let _ = set(Breadcrumb::new(trail())).show(ui);
        });
    harness.run();
    let rects: Vec<egui::Rect> = ["Home", "Garden", "Orchard", "South wall", "Row four"]
        .iter()
        .map(|label| harness.rect_of_label(label))
        .collect();
    let end = rects.last().map_or(0.0, egui::Rect::right);
    let after = harness
        .output()
        .shapes
        .iter()
        .filter(|clipped| clipped.shape.visual_bounding_rect().left() > end + 1.0)
        .filter(|clipped| clipped.shape.visual_bounding_rect().is_positive())
        .count();
    (rects, after)
}

// RC-BREADCRUMB-1.4: a separator glyph 4 px either side sits between crumbs, none after the
// last; `separator(None)` draws none.
#[test]
fn breadcrumb_separators_sit_between_crumbs() {
    let gaps = |rects: &[egui::Rect]| -> Vec<f32> {
        rects
            .windows(2)
            .filter_map(|pair| match pair {
                [left, right] => Some(right.left() - left.right()),
                _ => None,
            })
            .collect()
    };
    let (shown, after) = crumb_places(|trail| trail);
    assert_eq!(after, 0, "nothing follows the last crumb");
    let (bare, _) = crumb_places(|trail| trail.separator(None));
    let (with, bare) = (gaps(&shown), gaps(&bare));
    for (with, bare) in with.iter().zip(&bare) {
        assert!(
            with - bare >= 8.0 + 10.0,
            "a glyph and 4 px either side: {with} vs {bare}"
        );
    }
    let (starred, _) = crumb_places(|trail| trail.separator(Some(Glyph::Star)));
    assert_eq!(gaps(&starred), with, "another glyph takes the same place");
}

// RC-BREADCRUMB-2.5: a crumb cut short shows its whole label in a tooltip on keyboard focus.
#[test]
fn cut_crumbs_show_their_whole_label() {
    let long = "The long walled kitchen garden";
    let mut harness = Harness::builder()
        .with_size(vec2(260.0, 120.0))
        .build_ui(move |ui| {
            let _ = Breadcrumb::new(vec![
                Crumb::new("Home").id("home"),
                Crumb::new(long).id("garden"),
                Crumb::new("Bed three"),
            ])
            .show(ui);
        });
    harness.run();
    assert_eq!(harness.query_all_by_label(long).count(), 1);
    for _ in 0..2 {
        harness.press(Key::Tab).run();
    }
    assert_eq!(focused_label(&harness).as_deref(), Some(long));
    assert_eq!(
        harness.query_all_by_label(long).count(),
        2,
        "the tooltip reads the whole label"
    );
}

// RC-OVERFLOW-LIST-1.2: collapsing from the start keeps the last items, with the indicator
// before them; the default keeps the first ones with the indicator after.
#[test]
fn overflow_list_collapses_from_either_end() {
    let fruit = ["Apple", "Banana", "Cherry", "Damson", "Elderberry", "Fig"];
    let row = |from: rusty_components::CollapseFrom| {
        let mut harness = Harness::builder()
            .with_size(vec2(220.0, 60.0))
            .build_ui_state(
                move |ui, hidden: &mut usize| {
                    let response = OverflowList::new("fruit").collapse_from(from).show(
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
        let indicator = harness.rect_of_label(&format!("+{hidden}"));
        let shown: Vec<(&str, egui::Rect)> = fruit
            .iter()
            .filter_map(|name| {
                harness
                    .query_by_label(name)
                    .map(|node| (*name, node.rect()))
            })
            .collect();
        (indicator, shown)
    };
    let (indicator, shown) = row(rusty_components::CollapseFrom::Start);
    assert_eq!(shown.last().map(|(name, _)| *name), Some("Fig"));
    assert!(shown.iter().all(|(name, _)| *name != "Apple"));
    assert!(
        shown
            .iter()
            .all(|(_, rect)| rect.left() >= indicator.right())
    );
    let (indicator, shown) = row(rusty_components::CollapseFrom::End);
    assert_eq!(shown.first().map(|(name, _)| *name), Some("Apple"));
    assert!(
        shown
            .iter()
            .all(|(_, rect)| rect.right() <= indicator.left())
    );
}

// RC-BREADCRUMB-1.5: each size takes its type on its line; truncated labels shrink and end in an
// ellipsis when the row runs out of room.
#[test]
fn breadcrumb_sizes_and_truncation() {
    use rusty_components::Size;
    for (size, line) in [
        (Size::Xs, 16.0),
        (Size::Sm, 20.0),
        (Size::Md, 24.0),
        (Size::Lg, 28.0),
    ] {
        let mut harness = Harness::new_ui(move |ui| {
            let _ = Breadcrumb::new(trail()).size(size).show(ui);
        });
        harness.run();
        let tokens = rusty_components::Theme::of_ctx(&harness.ctx).tokens;
        let type_size = match size {
            Size::Xs => tokens.font_size_xs,
            Size::Sm => tokens.font_size_sm,
            Size::Md => tokens.font_size_md,
            Size::Lg => tokens.font_size,
        };
        let home = crate::drawing::painted_text(&harness, "Home");
        assert!(
            (home.format.font_id.size - type_size).abs() < 0.01,
            "{size:?}: {} px type",
            home.format.font_id.size
        );
        let link = harness.rect_of(Role::Link, "Home");
        assert!((link.height() - line).abs() < 0.01, "{size:?}: {link:?}");
    }
    let long = "The long walled kitchen garden by the old south gate";
    let mut harness = Harness::builder()
        .with_size(vec2(240.0, 80.0))
        .build_ui_state(
            move |ui, room: &mut egui::Rect| {
                *room = ui.available_rect_before_wrap();
                let _ = Breadcrumb::new(vec![
                    Crumb::new("Home").id("home"),
                    Crumb::new(long).id("garden"),
                    Crumb::new("Bed three"),
                ])
                .show(ui);
            },
            egui::Rect::NOTHING,
        );
    harness.run();
    let room = *harness.state();
    let cut = crate::drawing::painted_texts(&harness)
        .iter()
        .any(|painted| painted.shown.ends_with('…'));
    assert!(cut, "a label is cut with an ellipsis");
    let right = crate::drawing::painted_texts(&harness)
        .iter()
        .map(|painted| painted.rect.right())
        .fold(f32::NEG_INFINITY, f32::max);
    assert!(
        right <= room.right() + 0.5,
        "the row fits: {right} in {room:?}"
    );
}

// RC-DRAG-HANDLE-1.2: a handle is no Tab stop unless `tab_stop(true)`.
#[test]
fn drag_handles_stay_out_of_the_tab_order() {
    for tab_stop in [false, true] {
        let mut harness = Harness::new_ui(move |ui| {
            let _ = ui.add(rusty_components::Button::new("Before"));
            let _ = ui.add(DragHandle::new("Drag Apples").tab_stop(tab_stop));
            let _ = ui.add(rusty_components::Button::new("After"));
        });
        harness.run();
        harness.press(Key::Tab).run();
        assert_eq!(focused_label(&harness).as_deref(), Some("Before"));
        harness.press(Key::Tab).run();
        let expected = if tab_stop { "Drag Apples" } else { "After" };
        assert_eq!(
            focused_label(&harness).as_deref(),
            Some(expected),
            "{tab_stop}"
        );
    }
}

/// Where `text` paints, and the clip it paints in.
fn painted_in_clip<S>(harness: &Harness<'_, S>, text: &str) -> (egui::Rect, egui::Rect) {
    harness
        .output()
        .shapes
        .iter()
        .find_map(|clipped| {
            if let egui::Shape::Text(shape) = &clipped.shape
                && shape.galley.text() == text
            {
                Some((
                    shape.galley.rect.translate(shape.pos.to_vec2()),
                    clipped.clip_rect,
                ))
            } else {
                None
            }
        })
        .unwrap_or_else(|| panic!("{text} paints"))
}

// RC-ACTION-ROW-2.1: lead content draws before the actions, muted, in the room they leave, 8 px
// from them; `lead_scroll` scrolls it sideways when wider than its room.
#[test]
fn lead_content_takes_the_room_the_actions_leave() {
    const LONG: &str = "Twelve items chosen from three folders, two of them shared with the team";
    let build = |scroll: bool| {
        let mut harness = Harness::builder()
            .with_size(vec2(360.0, 120.0))
            .build_ui(move |ui| {
                let actions = [
                    RowAction::new("bold", "Bold").glyph(Glyph::Bold),
                    RowAction::new("link", "Link").glyph(Glyph::Link),
                ];
                let _ = ActionRow::new("row")
                    .overflow(ActionOverflow::None)
                    .lead_scroll(scroll)
                    .show_with_lead(ui, &actions, |ui| {
                        ui.label(LONG);
                    });
            });
        harness.run_steps(3);
        harness
    };
    for scroll in [false, true] {
        let mut harness = build(scroll);
        let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
        let bold = harness.rect_of_label("Bold");
        let (text, clip) = painted_in_clip(&harness, LONG);
        assert_eq!(
            crate::drawing::painted_text(&harness, LONG).color,
            theme.muted(),
            "muted"
        );
        assert!(text.left() < bold.left(), "before the actions");
        assert!(
            (clip.right() - (bold.left() - 8.0)).abs() < 0.5,
            "{clip:?} {bold:?}"
        );
        assert!(text.width() > clip.width(), "wider than its room");
        if scroll {
            harness.hover_at(text.center());
            harness.event(wheel_event(vec2(-120.0, 0.0)));
            harness.run_steps(3);
            let (moved, _) = painted_in_clip(&harness, LONG);
            assert!(
                moved.left() < text.left() - 10.0,
                "scrolled: {moved:?} {text:?}"
            );
        }
    }
}

/// A menu of two items, Tools' panel much larger than Guides', stepped `dt` seconds with motion
/// on.
fn menu_in_motion(dt: f32) -> Harness<'static> {
    let harness = Harness::builder()
        .with_size(vec2(700.0, 500.0))
        .with_step_dt(dt)
        .build_ui(|ui| {
            let _ = NavigationMenu::new("Main")
                .open_on_hover(false)
                .show(ui, |nav| {
                    nav.item("guides", "Guides", |panel| {
                        panel.link(NavigationLink::new("Planting"));
                    });
                    nav.item("tools", "Tools", |panel| {
                        for name in ["Planner", "Calendar", "Journal", "Seed list", "Weather"] {
                            panel.link(
                                NavigationLink::new(name)
                                    .description("A longer line that widens the panel"),
                            );
                        }
                    });
                });
        });
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    harness
        .ctx
        .all_styles_mut(|style| style.animation_time = theme.tokens.duration_fast);
    harness
}

/// Which way the chevron in `trigger` points, in radians: π/2 down, -π/2 up.
fn chevron_angle(harness: &Harness<'_>, trigger: egui::Rect) -> f32 {
    harness
        .output()
        .shapes
        .iter()
        .find_map(|clipped| {
            if let egui::Shape::Path(path) = &clipped.shape
                && !path.closed
                && path.points.len() >= 3
                && path.points.iter().all(|point| trigger.contains(*point))
            {
                let first = path.points.first()?;
                let last = path.points.last()?;
                let tip = path.points.get(path.points.len() / 2)?;
                let toward = *tip - first.lerp(*last, 0.5);
                Some(toward.y.atan2(toward.x))
            } else {
                None
            }
        })
        .unwrap_or_else(|| panic!("a chevron in {trigger:?}"))
}

// RC-NAVIGATION-MENU-1.4: the chevron turns half a turn as the panel opens and back as it closes,
// over the fast duration.
#[test]
fn navigation_menu_chevron_turns_with_its_panel() {
    let dt = 0.02;
    let mut harness = menu_in_motion(dt);
    harness.run();
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let trigger = harness.rect_of(Role::Button, "Guides");
    let down = std::f32::consts::FRAC_PI_2;
    assert!(
        (chevron_angle(&harness, trigger) - down).abs() < 0.05,
        "points down"
    );
    harness.click(Role::Button, "Guides");
    let frames = (theme.tokens.duration_fast / dt).ceil() as usize + 2;
    let mut angles = Vec::new();
    for _ in 0..frames {
        harness.step();
        angles.push(chevron_angle(&harness, trigger));
    }
    let open = angles.last().copied().unwrap_or_default();
    assert!(
        (open + down).abs() < 0.05,
        "points up once open: {angles:?}"
    );
    assert!(
        angles.iter().any(|angle| angle.cos().abs() > 0.3),
        "turns through the frames between: {angles:?}"
    );
    harness.key_press(Key::Escape);
    for _ in 0..frames {
        harness.step();
    }
    assert!(
        (chevron_angle(&harness, trigger) - down).abs() < 0.05,
        "back down"
    );
}

/// The panel box: the frame painted from the trigger row's bottom edge plus 8.
fn panel_box(harness: &Harness<'_>, trigger: egui::Rect) -> Option<egui::Rect> {
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let shapes = harness
        .output()
        .shapes
        .iter()
        .flat_map(|clipped| match &clipped.shape {
            egui::Shape::Vec(shapes) => shapes.clone(),
            shape @ (egui::Shape::Noop
            | egui::Shape::Circle(_)
            | egui::Shape::Ellipse(_)
            | egui::Shape::LineSegment { .. }
            | egui::Shape::Path(_)
            | egui::Shape::Rect(_)
            | egui::Shape::Text(_)
            | egui::Shape::Mesh(_)
            | egui::Shape::QuadraticBezier(_)
            | egui::Shape::CubicBezier(_)
            | egui::Shape::Callback(_)
            | egui::Shape::Band(_)
            | egui::Shape::Clear(_)) => vec![shape.clone()],
        });
    shapes.into_iter().find_map(|shape| {
        if let egui::Shape::Rect(rect) = &shape
            && (rect.rect.top() - (trigger.bottom() + 8.0)).abs() < 0.5
            && rect.corner_radius == rusty_theme::radius(theme.tokens.radius_lg)
            && rect.stroke.width > 0.0
        {
            Some(rect.rect)
        } else {
            None
        }
    })
}

// RC-NAVIGATION-MENU-1.5: one panel box eases its size to the open panel's, clipping its content
// meanwhile; a panel opening first takes its size at once.
#[test]
fn navigation_menu_panel_box_eases_between_items() {
    let dt = 0.02;
    let mut harness = menu_in_motion(dt);
    harness.run();
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let guides = harness.rect_of(Role::Button, "Guides");
    harness.click(Role::Button, "Guides").step();
    harness.step();
    let small = panel_box(&harness, guides).expect("a panel box");
    harness.step();
    assert_eq!(panel_box(&harness, guides), Some(small), "its size at once");
    harness.click(Role::Button, "Tools");
    let frames = (theme.tokens.duration / dt).ceil() as usize + 4;
    let mut sizes = Vec::new();
    for _ in 0..frames {
        harness.step();
        if let Some(rect) = panel_box(&harness, guides) {
            sizes.push(rect.size());
        }
    }
    let large = sizes.last().copied().unwrap_or_default();
    assert!(
        large.y > small.height() + 40.0,
        "the larger panel: {small:?} {sizes:?}"
    );
    let between = sizes
        .iter()
        .filter(|size| size.y > small.height() + 1.0 && size.y < large.y - 1.0)
        .count();
    assert!(between >= 3, "eases through the frames between: {sizes:?}");
    // Mid-way the content is clipped to the box.
    let mut harness = menu_in_motion(dt);
    harness.run();
    harness.click(Role::Button, "Guides");
    for _ in 0..3 {
        harness.step();
    }
    harness.click(Role::Button, "Tools");
    for _ in 0..3 {
        harness.step();
    }
    let frame = panel_box(&harness, guides).expect("a panel box");
    let clip = harness
        .output()
        .shapes
        .iter()
        .find_map(|clipped| {
            if let egui::Shape::Text(text) = &clipped.shape
                && text.galley.text() == "Weather"
            {
                Some(clipped.clip_rect)
            } else {
                None
            }
        })
        .expect("the last link paints");
    assert!(
        (clip.bottom() - (frame.bottom() - 1.0)).abs() < 0.5,
        "clipped to the box: {clip:?} {frame:?}"
    );
}

/// The right edge of the rightmost badge in view.
fn row_end(harness: &Harness<'_, (Vec<String>, usize)>) -> f32 {
    harness
        .state()
        .0
        .iter()
        .chain(std::iter::once(&format!("+{}", harness.state().1)))
        .filter_map(|label| {
            harness
                .query_by_label(label)
                .map(|node| node.rect().right())
        })
        .fold(f32::MIN, f32::max)
}

// RC-OVERFLOW-LIST-1.3: items are measured off screen the first time, then from each frame's
// drawing, and a size that changes is solved again before the frame shows.
#[test]
fn overflow_list_solves_sizes_before_the_frame_shows() {
    let mut harness = Harness::builder()
        .with_size(vec2(260.0, 60.0))
        .build_ui_state(
            |ui, (fruit, hidden): &mut (Vec<String>, usize)| {
                let response = OverflowList::new("fruit").show(
                    ui,
                    fruit,
                    Clone::clone,
                    |ui, fruit, _| {
                        ui.add(Badge::new(fruit.as_str()));
                    },
                    |ui, rest| {
                        ui.add(Badge::new(format!("+{}", rest.len())));
                    },
                );
                *hidden = response.hidden.len();
            },
            (
                ["Apple", "Banana", "Cherry", "Damson", "Elderberry", "Fig"]
                    .map(str::to_owned)
                    .to_vec(),
                0,
            ),
        );
    harness.step();
    let first = harness.state().1;
    let right = harness.ctx.content_rect().right();
    assert!(first > 0, "the first frame already leaves some out");
    assert!(
        row_end(&harness) <= right,
        "and fits: {} {right}",
        row_end(&harness)
    );
    harness.run();
    assert_eq!(harness.state().1, first, "the first frame's answer stands");
    if let Some(apple) = harness.state_mut().0.first_mut() {
        "Apple with a much longer name".clone_into(apple);
    }
    harness.step();
    assert!(harness.state().1 > first, "a grown item hides more at once");
    assert!(
        row_end(&harness) <= right,
        "within the same frame: {}",
        row_end(&harness)
    );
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
            harness.focus_label(focused).run();
        }
        let trigger = harness.rect_of_label("Guides").center();
        harness.hover_at(trigger);
        harness.run_steps(20);
        let panel = harness.rect_of_label("Planting");
        if stays {
            harness.focus_label(focused).run_steps(4);
        } else {
            let under = harness.rect_of_label("Under");
            assert!(under.intersects(panel.expand(16.0)), "the panel covers it");
        }
        harness.hover_at(egui::pos2(590.0, 390.0));
        harness.run_steps(120);
        assert_eq!(
            harness.shows_label("Planting"),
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

#[derive(Default)]
struct Zooming {
    zoom: f64,
    requested: Vec<f64>,
    presets: Vec<String>,
    enabled: bool,
    wheel: bool,
    size: Option<Size>,
    scroll: f32,
}

fn zooming(
    zoom: f64,
    configure: fn(ZoomControl<'_>) -> ZoomControl<'_>,
) -> Harness<'static, Zooming> {
    let mut harness = Harness::builder()
        .with_size(vec2(640.0, 300.0))
        .build_ui_state(
            move |ui, state: &mut Zooming| {
                let output = egui::ScrollArea::vertical()
                    .max_height(200.0)
                    .show(ui, |ui| {
                        let mut control = ZoomControl::new(&mut state.zoom)
                            .enabled(state.enabled)
                            .zooms_on_wheel(state.wheel);
                        if let Some(size) = state.size {
                            control = control.size(size);
                        }
                        let response = configure(control).show(ui);
                        ui.add_space(800.0);
                        response
                    });
                state.scroll = output.state.clamped_offset().y;
                state.requested.extend(output.inner.requested);
                state.presets.extend(output.inner.preset);
            },
            Zooming {
                zoom,
                enabled: true,
                wheel: true,
                ..Zooming::default()
            },
        );
    harness.run();
    harness
}

fn wheel_over(
    harness: &mut Harness<'_, Zooming>,
    unit: egui::MouseWheelUnit,
    delta: egui::Vec2,
    modifiers: Modifiers,
) {
    let over = harness.rect_of(Role::Slider, "Zoom level").center();
    harness.hover_at(over);
    harness.event(egui::Event::MouseWheel {
        unit,
        delta,
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers,
    });
    harness.run();
}

// RC-ZOOM-CONTROL-1.1: a group named "Zoom" holds, 4 px apart, zoom out, the slider, zoom in and
// the value.
#[test]
fn rc_zoom_control_1_1_the_group_holds_its_parts_in_order() {
    let harness = zooming(100.0, |control| control);
    let group = harness.get_by_role_and_label(Role::Group, "Zoom");
    let out = group.get_by_role_and_label(Role::Button, "Zoom out").rect();
    let slider = group
        .get_by_role_and_label(Role::Slider, "Zoom level")
        .rect();
    let zoom_in = group.get_by_role_and_label(Role::Button, "Zoom in").rect();
    let value = crate::drawing::painted_text(&harness, "100%").rect;
    // `.ui-zoom-control__slider { margin: 0 4px }` adds to the gap on each side of the slider.
    assert!(
        (slider.left() - out.right() - 8.0).abs() < 0.5,
        "{out:?} {slider:?}"
    );
    assert!(
        (zoom_in.left() - slider.right() - 8.0).abs() < 0.5,
        "{slider:?} {zoom_in:?}"
    );
    // `.ui-zoom-control__value { min-width: 6ch; text-align: end }`: the value ends a 6ch box
    // that starts 4 px after zoom in.
    assert!(
        value.left() >= zoom_in.right() + 4.0 - 0.01,
        "{zoom_in:?} {value:?}"
    );
    assert!(
        value.max.y > zoom_in.min.y && value.min.y < zoom_in.max.y,
        "on one row"
    );
}

// RC-ZOOM-CONTROL-1.2: levels are used sorted, without duplicates or non-finite entries; the
// default levels run from 25 to 400; the bound value may lie between levels and every request is
// applied and reported.
#[test]
fn rc_zoom_control_1_2_levels_are_sorted_and_requests_reported() {
    let mut harness = zooming(60.0, |control| {
        control.levels(vec![200.0, 50.0, f64::NAN, 100.0, 100.0, f64::INFINITY])
    });
    let _ = harness.get_by_label("60%");
    harness.click_label("Zoom in").run();
    harness.click_label("Zoom in").run();
    assert!(
        harness
            .get_by_label("Zoom in")
            .accesskit_node()
            .is_disabled(),
        "200 is the last"
    );
    assert_eq!(harness.state().requested, [100.0, 200.0]);
    assert!((harness.state().zoom - 200.0).abs() < 1e-9);
    let levels = [25.0, 50.0, 75.0, 100.0, 125.0, 150.0, 200.0, 300.0, 400.0];
    assert_eq!(DEFAULT_ZOOM_LEVELS.len(), levels.len());
    for (level, expected) in DEFAULT_ZOOM_LEVELS.iter().zip(levels) {
        assert!((level - expected).abs() < 1e-9, "{level} is {expected}");
    }
}

// RC-ZOOM-CONTROL-1.7: `enabled(false)` disables every part.
#[test]
fn rc_zoom_control_1_7_a_disabled_control_disables_every_part() {
    let mut harness = zooming(100.0, |control| {
        control.reset(50.0).presets(vec![ZoomPreset::Percent(50.0)])
    });
    harness.state_mut().enabled = false;
    harness.run();
    for (role, name) in [
        (Role::Button, "Zoom out"),
        (Role::Slider, "Zoom level"),
        (Role::Button, "Zoom in"),
        (Role::Button, "Zoom presets"),
        (Role::Button, "Reset zoom"),
    ] {
        assert!(harness.is_disabled(role, name), "{name}");
    }
    assert!(harness.is_disabled(Role::Group, "Zoom"));
    harness.click_label("Zoom out").run();
    assert_eq!(harness.state().requested, Vec::<f64>::new());
}

// RC-ZOOM-CONTROL-1.9: `size` sizes the buttons and the slider; small by default.
#[test]
fn rc_zoom_control_1_9_size_sizes_buttons_and_slider() {
    let mut harness = zooming(100.0, |control| control);
    let tokens = rusty_theme::Theme::of_ctx(&harness.ctx).tokens;
    let small = harness.rect_of_label("Zoom out");
    let small_slider = harness.rect_of(Role::Slider, "Zoom level");
    assert!(
        (small.height() - Size::Sm.control_height(tokens)).abs() < 0.5,
        "{small:?}"
    );
    assert!(
        (small_slider.width() - 96.0).abs() < 0.5,
        "{small_slider:?}"
    );
    harness.state_mut().size = Some(Size::Lg);
    harness.run();
    let large = harness.rect_of_label("Zoom out");
    let large_slider = harness.rect_of(Role::Slider, "Zoom level");
    assert!(
        (large.height() - Size::Lg.control_height(tokens)).abs() < 0.5,
        "{large:?}"
    );
    assert!(
        (large_slider.width() - 136.0).abs() < 0.5,
        "{large_slider:?}"
    );
}

// RC-ZOOM-CONTROL-1.10: the preset menu after the value lists percentages, which request that
// zoom, and named presets, which the response reports.
#[test]
fn rc_zoom_control_1_10_presets_request_or_report() {
    let mut harness = zooming(100.0, |control| {
        control.presets(vec![
            ZoomPreset::Percent(75.0),
            ZoomPreset::named("fit-width", "Fit width"),
        ])
    });
    let value = crate::drawing::painted_text(&harness, "100%").rect;
    let trigger = harness.rect_of(Role::Button, "Zoom presets");
    assert!(trigger.left() > value.right(), "after the value");
    harness.click_label("Zoom presets").run();
    harness.click(Role::MenuItem, "75%").run();
    assert_eq!(harness.state().requested, [75.0]);
    harness.click_label("Zoom presets").run();
    harness.click(Role::MenuItem, "Fit width").run();
    assert_eq!(harness.state().presets, ["fit-width"]);
    assert_eq!(
        harness.state().requested,
        [75.0],
        "the caller resolves a named preset"
    );
}

// RC-ZOOM-CONTROL-1.11: the vertical wheel over the control steps a level per notch, small deltas
// adding up and a turn starting afresh, and keeps the page still; the zoom gesture and sideways
// wheels are left alone, and `zooms_on_wheel(false)` turns it off.
#[test]
fn rc_zoom_control_1_11_the_wheel_steps_a_level_per_notch() {
    use egui::MouseWheelUnit::{Line, Point};
    let mut harness = zooming(100.0, |control| control);
    wheel_over(&mut harness, Point, vec2(0.0, 60.0), Modifiers::NONE);
    assert_eq!(harness.state().requested, [125.0], "a notch");
    assert!(harness.state().scroll.abs() < 0.01, "the page stays");
    wheel_over(&mut harness, Point, vec2(0.0, 30.0), Modifiers::NONE);
    assert_eq!(
        harness.state().requested,
        [125.0],
        "less than a notch waits"
    );
    wheel_over(&mut harness, Point, vec2(0.0, -30.0), Modifiers::NONE);
    assert_eq!(harness.state().requested, [125.0], "a turn starts afresh");
    wheel_over(&mut harness, Point, vec2(0.0, -30.0), Modifiers::NONE);
    assert_eq!(
        harness.state().requested,
        [125.0, 100.0],
        "two small deltas make a notch"
    );
    wheel_over(&mut harness, Line, vec2(0.0, 1.0), Modifiers::NONE);
    assert_eq!(
        harness.state().requested,
        [125.0, 100.0, 125.0],
        "a line is a notch"
    );
    wheel_over(&mut harness, Point, vec2(0.0, 60.0), Modifiers::CTRL);
    wheel_over(&mut harness, Point, vec2(-80.0, 10.0), Modifiers::NONE);
    assert_eq!(
        harness.state().requested,
        [125.0, 100.0, 125.0],
        "gesture and sideways"
    );
    harness.state_mut().wheel = false;
    harness.run();
    wheel_over(&mut harness, Point, vec2(0.0, 60.0), Modifiers::NONE);
    assert_eq!(
        harness.state().requested,
        [125.0, 100.0, 125.0],
        "turned off"
    );
}

// RC-REACTION-BAR-1.6: the bar is a group named "Reactions" unless `label` names it.
#[test]
fn rc_reaction_bar_1_6_the_bar_is_a_named_group() {
    for (label, name) in [(None, "Reactions"), (Some("Responses"), "Responses")] {
        let harness = Harness::new_ui(move |ui| {
            let list = reactions();
            let mut bar = ReactionBar::new(&list);
            if let Some(label) = label {
                bar = bar.label(label);
            }
            let _ = bar.show(ui);
        });
        let group = harness.get_by_role_and_label(Role::Group, name);
        assert_eq!(group.accesskit_node().label().as_deref(), Some(name));
    }
}

// RC-REACTION-BAR-1.8: the bar installs the color emoji, so its chips draw them in color.
#[test]
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "egui's shapes: only text is read"
)]
fn rc_reaction_bar_1_8_emoji_draw_in_color() {
    let mut harness = Harness::new_ui(|ui| {
        let list = reactions();
        let _ = ReactionBar::new(&list).show(ui);
    });
    harness.run();
    let colored: Vec<bool> = harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) if text.galley.text().contains('👍') => Some(
                text.galley
                    .rows
                    .iter()
                    .flat_map(|row| row.glyphs.iter())
                    .filter(|glyph| glyph.chr == '👍')
                    .all(|glyph| glyph.is_color),
            ),
            _ => None,
        })
        .collect();
    assert_eq!(
        colored,
        [cfg!(any(feature = "color-emoji", feature = "system-emoji"))],
        "the chip's emoji, drawn once"
    );
}

// RC-ACTION-ROW-2.4: Tab enters a toolbar with a menu once and leaves it once; Left and Right reach
// the more button, and Home and End move nothing.
#[test]
fn an_action_toolbar_is_one_tab_stop_without_home_and_end() {
    let mut harness = Harness::builder()
        .with_size(vec2(110.0, 100.0))
        .build_ui(|ui| {
            let _ = ActionRow::new("row")
                .toolbar("Formatting")
                .overflow(ActionOverflow::Menu)
                .show(ui, &actions());
            ui.add(rusty_components::Button::new("After"));
        });
    harness.run();
    let places = [
        (Key::Tab, "Bold"),
        (Key::End, "Bold"),
        (Key::ArrowRight, "Italic"),
        (Key::Home, "Italic"),
        (Key::ArrowRight, "3 more items"),
        (Key::ArrowRight, "3 more items"),
        (Key::Tab, "After"),
    ];
    for (key, place) in places {
        harness.press(key).run();
        assert_eq!(focused_label(&harness).as_deref(), Some(place), "{key:?}");
    }
    harness.press_with(egui::Modifiers::SHIFT, Key::Tab).run();
    assert_eq!(
        focused_label(&harness).as_deref(),
        Some("3 more items"),
        "Shift+Tab comes back to where the focus was"
    );
}

// RC-ACTION-ROW-1.7: an action that goes to the more menu while it has the focus hands it to the
// more button when no action stands after it.
#[test]
fn an_action_that_moves_to_the_menu_hands_its_focus_on() {
    let mut harness = Harness::builder()
        .with_size(vec2(600.0, 100.0))
        .build_ui_state(
            |ui, width: &mut f32| {
                ui.set_max_width(*width);
                let _ = ActionRow::new("row")
                    .overflow(ActionOverflow::Menu)
                    .show(ui, &actions());
            },
            400.0,
        );
    harness.run();
    harness.focus_label("Arrange").run();
    *harness.state_mut() = 100.0;
    harness.run();
    assert_eq!(focused_label(&harness).as_deref(), Some("3 more items"));
}

/// The middles of the texts painted, in order, each with its words.
fn middles<S>(harness: &Harness<'_, S>) -> Vec<(String, f32)> {
    super::drawing::painted_texts(harness)
        .into_iter()
        .map(|text| (text.text, text.rect.center().y))
        .collect()
}

// RC-BREADCRUMB-1.8, RC-TRACE-1.1: the words of one line stand at one height, beside a menu button
// taller than they are and in every size and flavor.
#[test]
fn the_words_of_a_line_stand_level() {
    for flavor in [rusty_theme::Flavor::Reference, rusty_theme::Flavor::Shadcn] {
        for size in [Size::Xs, Size::Sm, Size::Md, Size::Lg] {
            let mut harness = Harness::new_ui(move |ui| {
                let places = vec![MenuEntry::item("shed", "Shed").into()];
                let crumbs = vec![
                    Crumb::new("Home"),
                    Crumb::new("Hall").places(places),
                    Crumb::new("Here"),
                ];
                let _ = Breadcrumb::new(crumbs).size(size).show(ui);
            });
            rusty_theme::install(&harness.ctx, flavor);
            harness.run_steps(3);
            let words = middles(&harness);
            assert_eq!(words.len(), 3, "{words:?}");
            assert!(
                words.iter().all(|(_, y)| (y - words[0].1).abs() <= 0.5),
                "{flavor:?} {size:?}: {words:?}"
            );
        }
        let mut harness = Harness::new_ui(|ui| {
            Trace::new().show(ui, |trace| {
                trace.line(TraceLine::new("Read the plan").description("12 lines"));
            });
        });
        rusty_theme::install(&harness.ctx, flavor);
        harness.run_steps(3);
        let words = middles(&harness);
        assert_eq!(words.len(), 2, "{words:?}");
        assert!(
            (words[0].1 - words[1].1).abs() <= 0.5,
            "{flavor:?}: {words:?}"
        );
    }
}

// RC-REACTION-BAR-1.9: two bars in one place are two bars, each with its own chips.
#[test]
fn two_reaction_bars_answer_their_own_presses() {
    let mut harness = Harness::new_ui_state(
        |ui, toggled: &mut Vec<usize>| {
            for bar in 0..2 {
                let list = [Reaction::new("👍").count(2)];
                if ReactionBar::new(&list).show(ui).toggled.is_some() {
                    toggled.push(bar);
                }
            }
        },
        Vec::new(),
    );
    harness.run_steps(2);
    for bar in 0..2 {
        let chips: Vec<_> = harness.get_all_by_label_contains("👍").collect();
        assert_eq!(chips.len(), 2, "a chip in each bar");
        chips[bar].click();
        drop(chips);
        harness.run_steps(2);
    }
    assert_eq!(*harness.state(), [0, 1]);
}

// RC-NAVIGATION-RAIL-2.3: the count of a collapsed rail hangs off the icon's corner, over the next
// entry's fill, and leaves the icon readable.
#[test]
fn a_collapsed_count_leaves_the_icon_readable() {
    use rusty_components::{NavigationRail, RailItem};
    let mut harness = Harness::builder()
        .with_size(egui::vec2(300.0, 400.0))
        .build_ui(|ui| {
            let _ = NavigationRail::new("rail", "Main", &mut true).show(ui, |rail| {
                let mail = RailItem::new("Mail").icon(rusty_components::Glyph::Bell);
                let _ = rail.item(RailItem::new("Home").icon(rusty_components::Glyph::Bell));
                let _ = rail.item(mail.count(120));
                let _ = rail.item(RailItem::new("Plans").icon(rusty_components::Glyph::Bell));
            });
        });
    harness.run();
    let entry = harness.rect_of(Role::Link, "Mail 99+");
    let icon = egui::Rect::from_center_size(entry.center(), egui::vec2(18.0, 18.0));
    let text = crate::drawing::painted_text(&harness, "99+");
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    assert_eq!(text.color, theme.muted(), "a count badge");
    let badge = crate::drawing::painted_rects(&harness.output().shapes)
        .into_iter()
        .rfind(|shape| shape.rect.contains_rect(text.rect))
        .expect("the badge's ground")
        .rect;
    let covered = badge.intersect(icon);
    let covered = covered.width().max(0.0) * covered.height().max(0.0);
    assert!(covered < icon.area() / 4.0, "{badge:?} over {icon:?}");
}

// RC-REACTION-BAR-1.1, RC-REACTION-BAR-1.4: a chip lies on the surface color and the add button is
// muted.
#[test]
fn reactions_lie_on_the_surface() {
    let mut harness = Harness::new_ui(|ui| {
        let _ = ReactionBar::new(&reactions()).show(ui);
    });
    harness.run();
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let chip = harness.rect_of_label("🎉 1, reacted by Ana Lima");
    let frame = crate::drawing::frame_over(&harness.output().shapes, chip);
    assert_eq!(frame.map(|(fill, _)| fill), Some(theme.surface()));
    let add = harness.rect_of_label("Add reaction");
    let muted = crate::drawing::points_in(&harness.output().shapes, theme.muted());
    assert!(muted.iter().any(|at| add.contains(*at)));
}

// RC-REACTION-BAR-1.7: each emoji of the summary lies on a disc that overlaps the one before.
#[test]
fn the_summarys_last_emoji_is_whole() {
    let mut harness = Harness::new_ui(|ui| {
        let list = [
            Reaction::new("👍").count(2),
            Reaction::new("🎉").count(2),
            Reaction::new("👀").count(2),
        ];
        let _ = ReactionBar::new(&list)
            .presentation(ReactionPresentation::Summary)
            .show(ui);
    });
    harness.run();
    let discs: Vec<f32> = harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| {
            if let egui::Shape::Circle(disc) = &clipped.shape {
                Some(disc.center.x)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(discs.len(), 3);
    assert!(discs.is_sorted(), "the last is painted on top: {discs:?}");
}

// RC-ACTION-ROW-1.5, RC-ACTION-ROW-1.6: a pending action refuses presses, and a pending or
// disabled one with a menu does not open it.
#[test]
fn a_pending_action_refuses_its_press_and_its_menu() {
    let mut harness = Harness::new_ui_state(
        |ui, pressed: &mut Pressed| {
            let items = || vec![MenuEntry::item("up", "Move up").into()];
            let actions = [
                RowAction::new("save", "Save").pending(true),
                RowAction::new("move", "Move").items(items()).pending(true),
                RowAction::new("sort", "Sort").items(items()).enabled(false),
            ];
            let response = ActionRow::new("row").show(ui, &actions);
            pressed.pressed.extend(response.pressed);
        },
        Pressed::default(),
    );
    harness.run_steps(3);
    for name in ["Save", "Move", "Sort"] {
        harness.click_label(name).run_steps(4);
        assert!(!harness.shows_label("Move up"), "{name}");
    }
    assert_eq!(harness.state().pressed, Vec::<String>::new());
}

// RC-BREADCRUMB-1.7: the menu of hidden crumbs reports the one chosen.
#[test]
fn a_hidden_crumb_is_reported_from_the_menu() {
    let mut harness = Harness::builder()
        .with_size(vec2(260.0, 80.0))
        .build_ui_state(
            |ui, chosen: &mut Vec<String>| {
                let trail = Breadcrumb::new(trail()).overflow(BreadcrumbOverflow::Menu);
                chosen.extend(trail.show(ui).action);
            },
            Vec::new(),
        );
    harness.run();
    harness.get_by_label_contains("more item").click();
    harness.run();
    harness.click_label("Garden").run();
    assert_eq!(*harness.state(), ["garden"]);
}

// RC-OVERFLOW-LIST-1.3: an indicator that is wider for one hidden item than for two rests on the
// row that fits both, instead of changing with every pass.
#[test]
fn an_indicator_that_changes_width_with_the_count_settles() {
    let items = ["Kidney beans", "Peas", "Leek", "Pumpkin"];
    for width in (225_u16..=300).step_by(3) {
        let mut harness = Harness::builder()
            .with_size(vec2(f32::from(width), 60.0))
            .build_ui_state(
                move |ui, seen: &mut Vec<usize>| {
                    let response = OverflowList::new("vegetables").show(
                        ui,
                        &items,
                        |item| *item,
                        |ui, item, _| {
                            ui.add(Badge::new(*item));
                        },
                        |ui, hidden| {
                            ui.add(Badge::new(if hidden.len() == 1 {
                                "Pumpkin only".to_owned()
                            } else {
                                format!("+{}", hidden.len())
                            }));
                        },
                    );
                    seen.push(response.hidden.len());
                },
                Vec::new(),
            );
        harness.run_steps(4);
        harness.state_mut().clear();
        harness.run_steps(6);
        let seen = harness.state();
        assert!(
            seen.windows(2).all(|pair| pair[0] == pair[1]),
            "{width} wide: {seen:?}"
        );
    }
}

// RC-OVERFLOW-LIST-1.3: an item that fills the room it gets is measured in a wide but finite one.
#[cfg(feature = "code")]
#[test]
fn an_item_that_fills_its_room_can_be_measured() {
    let mut harness = Harness::builder()
        .with_size(vec2(400.0, 200.0))
        .build_ui_state(
            |ui, hidden: &mut Vec<usize>| {
                let response = OverflowList::new("wide").show(
                    ui,
                    &["fig", "code"],
                    |item| *item,
                    |ui, item, _| {
                        if *item == "code" {
                            let _ = rusty_components::CodeBlock::new("x = 1").show(ui);
                        } else {
                            ui.add(Badge::new(*item));
                        }
                    },
                    |ui, hidden| {
                        ui.add(Badge::new(format!("+{}", hidden.len())));
                    },
                );
                *hidden = response.hidden;
            },
            Vec::new(),
        );
    harness.run();
    assert_eq!(*harness.state(), [1], "the endless item is left out");
}

// RC-NAVIGATION-MENU-2.4: a menu opened from the panel is inside it also where it reaches past the
// panel's edge: resting on a row there keeps the panel and a press picks the row.
#[test]
fn a_menu_opened_from_the_panel_is_inside_it() {
    let mut harness = Harness::builder()
        .with_size(vec2(700.0, 500.0))
        .build_ui_state(
            |ui, picked: &mut Vec<&'static str>| {
                NavigationMenu::new("Main").show(ui, |nav| {
                    nav.item("guides", "Guides", |panel| {
                        panel.link(NavigationLink::new("Planting"));
                        let _ = rusty_components::DropdownMenu::new("Choose").show(
                            panel.ui(),
                            |menu| {
                                for name in ["One", "Two", "Three", "Four", "Five", "Six"] {
                                    if menu.item(name).clicked() {
                                        picked.push(name);
                                    }
                                }
                            },
                        );
                    });
                });
            },
            Vec::new(),
        );
    harness.run();
    let trigger = harness.rect_of_label("Guides").center();
    harness.hover_at(trigger);
    harness.run_steps(20);
    let choose = harness.rect_of_label("Choose");
    press_at(&mut harness, choose.center(), true);
    press_at(&mut harness, choose.center(), false);
    harness.run_steps(6);
    let row = harness.rect_of(Role::MenuItem, "Five").center();
    assert!(row.y > choose.bottom() + 24.0, "the row is past the panel");
    harness.hover_at(row);
    harness.run_steps(120);
    assert!(harness.shows_label("Planting"));
    press_at(&mut harness, row, true);
    press_at(&mut harness, row, false);
    harness.run_steps(6);
    assert_eq!(harness.state(), &["Five"]);
    assert!(harness.shows_label("Planting"));
}

// RC-NAVIGATION-MENU-2.1: a press on a later item shows its panel alone from the first frame.
#[test]
fn a_later_navigation_panel_never_shows_beside_the_first() {
    let mut harness = Harness::new_ui(|ui| {
        let _ = NavigationMenu::new("Main").show(ui, |nav| {
            for (label, link) in [("Plan", "Calendar"), ("Build", "Tools")] {
                nav.item(label, label, |panel| {
                    panel.link(NavigationLink::new(link));
                });
            }
        });
    });
    harness.click(Role::Button, "Plan").run();
    assert!(harness.shows(Role::Link, "Calendar"));
    harness.click(Role::Button, "Build");
    for _ in 0..3 {
        harness.step();
        let shown = ["Calendar", "Tools"].map(|link| harness.shows(Role::Link, link));
        assert_ne!(shown, [true, true], "both panels are open");
    }
    assert!(harness.shows(Role::Link, "Tools"));
}

// RC-NAVIGATION-RAIL-1.1: the footer stands inside the rail, however much it holds.
#[test]
fn a_rails_footer_is_as_high_as_what_it_holds() {
    let mut harness = Harness::builder()
        .with_size(vec2(400.0, 400.0))
        .build_ui_state(
            |ui, lines: &mut usize| {
                let _ = NavigationRail::new("rail", "Main", &mut false)
                    .footer(|ui, _| {
                        ui.vertical(|ui| {
                            for line in 0..*lines {
                                ui.label(format!("Line {line}"));
                            }
                        });
                    })
                    .show(ui, |_| {});
            },
            4,
        );
    harness.run();
    let bottom = harness.rect_of_label("Line 3").bottom();
    assert!((370.0..=392.5).contains(&bottom), "{bottom}");
    *harness.state_mut() = 1;
    harness.run();
    let top = harness.rect_of_label("Line 0").top();
    assert!(top > 340.0, "the footer shrinks again: {top}");
}

// RC-OVERFLOW-LIST-1.8: an item that leaves a narrower row hands its focus on.
#[test]
fn an_item_that_leaves_the_row_hands_its_focus_on() {
    let row = |from: CollapseFrom| {
        let mut harness = Harness::new_ui_state(
            move |ui, width: &mut f32| {
                ui.set_max_width(*width);
                OverflowList::new("fruit").collapse_from(from).show(
                    ui,
                    &["Apple", "Banana", "Cherry", "Damson", "Elder", "Fig"],
                    |fruit| *fruit,
                    |ui, fruit, _| {
                        ui.add(Button::new(*fruit));
                    },
                    |ui, _| {
                        ui.add(Button::new("More"));
                    },
                );
            },
            700.0,
        );
        harness.run();
        harness
    };
    let mut harness = row(CollapseFrom::End);
    harness.focus(Role::Button, "Elder").run();
    *harness.state_mut() = 250.0;
    harness.run();
    assert!(!harness.shows_label("Elder"));
    assert_eq!(focused_label(&harness).as_deref(), Some("More"));
    *harness.state_mut() = 700.0;
    harness.run();
    let heir = focused_label(&harness);
    assert!(heir.is_some_and(|label| label != "More"), "a fruit has it");

    let mut harness = row(CollapseFrom::Start);
    harness.focus(Role::Button, "Apple").run();
    *harness.state_mut() = 250.0;
    harness.run();
    let heir = focused_label(&harness);
    let first = ["Banana", "Cherry", "Damson", "Elder", "Fig"];
    let first = first.into_iter().find(|fruit| harness.shows_label(fruit));
    assert_eq!(heir.as_deref(), first);
}

// RC-ZOOM-CONTROL-1.4: the slider's groove ends flush with the thumb at the smallest and the
// largest zoom.
#[test]
fn the_zoom_grooves_ends_are_the_thumbs() {
    let mut harness = Harness::new_ui(|ui| {
        let _ = ZoomControl::new(&mut 100.0).show(ui);
    });
    harness.run();
    let slider = harness.rect_of(Role::Slider, "Zoom level");
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let grooves = super::drawing::fills_in(&harness, theme.border_strong());
    let groove = grooves.iter().find(|fill| slider.contains_rect(**fill));
    let width = groove.map(egui::Rect::width);
    assert_eq!(width, Some(slider.width()), "{grooves:?} in {slider:?}");
}

// RC-BREADCRUMB-1.2, RC-BREADCRUMB-1.7: a crumb hidden in the menu opens its address too.
#[test]
fn a_hidden_crumb_opens_its_address() {
    let mut harness = Harness::builder()
        .with_size(vec2(260.0, 200.0))
        .build_ui(|ui| {
            let mut crumbs = trail();
            crumbs[1] = Crumb::new("Garden").id("garden").url("#garden");
            let _ = Breadcrumb::new(crumbs)
                .overflow(BreadcrumbOverflow::Menu)
                .show(ui);
        });
    harness.run();
    harness.get_by_label_contains("more item").click();
    harness.run();
    let entry = harness.rect_of_label("Garden").center();
    harness.event(egui::Event::PointerMoved(entry));
    let mut opened = Vec::new();
    for pressed in [true, false] {
        harness.event(super::support::primary(entry, pressed));
        for _ in 0..3 {
            harness.step();
            let commands = &harness.output().platform_output.commands;
            opened.extend(commands.iter().filter_map(|command| {
                if let egui::OutputCommand::OpenUrl(open) = command {
                    Some(open.url.clone())
                } else {
                    None
                }
            }));
        }
    }
    assert_eq!(opened, ["#garden"]);
}

// RC-NAVIGATION-MENU-2.3: the panel a resting mouse opened stays while the pointer is over it,
// another item takes its place at once, and a press pins it: it stays after the pointer left.
#[test]
fn a_hovered_navigation_panel_stays_switches_and_pins() {
    let far = egui::pos2(690.0, 390.0);
    let mut harness = site_menu(true);
    harness.run_steps(2);
    let guides = harness.rect_of(Role::Button, "Guides").center();
    let tools = harness.rect_of(Role::Button, "Tools").center();
    harness.event(egui::Event::PointerMoved(guides));
    harness.run_steps(8);
    let link = harness.rect_of(Role::Link, "Planting").center();
    harness.event(egui::Event::PointerMoved(link));
    harness.run_steps(20);
    assert_eq!(harness.state().0.as_deref(), Some("guides"), "over it");

    harness.event(egui::Event::PointerMoved(tools));
    harness.run_steps(2);
    assert_eq!(harness.state().0.as_deref(), Some("tools"), "at once");

    for pressed in [true, false] {
        harness.event(primary(tools, pressed));
        harness.run_steps(2);
    }
    assert_eq!(harness.state().0.as_deref(), Some("tools"), "pinned");
    harness.event(egui::Event::PointerMoved(far));
    harness.run_steps(20);
    assert_eq!(harness.state().0.as_deref(), Some("tools"), "still pinned");
}

// RC-NAVIGATION-MENU-2.3: a finger never opens an item by resting on it.
#[test]
fn a_finger_does_not_hover_a_navigation_item_open() {
    let mut harness = site_menu(true);
    harness.run_steps(2);
    let guides = harness.rect_of(Role::Button, "Guides").center();
    harness.event(egui::Event::Touch {
        device_id: egui::TouchDeviceId(1),
        id: egui::TouchId(1),
        phase: egui::TouchPhase::Start,
        pos: guides,
        force: None,
    });
    harness.event(egui::Event::PointerMoved(guides));
    harness.run_steps(10);
    assert_eq!(harness.state().0, None);
}

// RC-NAVIGATION-MENU-1.2: the panel is at most 560 px wide, however wide its content and its room.
#[test]
fn a_navigation_panel_is_at_most_560_wide() {
    let mut harness = Harness::builder()
        .with_size(vec2(1200.0, 500.0))
        .build_ui_state(
            |ui, (open, room): &mut (Option<String>, f32)| {
                let _ = NavigationMenu::new("Main").show_with(ui, open, |nav| {
                    nav.item("guides", "Guides", |panel| {
                        *room = panel.ui().available_width();
                        panel.link(NavigationLink::new("Planting"));
                    });
                });
            },
            (Some("guides".to_owned()), 0.0),
        );
    harness.run();
    // `padding: 16px` on both sides, and the 1 px border.
    let room = harness.state().1;
    assert!(room > 500.0 && room <= 560.0 - 32.0, "{room}");
}

// RC-OVERFLOW-LIST-1.3: the row is as high as its tallest item, and lower again once that is.
#[test]
fn overflow_list_gets_lower_with_its_tallest_item() {
    let mut harness = Harness::builder()
        .with_size(vec2(400.0, 200.0))
        .build_ui_state(
            |ui, (tall, row): &mut ([f32; 2], f32)| {
                let heights = *tall;
                let shown = OverflowList::new("heights").show(
                    ui,
                    &["First", "Second"],
                    |name| (*name).to_owned(),
                    |ui, name, index| {
                        let height = heights.get(index).copied().unwrap_or_default();
                        ui.add_sized(vec2(80.0, height), egui::Button::new(*name));
                    },
                    |_, _| {},
                );
                *row = shown.response.rect.height();
            },
            ([20.0, 24.0], 0.0),
        );
    harness.run();
    assert_eq!(harness.state().1, 24.0);
    // The second item sets the height, then the first, then the second again.
    for (heights, row) in [
        ([80.0, 90.0], 90.0),
        ([80.0, 24.0], 80.0),
        ([20.0, 24.0], 24.0),
    ] {
        harness.state_mut().0 = heights;
        harness.run();
        assert_eq!(harness.state().1, row);
    }
}

// RC-OVERFLOW-LIST-1.3: a hidden item keeps the size it had: it is not measured again each frame.
#[test]
fn overflow_list_measures_a_hidden_item_once() {
    let mut harness = Harness::builder()
        .with_size(vec2(200.0, 60.0))
        .build_ui_state(
            |ui, drawn: &mut Vec<&'static str>| {
                let fruit = ["Apple", "Banana", "Cherry", "Damson", "Elderberry", "Fig"];
                let _ = OverflowList::new("measured").show(
                    ui,
                    &fruit,
                    |fruit| (*fruit).to_owned(),
                    |ui, fruit, _| {
                        drawn.push(fruit);
                        ui.add(Badge::new(*fruit));
                    },
                    |ui, rest| {
                        ui.add(Badge::new(format!("+{}", rest.len())));
                    },
                );
            },
            Vec::new(),
        );
    harness.run();
    assert!(!harness.shows_label("Fig"), "it is hidden");
    assert!(harness.state().contains(&"Fig"), "measured at first");
    harness.state_mut().clear();
    harness.run_steps(3);
    let again = harness.state().iter().filter(|name| **name == "Fig");
    assert_eq!(again.count(), 0, "and not again");
}
