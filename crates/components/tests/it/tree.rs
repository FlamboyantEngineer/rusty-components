//! Behaviour of the tree, driven through its accessibility tree.

use egui::{Key, Modifiers, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    LoadReason, RevealMiss, SelectionBehavior, SelectionMode, Tree, TreeNode, TreeResponse,
    TreeState,
};

use super::{
    drawing::{assert_draws_glyph, outline, painted_text, texts},
    support::{Drive as _, focused_label, names_down, names_of, page_of, primary, window_of},
};

fn nodes() -> Vec<TreeNode> {
    vec![
        TreeNode::new("fruit", "Fruit").children(vec![
            TreeNode::new("apple", "Apple"),
            TreeNode::new("pear", "Pear"),
            TreeNode::new("plum", "Plum").disabled(true),
        ]),
        TreeNode::new("roots", "Roots").children(vec![
            TreeNode::new("beet", "Beet"),
            TreeNode::new("cafe", "Café root"),
        ]),
        TreeNode::new("remote", "Remote").has_children(true),
    ]
}

#[derive(Default)]
struct Lab {
    state: TreeState,
    filter: String,
    actions: Vec<String>,
    double_clicks: Vec<String>,
    loads: Vec<(String, LoadReason)>,
    renamed: Vec<(String, String)>,
    reveal: Option<(String, bool)>,
    revealed: Option<Result<(), RevealMiss>>,
    error: Option<String>,
    menu: Vec<(String, String)>,
    expanded_changes: usize,
}

fn harness(configure: fn(Tree<'_>) -> Tree<'_>) -> Harness<'static, Lab> {
    let nodes = nodes();
    page_of(Lab::default(), move |ui, lab| {
        let mut tree = configure(Tree::new("tree", "Produce")).filter(&lab.filter);
        if let Some((id, focus)) = lab.reveal.take() {
            tree = tree.reveal(id, focus);
        }
        if let Some(message) = &lab.error {
            tree = tree.load_error("remote", message.clone());
        }
        let response: TreeResponse = tree.show(ui, &nodes, &mut lab.state, |_, _| {});
        lab.actions.extend(response.action);
        lab.double_clicks.extend(response.double_clicked);
        lab.loads.extend(response.load);
        lab.renamed.extend(response.renamed);
        lab.menu.extend(response.menu_action);
        lab.expanded_changes += usize::from(response.expanded_changed);
        if response.reveal.is_some() {
            lab.revealed = response.reveal;
        }
    })
}

// RC-TREE-1.1, RC-TREE-2.1: a named tree of leveled rows; expand buttons and presses on branches
// open them.
#[test]
fn branches_expand_and_collapse() {
    let mut harness = harness(|tree| tree);
    harness.run();
    harness.get_by_role_and_label(Role::Tree, "Produce");
    let fruit = harness.get_by_role_and_label(Role::TreeItem, "Fruit");
    assert_eq!(fruit.accesskit_node().data().is_expanded(), Some(false));
    assert_eq!(fruit.accesskit_node().data().level(), Some(0));
    harness.click(Role::Button, "Expand Fruit").run();
    assert!(harness.state().state.expanded.contains("fruit"));
    assert_eq!(
        harness
            .get_by_role_and_label(Role::TreeItem, "Apple")
            .accesskit_node()
            .data()
            .level(),
        Some(1)
    );
    harness.click(Role::TreeItem, "Roots").run();
    harness.get_by_role_and_label(Role::TreeItem, "Beet");
    harness.click(Role::Button, "Collapse Fruit").run();
    assert!(!harness.shows(Role::TreeItem, "Apple"));
}

// RC-TREE-3.1: one tab stop; arrows, Right and Left, End and typeahead move between rows.
#[test]
fn keys_move_and_expand() {
    let mut harness = harness(|tree| tree);
    harness.run();
    harness.focus(Role::TreeItem, "Fruit").run();
    harness.press(Key::ArrowRight).run();
    assert!(harness.state().state.expanded.contains("fruit"));
    harness.press(Key::ArrowRight).run();
    assert!(harness.has_focus(Role::TreeItem, "Apple"));
    harness.press(Key::ArrowDown).run();
    assert!(harness.has_focus(Role::TreeItem, "Pear"));
    harness.press(Key::ArrowLeft).run();
    assert!(harness.has_focus(Role::TreeItem, "Fruit"));
    harness.press(Key::End).run();
    assert!(harness.has_focus(Role::TreeItem, "Remote"));
    harness.type_in(Role::TreeItem, "Remote", "r").run();
    assert!(harness.has_focus(Role::TreeItem, "Roots"));
}

// RC-TREE-3.2, RC-TREE-3.3: presses select (replace) and Enter activates.
#[test]
fn rows_select_and_activate() {
    let mut harness = harness(|tree| {
        tree.selection_mode(SelectionMode::Single)
            .selection_behavior(SelectionBehavior::Replace)
            .actions(true)
    });
    harness.run();
    harness.click(Role::TreeItem, "Roots").run();
    assert!(harness.state().state.selected.contains("roots"));
    assert_eq!(harness.is_selected(Role::TreeItem, "Roots"), Some(true));
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().actions, ["roots"]);
}

// RC-TREE-3.11: a dimmed row has a grey label and is activated as any other.
#[test]
fn a_dimmed_row_is_greyed_and_still_works() {
    let mut harness = page_of(Vec::new(), |ui, actions: &mut Vec<String>| {
        let nodes = [
            TreeNode::new("lid", "Lid").dimmed(true).link(true),
            TreeNode::new("base", "Base").link(true),
        ];
        let mut state = TreeState::default();
        let shown = Tree::new("parts", "Parts").show(ui, &nodes, &mut state, |_, _| ());
        actions.extend(shown.action);
    });
    harness.run();
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let color = |harness: &Harness<'_, Vec<String>>, text: &str| {
        super::drawing::painted_text(harness, text).color
    };
    assert_eq!(color(&harness, "Lid"), theme.disabled(theme.text()));
    assert_eq!(color(&harness, "Base"), theme.text());
    harness.click(Role::TreeItem, "Lid").run();
    assert_eq!(harness.state().as_slice(), ["lid"]);
}

// RC-TREE-5.1, RC-TREE-5.2: checkboxes select a branch and its enabled children, and a branch
// with some selected shows mixed.
#[test]
fn checkboxes_propagate() {
    let mut harness = harness(|tree| {
        tree.selection_mode(SelectionMode::Multiple)
            .checkbox_selection(true)
            .selection_propagation(true)
    });
    harness
        .state_mut()
        .state
        .expanded
        .insert("fruit".to_owned());
    harness.run();
    harness.click(Role::CheckBox, "Select Fruit").run();
    let selected = &harness.state().state.selected;
    assert!(selected.contains("apple") && selected.contains("pear") && selected.contains("fruit"));
    assert!(!selected.contains("plum"), "disabled rows stay out");
    harness.click(Role::CheckBox, "Select Pear").run();
    let selected = &harness.state().state.selected;
    assert!(!selected.contains("fruit"), "a branch follows its children");
    assert!(selected.contains("apple"));
}

