//! What assistive technology reads of an adjustable control, and moves it with (specs/FOCUS.md).

use std::collections::BTreeSet;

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
    ActionRow, BooleanField, BooleanVariant, Breadcrumb, Button, CardGrid, CardGridItem, Choice,
    ChoiceGroup, ColorField, ColorSwatchPicker, Combobox, Crumb, DateTimeField, Disclosure,
    DockPane, DockPanel, DropdownMenu, EmojiPicker, GridSizePicker, ListView, ListViewEntry,
    ListViewItem, NavigationLink, NavigationMenu, Orientation, Outline, OutlineHeading, Pane,
    PeoplePicker, PickerOption, PinInput, ProgressBar, RatingField, ResizeHandle, RowAction,
    SegmentedChoice, SelectField, SelectionMode, SplitView, Step, Steps, SwatchItem, Tabs, Tag,
    TagGroup, TagsInput, Tree, TreeNode, TreeState, ZoomControl,
};
#[cfg(feature = "data-views")]
use rusty_components::{Board, BoardColumn, GroupBy, Table, TableColumn, TableSlot, TableState};
#[cfg(feature = "conversation")]
use rusty_components::{CommentComposer, MentionCandidate, MentionSearch};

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
        let input = harness.get_by_role_and_label(Role::EditableComboBox, label);
        let node = input.accesskit_node();
        assert_eq!(node.is_disabled(), disabled, "{label}");
        assert_eq!(node.data().is_read_only(), !disabled, "{label}");
    }
}

/// The nodes around a control, from the nearest out, without the plain containers egui's layouts
/// add: their role, name and place.
fn around<S>(harness: &Harness<'_, S>, role: Role, label: &str) -> Vec<(Role, String, bool)> {
    let mut chain = Vec::new();
    let mut at = harness
        .get_by_role_and_label(role, label)
        .accesskit_node()
        .parent();
    while let Some(node) = at {
        if !matches!(node.role(), Role::GenericContainer | Role::ScrollView) {
            let placed = node.raw_bounds().is_some_and(|rect| {
                [rect.x0, rect.y0, rect.x1, rect.y1]
                    .iter()
                    .all(|side| side.is_finite())
                    && rect.x1 > rect.x0
                    && rect.y1 > rect.y0
            });
            chain.push((node.role(), node.label().unwrap_or_default(), placed));
        }
        at = node.parent();
    }
    chain
}

/// The control is inside each of `containers`, from the nearest out, and each has a place.
#[track_caller]
fn assert_inside(
    show: impl Fn(&mut Ui) + 'static,
    (role, label): (Role, &str),
    containers: &[(Role, &str)],
) {
    let mut harness = Harness::builder()
        .with_size(vec2(800.0, 700.0))
        .build_ui_state(move |ui, (): &mut ()| show(ui), ());
    harness.run();
    let chain = around(&harness, role, label);
    let mut outward = chain.iter();
    for (role, name) in containers {
        let found = outward.find(|(found, label, _)| found == role && label == name);
        assert!(
            found.is_some_and(|(.., placed)| *placed),
            "{label} is inside the placed {role:?} {name}: {chain:?}"
        );
    }
}

// RC-FOCUS-2.3: choices, ratings and code cells stand in their group.
#[test]
fn choices_are_inside_their_group() {
    assert_inside(
        |ui| {
            ChoiceGroup::new("Plan", &mut Some("a".to_owned()))
                .choices([
                    Choice::new("a".to_owned(), "Basic"),
                    Choice::new("b".to_owned(), "Plus"),
                ])
                .show(ui);
        },
        (Role::RadioButton, "Plus"),
        &[(Role::RadioGroup, "Plan")],
    );
    assert_inside(
        |ui| {
            RatingField::new("Taste", &mut Some(2.0)).show(ui);
        },
        (Role::RadioButton, "3 out of 5"),
        &[(Role::RadioGroup, "Taste")],
    );
    assert_inside(
        |ui| {
            PinInput::new("Code", &mut String::new(), 6).show(ui);
        },
        (Role::TextInput, "Character 2 of 6"),
        &[(Role::Group, "Code")],
    );
    assert_inside(
        |ui| {
            GridSizePicker::new().show(ui);
        },
        (Role::Cell, "2 rows by 3 columns"),
        &[(Role::Grid, "Table size")],
    );
    assert_inside(
        |ui| {
            ColorSwatchPicker::new(&mut None)
                .item(SwatchItem::new("#ff0000"))
                .show(ui);
        },
        (Role::ListBoxOption, "vibrant red"),
        &[(Role::ListBox, "Color swatches")],
    );
}

