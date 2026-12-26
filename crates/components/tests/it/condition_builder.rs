//! Behaviour of the condition builder and its matcher, driven by role and label as a user would.

use egui::{Key, Modifiers, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{
    ConditionBuilder, ConditionCombinator, ConditionGroup, ConditionMatcher, ConditionNode,
    ConditionRule, Decimal, FilterCondition, FilterField, FilterFieldType, FilterOperator,
    FilterOption, FilterRecordValue, FilterValue,
};

use super::support::{Drive as _, button_event, calendar_button};

fn fields() -> Vec<FilterField> {
    vec![
        FilterField::new("name", "Name", FilterFieldType::Text),
        FilterField::new("status", "Status", FilterFieldType::Choice).options([
            FilterOption::new("open", "Open"),
            FilterOption::new("done", "Done"),
        ]),
        FilterField::new("count", "Count", FilterFieldType::Number),
    ]
}

fn rule(id: &str, field: &str, operator: FilterOperator, value: FilterValue) -> ConditionNode {
    ConditionNode::Rule(ConditionRule {
        id: id.to_owned(),
        condition: FilterCondition {
            field: field.to_owned(),
            operator,
            value,
        },
    })
}

fn tree() -> ConditionGroup {
    ConditionGroup {
        id: "root".to_owned(),
        combinator: ConditionCombinator::And,
        rules: vec![
            rule(
                "a",
                "name",
                FilterOperator::Contains,
                FilterValue::Text("plan".to_owned()),
            ),
            ConditionNode::Group(ConditionGroup {
                id: "g".to_owned(),
                combinator: ConditionCombinator::Or,
                rules: vec![
                    rule(
                        "b",
                        "status",
                        FilterOperator::AnyOf,
                        FilterValue::List(vec!["open".to_owned()]),
                    ),
                    rule(
                        "c",
                        "count",
                        FilterOperator::AtLeast,
                        FilterValue::Number(Decimal::from(5)),
                    ),
                ],
            }),
        ],
    }
}

fn record(name: &str, status: &str, count: f64) -> impl FnMut(&str) -> FilterRecordValue {
    let (name, status) = (name.to_owned(), status.to_owned());
    move |id| match id {
        "name" => FilterRecordValue::from(name.as_str()),
        "status" => FilterRecordValue::from(status.as_str()),
        _ => FilterRecordValue::Number(count),
    }
}

// RC-CONDITION-BUILDER-2.1, RC-CONDITION-BUILDER-2.2: and needs every active node, or one; rules
// missing their value or on unknown fields are not active, and an empty tree matches all.
#[test]
fn the_matcher_combines_groups() {
    let fields = fields();
    let matcher = ConditionMatcher::new(&tree(), &fields);
    assert!(matcher.matches(record("Plan the beds", "open", 1.0)));
    assert!(matcher.matches(record("Plan the beds", "done", 7.0)));
    assert!(!matcher.matches(record("Plan the beds", "done", 1.0)));
    assert!(!matcher.matches(record("Water", "open", 9.0)));
    let mut loose = tree();
    loose.rules.push(rule(
        "d",
        "gone",
        FilterOperator::Contains,
        FilterValue::Text("x".to_owned()),
    ));
    loose.rules.push(rule(
        "e",
        "name",
        FilterOperator::Contains,
        FilterValue::Text(String::new()),
    ));
    assert!(ConditionMatcher::new(&loose, &fields).matches(record("Plan", "open", 0.0)));
    assert!(
        ConditionMatcher::new(&ConditionGroup::new("empty"), &fields).matches(record("", "", 0.0))
    );
}

struct Host {
    fields: Vec<FilterField>,
    tree: ConditionGroup,
    changes: u32,
}

fn builder(tree: ConditionGroup) -> Harness<'static, Host> {
    Harness::builder()
        .with_size(egui::vec2(900.0, 700.0))
        .build_ui_state(
            |ui, host: &mut Host| {
                let response = ConditionBuilder::new("conditions", &host.fields, &mut host.tree)
                    .validate(|rule| {
                        (rule.condition.value == FilterValue::Text("bad".to_owned()))
                            .then(|| "That value is not allowed.".to_owned())
                    })
                    .show(ui);
                host.changes += u32::from(response.changed);
            },
            Host {
                fields: fields(),
                tree,
                changes: 0,
            },
        )
}

