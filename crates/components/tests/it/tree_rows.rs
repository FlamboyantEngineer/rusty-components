//! What a tree's rows hold beside their label (a status, leading controls, a drawn menu) and the
//! row of a new item (`specs/TREE.md`, RC-TREE-1.5, 3.12, 3.13 and 10).

use std::cell::RefCell;

use egui::{Key, Modifiers, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    Button, Glyph, Size, StatusDot, Theme, Tone, Tree, TreeDraft, TreeDraftAction, TreeNode,
    TreeState, Variant,
};

use super::drawing::{circles, text_boxes};
use super::support::{
    Drive as _, focused_label, names_down, page_of, press_at, right_click, window_of,
};

/// Passes a draft or a menu takes to settle at most.
const PASSES: usize = 16;

fn garden() -> Vec<TreeNode> {
    vec![
        TreeNode::new("beds", "Beds").children(vec![
            TreeNode::new("mint", "Mint"),
            TreeNode::new("sage", "Sage"),
        ]),
        TreeNode::new("empty", "Empty shed"),
        TreeNode::new("pond", "Pond"),
    ]
}

fn description<S>(harness: &Harness<'_, S>, row: &str) -> Option<String> {
    let node = harness.get_by_role_and_label(Role::TreeItem, row);
    node.accesskit_node()
        .data()
        .description()
        .map(str::to_owned)
}

fn label_left<S>(harness: &Harness<'_, S>, label: &str) -> f32 {
    text_boxes(&harness.output().shapes)
        .find(|(text, _, _)| *text == label)
        .map_or(f32::NAN, |(_, _, place)| place.left())
}

// RC-TREE-3.12, RC-STATUS-DOT-1.1: a status draws a dot at the row's end, before its controls, and
// describes the row.
#[test]
fn a_status_dot_describes_its_row() {
    let mut harness = page_of((), |ui, ()| {
        let nodes = [
            TreeNode::new("a", "Notes")
                .meta("2 KB")
                .status(Some(StatusDot::new(Tone::Warning, "Unsaved changes"))),
            TreeNode::new("b", "Later").status(None),
        ];
        Tree::new("files", "Files").show(ui, &nodes, &mut TreeState::default(), |ui, node| {
            let _ =
                ui.add(Button::icon(Glyph::XMark, format!("Close {}", node.label)).size(Size::Xs));
        });
    });
    harness.run();
    assert_eq!(
        description(&harness, "Notes").as_deref(),
        Some("2 KB, Unsaved changes")
    );
    assert_eq!(description(&harness, "Later"), None);
    let gold = Tone::Warning.fill(&Theme::of_ctx(&harness.ctx));
    let dots: Vec<egui::Rect> = circles(&harness.output().shapes)
        .filter(|circle| circle.fill == gold)
        .map(egui::epaint::CircleShape::visual_bounding_rect)
        .collect();
    let row = harness.rect_of(Role::TreeItem, "Notes");
    let close = harness.rect_of(Role::Button, "Close Notes");
    assert_eq!(dots.len(), 1);
    assert!(row.contains_rect(dots[0]) && dots[0].right() < close.left());
    assert!(close.left() - dots[0].right() < 8.0);
}

/// Whether each row's thing shows, and is locked, as its leading controls set it.
#[derive(Default)]
struct Layers {
    state: TreeState,
    hidden: Vec<String>,
    actions: Vec<String>,
}

fn layers(ui: &mut egui::Ui, lab: &mut Layers) {
    let toggled = RefCell::new(None);
    let hidden = &lab.hidden;
    let nodes = garden();
    let response = Tree::new("layers", "Layers")
        .actions(true)
        .leading_controls(|ui, node| {
            if node.id == "pond" {
                return;
            }
            let glyph = if hidden.contains(&node.id) {
                Glyph::EyeSlash
            } else {
                Glyph::Eye
            };
            let eye = Button::icon(glyph, format!("Show {}", node.label))
                .variant(Variant::Ghost)
                .size(Size::Xs);
            if ui.add(eye).clicked() {
                *toggled.borrow_mut() = Some(node.id.clone());
            }
            if node.id == "beds" {
                let lock = Button::icon(Glyph::LockClosed, "Lock Beds").size(Size::Xs);
                let _ = ui.add(lock);
            }
        })
        .show(ui, &nodes, &mut lab.state, |_, _| {});
    lab.actions.extend(response.action);
    lab.hidden.extend(toggled.into_inner());
}

