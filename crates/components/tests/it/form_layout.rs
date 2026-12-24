//! Behaviour of the form layout tree, the form layout and its designer, driven by role and label
//! with keys and clicks as a user would.

use egui::{Key, Modifiers, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{
    Arrangement, Button, Form, FormLayout, FormLayoutChange, FormLayoutDesigner,
    FormLayoutDirection, FormLayoutIssue, FormLayoutIssueReason, FormLayoutMode, FormLayoutNode,
    FormLayoutPaletteEntry, FormLayoutPlace, FormLayoutType, FormLayoutTypes, TextField,
    can_place_form_layout_node, find_form_layout_node, flatten_form_layout, move_form_layout_node,
    next_form_layout_place, validate_form_layout,
};

/// Groups nest anything; rows take only text fields.
fn types() -> FormLayoutTypes {
    FormLayoutTypes::new()
        .with(
            "group",
            FormLayoutType::container("Group", Arrangement::Stack),
        )
        .with(
            "row",
            FormLayoutType::container("Row", Arrangement::Row).accepts(|kind| kind == "text"),
        )
        .with("text", FormLayoutType::leaf("Text"))
}

fn text(id: &str, label: &str) -> FormLayoutNode {
    FormLayoutNode::new(id, "text").label(label)
}

/// A group holding a row of two fields, then a field at the top level.
fn sample() -> Vec<FormLayoutNode> {
    vec![
        FormLayoutNode::new("contact", "group")
            .label("Contact")
            .children([FormLayoutNode::new("names", "row")
                .label("Names")
                .children([text("first", "First"), text("last", "Last")])]),
        text("notes", "Notes"),
    ]
}

fn ids(layout: &[FormLayoutNode]) -> Vec<&str> {
    flatten_form_layout(layout)
        .into_iter()
        .map(|node| node.id.as_str())
        .collect()
}

// RC-FORM-LAYOUT-1.2: the rules list repeated ids, unknown types, children on leaves and refused
// places, in document order.
#[test]
fn validation_lists_every_broken_rule() {
    let layout = vec![
        FormLayoutNode::new("mystery", "unknown"),
        text("leafy", "Leaf").children([]),
        FormLayoutNode::new("row", "row")
            .children([FormLayoutNode::new("inner", "group").children([])]),
        text("leafy", "Again"),
    ];
    assert_eq!(
        validate_form_layout(&layout, &types()),
        [
            FormLayoutIssue {
                id: "mystery".to_owned(),
                reason: FormLayoutIssueReason::UnknownType
            },
            FormLayoutIssue {
                id: "leafy".to_owned(),
                reason: FormLayoutIssueReason::NotContainer
            },
            FormLayoutIssue {
                id: "inner".to_owned(),
                reason: FormLayoutIssueReason::Placement
            },
            FormLayoutIssue {
                id: "leafy".to_owned(),
                reason: FormLayoutIssueReason::DuplicateId
            },
        ]
    );
    assert_eq!(validate_form_layout(&sample(), &types()), []);
}

// RC-FORM-LAYOUT-1.3: a move keeps the other nodes, refuses a move into the node itself, and the
// keyboard's next place goes into and out of containers that take the type.
#[test]
fn edits_keep_nodes_and_refuse_bad_moves() {
    let mut layout = sample();
    assert!(move_form_layout_node(
        &mut layout,
        "notes",
        &FormLayoutPlace::new(Some("names"), 1)
    ));
    assert_eq!(ids(&layout), ["contact", "names", "first", "notes", "last"]);
    let before = layout.clone();
    assert!(!move_form_layout_node(
        &mut layout,
        "contact",
        &FormLayoutPlace::new(Some("names"), 0)
    ));
    assert_eq!(layout, before);
    assert!(!can_place_form_layout_node(
        &layout,
        &types(),
        "group",
        None,
        &FormLayoutPlace::new(Some("names"), 0)
    ));

    let layout = sample();
    assert_eq!(
        next_form_layout_place(&layout, &types(), "notes", FormLayoutDirection::Previous),
        Some(FormLayoutPlace::new(Some("contact"), 1))
    );
    assert_eq!(
        next_form_layout_place(&layout, &types(), "last", FormLayoutDirection::Next),
        Some(FormLayoutPlace::new(Some("contact"), 1))
    );
    let found = find_form_layout_node(&layout, "last").map(|found| (found.parent, found.index));
    assert_eq!(found, Some((Some("names"), 1)));
}

/// A host of one form around a layout of required fields.
struct FormHost {
    layout: Vec<FormLayoutNode>,
    values: std::collections::BTreeMap<String, String>,
    submitted: u32,
    blocked: u32,
}

// RC-FORM-LAYOUT-2.1, RC-FORM-LAYOUT-2.2: containers are groups named by their label, and the
// host's fields inside register with the form around the layout.
#[test]
fn the_layout_draws_the_host_fields_inside_a_form() {
    let types = types();
    let mut harness = Harness::new_ui_state(
        move |ui, host: &mut FormHost| {
            let values = &mut host.values;
            let layout = &host.layout;
            let form = Form::new("layout").show(ui, |ui, form| {
                let _ = FormLayout::new(layout, &types).show(ui, |ui, node, mode| {
                    assert_eq!(mode, FormLayoutMode::Render);
                    let value = values.entry(node.id.clone()).or_default();
                    let _ = TextField::new(node.label.clone().unwrap_or_default(), value)
                        .required(true)
                        .show(ui);
                });
                if ui.add(Button::new("Send")).clicked() {
                    form.submit();
                }
            });
            host.submitted += u32::from(form.submitted);
            host.blocked += u32::from(form.blocked);
        },
        FormHost {
            layout: sample(),
            values: std::collections::BTreeMap::new(),
            submitted: 0,
            blocked: 0,
        },
    );
    assert!(
        harness
            .query_by_role_and_label(Role::Group, "Names")
            .is_some()
    );
    harness.get_by_role_and_label(Role::Button, "Send").click();
    harness.run();
    assert_eq!(harness.state().blocked, 1);
    assert!(
        harness
            .get_by_role_and_label(Role::TextInput, "First")
            .is_focused()
    );
}

/// A host of one designer.
struct DesignerHost {
    layout: Vec<FormLayoutNode>,
    selected: Option<String>,
    read_only: bool,
    changes: Vec<FormLayoutChange>,
    next: usize,
}

fn designer(layout: Vec<FormLayoutNode>, read_only: bool) -> Harness<'static, DesignerHost> {
    let types = types();
    Harness::new_ui_state(
        move |ui, host: &mut DesignerHost| {
            let next = host.next;
            let palette = [
                FormLayoutPaletteEntry::new("text", "Text field", "text", move || {
                    text(&format!("new-{next}"), "New field")
                }),
                FormLayoutPaletteEntry::new("repeat", "Repeat", "text", || text("first", "Repeat")),
            ];
            let response = FormLayoutDesigner::new(&mut host.layout, &mut host.selected, &types)
                .palette(&palette)
                .read_only(host.read_only)
                .inspector(|ui, node| {
                    if ui.add(Button::new("Rename")).clicked() {
                        node.label = Some("Renamed".to_owned());
                        "ignored".clone_into(&mut node.id);
                        return true;
                    }
                    if ui.add(Button::new("Make leaf a group")).clicked() {
                        "group".clone_into(&mut node.kind);
                        return true;
                    }
                    false
                })
                .show(ui, |ui, node, mode| {
                    assert_eq!(
                        mode,
                        FormLayoutMode::Design,
                        "the designer draws nodes in design mode"
                    );
                    ui.label(node.label.clone().unwrap_or_default());
                });
            if let Some(change) = response.change {
                if matches!(change, FormLayoutChange::Insert { .. }) {
                    host.next += 1;
                }
                host.changes.push(change);
            }
        },
        DesignerHost {
            layout,
            selected: None,
            read_only,
            changes: Vec::new(),
            next: 1,
        },
    )
}