// RC-FOCUS-2.3: a table's rows are in the grid, its cells in their row, a cell's controls in it.
#[cfg(feature = "data-views")]
#[test]
fn rows_and_cells_are_inside_their_table() {
    let show = |ui: &mut Ui| {
        let columns = [
            TableColumn::new("name", "Name", |row: &&str| (*row).into()),
            TableColumn::new("size", "Size", |row: &&str| {
                format!("{row} size").as_str().into()
            })
            .footer(|_| "Sum".into()),
        ];
        Table::new("Fruit", &["Apples", "Pears"], &columns, |row| {
            (*row).to_owned()
        })
        .row_controls(60.0)
        .show_with(ui, &mut TableState::default(), |ui, row, slot| {
            if slot == TableSlot::Actions {
                let _button = ui.button(format!("Open {row}"));
            }
        });
    };
    let row = [(Role::Row, "Pears"), (Role::Grid, "Fruit")];
    assert_inside(show, (Role::RowHeader, "Pears"), &row);
    assert_inside(show, (Role::Cell, "Pears size"), &row);
    assert_inside(show, (Role::Button, "Open Pears"), &row);
    assert_inside(show, (Role::ColumnHeader, "Size"), &row[1..]);
    assert_inside(show, (Role::Cell, "Sum"), &[(Role::Row, "Summary"), row[1]]);
}

// RC-FOCUS-2.3: the rows and items of a list, a card grid, a tree and a board.
#[test]
fn items_are_inside_their_collection() {
    assert_inside(
        |ui| {
            let entries: Vec<ListViewEntry> = ["Apples", "Pears"]
                .map(|name| ListViewItem::new(name, name).into())
                .into();
            ListView::new("list").label("Fruit").show(
                ui,
                &entries,
                &mut BTreeSet::new(),
                |ui, item| {
                    let _button = ui.button(format!("Eat {}", item.key()));
                },
            );
        },
        (Role::Button, "Eat Pears"),
        &[(Role::Row, "Pears"), (Role::Grid, "Fruit")],
    );
    assert_inside(
        |ui| {
            let items = [CardGridItem::new("a", "Apples")];
            CardGrid::new("cards").label("Fruit").show(
                ui,
                &items,
                &mut BTreeSet::new(),
                |ui, _, _| {
                    let _button = ui.button("Eat");
                },
            );
        },
        (Role::Button, "Eat"),
        &[(Role::Row, "Apples"), (Role::Grid, "Fruit")],
    );
    assert_inside(
        |ui| {
            let nodes = [TreeNode::new("a", "Apples"), TreeNode::new("b", "Pears")];
            Tree::new("tree", "Fruit").show(ui, &nodes, &mut TreeState::default(), |ui, node| {
                let _button = ui.button(format!("Eat {}", node.id));
            });
        },
        (Role::Button, "Eat b"),
        &[(Role::TreeItem, "Pears"), (Role::Tree, "Fruit")],
    );
    #[cfg(feature = "data-views")]
    assert_inside(
        |ui| {
            let columns = [BoardColumn::new("todo", "To do")];
            Board::new(
                "Chores",
                &columns,
                &["sweep"],
                |card: &&str| (*card).to_owned(),
                |_: &&str| "todo".to_owned(),
            )
            .show(ui, |ui, card, _| {
                let _button = ui.button(format!("Do {card}"));
            });
        },
        (Role::Button, "Do sweep"),
        &[
            (Role::Row, "sweep"),
            (Role::Grid, "To do"),
            (Role::Group, "Chores"),
        ],
    );
}