// RC-TREE-1.5: leading controls stand after the expand button and before the label, which starts at
// one place on a level whatever controls its rows have; they act alone and take Tab after the row.
#[test]
fn leading_controls_stand_before_aligned_labels() {
    let mut harness = page_of(Layers::default(), layers);
    harness.run();
    harness.click(Role::Button, "Expand Beds").run();
    let expand = harness.rect_of(Role::Button, "Collapse Beds");
    let eye = harness.rect_of(Role::Button, "Show Beds");
    let lock = harness.rect_of(Role::Button, "Lock Beds");
    let label = label_left(&harness, "Beds");
    assert!(expand.right() <= eye.left() && eye.right() <= lock.left() && lock.right() <= label);
    for other in ["Empty shed", "Pond"] {
        assert!((label_left(&harness, other) - label).abs() < 0.5, "{other}");
    }
    // A level has room for its own controls alone: one here.
    let mint = harness.rect_of(Role::Button, "Show Mint");
    let gap = label_left(&harness, "Mint") - mint.right();
    assert!((0.0..6.0).contains(&gap), "{gap}");
    harness.click(Role::Button, "Show Mint").run();
    assert_eq!(harness.state().hidden, ["mint"]);
    assert!(
        harness.state().actions.is_empty(),
        "the row was not pressed"
    );
    harness.focus(Role::TreeItem, "Beds").run();
    for next in ["Show Beds", "Lock Beds", "Show Mint"] {
        harness.press(Key::Tab).run();
        assert_eq!(focused_label(&harness).as_deref(), Some(next));
    }
    harness.press(Key::Space).run();
    assert_eq!(harness.state().hidden, ["mint", "mint"]);
}

// RC-TREE-1.5, RC-TREE-4.5: labels of a virtualized tree do not move back as a row with more
// controls scrolls out of view.
#[test]
fn labels_hold_still_while_a_virtualized_tree_scrolls() {
    let nodes: Vec<TreeNode> = (0..5000)
        .map(|n| TreeNode::new(n.to_string(), format!("Row {n}")))
        .collect();
    let drawn = std::rc::Rc::new(std::cell::Cell::new(0));
    let count = drawn.clone();
    let mut harness = window_of(
        egui::vec2(300.0, 200.0),
        None,
        move |ui, reveal: &mut Option<&str>| {
            count.set(0);
            let mut tree =
                Tree::new("big", "Big")
                    .max_height(180.0)
                    .leading_controls(|ui, node| {
                        count.set(count.get() + 1);
                        if node.id == "0" {
                            ui.allocate_response(egui::vec2(40.0, 10.0), egui::Sense::hover());
                        }
                    });
            if let Some(row) = reveal.take() {
                tree = tree.reveal(row, false);
            }
            tree.show(ui, &nodes, &mut TreeState::default(), |_, _| {});
        },
    );
    harness.run_steps(4);
    let before = label_left(&harness, "Row 1");
    *harness.state_mut() = Some("4000");
    harness.run_steps(PASSES * 4);
    // RC-TREE-9.1: a row far out of view is revealed without focus too.
    assert!((label_left(&harness, "Row 4000") - before).abs() < 0.5);
    assert!(drawn.get() < 40, "only the rows in view: {}", drawn.get());
}