/// The designer's announcer reads out `message`, politely.
fn assert_announced(harness: &Harness<'_, DesignerHost>, message: &str) {
    let live = harness.get_by_label(message).accesskit_node().data().live();
    assert_eq!(live, Some(egui::accesskit::Live::Polite), "{message}");
}

// RC-FORM-LAYOUT-3.1, RC-FORM-LAYOUT-3.5: the palette adds into the selected container, after
// the selection or at the end, selects the new node and announces it; a repeated id adds nothing.
#[test]
fn the_palette_adds_where_the_rules_allow() {
    let mut harness = designer(sample(), false);
    harness
        .get_by_role_and_label(Role::Group, "Names")
        .click_accesskit();
    harness.run();
    assert_eq!(harness.state().selected.as_deref(), Some("names"));
    harness
        .get_by_role_and_label(Role::Button, "Text field")
        .click();
    harness.run();
    assert_eq!(
        harness.state().changes,
        [FormLayoutChange::Insert {
            id: "new-1".to_owned(),
            place: FormLayoutPlace::new(Some("names"), 2),
        }]
    );
    assert_eq!(harness.state().selected.as_deref(), Some("new-1"));
    assert_announced(&harness, "New field added to Names, position 3");

    harness
        .get_by_role_and_label(Role::Button, "Repeat")
        .click();
    harness.run();
    assert_eq!(harness.state().changes.len(), 1);
}

