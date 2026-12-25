//! What assistive technology reads of an adjustable control, and moves it with (specs/FOCUS.md).

use egui::{
    Role, Ui,
    accesskit::{Action, ActionData, ActionRequest, AriaCurrent},
    vec2,
};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    BooleanField, BooleanVariant, CardGrid, CardGridItem, ColorField, Combobox, DockPane,
    DockPanel, ListView, ListViewEntry, ListViewItem, NavigationLink, NavigationMenu, Orientation,
    Pane, PeoplePicker, PickerOption, ResizeHandle, SegmentedChoice, SelectionMode, SplitView,
    Step, Steps, Tabs, ZoomControl,
};

use super::support::Drive as _;

/// Asks `action` of the named control as assistive technology does, and shows the frames after.
pub(super) fn ask<S>(
    harness: &mut Harness<'_, S>,
    role: Role,
    label: &str,
    action: Action,
    value: Option<f64>,
) {
    let (target_node, target_tree) = harness
        .get_by_role_and_label(role, label)
        .accesskit_node()
        .locate();
    harness.event(egui::Event::AccessKitActionRequest(ActionRequest {
        action,
        target_tree,
        target_node,
        data: value.map(ActionData::NumericValue),
    }));
    harness.run_steps(3);
}

/// The control's number, bounds and step.
pub(super) fn reach<S>(harness: &Harness<'_, S>, role: Role, label: &str) -> [Option<f64>; 4] {
    let node = harness.get_by_role_and_label(role, label);
    let node = node.accesskit_node();
    [
        node.numeric_value(),
        node.min_numeric_value(),
        node.max_numeric_value(),
        node.numeric_value_step(),
    ]
}

/// The control starts at `now`, steps by `step` and takes `set`; nothing gives it focus.
#[track_caller]
fn assert_adjusts<S>(
    harness: &mut Harness<'_, S>,
    role: Role,
    label: &str,
    [now, step, set]: [f64; 3],
) {
    let near = |harness: &Harness<'_, S>, expected: f64, when: &str| {
        let value = reach(harness, role, label)[0].unwrap_or(f64::NAN);
        assert!(
            (value - expected).abs() < 0.7,
            "{label} {when}: {value}, not {expected}"
        );
    };
    near(harness, now, "at first");
    let [_, min, max, by] = reach(harness, role, label);
    assert!(min.is_some_and(|min| min < now), "{label} min {min:?}");
    assert!(max.is_some_and(|max| max > now), "{label} max {max:?}");
    assert!(
        by.is_some_and(|by| (by - step).abs() < 0.7),
        "{label} step {by:?}"
    );
    ask(harness, role, label, Action::Increment, None);
    near(harness, now + step, "after Increment");
    ask(harness, role, label, Action::Decrement, None);
    near(harness, now, "after Decrement");
    ask(harness, role, label, Action::SetValue, Some(set));
    near(harness, set, "after SetValue");
    ask(harness, role, label, Action::SetValue, Some(1e9));
    near(
        harness,
        max.unwrap_or(f64::NAN),
        "after SetValue past the end",
    );
}

fn page<S: 'static>(state: S, show: fn(&mut Ui, &mut S)) -> Harness<'static, S> {
    let mut harness = Harness::builder()
        .with_size(vec2(800.0, 500.0))
        .build_ui_state(show, state);
    harness.run();
    harness
}

// RC-FOCUS-2.1: a zoom slider counts its levels.
#[test]
fn moves_a_zoom_slider() {
    let mut harness = page(100.0, |ui, zoom| {
        ZoomControl::new(zoom).show(ui);
    });
    assert_adjusts(&mut harness, Role::Slider, "Zoom level", [3.0, 1.0, 1.0]);
    assert!((*harness.state() - 400.0).abs() < 1e-9);
}

// RC-FOCUS-2.1: a disabled slider offers nothing and refuses what is asked.
#[test]
fn leaves_a_disabled_slider() {
    let mut harness = page(100.0, |ui, zoom| {
        ZoomControl::new(zoom).enabled(false).show(ui);
    });
    ask(
        &mut harness,
        Role::Slider,
        "Zoom level",
        Action::Increment,
        None,
    );
    assert!((*harness.state() - 100.0).abs() < 1e-9);
}