fn ids(group: &ConditionGroup) -> Vec<String> {
    group
        .rules
        .iter()
        .map(|node| node.id().to_owned())
        .collect()
}

// RC-CONDITION-BUILDER-1.2, RC-CONDITION-BUILDER-3.1: groups and rules are named groups; a group
// starts with its all-or-any choice.
#[test]
fn groups_and_rules_are_named() {
    let mut harness = builder(tree());
    harness.run();
    assert!(harness.shows(Role::Group, "Conditions"));
    assert!(harness.shows(Role::Group, "Group"));
    assert_eq!(
        harness
            .query_all_by_role_and_label(Role::Group, "Rule 1")
            .count(),
        2
    );
    assert!(harness.shows(Role::Group, "Rule 2"));
    assert_eq!(
        harness
            .query_all_by_role_and_label(Role::RadioGroup, "Match")
            .count(),
        2
    );
    harness.get_all_by_label("Any").next().expect("Any").click();
    harness.run();
    assert_eq!(harness.state().tree.combinator, ConditionCombinator::Or);
}

// RC-CONDITION-BUILDER-1.4: Add rule appends a rule on the first field and focuses its field
// select; Add group adds a group holding one rule; an empty group says so.
#[test]
fn adding_rules_and_groups() {
    let mut harness = builder(ConditionGroup::new("root"));
    harness.run();
    assert!(harness.shows_label("No rules yet."));
    harness.click(Role::Button, "Add rule").run();
    harness.run();
    let tree = &harness.state().tree;
    assert_eq!(tree.rules.len(), 1);
    let ConditionNode::Rule(first) = &tree.rules[0] else {
        panic!("a rule")
    };
    assert_eq!(first.condition.field, "name");
    assert_eq!(first.condition.operator, FilterOperator::Contains);
    harness.click(Role::Button, "Add group").run();
    harness.run();
    let ConditionNode::Group(group) = &harness.state().tree.rules[1] else {
        panic!("a group")
    };
    assert_eq!(group.rules.len(), 1);
    let mut all = Vec::new();
    for node in &harness.state().tree.rules {
        all.push(node.id().to_owned());
    }
    all.push(group.rules[0].id().to_owned());
    let mut unique = all.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), all.len());
}

// RC-CONDITION-BUILDER-1.5, RC-CONDITION-BUILDER-3.2: the menu moves, duplicates under new ids
// and deletes; Alt+Arrow Down on the menu button moves the node.
#[test]
fn moving_duplicating_and_deleting() {
    let mut harness = builder(tree());
    harness.run();
    let first_menu = || "Actions";
    harness
        .get_all_by_label(first_menu())
        .next()
        .expect("menu")
        .click();
    harness.run();
    assert!(
        harness
            .get_by_label("Move up")
            .accesskit_node()
            .is_disabled()
    );
    harness.click_label("Move down").run();
    harness.run();
    assert_eq!(ids(&harness.state().tree), ["g", "a"]);

    harness
        .get_all_by_label("Actions")
        .nth(3)
        .expect("a's menu")
        .click();
    harness.run();
    harness.click_label("Duplicate").run();
    harness.run();
    let order = ids(&harness.state().tree);
    assert_eq!(order.len(), 3);
    assert_eq!(&order[..2], ["g", "a"]);
    assert!(!["a", "b", "c", "g", "root"].contains(&order[2].as_str()));

    harness
        .get_all_by_label("Actions")
        .next()
        .expect("g's menu")
        .focus();
    harness.run();
    harness.press_with(Modifiers::ALT, Key::ArrowDown).run();
    harness.run();
    assert_eq!(&ids(&harness.state().tree)[..2], ["a", "g"]);

    harness
        .get_all_by_label("Actions")
        .next()
        .expect("a's menu")
        .click();
    harness.run();
    harness.click_label("Delete").run();
    harness.run();
    assert_eq!(ids(&harness.state().tree).len(), 2);
    assert!(
        harness
            .get_all_by_role_and_label(Role::Button, "Add rule")
            .last()
            .expect("root add rule")
            .accesskit_node()
            .is_focused()
    );
}