// RC-FOCUS-2.3: a tag's remove button is in the tag, the tag in its group; the buttons of a
// toolbar, the marks of a scale and the picker's emoji are in theirs.
#[test]
fn parts_are_inside_their_group() {
    assert_inside(
        |ui| {
            let tags = [Tag::new("a", "Apples")];
            TagGroup::new("Fruit")
                .removable(true)
                .show(ui, &tags, &mut BTreeSet::new());
        },
        (Role::Button, "Remove Apples"),
        &[(Role::Row, "Apples"), (Role::Grid, "Fruit")],
    );
    assert_inside(
        |ui| {
            let mut tags = vec!["Apples".to_owned()];
            TagsInput::new("Fruit", &mut tags).show(ui);
        },
        (Role::Button, "Remove Apples"),
        &[(Role::Row, "Apples"), (Role::Grid, "Fruit selected values")],
    );
    assert_inside(
        |ui| {
            ActionRow::new("row")
                .toolbar("Text")
                .show(ui, &[RowAction::new("bold", "Bold")]);
        },
        (Role::Button, "Bold"),
        &[(Role::Toolbar, "Text")],
    );
    assert_inside(
        |ui| {
            EmojiPicker::new("emoji").show(ui);
        },
        (Role::Tab, "Symbols"),
        &[(Role::TabList, "Emoji categories")],
    );
}

/// Asks the control to open, or to close where it is open, and back, as a screen reader on
/// Windows does; nothing else changes hands.
#[track_caller]
fn assert_opens<S>(harness: &mut Harness<'_, S>, role: Role, label: &str) {
    for _ in 0..2 {
        let open = harness.is_expanded(role, label);
        let action = if open == Some(true) {
            Action::Collapse
        } else {
            Action::Expand
        };
        ask(harness, role, label, action, None);
        assert_eq!(
            harness.is_expanded(role, label),
            open.map(|open| !open),
            "{label} was {open:?} before {action:?}"
        );
    }
}

// RC-FOCUS-2.4: Windows offers Expand and Collapse in place of a click on what says whether it is
// open: the control opens and closes, and a row is neither chosen nor followed.
#[test]
fn what_opens_answers_expand_and_collapse() {
    let mut controls = page((None, None, String::new()), |ui, (fruit, due, _)| {
        let _ = DropdownMenu::from_button(Button::new("More")).show(ui, |menu| {
            let _ = menu.item("Rename");
        });
        Disclosure::new("details", "Details").show(ui, |ui| {
            ui.label("Hidden at first");
        });
        let fruits = [
            PickerOption::new("a", "Apple"),
            PickerOption::new("p", "Pear"),
        ];
        SelectField::single("Basket", &mut None)
            .options(fruits.clone())
            .show(ui);
        Combobox::single("Fruit", fruit)
            .label("Fruit")
            .items(fruits)
            .show(ui);
        DateTimeField::date("Due", due).show(ui);
    });
    assert_opens(&mut controls, Role::Button, "More");
    assert_opens(&mut controls, Role::Button, "Details");
    assert_opens(&mut controls, Role::EditableComboBox, "Fruit");
    assert_opens(&mut controls, Role::Button, "Calendar, Due");
    assert_eq!(controls.state().0, None);
    assert_eq!(controls.state().1, None);
}