// RC-TREE-3.13: a drawn menu opens on its row, before Expand all and Collapse all, and gives the
// focus to the row once something is chosen.
#[test]
fn a_row_menu_can_be_drawn() {
    let mut harness = page_of(Vec::new(), |ui, chosen: &mut Vec<String>| {
        let nodes = garden();
        let response = Tree::new("menus", "Menus")
            .item_menu_with(|menu, node| {
                let mut on = node.id == "pond";
                if menu
                    .checkbox(&mut on, format!("Water {}", node.label))
                    .clicked()
                {
                    chosen.push(node.id.clone());
                }
            })
            .show(ui, &nodes, &mut TreeState::default(), |_, _| {});
        assert_eq!(response.menu_action, None);
    });
    harness.run();
    let pond = harness.rect_of(Role::TreeItem, "Pond").center();
    right_click(&mut harness, pond);
    harness.run_steps(PASSES);
    assert!(harness.shows(Role::Menu, "Row actions") && harness.shows_label("Expand all"));
    harness.click_label("Water Pond").run_steps(PASSES);
    assert_eq!(*harness.state(), ["pond"]);
    assert!(!harness.shows_label("Water Pond"));
    assert_eq!(focused_label(&harness).as_deref(), Some("Pond"));
    harness
        .press_with(Modifiers::SHIFT, Key::F10)
        .run_steps(PASSES);
    assert_eq!(focused_label(&harness).as_deref(), Some("Water Pond"));
    harness.press(Key::Escape).run_steps(PASSES);
    assert_eq!(focused_label(&harness).as_deref(), Some("Pond"));
}

/// A tree whose owner starts, keeps and ends a draft.
#[derive(Default)]
struct Drafting {
    nodes: Vec<TreeNode>,
    state: TreeState,
    filter: String,
    draft: Option<TreeDraft>,
    refuse: Option<&'static str>,
    answers: Vec<TreeDraftAction>,
}

const FIELD: (Role, &str) = (Role::TextInput, "Plant name");

fn drafting(nodes: Vec<TreeNode>) -> Harness<'static, Drafting> {
    let state = Drafting {
        nodes,
        ..Drafting::default()
    };
    let mut harness = window_of(egui::vec2(320.0, 260.0), state, |ui, lab: &mut Drafting| {
        let response = Tree::new("draft", "Garden")
            .filter(&lab.filter)
            .max_height(240.0)
            .empty_text("Nothing planted")
            .item_menu(|_| vec![("new".to_owned(), "New plant".to_owned())])
            .draft(lab.draft.as_mut())
            .show(ui, &lab.nodes, &mut lab.state, |_, _| {});
        if let Some((row, _)) = response.menu_action {
            lab.draft = Some(plant().parent(row));
        }
        if let Some(answer) = response.draft {
            match (&answer, lab.refuse) {
                (TreeDraftAction::Create(_), Some(why)) => {
                    if let Some(draft) = &mut lab.draft {
                        draft.error = Some(why.to_owned());
                    }
                }
                (TreeDraftAction::Create(_) | TreeDraftAction::Cancel, _) => lab.draft = None,
            }
            lab.answers.push(answer);
        }
    });
    harness.run_steps(PASSES);
    harness
}

fn plant() -> TreeDraft {
    TreeDraft::new("Plant name")
        .placeholder("rosemary")
        .icon(Glyph::Document)
        .buttons("Create plant", "Cancel new plant")
}

fn start(harness: &mut Harness<'_, Drafting>, draft: TreeDraft) {
    harness.state_mut().draft = Some(draft);
    harness.run_steps(PASSES);
}

// RC-TREE-10.1, 10.3: a draft opens its parent, stands first under it with the focus in its field,
// and Enter reports the trimmed name; a blank one reports nothing.
#[test]
fn a_draft_names_a_new_item_under_its_parent() {
    let mut harness = drafting(garden());
    start(&mut harness, plant().parent("beds"));
    assert!(harness.state().state.expanded.contains("beds"));
    assert!(harness.has_focus(FIELD.0, FIELD.1));
    let field = harness.rect_of(FIELD.0, FIELD.1);
    let (beds, mint) = (
        harness.rect_of(Role::TreeItem, "Beds"),
        harness.rect_of(Role::TreeItem, "Mint"),
    );
    assert!(beds.bottom() <= field.top() && field.bottom() <= mint.top());
    assert!(field.left() > label_left(&harness, "Mint"), "past the icon");
    harness.press(Key::Enter).run_steps(PASSES);
    assert_eq!(harness.state().answers, []);
    assert!(harness.is_disabled(Role::Button, "Create plant"));
    harness.type_in(FIELD.0, FIELD.1, "  Thyme ").run();
    harness.press(Key::Enter).run_steps(PASSES);
    assert_eq!(
        harness.state().answers,
        [TreeDraftAction::Create("Thyme".to_owned())]
    );
    assert!(!harness.shows(FIELD.0, FIELD.1));
    assert_eq!(focused_label(&harness).as_deref(), Some("Beds"));
}