// RC-CONDITION-BUILDER-1.6: a rule shows the caller's message, else "Enter a value." when it misses
// its value, else that its field is no longer available.
#[test]
fn rules_show_their_messages() {
    let mut group = ConditionGroup::new("root");
    group.rules = vec![
        rule(
            "a",
            "name",
            FilterOperator::Contains,
            FilterValue::Text("bad".to_owned()),
        ),
        rule("b", "count", FilterOperator::AtLeast, FilterValue::Null),
        rule(
            "c",
            "owner",
            FilterOperator::AnyOf,
            FilterValue::List(vec!["ada".to_owned()]),
        ),
    ];
    let mut harness = builder(group);
    harness.run();
    assert!(harness.shows_label("That value is not allowed."));
    assert!(harness.shows_label("Enter a value."));
    assert!(harness.shows_label("owner is no longer available"));
}

// RC-LAYOUT-4.1
#[test]
fn stands_in_its_place_from_the_first_frame() {
    super::first_frame::assert_stands_from_its_first_frame(
        "ConditionBuilder",
        &mut builder(tree()),
    );
}

// RC-CONDITION-BUILDER-1.3: with the clock, an empty date opens its calendar on today's month.
#[test]
fn a_date_rules_calendar_opens_on_today() {
    let fields = vec![FilterField::new("due", "Due", FilterFieldType::Date)];
    let mut root = ConditionGroup::new("root");
    root.rules = vec![rule("a", "due", FilterOperator::Equals, FilterValue::Null)];
    let mut harness = Harness::builder()
        .with_size(egui::vec2(700.0, 700.0))
        .build_ui_state(
            |ui, root: &mut ConditionGroup| {
                // Noon, June 15, 2026.
                ConditionBuilder::new("tree", &fields, root)
                    .now(1_781_524_800.0)
                    .show(ui);
            },
            root,
        );
    harness.run();
    calendar_button(&harness).click();
    harness.run();
    assert!(harness.query_all_by_label("June 2026").next().is_some());
}

/// Every id in `group`, depth first, the group's own first.
fn all_ids(group: &ConditionGroup) -> Vec<String> {
    let mut ids = vec![group.id.clone()];
    for node in &group.rules {
        match node {
            ConditionNode::Rule(rule) => ids.push(rule.id.clone()),
            ConditionNode::Group(inner) => ids.extend(all_ids(inner)),
        }
    }
    ids
}

// RC-CONDITION-BUILDER-1.1: a new group is an empty And group; the builder edits the caller's
// tree in place, reports `changed`, and every node it adds or copies takes a `rule-n` or
// `group-n` id that no node of the tree holds.
#[test]
fn the_builder_edits_the_tree_in_place_under_fresh_ids() {
    let empty = ConditionGroup::new("root");
    assert_eq!(empty.combinator, ConditionCombinator::And);
    assert_eq!(empty.rules.len(), 0);
    let mut tree = tree();
    tree.rules.push(rule(
        "rule-1",
        "name",
        FilterOperator::Contains,
        FilterValue::Text("x".to_owned()),
    ));
    if let Some(ConditionNode::Group(group)) = tree.rules.get_mut(1) {
        group.id = "group-1".to_owned();
    }
    let mut harness = builder(tree);
    harness.run();
    assert_eq!(harness.state().changes, 0, "drawing changes nothing");
    let before = all_ids(&harness.state().tree);
    harness
        .get_all_by_role_and_label(Role::Button, "Add rule")
        .last()
        .expect("root add rule")
        .click();
    harness.run();
    harness.run();
    assert_eq!(harness.state().changes, 1);
    let after = all_ids(&harness.state().tree);
    let added: Vec<&String> = after.iter().filter(|id| !before.contains(id)).collect();
    let [added] = added[..] else {
        panic!("one new id: {after:?}")
    };
    assert!(added.starts_with("rule-") && added != "rule-1", "{added}");
    // Duplicate the nested group: the copy and its rules all take fresh ids.
    harness
        .get_all_by_label("Actions")
        .nth(1)
        .expect("the group's menu")
        .click();
    harness.run();
    harness.click_label("Duplicate").run();
    harness.run();
    let copied = all_ids(&harness.state().tree);
    let fresh: Vec<&String> = copied.iter().filter(|id| !after.contains(id)).collect();
    assert_eq!(fresh.len(), 3, "the group and its two rules: {copied:?}");
    assert!(
        fresh
            .iter()
            .any(|id| id.starts_with("group-") && *id != "group-1")
    );
    assert_eq!(fresh.iter().filter(|id| id.starts_with("rule-")).count(), 2);
    let mut unique = copied.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), copied.len(), "no id twice");
}