#[test]
fn rows_answer_expand_and_collapse() {
    let mut tree = page(TreeState::default(), |ui, state| {
        let nodes = [TreeNode::new("a", "Fruit").children(vec![TreeNode::new("b", "Pears")])];
        Tree::new("tree", "Food")
            .selection_mode(SelectionMode::Single)
            .show(ui, &nodes, state, |_, _| {});
    });
    assert_opens(&mut tree, Role::TreeItem, "Fruit");
    assert!(tree.state().selected.is_empty());

    let mut outline = page(None, |ui, followed| {
        let headings = [
            OutlineHeading::new("a", "Fruit", 1),
            OutlineHeading::new("b", "Pears", 2),
        ];
        let shown = Outline::new("outline", &headings).show(ui);
        *followed = shown.followed.or(followed.take());
    });
    assert_opens(&mut outline, Role::Link, "Fruit");
    assert_eq!(*outline.state(), None);

    let mut choice = page(None, |ui, value| {
        let nodes = [TreeNode::new("a", "Fruit").children(vec![TreeNode::new("b", "Pears")])];
        SelectField::single("Food", value)
            .tree(nodes)
            .selectable_branches(true)
            .show(ui);
    });
    choice.click(Role::ComboBox, "Food").run();
    assert_opens(&mut choice, Role::TreeItem, "Fruit");
    assert_eq!(*choice.state(), None);
}

#[cfg(feature = "data-views")]
#[test]
fn table_rows_answer_expand_and_collapse() {
    let mut table = page(TableState::default(), |ui, state| {
        let columns = [TableColumn::new("name", "Name", |row: &&str| (*row).into())];
        Table::new("Nested", &["Fruit"], &columns, |row| (*row).to_owned())
            .child_rows(|row| if *row == "Fruit" { &["Pears"] } else { &[] })
            .selection_mode(SelectionMode::Single)
            .show(ui, state);
    });
    assert_opens(&mut table, Role::Row, "Fruit");
    assert!(table.state().selected.is_empty());

    let mut groups = page(TableState::default(), |ui, state| {
        let columns = [TableColumn::new("name", "Name", |row: &&str| (*row).into())];
        Table::new("Grouped", &["Pears"], &columns, |row| (*row).to_owned())
            .group_by(vec![GroupBy::column("name")])
            .show(ui, state);
    });
    assert_opens(&mut groups, Role::Row, "Name: Pears 1 item");
}

#[cfg(feature = "conversation")]
#[test]
fn a_mention_list_answers_collapse() {
    let mut composer = page((), |ui, ()| {
        let mut search = |_: &str| MentionSearch::Ready(vec![MentionCandidate::new("1", "Ana")]);
        CommentComposer::new("reply")
            .label("Reply")
            .mentions(&mut search)
            .show(ui);
    });
    let (role, label) = (Role::MultilineTextInput, "Reply");
    composer.get_by_role_and_label(role, label).focus();
    composer.run();
    composer.type_in(role, label, "@").run();
    assert_eq!(composer.is_expanded(role, label), Some(true));
    ask(&mut composer, role, label, Action::Collapse, None);
    assert_eq!(composer.is_expanded(role, label), Some(false));
    let text = composer.get_by_role_and_label(role, label).value();
    assert_eq!(text.as_deref(), Some("@"));
}

// RC-BREADCRUMB-1.2: the last crumb is told as the current page, not as a pressed button.
#[test]
fn the_last_crumb_is_the_current_page() {
    let mut harness = page((), |ui, ()| {
        let _ = Breadcrumb::new(vec![Crumb::new("Orchard"), Crumb::new("Row four")]).show(ui);
    });
    harness.run();
    let state = |label: &str| {
        let crumb = harness.get_by_role_and_label(Role::Link, label);
        let node = crumb.accesskit_node();
        (node.toggled(), node.data().aria_current())
    };
    assert_eq!(state("Orchard"), (None, None));
    assert_eq!(state("Row four"), (None, Some(AriaCurrent::Page)));
}

// RC-PROGRESS-2.4: a bar tells its percentage without a rounding error, the range it is in and
// the text it draws.
#[test]
fn a_progress_bar_tells_its_range_and_its_text() {
    for (value, percent, text) in [(0.62, 62.0, "62%"), (299.0 / 300.0, 99.7, "99%")] {
        let mut harness = Harness::new_ui(move |ui| {
            ui.add(ProgressBar::new(value).label("Uploading"));
        });
        harness.run();
        let bar = harness.get_by_role_and_label(Role::ProgressIndicator, "Uploading");
        let node = bar.accesskit_node();
        assert_eq!(node.numeric_value(), Some(percent));
        assert_eq!(node.min_numeric_value(), Some(0.0));
        assert_eq!(node.max_numeric_value(), Some(100.0));
        assert_eq!(node.value().as_deref(), Some(text));
    }
}