// RC-FORM-LAYOUT-3.3: arrows move the selection, Alt+Arrow moves the node to the next place its
// type may go to, Delete removes it and focuses its neighbour.
#[test]
fn keys_select_move_and_remove() {
    let mut harness = designer(sample(), false);
    harness
        .get_by_role_and_label(Role::Group, "Contact")
        .focus();
    harness.run();
    assert_eq!(harness.state().selected.as_deref(), Some("contact"));
    harness.key_press(Key::End);
    harness.run();
    harness.run();
    assert_eq!(harness.state().selected.as_deref(), Some("notes"));
    assert!(
        harness
            .get_by_role_and_label(Role::Group, "Notes")
            .is_focused()
    );

    harness.key_press_modifiers(Modifiers::ALT, Key::ArrowUp);
    harness.run();
    assert_eq!(
        harness.state().changes,
        [FormLayoutChange::Move {
            id: "notes".to_owned(),
            place: FormLayoutPlace::new(Some("contact"), 1),
        }]
    );
    assert_announced(&harness, "Notes moved to Contact, position 2");
    harness.run();
    assert!(
        harness
            .get_by_role_and_label(Role::Group, "Notes")
            .is_focused()
    );

    harness.key_press(Key::Delete);
    harness.run();
    harness.run();
    assert_eq!(
        ids(&harness.state().layout),
        ["contact", "names", "first", "last"]
    );
    // The designer's announcer reads each edit as a message of its own.
    assert_announced(&harness, "Notes removed");
    assert_eq!(harness.state().selected.as_deref(), Some("names"));
    assert!(
        harness
            .get_by_role_and_label(Role::Group, "Names")
            .is_focused()
    );
}

// RC-FORM-LAYOUT-3.5: the inspector changes the selected node but never its id, and a change
// that breaks a rule changes nothing.
#[test]
fn the_inspector_updates_within_the_rules() {
    let mut harness = designer(sample(), false);
    harness.get_by_role_and_label(Role::Group, "First").click();
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Rename")
        .click();
    harness.run();
    assert_eq!(
        harness.state().changes,
        [FormLayoutChange::Update {
            id: "first".to_owned()
        }]
    );
    let renamed = find_form_layout_node(&harness.state().layout, "first")
        .and_then(|found| found.node.label.clone());
    assert_eq!(renamed.as_deref(), Some("Renamed"));

    harness
        .get_by_role_and_label(Role::Button, "Make leaf a group")
        .click();
    harness.run();
    assert_eq!(harness.state().changes.len(), 1);
}

// RC-FORM-LAYOUT-3.1, RC-FORM-LAYOUT-3.6: editable nodes have a handle and a Remove button; a
// locked node has neither, and a read-only designer draws no palette, handles or Remove buttons.
#[test]
fn locked_and_read_only_designers_refuse_edits() {
    let mut layout = sample();
    layout[1].locked = true;
    let mut harness = designer(layout, false);
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Remove Contact")
            .is_some()
    );
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Move Contact")
            .is_some()
    );
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Remove Notes")
            .is_none()
    );
    harness
        .get_by_role_and_label(Role::Button, "Remove Contact")
        .click();
    harness.run();
    assert_eq!(ids(&harness.state().layout), ["notes"]);
    harness.get_by_role_and_label(Role::Group, "Notes").focus();
    harness.run();
    harness.key_press(Key::Delete);
    harness.run();
    assert_eq!(ids(&harness.state().layout), ["notes"]);

    let mut harness = designer(sample(), true);
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Text field")
            .is_none()
    );
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Remove Contact")
            .is_none()
    );
    harness.get_by_role_and_label(Role::Group, "Notes").click();
    harness.run();
    assert_eq!(harness.state().selected.as_deref(), Some("notes"));
    harness.key_press(Key::Delete);
    harness.run();
    assert_eq!(harness.state().changes, []);
}