// RC-FOCUS-2.1: a resize handle and a split's separators.
#[test]
fn moves_a_splitter() {
    let mut harness = page(200.0_f32, |ui, value| {
        ui.add(
            ResizeHandle::new(value, Orientation::Horizontal)
                .range(100.0..=400.0)
                .extent(400.0),
        );
    });
    assert_adjusts(&mut harness, Role::Splitter, "Resize", [200.0, 20.0, 150.0]);

    let mut harness = page((), |ui, ()| {
        SplitView::new("assistive")
            .pane(Pane::percent("nav").default_size(30.0))
            .pane(Pane::percent("main"))
            .pane(
                Pane::pixel("side")
                    .default_size(200.0)
                    .min(100.0)
                    .max(300.0),
            )
            .show(ui, |ui, pane| {
                ui.label(pane);
            });
    });
    let nav = "Resize nav and main";
    assert_adjusts(&mut harness, Role::Splitter, nav, [30.0, 5.0, 50.0]);
    let step = reach(&harness, Role::Splitter, "Resize main and side")[3].unwrap_or_default();
    let side = "Resize main and side";
    assert_adjusts(&mut harness, Role::Splitter, side, [200.0, step, 150.0]);
}

// RC-FOCUS-2.1: a dock panel's separator.
#[test]
fn moves_a_dock_panel() {
    let mut harness = page((), |ui, ()| {
        DockPanel::new("assistive", "Details")
            .pane(DockPane::new("properties", "Properties"))
            .show(ui, |_| ());
    });
    let label = "Resize Details";
    let now = reach(&harness, Role::Splitter, label)[0].unwrap_or_default();
    assert_adjusts(&mut harness, Role::Splitter, label, [now, 10.0, 250.0]);
}

// RC-FOCUS-2.1: a color's area moves its saturation, a track its channel.
#[test]
fn moves_a_color() {
    let mut harness = page(Some("#4d79ff".to_owned()), |ui, color| {
        ColorField::new("Accent", color).show(ui);
    });
    harness.click(Role::Button, "Accent").run_steps(3);
    assert_adjusts(&mut harness, Role::Slider, "Hue", [225.0, 1.0, 120.0]);
    let area = harness
        .get_all_by_role(Role::Slider)
        .find_map(|node| {
            let node = node.accesskit_node();
            node.label().filter(|label| label != "Hue")
        })
        .unwrap_or_default();
    let now = reach(&harness, Role::Slider, &area)[0].unwrap_or_default();
    assert_adjusts(&mut harness, Role::Slider, &area, [now, 1.0, 20.0]);
}

/// The node of `role` named `label` has these descendants of `inner`, in order, and the page has
/// no others.
#[track_caller]
fn assert_holds<S>(harness: &Harness<'_, S>, role: Role, label: &str, inner: Role, names: &[&str]) {
    let group = harness.get_by_role_and_label(role, label);
    let inside: Vec<_> = group
        .query_all_by_role(inner)
        .filter_map(|node| node.accesskit_node().label())
        .collect();
    assert_eq!(inside, names, "{label}");
    let all = harness.query_all_by_role(inner).count();
    assert_eq!(all, names.len(), "{label} holds every one of them");
}

// RC-TABS-1.11: the tab list has a name and holds its tabs, and the chosen one is selected.
#[test]
fn a_tab_list_is_named_and_holds_its_tabs() {
    let mut harness = page(1, |ui, tab| {
        ui.add(Tabs::new(tab, [(0, "Overview"), (1, "Activity")]).label("Views"));
    });
    assert_holds(
        &harness,
        Role::TabList,
        "Views",
        Role::Tab,
        &["Overview", "Activity"],
    );
    let states = |harness: &Harness<'_, i32>| {
        ["Overview", "Activity"].map(|label| {
            let tab = harness.get_by_role_and_label(Role::Tab, label);
            assert_eq!(tab.accesskit_node().toggled(), None, "{label}");
            tab.accesskit_node().is_selected()
        })
    };
    assert_eq!(states(&harness), [Some(false), Some(true)]);
    harness.click_label("Overview").run();
    assert_eq!(states(&harness), [Some(true), Some(false)]);
}