// RC-SELECT-FIELD-3.7: of a long list, whose options out of view are not there, each option tells
// its place, from 0 as accesskit counts, and the list around them how many there are.
#[test]
fn an_option_of_a_long_list_tells_its_place() {
    let mut harness = page(None, |ui, value| {
        let options = (1..=300).map(|at| PickerOption::new(at.to_string(), format!("Row {at}")));
        SelectField::single("Row", value).options(options).show(ui);
    });
    harness.click(Role::ComboBox, "Row").run();
    let first = harness.get_by_role_and_label(Role::ListBoxOption, "Row 1");
    assert_eq!(first.accesskit_node().position_in_set(), Some(0));
    let list = harness.get_by_role(Role::ListBox);
    assert_eq!(list.accesskit_node().data().size_of_set(), Some(300));
    let option = around(&harness, Role::ListBoxOption, "Row 1");
    assert!(option.iter().any(|(role, _, _)| *role == Role::ListBox));
}

/// Every node that means something tells where it is on the screen; `expected` are among them.
#[track_caller]
pub(super) fn assert_placed<S>(harness: &Harness<'_, S>, expected: &[Role]) {
    let mut seen = Vec::new();
    let mut lost = Vec::new();
    for node in harness.query_all_by(|_| true) {
        let node = node.accesskit_node();
        let role = node.role();
        // A live region is heard, not looked for.
        if matches!(role, Role::GenericContainer | Role::Window | Role::Status) {
            continue;
        }
        seen.push(role);
        let placed = node
            .raw_bounds()
            .is_some_and(|at| (at.x0 + at.y0 + at.x1 + at.y1).is_finite());
        if !placed {
            lost.push((role, node.label()));
        }
    }
    assert_eq!(lost, [], "without a place");
    for role in expected {
        assert!(seen.contains(role), "{role:?} in {seen:?}");
    }
}

// RC-FOCUS-2.2: a tree, a table, a list, a group of radios, a rail, a section and the other
// containers say where they are, as the rows and buttons in them do.
#[test]
fn containers_tell_their_place() {
    let expect = |show: fn(&mut Ui, &mut ()), roles: &[Role]| {
        assert_placed(&page((), show), roles);
    };
    expect(
        |ui, ()| {
            let nodes = [TreeNode::new("a", "Apples"), TreeNode::new("b", "Pears")];
            Tree::new("tree", "Fruit").show(ui, &nodes, &mut TreeState::default(), |_, _| {});
            RatingField::new("Taste", &mut Some(2.0)).show(ui);
        },
        &[Role::Tree, Role::RadioGroup],
    );
    expect(
        |ui, ()| {
            let entries = ["Apples", "Pears"].map(|name| ListViewItem::new(name, name).into());
            ListView::new("list").label("Fruit").show(
                ui,
                &entries,
                &mut BTreeSet::new(),
                |_, _| {},
            );
        },
        &[Role::Grid],
    );
    #[cfg(feature = "data-views")]
    expect(
        |ui, ()| {
            let columns = [TableColumn::new("name", "Name", |row: &&str| (*row).into())];
            Table::new("Fruit", &["Apples", "Pears"], &columns, |row| {
                (*row).to_owned()
            })
            .show(ui, &mut TableState::default());
        },
        &[Role::Grid],
    );
    expect(
        |ui, ()| {
            let tags = [Tag::new("a", "Apples")];
            TagGroup::new("Fruit").show(ui, &tags, &mut BTreeSet::new());
            TagsInput::new("Kinds", &mut vec!["Pears".to_owned()]).show(ui);
            PinInput::new("Code", &mut String::new(), 6).show(ui);
        },
        &[Role::Grid, Role::Group],
    );
    expect(
        |ui, ()| {
            Steps::new([Step::new("upload", "Upload"), Step::new("map", "Map")]).show(ui);
            rusty_components::Section::new("Files")
                .collapsible(true)
                .show(
                    ui,
                    |_| {},
                    |ui| {
                        rusty_components::Pagination::new(&mut 1, 12)
                            .label("Pages")
                            .show(ui);
                    },
                );
        },
        &[Role::List, Role::Region, Role::Heading, Role::Navigation],
    );
    expect(
        |ui, ()| {
            let _ = rusty_components::NavigationRail::new("rail", "Main", &mut false).show(
                ui,
                |rail| {
                    let _ = rail.item(rusty_components::RailItem::new("Inbox"));
                },
            );
        },
        &[Role::Navigation],
    );
}