fn secondary_click(harness: &mut Harness<'_, Host>, at: egui::Pos2) {
    harness.hover_at(at);
    for pressed in [true, false] {
        harness.event(button_event(at, egui::PointerButton::Secondary, pressed));
    }
    harness.run();
}

// RC-CONDITION-BUILDER-1.8: a secondary click on a rule or a nested group opens its actions as a
// context menu, the innermost node's only.
#[test]
fn a_secondary_click_opens_the_innermost_nodes_actions() {
    let mut harness = builder(tree());
    harness.run();
    // Group nodes carry no rect: press beside each node's own menu button, in the row's gap or
    // the group's padding. Down the page: a's menu, the group's, then b's and c's.
    let menus = |harness: &Harness<'_, Host>| {
        let mut menus: Vec<egui::Rect> = harness
            .get_all_by_label("Actions")
            .map(|node| node.rect())
            .collect();
        menus.sort_by(|a, b| a.top().total_cmp(&b.top()));
        menus
    };
    let inner_rule = menus(&harness)[2];
    secondary_click(
        &mut harness,
        egui::pos2(inner_rule.left() - 3.0, inner_rule.center().y),
    );
    assert_eq!(harness.query_all_by_label("Move up").count(), 1, "one menu");
    assert!(
        harness
            .get_by_label("Move up")
            .accesskit_node()
            .is_disabled(),
        "the inner rule is first in its group"
    );
    harness.click_label("Delete").run();
    harness.run();
    let tree = &harness.state().tree;
    assert_eq!(ids(tree), ["a", "g"], "the root keeps its nodes");
    let Some(ConditionNode::Group(group)) = tree.rules.get(1) else {
        panic!("the group stays")
    };
    assert_eq!(ids(group), ["c"]);

    let group_menu = menus(&harness)[1];
    secondary_click(
        &mut harness,
        egui::pos2(group_menu.right() + 5.0, group_menu.center().y),
    );
    assert!(
        !harness
            .get_by_label("Move up")
            .accesskit_node()
            .is_disabled(),
        "the group is second at the root"
    );
    harness.click_label("Move up").run();
    harness.run();
    assert_eq!(ids(&harness.state().tree), ["g", "a"]);
}

// RC-CONDITION-BUILDER-1.2: "Add group" is offered below the depth limit only, and an empty group
// says that it has no rules.
#[test]
fn add_group_stops_at_the_depth_limit() {
    for (depth, offered) in [(1, 0), (2, 1), (3, 2)] {
        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 700.0))
            .build_ui_state(
                move |ui, tree: &mut ConditionGroup| {
                    let _ = ConditionBuilder::new("conditions", &fields(), tree)
                        .max_depth(depth)
                        .show(ui);
                },
                tree(),
            );
        harness.run();
        let count = harness
            .query_all_by_role_and_label(Role::Button, "Add group")
            .count();
        assert_eq!(count, offered, "a limit of {depth}");
        assert!(!harness.shows_label("No rules yet."));
        *harness.state_mut() = ConditionGroup::new("empty");
        harness.run();
        assert!(harness.shows_label("No rules yet."));
    }
}