// RC-TREE-10.1: a draft also goes at the top of the tree, of an empty one too, and under a row that
// has no children yet.
#[test]
fn a_draft_goes_at_the_top_and_under_a_leaf() {
    let mut harness = drafting(garden());
    start(&mut harness, plant());
    let top = harness.rect_of(FIELD.0, FIELD.1);
    assert!(top.bottom() <= harness.rect_of(Role::TreeItem, "Beds").top());
    start(&mut harness, plant().parent("empty"));
    let field = harness.rect_of(FIELD.0, FIELD.1);
    assert!(field.left() > top.left(), "a level deeper");
    assert!(field.top() >= harness.rect_of(Role::TreeItem, "Empty shed").bottom());
    assert!(field.bottom() <= harness.rect_of(Role::TreeItem, "Pond").top());
    let mut bare = drafting(Vec::new());
    assert!(bare.shows_label("Nothing planted"));
    start(&mut bare, plant());
    assert!(bare.has_focus(FIELD.0, FIELD.1) && !bare.shows_label("Nothing planted"));
}

// RC-TREE-10.3: Escape and the cross cancel, the check creates.
#[test]
fn a_draft_is_cancelled_and_confirmed() {
    let mut harness = drafting(garden());
    start(&mut harness, plant().parent("beds"));
    harness.press(Key::Escape).run_steps(PASSES);
    assert_eq!(focused_label(&harness).as_deref(), Some("Beds"));
    start(&mut harness, plant().parent("beds"));
    harness
        .click(Role::Button, "Cancel new plant")
        .run_steps(PASSES);
    start(&mut harness, plant().parent("beds").text("Thyme"));
    harness
        .click(Role::Button, "Create plant")
        .run_steps(PASSES);
    assert_eq!(
        harness.state().answers,
        [
            TreeDraftAction::Cancel,
            TreeDraftAction::Cancel,
            TreeDraftAction::Create("Thyme".to_owned())
        ]
    );
    assert!(harness.state().draft.is_none());
}

// RC-TREE-10.4: a refused name keeps the row with its message, wrapped over the rows it needs, and
// the focus in the field; typing clears the message.
#[test]
fn a_refused_name_says_why() {
    let why = "There is a plant of this name in the bed already, choose another name for it.";
    let mut harness = drafting(garden());
    harness.state_mut().refuse = Some(why);
    start(&mut harness, plant().parent("beds").text("Mint"));
    harness
        .click(Role::Button, "Create plant")
        .run_steps(PASSES);
    assert!(harness.has_focus(FIELD.0, FIELD.1));
    assert!(harness.is_invalid(FIELD.0, FIELD.1));
    let message = harness.rect_of(Role::Alert, why);
    let field = harness.rect_of(FIELD.0, FIELD.1);
    let mint = harness.rect_of(Role::TreeItem, "Mint");
    assert!(message.top() >= field.bottom() && message.bottom() <= mint.top() + 0.5);
    assert!(message.height() > mint.height() * 1.5, "two rows at least");
    harness.type_in(FIELD.0, FIELD.1, "y").run_steps(PASSES);
    assert!(!harness.is_invalid(FIELD.0, FIELD.1));
    assert!(!harness.shows(Role::Alert, why));
}