// RC-FOCUS-2.5: a row says which of how many it is, also in a long list that draws only the ones in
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
                TreeNode::new("e", "Wax"),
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
    // The number on the closest node around it that counts a set, as a screen reader finds it.
    let of = |role, label: &str| {
        let mut around = harness
            .get_by_role_and_label(role, label)
            .accesskit_node()
            .parent();
        while let Some(node) = around {
            if let Some(size) = node.data().size_of_set() {
                return Some(size);
            }
            around = node.parent();
        }
        None
    };
    assert_eq!(size(Role::Grid, "Rows"), Some(401));
    assert_eq!(of(Role::Row, "Row 1"), Some(401));
    assert_eq!(place(Role::Row, "First"), Some(0));
    assert_eq!(place(Role::Row, "Row 1"), Some(2));
    assert!(!harness.shows(Role::Row, "Row 300"));
    assert_eq!(size(Role::Tree, "Produce"), Some(2));
    assert_eq!(size(Role::TreeItem, "Beans"), Some(3));
    assert_eq!(of(Role::TreeItem, "Beans"), Some(2));
    assert_eq!(of(Role::TreeItem, "Runner"), Some(3));
    assert_eq!(place(Role::TreeItem, "Beans"), Some(1));
    assert_eq!(place(Role::TreeItem, "Runner"), Some(1));
}

// RC-MENU-2.6, RC-TREE-1.2, RC-LIST-ROW-2.11, RC-SEGMENTED-BAR-1.5: what a row or a group paints
// beside its name is told to assistive technology too.
#[test]
fn texts_beside_a_name_are_told() {
    let mut harness = page((), |ui, ()| {
        ui.add(rusty_components::MenuItem::new("Cut").shortcut("Ctrl+X"));
        ui.add(
            rusty_components::MenuItem::new("Drafts")
                .description("Not sent yet")
                .trailing("12"),
        );
        let _ = rusty_components::List::new("beds").show(ui, |list| {
            list.row(
                rusty_components::ListRow::new("one", "Greenhouse")
                    .action()
                    .header("Indoors")
                    .footer("Checked every morning"),
            )
        });
        let nodes = [rusty_components::TreeNode::new("main", "main.rs").meta("14 KB")];
        let mut state = rusty_components::TreeState::default();
        let _ =
            rusty_components::Tree::new("files", "Files").show(ui, &nodes, &mut state, |_, _| {});
        ui.add(
            rusty_components::SegmentedBar::new([rusty_components::Segment::new("Passed", 30.0)])
                .label("Checks"),
        );
    });
    harness.run();
    let node = |role, label| {
        let node = harness.get_by_role_and_label(role, label).accesskit_node();
        (
            node.description(),
            node.data().keyboard_shortcut().map(str::to_owned),
        )
    };
    let text = |text: &str| Some(text.to_owned());
    assert_eq!(node(Role::MenuItem, "Cut"), (None, text("Ctrl+X")));
    assert_eq!(
        node(Role::MenuItem, "Drafts"),
        (text("Not sent yet 12"), None)
    );
    assert_eq!(node(Role::TreeItem, "main.rs"), (text("14 KB"), None));
    assert_eq!(node(Role::Group, "Checks"), (text("30 total"), None));
    for line in ["Indoors", "Checked every morning"] {
        assert!(harness.shows(Role::Label, line), "{line}");
    }
}