// RC-CONDITION-BUILDER-1.2, RC-SEGMENTED-1.3: in the head of a group the all-or-any choice
// is as wide as its options, and the buttons that add read as something to press.
#[test]
fn the_combinator_is_no_wider_than_its_options() {
    let mut harness = builder(tree());
    harness.run();
    let accent = rusty_theme::Theme::of_ctx(&harness.ctx).accent_ink();
    let painted = super::drawing::painted_texts(&harness);
    let any: Vec<egui::Rect> = (painted.iter())
        .filter(|text| text.text == "Any")
        .map(|text| text.rect)
        .collect();
    assert_eq!(any.len(), 2, "one for each group");
    for rect in any {
        assert!(rect.right() < 200.0, "{rect:?} of 900 wide");
    }
    for label in ["Add rule", "Add group"] {
        let inks: Vec<_> = (painted.iter())
            .filter(|text| text.text == label)
            .map(|text| text.color)
            .collect();
        assert!(!inks.is_empty(), "{label} is painted");
        assert!(inks.iter().all(|ink| *ink == accent), "{label}: {inks:?}");
    }
}

// RC-CONDITION-BUILDER-3.1: Move up and Move down in a node's menu move it among its siblings.
#[test]
fn the_menu_moves_a_node_up_and_down() {
    let mut harness = builder(tree());
    harness.run();
    let before = ids(&harness.state().tree);
    let swapped = [before[1].clone(), before[0].clone()];
    let choose = |harness: &mut Harness<'_, Host>, last: bool, item: &str| {
        // The first menu is the first node's; the last node's stands `last`.
        let menus = harness.get_all_by_label("Actions");
        let menu = if last {
            menus.last()
        } else {
            menus.into_iter().next()
        };
        menu.expect("a node's menu").click();
        harness.run();
        harness.click_label(item).run();
        harness.run();
    };
    choose(&mut harness, false, "Move down");
    assert_eq!(ids(&harness.state().tree), swapped);
    choose(&mut harness, true, "Move up");
    assert_eq!(ids(&harness.state().tree), before);
    assert_eq!(harness.state().changes, 2);
}

// RC-CONDITION-BUILDER-1.9: the fields of a read-only builder are reached and read, and no field,
// button, menu or key changes the tree.
#[test]
fn a_read_only_builder_is_read_and_not_changed() {
    let fields = fields();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(900.0, 700.0))
        .build_ui_state(
            move |ui, tree: &mut ConditionGroup| {
                let _ = ConditionBuilder::new("conditions", &fields, tree)
                    .read_only(true)
                    .show(ui);
            },
            tree(),
        );
    harness.run();
    for name in ["Add rule", "Add group", "Actions"] {
        let mut buttons = harness.query_all_by_role_and_label(Role::Button, name);
        assert!(
            buttons.all(|button| button.accesskit_node().is_disabled()),
            "{name}"
        );
    }
    let first = |harness: &Harness<'_, ConditionGroup>, role, name: &str| {
        let node = harness.query_all_by_role_and_label(role, name).next();
        node.map(|node| node.rect().center())
    };
    let any = first(&harness, Role::RadioButton, "Any").expect("the choice");
    let menu = first(&harness, Role::Button, "Actions").expect("a menu");
    for at in [any, menu] {
        for pressed in [true, false] {
            harness.event(button_event(at, egui::PointerButton::Primary, pressed));
        }
        harness.run();
    }
    let menu = harness
        .query_all_by_role_and_label(Role::Button, "Actions")
        .next()
        .map(|node| node.rect())
        .expect("a menu");
    let beside = egui::pos2(menu.left() - 3.0, menu.center().y);
    harness.hover_at(beside);
    for pressed in [true, false] {
        harness.event(button_event(
            beside,
            egui::PointerButton::Secondary,
            pressed,
        ));
    }
    harness.run();
    assert_eq!(harness.query_all_by_label("Duplicate").count(), 0);
    harness.focus(Role::TextInput, "Value").run();
    assert!(harness.has_focus(Role::TextInput, "Value"));
    harness.event(egui::Event::Text("x".to_owned()));
    harness.run();
    assert_eq!(*harness.state(), tree());
}