// RC-TREE-10.2: a draft shows with the way to it under a filter that leaves its parent out, also
// once the filter changes or clears.
#[test]
fn a_draft_shows_through_a_filter() {
    let mut harness = drafting(vec![
        TreeNode::new("garden", "Garden").children(garden()),
        TreeNode::new("shop", "Shop").children(vec![TreeNode::new("till", "Till")]),
    ]);
    harness.state_mut().filter = "till".to_owned();
    start(&mut harness, plant().parent("beds"));
    assert!(harness.has_focus(FIELD.0, FIELD.1));
    assert_eq!(
        names_down(&harness, Role::TreeItem),
        ["Garden", "Beds", "Shop", "Till"]
    );
    for filter in ["shop", ""] {
        harness.state_mut().filter = filter.to_owned();
        harness.run_steps(PASSES);
        assert!(harness.shows(FIELD.0, FIELD.1), "{filter:?}");
    }
    assert!(harness.state().state.expanded.contains("garden"));
}

// RC-TREE-10.2, RC-TREE-4.5: a draft far out of view of a virtualized tree scrolls into view.
#[test]
fn a_draft_scrolls_into_view() {
    let nodes: Vec<TreeNode> = (0..2000)
        .map(|n| TreeNode::new(n.to_string(), format!("Row {n}")))
        .collect();
    let mut harness = drafting(nodes);
    start(&mut harness, plant().parent("1500"));
    assert!(harness.has_focus(FIELD.0, FIELD.1));
    let field = harness.rect_of(FIELD.0, FIELD.1);
    let view = harness.rect_of(Role::Tree, "Garden");
    assert!(view.contains_rect(field), "{field:?} in {view:?}");
    assert!(harness.shows(Role::TreeItem, "Row 1500"));
}

// RC-TREE-10.3: a draft whose parent the reader closes is cancelled, as is one whose parent leaves.
#[test]
fn a_draft_goes_with_its_parent() {
    let mut harness = drafting(garden());
    start(&mut harness, plant().parent("beds"));
    harness
        .click(Role::Button, "Collapse Beds")
        .run_steps(PASSES);
    assert_eq!(harness.state().answers, [TreeDraftAction::Cancel]);
    start(&mut harness, plant().parent("beds"));
    harness.state_mut().nodes.remove(0);
    harness.run_steps(PASSES);
    assert_eq!(harness.state().answers.len(), 2);
}

// RC-TREE-10.2: a draft started from its parent's menu keeps the focus the closing menu gives back.
#[test]
fn a_draft_started_from_a_menu_takes_the_focus() {
    let mut harness = drafting(garden());
    let beds = harness.rect_of(Role::TreeItem, "Beds").center();
    right_click(&mut harness, beds);
    harness.run_steps(PASSES);
    harness.click_label("New plant").run_steps(PASSES);
    assert!(harness.has_focus(FIELD.0, FIELD.1));
    // It asks no more once it had the focus.
    harness.press(Key::Tab).run_steps(PASSES);
    assert!(!harness.has_focus(FIELD.0, FIELD.1));
}

// RC-TREE-4.5: a tree over a picture takes the pointer where its rows are, not in all the height it
// may have.
#[test]
fn a_short_tree_leaves_what_lies_under_it_in_reach() {
    let mut harness = window_of(egui::vec2(400.0, 500.0), 0, |ui, clicks: &mut usize| {
        let picture = ui.max_rect();
        let under = ui.interact(picture, egui::Id::unique("picture"), egui::Sense::click());
        *clicks += usize::from(under.clicked());
        let over = rusty_components::ViewOverlay::new(ui, "view", picture);
        over.at(egui::Align2::LEFT_TOP, "list").show(ui, |ui| {
            ui.set_width(200.0);
            Tree::new("garden", "Garden")
                .virtualized(Some(true))
                .max_height(400.0)
                .show(ui, &garden(), &mut TreeState::default(), |_, _| {});
        });
    });
    harness.run_steps(3);
    let last = harness.rect_of(Role::TreeItem, "Pond");
    let tree = harness.rect_of(Role::Tree, "Garden");
    assert!(tree.bottom() < last.bottom() + 10.0, "{tree:?} {last:?}");
    let below = last.center_bottom() + egui::vec2(0.0, 100.0);
    press_at(&mut harness, below, true);
    press_at(&mut harness, below, false);
    assert_eq!(*harness.state(), 1);
}