// RC-TREE-6.1: a filter shows matches with their ancestors, open, ignoring accents.
#[test]
fn filter_shows_matches_and_ancestors() {
    let mut harness = harness(|tree| tree);
    harness.state_mut().filter = "cafe".to_owned();
    harness.run();
    harness.get_by_role_and_label(Role::TreeItem, "Roots");
    harness.get_by_role_and_label(Role::TreeItem, "Café root");
    assert!(!harness.shows(Role::TreeItem, "Fruit"));
    assert!(!harness.shows(Role::TreeItem, "Beet"));
    harness.state_mut().filter.clear();
    harness.run();
    assert!(
        !harness.shows(Role::TreeItem, "Beet"),
        "the reader's expansion returns once the filter clears"
    );
}

// RC-TREE-2.2, RC-TREE-2.4: expanding a branch without children asks for them once, and a
// failure's Retry asks again.
#[test]
fn branches_load_children() {
    let mut harness = harness(|tree| tree);
    harness.run();
    harness.click(Role::Button, "Expand Remote").run_steps(3);
    assert_eq!(
        harness.state().loads,
        [("remote".to_owned(), LoadReason::Initial)]
    );
    harness.state_mut().error = Some("Could not read".to_owned());
    harness.run();
    harness.click(Role::Button, "Retry").run();
    assert_eq!(
        harness.state().loads.last(),
        Some(&("remote".to_owned(), LoadReason::Retry))
    );
}

// RC-TREE-7.1: F2 opens a rename field with the name selected; Enter reports the trimmed new name.
#[test]
fn rows_rename_in_place() {
    let mut harness = harness(|tree| tree.renamable(true));
    harness.run();
    harness.focus(Role::TreeItem, "Roots").run();
    harness.press(Key::F2).run_steps(3);
    let field = harness.get_by_role_and_label(Role::TextInput, "Rename");
    field.type_text(" cellar ");
    harness.run();
    harness.press(Key::Enter).run();
    assert_eq!(
        harness.state().renamed,
        [("roots".to_owned(), "cellar".to_owned())]
    );
}

// RC-TREE-9.1, RC-TREE-9.2: revealing finds shown rows and says why others are not shown.
#[test]
fn reveal_reports_found_or_why_not() {
    let mut harness = harness(|tree| tree);
    harness.run();
    harness.state_mut().reveal = Some(("beet".to_owned(), false));
    harness.run();
    assert_eq!(harness.state().revealed, Some(Err(RevealMiss::Collapsed)));
    harness.state_mut().reveal = Some(("nothing".to_owned(), false));
    harness.run();
    assert_eq!(harness.state().revealed, Some(Err(RevealMiss::Missing)));
    harness.state_mut().reveal = Some(("roots".to_owned(), true));
    harness.run();
    assert_eq!(harness.state().revealed, Some(Ok(())));
    assert!(harness.has_focus(Role::TreeItem, "Roots"));
}

// RC-TREE-4.1, RC-TREE-4.2: loading and empty trees show their notices.
#[test]
fn loading_and_empty_notices() {
    let mut harness = Harness::new_ui(|ui| {
        let _ = Tree::new("empty", "Empty").empty_text("No folders").show(
            ui,
            &[],
            &mut TreeState::default(),
            |_, _| {},
        );
    });
    harness.run();
    harness.get_by_label("No folders");
}

// RC-TREE-3.9: a right press opens the row's menu with the caller's entries; a pick reports
// the row and the entry's key.
#[test]
fn row_menu_reports_the_entry() {
    let mut harness = harness(|tree| {
        tree.item_menu(|node| vec![("rename".to_owned(), format!("Rename {}", node.text()))])
    });
    harness.run();
    harness
        .get_by_role_and_label(Role::TreeItem, "Roots")
        .click_secondary();
    harness.run();
    assert!(harness.shows(Role::Menu, "Row actions"));
    harness.click(Role::MenuItem, "Rename Roots").run();
    assert_eq!(
        harness.state().menu,
        [("roots".to_owned(), "rename".to_owned())]
    );
}

// RC-TREE-3.9: a row's menu entries are asked for only while its menu opens or is open, not on
// every frame of every row.
#[test]
fn row_menus_are_built_only_when_opened() {
    use std::{cell::Cell, rc::Rc};
    let asked = Rc::new(Cell::new(0));
    let counter = Rc::clone(&asked);
    let nodes = nodes();
    let mut harness = page_of(TreeState::default(), move |ui, state| {
        let counter = Rc::clone(&counter);
        Tree::new("tree", "Produce")
            .item_menu(move |node| {
                counter.set(counter.get() + 1);
                vec![("rename".to_owned(), format!("Rename {}", node.text()))]
            })
            .show(ui, &nodes, state, |_, _| {});
    });
    harness.run();
    harness.run();
    assert_eq!(asked.get(), 0);
    harness
        .get_by_role_and_label(Role::TreeItem, "Roots")
        .click_secondary();
    harness.run();
    assert!(asked.get() > 0);
}

// RC-TREE-1.2: a long secondary string cannot push the primary label out of a narrow row.
#[test]
fn labels_have_priority_over_metadata_and_keep_trailing_space() {
    const META: &str = "the-complete-beginners-guide-to-irrigating-the-garden.md";
    let mut harness = page_of(TreeState::default(), |ui, state| {
        ui.set_width(220.0);
        let rows = [TreeNode::new("guide", "Getting started")
            .meta(META)
            .new_mark(true)];
        let _ = Tree::new("files", "Files").show(ui, &rows, state, |ui, _| {
            ui.label("More");
        });
    });
    harness.run();
    harness.get_by_role_and_label(Role::TreeItem, "Getting started");
    let find = |name: &str| {
        texts(&harness.output().shapes)
            .find(|text| text.galley.job.text == name)
            .map_or_else(
                || panic!("missing text {name}"),
                |text| {
                    (
                        text.pos.x,
                        text.pos.x + text.galley.size().x,
                        text.galley.elided,
                    )
                },
            )
    };
    let label = find("Getting started");
    let meta = find(META);
    let trailing = find("More");
    assert!(!label.2);
    assert!(meta.2);
    assert!(label.1 < meta.0);
    assert!(meta.1 < trailing.0);
}

// RC-TREE-3.9: targeting an unselected, non-link row leaves the existing selection intact.
#[test]
fn pointer_and_keyboard_menus_preserve_selection_and_return_row_focus() {
    use rusty_components::{Glyph, MenuEntry};
    let mut harness = harness(|tree| {
        tree.selection_mode(SelectionMode::Multiple)
            .selection_behavior(SelectionBehavior::Replace)
            .actions(true)
            .item_menu_entries(|node| {
                vec![
                    MenuEntry::item("blocked", "Unavailable")
                        .enabled(false)
                        .into(),
                    MenuEntry::item("info", format!("Details for {}", node.text()))
                        .glyph(Glyph::Document)
                        .into(),
                    MenuEntry::Separator,
                    MenuEntry::item("other", "Other").into(),
                ]
            })
    });
    harness.run();
    harness.click(Role::TreeItem, "Fruit").run();
    harness
        .get_by_role_and_label(Role::TreeItem, "Roots")
        .click_secondary();
    harness.run();
    assert!(harness.is_disabled(Role::MenuItem, "Unavailable"));
    assert!(harness.has_focus(Role::MenuItem, "Details for Roots"));
    harness.press(Key::Enter).run();
    assert_eq!(
        harness.state().menu,
        [("roots".to_owned(), "info".to_owned())]
    );
    assert!(harness.has_focus(Role::TreeItem, "Roots"));
    assert_eq!(
        harness.state().state.selected,
        std::collections::BTreeSet::from(["fruit".to_owned()])
    );
    assert_eq!(harness.state().actions, Vec::<String>::new());
    for (modifiers, key) in [
        (egui::Modifiers::SHIFT, Key::F10),
        (egui::Modifiers::NONE, Key::Menu),
    ] {
        harness.press_with(modifiers, key).run();
        assert!(harness.has_focus(Role::MenuItem, "Details for Roots"));
        harness.press(Key::Escape).run();
        assert!(!harness.shows(Role::MenuItem, "Details for Roots"));
        assert!(harness.has_focus(Role::TreeItem, "Roots"));
    }
    assert_eq!(harness.state().menu.len(), 1);
}