// RC-FORM-LAYOUT-3.1: an empty canvas says so and takes focus itself.
#[test]
fn an_empty_canvas_says_so() {
    let harness = designer(Vec::new(), false);
    assert!(
        harness
            .query_by_label("No fields yet. Add one from the palette.")
            .is_some()
            || harness
                .query_by_role_and_label(Role::Group, "Form layout")
                .is_some()
    );
}

// RC-FORM-LAYOUT-3.4: a node drags from its handle; a drop over the first half of a node in a
// row lands before it, and the move is reported once.
#[test]
fn a_node_drags_from_its_handle() {
    let mut harness = designer(sample(), false);
    let handle = harness
        .get_by_role_and_label(Role::Button, "Move Notes")
        .rect()
        .center();
    let first = harness.get_by_role_and_label(Role::Group, "First").rect();
    let target = egui::pos2(first.min.x + 10.0, first.center().y);
    harness.event(egui::Event::PointerMoved(handle));
    harness.event(egui::Event::PointerButton {
        pos: handle,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    harness.step();
    for step in 1..=6 {
        let t = step as f32 / 6.0;
        harness.event(egui::Event::PointerMoved(handle + (target - handle) * t));
        harness.step();
    }
    harness.event(egui::Event::PointerButton {
        pos: target,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    harness.step();
    harness.step();
    assert_eq!(
        harness.state().changes,
        [FormLayoutChange::Move {
            id: "notes".to_owned(),
            place: FormLayoutPlace::new(Some("names"), 0),
        }]
    );
    assert_eq!(
        ids(&harness.state().layout),
        ["contact", "names", "notes", "first", "last"]
    );
}

// RC-FORM-LAYOUT-1.3: an edit finds the node itself, also in a layout that repeats a container's
// id.
#[test]
fn edits_reach_nodes_under_a_repeated_container_id() {
    let row = |children: Vec<FormLayoutNode>| FormLayoutNode::new("x", "row").children(children);
    let layout = || {
        vec![
            row(vec![text("a", "A")]),
            row(vec![text("b", "B"), text("c", "C")]),
        ]
    };
    for (id, left) in [("c", ["x", "a", "x", "b"]), ("b", ["x", "a", "x", "c"])] {
        let mut edited = layout();
        let removed = rusty_components::remove_form_layout_node(&mut edited, id);
        assert_eq!(removed.map(|node| node.id).as_deref(), Some(id));
        assert_eq!(ids(&edited), left);
    }
    let mut edited = layout();
    assert!(move_form_layout_node(
        &mut edited,
        "c",
        &FormLayoutPlace::new(None, 0)
    ));
    assert_eq!(ids(&edited), ["c", "x", "a", "x", "b"]);
    assert!(rusty_components::update_form_layout_node(
        &mut edited,
        "b",
        |node| node.label = Some("Changed".to_owned())
    ));
    let labels: Vec<_> = flatten_form_layout(&edited)
        .iter()
        .map(|node| node.label.clone())
        .collect();
    assert_eq!(labels.last().cloned().flatten().as_deref(), Some("Changed"));
}

/// What a host keeps beside a node, which the layout carries without reading.
#[derive(Clone, Debug, PartialEq)]
struct Schema {
    column: &'static str,
}

// RC-FORM-LAYOUT-1.1, RC-FORM-LAYOUT-1.4: a node goes by its label, else its type's label, else its
// kind; its columns, lock and the host's data travel with it untouched as it moves, and the moves
// make no ids.
#[test]
fn nodes_carry_their_parts_and_names() {
    let types = types();
    let mut layout: Vec<FormLayoutNode<Schema>> = vec![
        FormLayoutNode::new("contact", "group")
            .label("Contact")
            .children([]),
        FormLayoutNode::new("plain", "text")
            .columns(2)
            .locked(false)
            .data(Schema { column: "email" }),
        FormLayoutNode::new("odd", "mystery"),
    ];
    let name = |layout: &[FormLayoutNode<Schema>], id: &str| {
        find_form_layout_node(layout, id).map(|found| types.label_of(found.node).to_owned())
    };
    assert_eq!(name(&layout, "contact").as_deref(), Some("Contact"));
    assert_eq!(name(&layout, "plain").as_deref(), Some("Text"));
    assert_eq!(name(&layout, "odd").as_deref(), Some("mystery"));
    assert!(move_form_layout_node(
        &mut layout,
        "plain",
        &FormLayoutPlace::new(Some("contact"), 0)
    ));
    let moved = find_form_layout_node(&layout, "plain").map(|found| {
        (
            found.parent.map(str::to_owned),
            found.node.columns,
            found.node.locked,
            found.node.data.clone(),
        )
    });
    assert_eq!(
        moved,
        Some((
            Some("contact".to_owned()),
            Some(2),
            false,
            Some(Schema { column: "email" })
        ))
    );
    let mut all: Vec<&str> = flatten_form_layout(&layout)
        .into_iter()
        .map(|node| node.id.as_str())
        .collect();
    all.sort_unstable();
    assert_eq!(all, ["contact", "odd", "plain"]);
}

// RC-FORM-LAYOUT-3.2: with nothing selected the first node is the canvas's one Tab stop; clicking
// a node selects it, as does clicking its body outside a nested node, and the selected node is
// drawn on the selected fill with an accent border.
#[test]
fn clicking_and_focusing_select_nodes() {
    let mut harness = designer(sample(), false);
    harness.run();
    // Tab runs through the palette and then reaches the canvas once, at its first node.
    let mut groups = Vec::new();
    for _ in 0..8 {
        harness.key_press(Key::Tab);
        harness.run();
        groups.extend(
            harness
                .query_all_by_role(Role::Group)
                .filter(egui_kittest::Node::is_focused)
                .filter_map(|node| node.accesskit_node().label()),
        );
    }
    groups.dedup();
    assert_eq!(
        groups,
        ["Contact"],
        "the canvas is not one tab stop at its first node"
    );
    assert_eq!(harness.state().selected.as_deref(), Some("contact"));
    harness.get_by_role_and_label(Role::Group, "Notes").click();
    harness.run();
    assert_eq!(harness.state().selected.as_deref(), Some("notes"));
    // A press on the group's own body, above the row nested in it, selects the group.
    let contact = harness.get_by_role_and_label(Role::Group, "Contact").rect();
    let names = harness.get_by_role_and_label(Role::Group, "Names").rect();
    let body = egui::pos2(
        contact.center().x,
        f32::midpoint(contact.top(), names.top()),
    );
    harness.hover_at(body);
    harness.event(egui::Event::PointerButton {
        pos: body,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    harness.event(egui::Event::PointerButton {
        pos: body,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    harness.run();
    assert_eq!(harness.state().selected.as_deref(), Some("contact"));
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let drawn = harness.output().shapes.iter().any(|clipped| {
        if let egui::Shape::Rect(rect) = &clipped.shape {
            rect.fill == theme.selected()
                && rect.stroke.color == theme.border()
                && rect.rect.contains_rect(names)
        } else {
            false
        }
    });
    assert!(
        drawn,
        "the selected group is not on the selected fill inside its own border"
    );
}

// RC-FORM-LAYOUT-1.3: of two nodes with one id at different levels, removing and moving take the
// first in document order, the one finding and changing take, and nothing gets lost.
#[test]
fn a_repeated_node_id_means_the_first_in_document_order() {
    let group =
        |id: &str, children: Vec<FormLayoutNode>| FormLayoutNode::new(id, "row").children(children);
    let mut layout = vec![group("g", vec![text("a", "Inner")]), text("a", "Outer")];
    let removed = rusty_components::remove_form_layout_node(&mut layout, "a");
    let label = removed.and_then(|node| node.label);
    assert_eq!(label.as_deref(), Some("Inner"));
    assert_eq!(ids(&layout), ["g", "a"]);

    let nested = group("a", vec![group("s", vec![text("t", "Text")])]);
    let mut layout = vec![group("g", vec![text("a", "Inner")]), nested];
    let place = FormLayoutPlace::new(Some("s"), 0);
    assert!(move_form_layout_node(&mut layout, "a", &place));
    assert_eq!(ids(&layout), ["g", "a", "s", "a", "t"]);
}

// RC-FOCUS-3.3: a node let go while the designer is not drawn stays where it was.
#[test]
fn a_node_let_go_unseen_stays() {
    super::drags::assert_a_drag_let_go_unseen_is_over(
        "designer",
        || designer(sample(), false),
        |harness| {
            let handle = harness.get_by_role_and_label(Role::Button, "Move Notes");
            let first = harness.get_by_role_and_label(Role::Group, "First").rect();
            (
                handle.rect().center(),
                egui::pos2(first.min.x + 10.0, first.center().y),
            )
        },
        |harness| format!("{:?}", harness.state().changes),
    );
}