// RC-SEGMENTED-1.8: the group has a name and holds its segments.
#[test]
fn a_segmented_choice_is_named_and_holds_its_segments() {
    let harness = page(0, |ui, value| {
        ui.add(SegmentedChoice::new(value, [(0, "Day"), (1, "Week")]).label("Range"));
    });
    assert_holds(
        &harness,
        Role::RadioGroup,
        "Range",
        Role::RadioButton,
        &["Day", "Week"],
    );
}

// RC-BOOLEAN-FIELD-1.4: the segments and the dropdown go by the field's label, with the answer as
// the dropdown's value.
#[test]
fn a_boolean_field_names_its_segments_and_dropdown() {
    let harness = page(Some(true), |ui, value| {
        let _ = BooleanField::new("Alerts", value)
            .variant(BooleanVariant::Segmented)
            .show(ui);
        let _ = BooleanField::new("Digest", value)
            .variant(BooleanVariant::Dropdown)
            .show(ui);
    });
    assert_holds(
        &harness,
        Role::RadioGroup,
        "Alerts",
        Role::RadioButton,
        &["False", "True"],
    );
    let digest = harness.get_by_role_and_label(Role::ComboBox, "Digest");
    assert_eq!(digest.accesskit_node().value().as_deref(), Some("True"));
}

/// The row `label` of a list or grid is selected, and no toggle.
#[track_caller]
fn assert_row_selected<S>(harness: &Harness<'_, S>, label: &str, selected: Option<bool>) {
    let row = harness.get_by_role_and_label(Role::Row, label);
    assert_eq!(row.accesskit_node().is_selected(), selected, "{label}");
    assert_eq!(row.accesskit_node().toggled(), None, "{label}");
}

// RC-LIST-ROW-3.3, RC-CARD-5.3: the chosen row or card is selected; without selection there is
// nothing to say.
#[test]
fn chosen_rows_and_cards_are_selected() {
    for mode in [SelectionMode::Multiple, SelectionMode::None] {
        let harness = page(mode, |ui, mode| {
            let mut chosen = ["b".to_owned()].into();
            let rows = [
                ListViewEntry::from(ListViewItem::new("a", "Apples")),
                ListViewEntry::from(ListViewItem::new("b", "Pears")),
            ];
            ListView::new("rows")
                .label("Rows")
                .selection_mode(*mode)
                .show(ui, &rows, &mut chosen, |_, _| {});
            let cards = [CardGridItem::new("b", "North")];
            CardGrid::new("cards")
                .label("Cards")
                .selection_mode(*mode)
                .show(ui, &cards, &mut chosen, |ui, _, _| {
                    ui.label("bed");
                });
        });
        let selects = mode != SelectionMode::None;
        assert_row_selected(&harness, "Apples", selects.then_some(false));
        assert_row_selected(&harness, "Pears", selects.then_some(true));
        assert_row_selected(&harness, "North", selects.then_some(true));
    }
}

// RC-NAVIGATION-MENU-1.6: the current link is the current page and no toggle; a trigger says
// whether its panel is open, and the panel goes by its trigger.
#[test]
fn a_navigation_menu_says_where_the_reader_is() {
    let mut harness = page((), |ui, ()| {
        NavigationMenu::new("Main").show(ui, |menu| {
            menu.link(NavigationLink::new("Home").current(true));
            menu.item("guides", "Guides", |panel| {
                panel.link(NavigationLink::new("Start").current(true));
                panel.link(NavigationLink::new("Next"));
            });
        });
    });
    let link = |harness: &Harness<'_, ()>, label: &str| {
        let link = harness.get_by_role_and_label(Role::Link, label);
        assert_eq!(link.accesskit_node().toggled(), None, "{label}");
        link.accesskit_node().data().aria_current()
    };
    assert_eq!(link(&harness, "Home"), Some(AriaCurrent::Page));
    for expanded in [false, true] {
        let trigger = harness.get_by_role_and_label(Role::Button, "Guides");
        assert_eq!(trigger.accesskit_node().toggled(), None);
        assert_eq!(
            trigger.accesskit_node().data().is_expanded(),
            Some(expanded)
        );
        if !expanded {
            trigger.click();
            harness.run();
        }
    }
    harness.get_by_role_and_label(Role::Group, "Guides");
    assert_eq!(link(&harness, "Start"), Some(AriaCurrent::Page));
    assert_eq!(link(&harness, "Next"), None);
}