// RC-TREE-3.9: the simple pair-based menu supports keyboard action on ordinary rows.
#[test]
fn keyboard_menu_chooses_a_command_without_expanding_a_branch() {
    let mut harness = harness(|tree| {
        tree.item_menu(|node| vec![("inspect".into(), format!("Inspect {}", node.text()))])
    });
    harness.run();
    harness.focus(Role::TreeItem, "Fruit").run();
    harness.press_with(egui::Modifiers::SHIFT, Key::F10).run();
    harness.click(Role::MenuItem, "Inspect Fruit").run();
    assert_eq!(
        harness.state().menu,
        [("fruit".to_owned(), "inspect".to_owned())]
    );
    assert!(!harness.state().state.expanded.contains("fruit"));
    assert!(harness.has_focus(Role::TreeItem, "Fruit"));
}

// RC-TREE-3.9: disabled and empty rows and nested buttons have no row menu.
#[test]
fn menus_skip_empty_disabled_and_nested_controls() {
    let mut harness = harness(|tree| {
        tree.item_menu(|node| {
            if node.id == "roots" {
                vec![]
            } else {
                vec![("inspect".into(), "Inspect".into())]
            }
        })
    });
    harness.run();
    harness.click(Role::Button, "Expand Fruit").run();
    for (role, name) in [
        (Role::TreeItem, "Roots"),
        (Role::TreeItem, "Plum"),
        (Role::Button, "Collapse Fruit"),
    ] {
        harness.get_by_role_and_label(role, name).click_secondary();
        harness.run();
        assert!(!harness.shows(Role::MenuItem, "Inspect"), "{name}");
    }
}

// RC-TREE-3.1: a space inside a typeahead search belongs to the search and selects nothing.
#[test]
fn a_space_in_a_search_does_not_select() {
    let mut harness = harness(|tree| tree.selection_mode(SelectionMode::Multiple));
    harness.state_mut().state.expanded.insert("roots".into());
    harness.run();
    harness.focus(Role::TreeItem, "Fruit").run();
    for c in "cafe r".chars() {
        if c == ' ' {
            harness.key_down(Key::Space);
        }
        harness.event(egui::Event::Text(c.to_string()));
        harness.run_steps(2);
    }
    assert!(harness.has_focus(Role::TreeItem, "Café root"));
    assert!(harness.state().state.selected.is_empty());
}

/// A tree whose nodes and settings the test changes while it shows.
#[derive(Default)]
struct Grove {
    nodes: Vec<TreeNode>,
    state: TreeState,
    filter: String,
    pending: Vec<String>,
    loads: Vec<(String, LoadReason)>,
    renamed: Vec<(String, String)>,
    actions: Vec<String>,
    changes: usize,
}

fn leaf(id: &str) -> TreeNode {
    TreeNode::new(id, format!("Node {id}"))
}

fn grove(nodes: Vec<TreeNode>, configure: fn(Tree<'_>) -> Tree<'_>) -> Harness<'static, Grove> {
    let mut harness = page_of(
        Grove {
            nodes,
            ..Grove::default()
        },
        move |ui, grove| {
            let response = configure(Tree::new("grove", "Grove"))
                .filter(&grove.filter)
                .pending(grove.pending.clone())
                .show(ui, &grove.nodes, &mut grove.state, |_, _| {});
            grove.loads.extend(response.load);
            grove.renamed.extend(response.renamed);
            grove.actions.extend(response.action);
            grove.changes += usize::from(response.selection_changed);
        },
    );
    harness.run();
    harness
}

fn press_row(harness: &mut Harness<'_, Grove>, id: &str, modifiers: Modifiers) {
    harness
        .get_by_role_and_label(Role::TreeItem, &format!("Node {id}"))
        .click_modifiers(modifiers);
    harness.run();
}

/// The shown rows, top to bottom.
fn shown(harness: &Harness<'_, Grove>) -> Vec<String> {
    let names = names_down(harness, Role::TreeItem).into_iter();
    names
        .map(|name| name.trim_start_matches("Node ").to_owned())
        .collect()
}

fn selected<'h>(harness: &'h Harness<'_, Grove>) -> Vec<&'h str> {
    let state = &harness.state().state;
    state.selected.iter().map(String::as_str).collect()
}

fn focus(harness: &mut Harness<'_, Grove>, id: &str) {
    harness.focus(Role::TreeItem, &format!("Node {id}")).run();
}

fn tick(harness: &mut Harness<'_, Grove>, id: &str) {
    harness
        .click(Role::CheckBox, &format!("Select Node {id}"))
        .run();
}

fn checks(tree: Tree<'_>) -> Tree<'_> {
    tree.selection_mode(SelectionMode::Multiple)
        .checkbox_selection(true)
        .selection_propagation(true)
}

fn replacing(tree: Tree<'_>) -> Tree<'_> {
    tree.selection_mode(SelectionMode::Multiple)
        .selection_behavior(SelectionBehavior::Replace)
}

// RC-TREE-6.1: a filter also opens the way to matches that arrive later, and a branch the reader
// closed under the filter stays closed.
#[test]
fn a_filter_opens_the_way_to_later_matches() {
    let mut harness = grove(
        vec![
            leaf("a").children(vec![leaf("zed-1")]),
            leaf("c").children(vec![leaf("d")]),
        ],
        |tree| tree,
    );
    harness.state_mut().filter = "zed".to_owned();
    harness.run();
    assert_eq!(shown(&harness), ["a", "zed-1"]);
    harness.click(Role::Button, "Collapse Node a").run();
    assert_eq!(shown(&harness), ["a"]);
    harness.state_mut().nodes[0].children.push(leaf("zed-2"));
    harness.state_mut().nodes[1].children.push(leaf("zed-3"));
    harness.run();
    assert_eq!(shown(&harness), ["a", "c", "zed-3"]);
}

// RC-TREE-3.2, RC-TREE-6.1: the reader cannot open a disabled branch, but the owner and the
// filter can.
#[test]
fn a_disabled_branch_shows_the_children_it_is_opened_for() {
    let nodes = || {
        vec![
            leaf("a")
                .disabled(true)
                .children(vec![leaf("zed"), leaf("e")]),
            leaf("b"),
        ]
    };
    let mut harness = grove(nodes(), |tree| tree);
    harness.state_mut().filter = "zed".to_owned();
    harness.run();
    assert_eq!(shown(&harness), ["a", "zed"]);
    harness.state_mut().filter.clear();
    harness.run();
    assert_eq!(shown(&harness), ["a", "b"]);
    harness.state_mut().state.expanded.insert("a".to_owned());
    harness.run();
    assert_eq!(shown(&harness), ["a", "zed", "e", "b"]);
    harness.click(Role::Button, "Collapse Node a").run();
    assert_eq!(shown(&harness), ["a", "zed", "e", "b"]);
}

// RC-TREE-5.2: children that load under a selected branch arrive selected.
#[test]
fn children_that_load_under_a_selected_branch_arrive_selected() {
    let mut harness = grove(vec![leaf("a").has_children(true), leaf("b")], checks);
    tick(&mut harness, "a");
    assert_eq!(selected(&harness), ["a"]);
    let changes = harness.state().changes;
    harness.state_mut().nodes[0].children = vec![leaf("a1"), leaf("a2"), leaf("a3").disabled(true)];
    harness.state_mut().state.expanded.insert("a".to_owned());
    harness.run();
    assert_eq!(selected(&harness), ["a", "a1", "a2"]);
    assert_eq!(harness.state().changes, changes + 1, "reported once");
    tick(&mut harness, "a1");
    assert_eq!(selected(&harness), ["a2"], "a1 is left out, a2 stays");
}

// RC-TREE-6.2, RC-TREE-5.2: selecting all under a filter selects what it shows, and a branch with
// hidden children that stay unselected shows mixed; without a filter it reaches closed branches.
#[test]
fn selecting_all_never_claims_hidden_rows() {
    let nodes = || {
        vec![
            leaf("a").children(vec![leaf("a1"), leaf("a2"), leaf("a3")]),
            leaf("b"),
        ]
    };
    let mut harness = grove(nodes(), checks);
    harness.state_mut().filter = "a1".to_owned();
    harness.run();
    focus(&mut harness, "a1");
    harness.press_with(Modifiers::COMMAND, Key::A).run();
    assert_eq!(selected(&harness), ["a1"]);

    let mut harness = grove(nodes(), checks);
    focus(&mut harness, "a");
    harness.press_with(Modifiers::COMMAND, Key::A).run();
    assert_eq!(selected(&harness), ["a", "a1", "a2", "a3", "b"]);
}

// RC-TREE-2.2, RC-TREE-2.4: the loading row shows while the branch loads; a branch that loaded
// nothing shows none and is not asked for again.
#[test]
fn an_empty_branch_stops_loading() {
    let mut harness = grove(vec![leaf("a").has_children(true), leaf("b")], |tree| tree);
    harness.state_mut().state.expanded.insert("a".to_owned());
    harness.step();
    harness.state_mut().pending = vec!["a".to_owned()];
    harness.run_steps(3);
    assert!(harness.query_all_by_label("Loading").count() > 0);
    harness.state_mut().pending.clear();
    harness.run_steps(3);
    assert_eq!(harness.query_all_by_label("Loading").count(), 0);
    assert_eq!(
        harness.state().loads,
        [("a".to_owned(), LoadReason::Initial)]
    );
}

// RC-TREE-3.1: when the focused row goes, focus moves to the nearest row left, or to the closest
// shown ancestor when its branch closed; without focus only the tab stop moves.
#[test]
fn focus_moves_to_the_nearest_row_when_the_focused_one_goes() {
    let mut harness = grove(
        vec![
            leaf("a"),
            leaf("b"),
            leaf("c").children(vec![leaf("c1"), leaf("c2")]),
            leaf("d"),
        ],
        |tree| tree,
    );
    harness.state_mut().state.expanded.insert("c".to_owned());
    harness.run();
    focus(&mut harness, "c2");
    harness.click(Role::Button, "Collapse Node c").run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Node c"));
    harness.state_mut().nodes.remove(2);
    harness.run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Node d"));
    harness.state_mut().nodes.pop();
    harness.run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Node b"));
    harness.press(Key::ArrowUp).run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Node a"));
    harness.ctx.memory_mut(|memory| {
        memory.surrender_focus(memory.focused().expect("the row has focus"));
    });
    harness.run();
    harness.state_mut().nodes = vec![leaf("x"), leaf("b")];
    harness.run();
    assert_eq!(focused_label(&harness), None);
    harness.press(Key::Tab).run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Node b"));
}

// RC-TREE-3.1, RC-TREE-3.2: in a replacing tree the arrows select the row they reach and Shift
// extends the selection from its anchor, by key or press; disabled rows are passed over.
#[test]
fn a_replacing_tree_selects_ranges() {
    let rows = || {
        vec![
            leaf("a"),
            leaf("b"),
            leaf("c").disabled(true),
            leaf("d"),
            leaf("e"),
        ]
    };
    let mut harness = grove(rows(), replacing);
    press_row(&mut harness, "a", Modifiers::NONE);
    harness.press(Key::ArrowDown).run();
    assert_eq!(selected(&harness), ["b"]);
    harness.press_with(Modifiers::SHIFT, Key::ArrowDown).run();
    assert_eq!(selected(&harness), ["b", "d"], "past the disabled row");
    harness.press_with(Modifiers::SHIFT, Key::ArrowUp).run();
    assert_eq!(selected(&harness), ["b"]);
    press_row(&mut harness, "e", Modifiers::SHIFT);
    assert_eq!(selected(&harness), ["b", "d", "e"]);
    press_row(&mut harness, "a", Modifiers::SHIFT);
    assert_eq!(selected(&harness), ["a", "b"], "from the same anchor");
}

// RC-TREE-3.3: with actions and toggled selection a press acts, and Space or the checkbox selects.
#[test]
fn a_press_acts_without_selecting() {
    let mut harness = grove(vec![leaf("a"), leaf("b")], |tree| {
        tree.selection_mode(SelectionMode::Multiple)
            .checkbox_selection(true)
            .actions(true)
    });
    harness.click(Role::TreeItem, "Node b").run();
    assert_eq!(harness.state().actions, ["b"]);
    assert_eq!(selected(&harness), Vec::<&str>::new());
    harness.press(Key::Space).run();
    assert_eq!(selected(&harness), ["b"]);
    tick(&mut harness, "a");
    assert_eq!(selected(&harness), ["a", "b"]);
    assert_eq!(harness.state().actions, ["b"]);
}

// RC-TREE-7.1: a rename ends with its row: a row that comes back shows its name, and typing finds
// rows meanwhile.
#[test]
fn a_rename_ends_when_its_row_goes() {
    let mut harness = grove(vec![leaf("a"), leaf("b"), leaf("c")], |tree| {
        tree.renamable(true)
    });
    focus(&mut harness, "b");
    harness.press(Key::F2).run_steps(3);
    harness.type_in(Role::TextInput, "Rename", "zz").run();
    let gone = harness.state_mut().nodes.remove(1);
    harness.run_steps(3);
    assert_eq!(focused_label(&harness).as_deref(), Some("Node c"));
    harness.state_mut().nodes.insert(1, gone);
    harness.run_steps(3);
    assert!(!harness.shows(Role::TextInput, "Rename"));
    assert_eq!(harness.state().renamed, []);
}

fn expansion_entry_disabled(harness: &Harness<'_, Lab>, label: &str) -> bool {
    harness.is_disabled(Role::MenuItem, label)
}

fn open_row_menu(harness: &mut Harness<'_, Lab>, row: &str) {
    harness
        .get_by_role_and_label(Role::TreeItem, row)
        .click_secondary();
    harness.run();
}

fn expanded(harness: &Harness<'_, Lab>) -> Vec<String> {
    harness.state().state.expanded.iter().cloned().collect()
}

// RC-TREE-3.10: by default every row's menu offers Expand all and Collapse all; Expand all opens
// the loaded branches only, and each entry is disabled while it would change nothing.
#[test]
fn row_menus_expand_and_collapse_every_branch_by_default() {
    let mut harness = harness(|tree| tree);
    harness.run();
    open_row_menu(&mut harness, "Remote");
    assert!(!expansion_entry_disabled(&harness, "Expand all"));
    assert!(expansion_entry_disabled(&harness, "Collapse all"));
    harness.click(Role::MenuItem, "Expand all").run();
    assert_eq!(expanded(&harness), ["fruit", "roots"]);
    assert_eq!(harness.state().expanded_changes, 1);
    harness.get_by_role_and_label(Role::TreeItem, "Beet");
    assert_eq!(harness.state().menu, []);
    open_row_menu(&mut harness, "Roots");
    assert!(expansion_entry_disabled(&harness, "Expand all"));
    harness.click(Role::MenuItem, "Collapse all").run();
    assert_eq!(expanded(&harness), Vec::<String>::new());
    assert_eq!(harness.state().expanded_changes, 2);
    assert!(!harness.shows(Role::TreeItem, "Beet"));
}

// RC-TREE-3.10: the tree's entries follow the owner's after a separator and never reach
// `menu_action`; the owner's still do.
#[test]
fn expansion_entries_follow_the_owner_entries() {
    let mut harness = harness(|tree| {
        tree.item_menu(|node| vec![("open".to_owned(), format!("Open {}", node.text()))])
    });
    harness.run();
    open_row_menu(&mut harness, "Fruit");
    let labels: Vec<String> = names_of(&harness, Role::MenuItem);
    assert_eq!(labels, ["Open Fruit", "Expand all", "Collapse all"]);
    harness.click(Role::MenuItem, "Expand all").run();
    assert_eq!(harness.state().menu, []);
    open_row_menu(&mut harness, "Fruit");
    harness.click(Role::MenuItem, "Open Fruit").run();
    assert_eq!(
        harness.state().menu,
        [("fruit".to_owned(), "open".to_owned())]
    );
}

// RC-TREE-3.10: `expansion_menu(false)` leaves a tree without the owner's menu with none.
#[test]
fn expansion_menu_can_be_turned_off() {
    let mut harness = harness(|tree| tree.expansion_menu(false));
    harness.run();
    open_row_menu(&mut harness, "Fruit");
    assert!(!harness.shows(Role::MenuItem, "Expand all"));
}

// RC-TREE-3.10: while a filter shows its matches, Collapse all closes the ways it opened.
#[test]
fn collapse_all_closes_the_branches_a_filter_opened() {
    let mut harness = harness(|tree| tree);
    harness.state_mut().filter = "beet".to_owned();
    harness.run();
    open_row_menu(&mut harness, "Beet");
    harness.click(Role::MenuItem, "Collapse all").run();
    assert!(!harness.shows(Role::TreeItem, "Beet"));
}

fn sized_small(tree: Tree<'_>) -> Tree<'_> {
    tree
}

fn sized_medium(tree: Tree<'_>) -> Tree<'_> {
    tree.size(rusty_components::Size::Md)
}

fn sized_large(tree: Tree<'_>) -> Tree<'_> {
    tree.size(rusty_components::Size::Lg)
}

fn picking(tree: Tree<'_>) -> Tree<'_> {
    tree.picker(true)
}

/// The color the row label `text` is painted in.
fn label_color(harness: &Harness<'_, Lab>, text: &str) -> Option<egui::Color32> {
    texts(&harness.output().shapes)
        .filter(|shape| shape.galley.text() == text)
        .find_map(|shape| {
            shape
                .galley
                .job
                .sections
                .first()
                .map(|section| match section.format.color {
                    egui::Color32::PLACEHOLDER => shape.fallback_color,
                    color => color,
                })
        })
}

// RC-TREE-4.3: rows are 23 px high at `Sm`, the default, 29 at `Md` and 35 at `Lg`; a picker
// fades a disabled row as a whole instead of greying its text.
/// Sizes one tree case.
type TreeCase = fn(Tree<'_>) -> Tree<'_>;

#[test]
fn tree_sizes_and_picker_rows() {
    let sizes: [(TreeCase, f32); 3] = [
        (sized_small, 23.0),
        (sized_medium, 29.0),
        (sized_large, 35.0),
    ];
    for (configure, height) in sizes {
        let mut harness = harness(configure);
        harness.run();
        let row = harness.rect_of(Role::TreeItem, "Fruit");
        assert!((row.height() - height).abs() < 0.5, "{row:?} for {height}");
    }
    let theme = |harness: &Harness<'_, Lab>| rusty_components::Theme::of_ctx(&harness.ctx);
    let mut plain = harness(sized_small);
    plain.state_mut().state.expanded.insert("fruit".to_owned());
    plain.run();
    let grey = theme(&plain).disabled(theme(&plain).text());
    assert_eq!(label_color(&plain, "Plum"), Some(grey));
    let mut picker = harness(picking);
    picker.state_mut().state.expanded.insert("fruit".to_owned());
    picker.run();
    let tokens = theme(&picker).tokens;
    let faded = rusty_components::Theme::mix(
        egui::Color32::TRANSPARENT,
        theme(&picker).text(),
        tokens.disabled_opacity,
    );
    assert_eq!(label_color(&picker, "Plum"), Some(faded));
    assert_ne!(faded, grey);
}

fn many(count: usize) -> Vec<TreeNode> {
    (1..=count)
        .map(|index| TreeNode::new(format!("item-{index}"), format!("Item {index}")))
        .collect()
}

/// How many rows a tree of `count` items draws, and the tree's height.
fn drawn_rows(count: usize, configure: fn(Tree<'_>) -> Tree<'_>) -> (usize, f32) {
    let nodes = many(count);
    let mut harness = window_of(
        egui::vec2(400.0, 700.0),
        (TreeState::default(), 0.0),
        move |ui, (state, height): &mut (TreeState, f32)| {
            let shown = ui.scope(|ui| {
                configure(Tree::new("long", "Items")).show(ui, &nodes, state, |_, _| {})
            });
            *height = shown.response.rect.height();
        },
    );
    harness.run();
    let rows = harness
        .query_all_by(|node| node.role() == Role::TreeItem)
        .count();
    (rows, harness.state().1)
}

fn virtual_and_bounded(tree: Tree<'_>) -> Tree<'_> {
    tree.virtualized(Some(true)).max_height(200.0)
}

// RC-TREE-4.5: past 100 items, or when asked, the tree draws only the rows in view; `max_height`
// bounds it, and it scrolls.
#[test]
fn long_trees_draw_only_the_rows_in_view() {
    assert_eq!(drawn_rows(60, sized_small).0, 60);
    let (rows, _) = drawn_rows(150, sized_small);
    assert!(rows < 40, "{rows} of 150 rows drawn in a 700 px window");
    let (rows, height) = drawn_rows(60, virtual_and_bounded);
    assert!(rows < 15, "{rows} of 60 rows drawn in 200 px");
    assert!(height <= 200.5, "the tree is {height} px high");
}

/// The muted points drawn inside the expand button named `name`, and the glyph's side.
fn expand_mark(harness: &Harness<'_, Lab>, name: &str) -> (Vec<egui::Pos2>, f32) {
    let rect = harness.rect_of(Role::Button, name);
    let inside: Vec<egui::epaint::ClippedShape> = harness
        .output()
        .shapes
        .iter()
        .filter(|clipped| rect.contains_rect(clipped.shape.visual_bounding_rect()))
        .cloned()
        .collect();
    let muted = rusty_components::Theme::of_ctx(&harness.ctx).muted();
    (crate::drawing::outline(&inside, muted), rect.width() - 6.0)
}

// RC-TREE-1.3: the expand button draws a muted chevron to the end, down when expanded, or plus and
// minus with `ExpandGlyph::PlusMinus`.
#[test]
fn expand_buttons_draw_their_glyph() {
    use rusty_components::{ExpandGlyph, Glyph};
    let cases: [(TreeCase, Glyph, Glyph); 2] = [
        (|tree| tree, Glyph::ChevronRight, Glyph::ChevronDown),
        (
            |tree| tree.expand_glyph(ExpandGlyph::PlusMinus),
            Glyph::Plus,
            Glyph::Minus,
        ),
    ];
    for (configure, closed, open) in cases {
        let mut harness = harness(configure);
        harness.run();
        let muted = rusty_components::Theme::of_ctx(&harness.ctx).muted();
        let (drawn, side) = expand_mark(&harness, "Expand Fruit");
        crate::drawing::assert_draws_glyph(&drawn, closed, side, muted, "collapsed");
        harness.click(Role::Button, "Expand Fruit").run();
        harness.remove_cursor();
        harness.run();
        let (drawn, side) = expand_mark(&harness, "Collapse Fruit");
        crate::drawing::assert_draws_glyph(&drawn, open, side, muted, "expanded");
    }
}

fn long_tree(count: usize, replace: bool) -> Harness<'static, TreeState> {
    let nodes: Vec<TreeNode> = (0..count)
        .map(|n| TreeNode::new(format!("n{n}"), format!("Row {n}")))
        .collect();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(300.0, 200.0))
        .with_max_steps(60)
        .build_ui_state(
            move |ui, state| {
                let mut tree = Tree::new("tree", "Rows").selection_mode(SelectionMode::Multiple);
                if replace {
                    tree = tree.selection_behavior(SelectionBehavior::Replace);
                }
                let _ = tree.show(ui, &nodes, state, |_, _| {});
            },
            TreeState::default(),
        );
    harness.run();
    harness.focus(Role::TreeItem, "Row 0").run();
    harness
}

fn tree_focus(harness: &Harness<'_, TreeState>) -> Option<(String, egui::Rect)> {
    let node = harness.query_by(|node| node.is_focused() && node.role() == Role::TreeItem)?;
    Some((node.accesskit_node().label()?, node.rect()))
}

// RC-TREE-4.5: a tree in a container of bounded height keeps to it and scrolls, drawn whole or by
// the rows in view.
#[test]
fn a_tree_keeps_to_the_height_of_its_container() {
    for count in [50, 150] {
        let mut harness = long_tree(count, false);
        harness.press(Key::End).run();
        let (label, rect) = tree_focus(&harness).expect("a focused row");
        assert_eq!(label, format!("Row {}", count - 1));
        assert!(rect.bottom() <= 200.5, "{label} is at {rect:?}");
    }
}

// RC-TREE-3.1: Page Down and Page Up move focus by the rows in view, to the ends at most.
#[test]
fn page_keys_move_by_a_view_of_tree_rows() {
    let mut harness = long_tree(50, false);
    let mut stops = Vec::new();
    for key in [Key::PageDown, Key::PageDown, Key::PageUp, Key::PageUp] {
        harness.press(key).run();
        let (label, _) = tree_focus(&harness).expect("a focused row");
        stops.push(label);
    }
    let by: usize = stops
        .first()
        .and_then(|label| label.trim_start_matches("Row ").parse().ok())
        .expect("a row's number");
    assert!((5..=9).contains(&by), "a page of {by} rows");
    assert_eq!(
        stops,
        [by, 2 * by, by, 0].map(|row| format!("Row {row}")),
        "two pages down and up again"
    );
}

// RC-TREE-3.2: with replaced selection, Ctrl with a movement key moves focus alone.
#[test]
fn control_moves_the_focus_of_a_replacing_tree_alone() {
    let mut harness = long_tree(5, true);
    harness.press(Key::ArrowDown).run();
    assert!(harness.state().selected.contains("n1"));
    for (key, row) in [
        (Key::ArrowDown, "Row 2"),
        (Key::ArrowUp, "Row 1"),
        (Key::End, "Row 4"),
        (Key::Home, "Row 0"),
    ] {
        harness.press_with(Modifiers::COMMAND, key).run();
        assert_eq!(
            tree_focus(&harness).map(|(label, _)| label).as_deref(),
            Some(row)
        );
        assert_eq!(harness.state().selected.iter().collect::<Vec<_>>(), ["n1"]);
    }
}

// RC-TREE-3.4: a link row reports its action on a press or Enter.
#[test]
fn rc_tree_3_4_link_rows_act() {
    let mut harness = grove(vec![leaf("a").link(true), leaf("b")], |tree| tree);
    harness.click(Role::TreeItem, "Node a").run();
    assert_eq!(harness.state().actions, ["a"], "a press");
    focus(&mut harness, "a");
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().actions, ["a", "a"], "and Enter");
}

// RC-TREE-3.5: `current` marks its row current: as the page on a link row, else true.
#[test]
fn rc_tree_3_5_the_current_row() {
    use egui::accesskit::AriaCurrent;
    let current = |id: &'static str| {
        let mut harness = page_of(
            Grove {
                nodes: vec![leaf("a").link(true), leaf("b")],
                ..Grove::default()
            },
            move |ui, grove| {
                let _ = Tree::new("grove", "Grove").current(Some(id)).show(
                    ui,
                    &grove.nodes,
                    &mut grove.state,
                    |_, _| {},
                );
            },
        );
        harness.run();
        ["a", "b"].map(|row| {
            harness
                .get_by_role_and_label(Role::TreeItem, &format!("Node {row}"))
                .accesskit_node()
                .data()
                .aria_current()
        })
    };
    assert_eq!(current("a"), [Some(AriaCurrent::Page), None]);
    assert_eq!(current("b"), [None, Some(AriaCurrent::True)]);
}

// RC-TREE-8.1: top-level nodes with a section group under muted extra-small strong headings that
// take no focus, in the order of each section's first item, after the nodes without one; levels
// stay and keys run across sections.
#[test]
fn rc_tree_8_1_sections() {
    let mut harness = grove(
        vec![
            leaf("x").section("later", "Later"),
            leaf("a"),
            leaf("y").section("soon", "Soon"),
            leaf("z").section("later", "Later"),
        ],
        |tree| tree,
    );
    assert_eq!(names_down(&harness, Role::RowHeader), ["Later", "Soon"]);
    assert_eq!(shown(&harness), ["a", "x", "z", "y"]);
    let x = harness.get_by_role_and_label(Role::TreeItem, "Node x");
    assert!(
        harness.rect_of(Role::RowHeader, "Later").min.y < x.rect().min.y,
        "the heading above its rows"
    );
    for row in ["a", "x", "y"] {
        assert_eq!(
            harness
                .get_by_role_and_label(Role::TreeItem, &format!("Node {row}"))
                .accesskit_node()
                .data()
                .level(),
            Some(0),
            "levels unchanged"
        );
    }
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let heading = crate::drawing::painted_text(&harness, "Later");
    assert_eq!(heading.color, theme.muted());
    assert_eq!(
        heading.format.font_id,
        theme.font(theme.tokens.font_size_xs, rusty_theme::Weight::Strong),
        "extra small and strong"
    );
    focus(&mut harness, "z");
    harness.press(Key::ArrowDown).run();
    assert_eq!(
        focused_label(&harness).as_deref(),
        Some("Node y"),
        "keys run across sections"
    );
    harness.press(Key::ArrowUp).run();
    harness.press(Key::ArrowUp).run();
    assert_eq!(
        focused_label(&harness).as_deref(),
        Some("Node x"),
        "headings take no focus"
    );
}

// RC-TREE-3.2: with toggled selection too, Shift selects a range beside the other selected rows,
// a deselected row leaves its start, and Escape clears the selection and leaves the row its focus.
#[test]
fn a_toggling_tree_selects_ranges_and_escape_clears() {
    let rows = || ["a", "b", "c", "d", "e"].map(leaf).to_vec();
    let mut harness = grove(rows(), |tree| tree.selection_mode(SelectionMode::Multiple));
    press_row(&mut harness, "a", Modifiers::NONE);
    press_row(&mut harness, "c", Modifiers::NONE);
    press_row(&mut harness, "e", Modifiers::SHIFT);
    assert_eq!(selected(&harness), ["a", "c", "d", "e"]);
    harness.press_with(Modifiers::SHIFT, Key::ArrowUp).run();
    assert_eq!(selected(&harness), ["a", "c", "d"]);
    press_row(&mut harness, "a", Modifiers::NONE);
    press_row(&mut harness, "b", Modifiers::SHIFT);
    assert_eq!(selected(&harness), ["b", "c"], "from the same start");
    let changes = harness.state().changes;
    press_row(&mut harness, "b", Modifiers::SHIFT);
    assert_eq!(harness.state().changes, changes, "nothing changed");
    harness.press(Key::Escape).run();
    assert_eq!(selected(&harness), Vec::<String>::new());
    assert_eq!(focused_label(&harness).as_deref(), Some("Node b"));
}

// RC-TREE-3.2, RC-TREE-5.2: a range that shrinks in a propagating tree takes the descendants of
// the rows it leaves with it.
#[test]
fn a_shrinking_range_leaves_no_descendants_selected() {
    let nodes = vec![
        leaf("a"),
        leaf("b").children(vec![leaf("b1"), leaf("b2")]),
        leaf("c"),
    ];
    let mut harness = grove(nodes, checks);
    tick(&mut harness, "a");
    focus(&mut harness, "a");
    for expected in [&["a", "b", "b1", "b2"][..], &["a", "b", "b1", "b2", "c"]] {
        harness.press_with(Modifiers::SHIFT, Key::ArrowDown).run();
        assert_eq!(selected(&harness), expected);
    }
    for expected in [&["a", "b", "b1", "b2"][..], &["a"]] {
        harness.press_with(Modifiers::SHIFT, Key::ArrowUp).run();
        assert_eq!(selected(&harness), expected);
    }
}

/// Where the painted text `text` starts.
fn text_left<S>(harness: &Harness<'_, S>, text: &str) -> Option<f32> {
    texts(&harness.output().shapes)
        .find(|shape| shape.galley.text() == text)
        .map(|shape| shape.pos.x)
}

// RC-TREE-1.2, 4.2: a row's icon is 16 px, 4 px before its label, and the notice of an empty tree
// is a muted description, not a title.
#[test]
fn row_icons_and_the_empty_notice_look_like_the_reference() {
    let mut harness = page_of(Lab::default(), |ui, _| {
        let nodes = [
            TreeNode::new("plain", "Plain"),
            TreeNode::new("leaf", "Leaf").icon(rusty_components::Glyph::Star),
        ];
        let mut state = TreeState::default();
        let _ = Tree::new("icons", "Icons").show(ui, &nodes, &mut state, |_, _| {});
        let _ = Tree::new("empty", "Empty").empty_text("No folders").show(
            ui,
            &[],
            &mut state,
            |_, _| {},
        );
    });
    harness.run();
    let muted = rusty_theme::Theme::of_ctx(&harness.ctx).muted();
    let left = |text| text_left(&harness, text);
    assert_eq!(
        left("Leaf")
            .zip(left("Plain"))
            .map(|(leaf, plain)| leaf - plain),
        Some(20.0)
    );
    assert_eq!(label_color(&harness, "No folders"), Some(muted));
}

// RC-TREE-3.1, RC-TREE-3.9, RC-TREE-3.10: a menu entry that hides its row, or whose owner removes it, hands
// the focus to the row that takes its place.
#[test]
fn a_menu_entry_that_takes_its_row_away_keeps_the_keyboard() {
    for keyed in [true, false] {
        let mut harness = harness(|tree| tree);
        harness
            .state_mut()
            .state
            .expanded
            .insert("fruit".to_owned());
        harness.run();
        harness.focus(Role::TreeItem, "Pear").run();
        if keyed {
            harness.press_with(Modifiers::SHIFT, Key::F10).run();
        } else {
            open_row_menu(&mut harness, "Pear");
        }
        harness.click(Role::MenuItem, "Collapse all").run();
        assert_eq!(focused_label(&harness).as_deref(), Some("Fruit"));
        harness.press(Key::ArrowDown).run();
        assert_eq!(focused_label(&harness).as_deref(), Some("Roots"));
    }

    let mut removing = page_of(
        (vec![leaf("a"), leaf("b"), leaf("c")], TreeState::default()),
        |ui, (nodes, state): &mut (Vec<TreeNode>, TreeState)| {
            let out = Tree::new("rows", "Rows")
                .item_menu(|_| vec![("delete".to_owned(), "Delete".to_owned())])
                .show(ui, nodes, state, |_, _| {});
            if let Some((row, _)) = out.menu_action {
                nodes.retain(|node| node.id != row);
            }
        },
    );
    removing.run();
    removing.focus(Role::TreeItem, "Node b").run();
    removing.press_with(Modifiers::SHIFT, Key::F10).run();
    removing.click(Role::MenuItem, "Delete").run();
    assert!(!removing.shows(Role::TreeItem, "Node b"));
    assert_eq!(focused_label(&removing).as_deref(), Some("Node c"));
}

// RC-TREE-4.5: beside a page, in a row that grows with its content, a tree shows every row.
#[test]
fn a_tree_in_a_row_takes_its_full_height() {
    let nodes: Vec<TreeNode> = (0..20).map(|n| leaf(&n.to_string())).collect();
    let mut harness = window_of(
        egui::vec2(600.0, 800.0),
        (TreeState::default(), egui::Rect::NOTHING),
        move |ui, (state, box_of_tree): &mut (TreeState, egui::Rect)| {
            ui.horizontal_top(|ui| {
                let side = ui.allocate_ui(egui::vec2(200.0, 0.0), |ui| {
                    Tree::new("side", "Side").show(ui, &nodes, state, |_, _| {});
                });
                *box_of_tree = side.response.rect;
                ui.label("Page");
            });
        },
    );
    harness.run();
    let last = harness.rect_of(Role::TreeItem, "Node 19");
    let tree = harness.state().1;
    assert!(tree.bottom() >= last.bottom(), "{tree:?} {last:?}");
}

// RC-TREE-7.1: a rename nobody typed follows the owner's name and changes nothing; a draft stays.
#[test]
fn an_untouched_rename_follows_the_owner() {
    let mut harness = grove(vec![leaf("a"), leaf("b")], |tree| tree.renamable(true));
    let owner_renames = |harness: &mut Harness<'_, Grove>, name: &str| {
        harness.state_mut().nodes[0] = TreeNode::new("a", name);
        harness.run_steps(3);
    };
    focus(&mut harness, "a");
    harness.press(Key::F2).run_steps(3);
    owner_renames(&mut harness, "Pear new");
    assert_eq!(
        harness.value_of(Role::TextInput, "Rename").as_deref(),
        Some("Pear new")
    );
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().renamed, []);
    // Still selected whole, so typing replaces the newer name too.
    harness.press(Key::F2).run_steps(3);
    owner_renames(&mut harness, "Pear newer");
    harness.type_in(Role::TextInput, "Rename", "Plum").run();
    owner_renames(&mut harness, "Pear newest");
    harness.press(Key::Enter).run();
    assert_eq!(
        harness.state().renamed,
        [("a".to_owned(), "Plum".to_owned())]
    );
}

// RC-TREE-7.1: a row disabled while it is renamed keeps its name; the nearest row takes the focus.
#[test]
fn a_disabled_row_is_not_renamed() {
    let mut harness = grove(vec![leaf("a"), leaf("b"), leaf("c")], |tree| {
        tree.renamable(true)
    });
    focus(&mut harness, "b");
    harness.press(Key::F2).run_steps(3);
    harness.type_in(Role::TextInput, "Rename", "Zed").run();
    harness.state_mut().nodes[1].disabled = true;
    harness.run_steps(3);
    assert!(!harness.shows(Role::TextInput, "Rename"));
    assert_eq!(focused_label(&harness).as_deref(), Some("Node c"));
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().renamed, []);
}

// RC-TREE-1.2: a row draws 16 px icons and body text, and controls taller than its line raise every
// row alike.
#[test]
fn rows_take_the_body_text_and_grow_with_their_controls() {
    let mut harness = page_of(0.0, |ui, control: &mut f32| {
        let nodes = [
            TreeNode::new("a", "Pear").icon(rusty_components::Glyph::Folder),
            TreeNode::new("b", "Plum"),
        ];
        let control = *control;
        Tree::new("rows", "Rows").show(ui, &nodes, &mut TreeState::default(), |ui, node| {
            if node.id == "a" && control > 0.0 {
                ui.allocate_response(egui::vec2(24.0, control), egui::Sense::hover());
            }
        });
    });
    harness.run();
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let tokens = theme.tokens;
    assert_eq!(
        painted_text(&harness, "Pear").format.font_id.size,
        tokens.font_size
    );
    let row = harness.rect_of(Role::TreeItem, "Pear");
    let shapes: Vec<egui::epaint::ClippedShape> = harness
        .output()
        .shapes
        .iter()
        .filter(|clipped| row.contains_rect(clipped.shape.visual_bounding_rect()))
        .cloned()
        .collect();
    assert_draws_glyph(
        &outline(&shapes, theme.text()),
        rusty_components::Glyph::Folder,
        tokens.icon_size_lg,
        theme.text(),
        "the row's icon",
    );
    for (control, height) in [(28.0, 30.0), (0.0, 23.0)] {
        *harness.state_mut() = control;
        harness.run_steps(4);
        for name in ["Pear", "Plum"] {
            let row = harness.rect_of(Role::TreeItem, name);
            assert!((row.height() - height).abs() < 0.5, "{name}: {row:?}");
        }
    }
}

// RC-TREE-2.2: what loads says so on one line, clear of the row below it.
#[test]
fn a_loading_row_stays_on_its_own_line() {
    let mut harness = harness(|tree| tree.pending(["fruit"]));
    harness.run_steps(2);
    harness.click(Role::Button, "Expand Fruit").run_steps(3);
    let words = painted_text(&harness, "Loading");
    let branch = harness.rect_of(Role::TreeItem, "Fruit");
    let next = harness.rect_of(Role::TreeItem, "Apple");
    assert!(
        words.rect.top() >= branch.bottom() - 0.5 && words.rect.bottom() <= next.top() + 0.5,
        "{:?} between {branch:?} and {next:?}",
        words.rect
    );
}

// RC-TREE-3.3: a double click reports its row also in a tree that neither selects nor acts, whose
// presses open and close the branch as ever.
#[test]
fn a_double_click_reports_its_row() {
    let mut harness = harness(|tree| tree);
    harness.run_steps(2);
    let fruit = harness.rect_of(Role::TreeItem, "Fruit").center();
    harness.hover_at(fruit);
    harness.run_steps(2);
    // Each click is whole in one frame, and the frames are closer than a double click allows.
    let click = |harness: &mut Harness<'_, Lab>| {
        let presses = [primary(fruit, true), primary(fruit, false)];
        harness.input_mut().events.extend(presses);
        harness.step();
    };
    click(&mut harness);
    assert_eq!(harness.state().double_clicks, Vec::<String>::new());
    assert!(harness.state().state.expanded.contains("fruit"));
    click(&mut harness);
    assert_eq!(harness.state().double_clicks, ["fruit"]);
    assert!(!harness.state().state.expanded.contains("fruit"));
    assert_eq!(harness.state().expanded_changes, 2);
}

// RC-TREE-1.6: a name that is cut short shows whole in a tooltip under the pointer; one that fits
// shows none, and neither does a row the arrows reached.
#[test]
fn a_cut_name_shows_whole_under_the_pointer() {
    const LONG: &str = "Notes on the two cold frames behind the shed, second version";
    let mut harness = window_of(
        egui::vec2(220.0, 300.0),
        TreeState::default(),
        |ui, state| {
            let nodes = [TreeNode::new("long", LONG), TreeNode::new("short", "Seeds")];
            Tree::new("files", "Files").show(ui, &nodes, state, |_, _| {});
        },
    );
    harness.run();
    let hint = |harness: &Harness<'_, TreeState>| {
        texts(&harness.output().shapes)
            .filter(|text| text.galley.text().contains("second version"))
            .count()
    };
    let drawn = hint(&harness);
    for (row, more) in [(LONG, 1), ("Seeds", 0)] {
        harness.get_by_role_and_label(Role::TreeItem, row).hover();
        harness.run_steps(8);
        assert_eq!(hint(&harness), drawn + more, "{row}");
    }
    harness.hover_at(egui::pos2(210.0, 290.0));
    harness.focus(Role::TreeItem, "Seeds").run();
    harness.press(Key::ArrowUp).run_steps(8);
    assert_eq!(hint(&harness), drawn);
}