// RC-STEPS-3.3: a step one has not come to is not disabled; one the owner disabled is.
#[test]
fn a_step_to_come_is_not_unavailable() {
    let harness = page((), |ui, ()| {
        Steps::new([
            Step::new("upload", "Upload"),
            Step::new("old", "Old").enabled(false),
            Step::new("map", "Map"),
            Step::new("confirm", "Confirm"),
        ])
        .current("map")
        .pressable(true)
        .show(ui);
    });
    for (label, role, disabled) in [
        ("Upload Completed", Role::Button, false),
        ("Old Completed", Role::Button, true),
        ("Map", Role::ListItem, false),
        ("Confirm", Role::ListItem, false),
    ] {
        let step = harness.get_by_role_and_label(role, label);
        assert_eq!(step.accesskit_node().is_disabled(), disabled, "{label}");
    }
}

// RC-COMBOBOX-1.3, RC-PEOPLE-PICKER-1.1: a disabled field is disabled, a read-only one read only.
#[test]
fn disabled_and_read_only_pickers_say_so() {
    let harness = page((), |ui, ()| {
        let options = [PickerOption::new("a", "Apples")];
        for (label, enabled) in [("Off", false), ("Locked", true)] {
            let mut value = None;
            let _ = Combobox::single(label, &mut value)
                .known_options(options.clone())
                .label(label)
                .enabled(enabled)
                .read_only(enabled)
                .show(ui);
            let mut person = None;
            let _ = PeoplePicker::single(format!("{label} people"), &mut person)
                .enabled(enabled)
                .read_only(enabled)
                .show(ui);
        }
    });
    for (label, disabled) in [
        ("Off", true),
        ("Off people", true),
        ("Locked", false),
        ("Locked people", false),
    ] {
        let input = harness.get_by_role_and_label(Role::ComboBox, label);
        let node = input.accesskit_node();
        assert_eq!(node.is_disabled(), disabled, "{label}");
        assert_eq!(node.data().is_read_only(), !disabled, "{label}");
    }
}

// RC-FOCUS-2.3: a row says which of how many it is, also in a long list that draws only the ones in
// view: a list's among its rows and not its headers, a tree's among its siblings.
#[test]
fn rows_tell_their_place_among_all_of_them() {
    use rusty_components::{ListViewSection, Tree, TreeNode, TreeState};
    let harness = page((), |ui, ()| {
        let mut entries: Vec<ListViewEntry<'_>> = vec![ListViewItem::new("first", "First").into()];
        let rows = (0..400).map(|n| ListViewItem::new(format!("r{n}"), format!("Row {n}")));
        entries.push(ListViewSection::new("rest", "Rest", rows.collect()).into());
        let _ = ListView::new("rows").label("Rows").max_height(200.0).show(
            ui,
            &entries,
            &mut std::collections::BTreeSet::new(),
            |_, _| {},
        );
        let nodes = [
            TreeNode::new("a", "Apples"),
            TreeNode::new("b", "Beans").children(vec![
                TreeNode::new("c", "Broad"),
                TreeNode::new("d", "Runner"),
            ]),
        ];
        let mut state = TreeState {
            expanded: ["b".to_owned()].into(),
            ..TreeState::default()
        };
        let _ = Tree::new("tree", "Produce").show(ui, &nodes, &mut state, |_, _| {});
    });
    let place = |role, label: &str| {
        let node = harness.get_by_role_and_label(role, label);
        node.accesskit_node().data().position_in_set()
    };
    let size = |role, label: &str| {
        let node = harness.get_by_role_and_label(role, label);
        node.accesskit_node().data().size_of_set()
    };
    assert_eq!(size(Role::Grid, "Rows"), Some(401));
    assert_eq!(place(Role::Row, "First"), Some(0));
    assert_eq!(place(Role::Row, "Row 1"), Some(2));
    assert!(!harness.shows(Role::Row, "Row 300"));
    assert_eq!(size(Role::Tree, "Produce"), Some(2));
    assert_eq!(size(Role::TreeItem, "Beans"), Some(2));
    assert_eq!(place(Role::TreeItem, "Beans"), Some(1));
    assert_eq!(place(Role::TreeItem, "Runner"), Some(1));
}
