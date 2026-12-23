//! Block commands, the insert menus and the block handle of the rich text editor, driven through
//! the accessibility tree by role and label, with typing, keys and the pointer as a user would.

use egui::{Event, Key, Modifiers, PointerButton, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    BlockHandle, FormatToolbar, InsertMenu, InsertMenuButton, RichTextDocument, RichTextEditor,
    insert_items, match_insert_items,
};
use serde_json::{Value, json};

struct Page {
    doc: RichTextDocument,
    grip: bool,
}

fn harness(content: Value) -> Harness<'static, Page> {
    harness_with(content, true)
}

fn harness_with(content: Value, grip: bool) -> Harness<'static, Page> {
    let mut root = json!({ "type": "doc" });
    root["content"] = content;
    let doc = RichTextDocument::from_json(root).expect("the schema reads it");
    let mut harness = Harness::builder()
        .with_size(egui::vec2(800.0, 600.0))
        .build_ui_state(
            |ui, page: &mut Page| {
                let grip = page.grip;
                RichTextEditor::new("Notes", &mut page.doc)
                    .toolbar(|ui, editor| {
                        FormatToolbar::new().show_with(ui, editor, |ui, editor| {
                            InsertMenuButton::new().show(ui, editor);
                        });
                    })
                    .chrome(move |ui, editor| {
                        InsertMenu::new().show(ui, editor);
                        BlockHandle::new().grip(grip).show(ui, editor);
                        let selected = !editor.is_selection_empty();
                        ui.data_mut(|data| {
                            data.insert_temp(egui::Id::unique("selected"), selected)
                        });
                    })
                    .show(ui);
            },
            Page { doc, grip },
        );
    harness.run();
    harness
}

/// Whether text was selected in the last frame.
fn selected(harness: &Harness<'_, Page>) -> bool {
    let id = egui::Id::unique("selected");
    harness
        .ctx
        .data(|data| data.get_temp(id))
        .unwrap_or_default()
}

fn paragraph(text: &str) -> Value {
    json!({ "type": "paragraph", "content": [{ "type": "text", "text": text }] })
}

fn content(harness: &Harness<'_, Page>) -> Value {
    harness.state().doc.json()["content"].clone()
}

/// The top-level blocks' texts, in order.
fn texts(harness: &Harness<'_, Page>) -> Vec<String> {
    content(harness)
        .as_array()
        .map(|blocks| {
            blocks
                .iter()
                .map(|block| match block["type"].as_str() {
                    Some("horizontalRule") => "---".to_owned(),
                    _ => block["content"][0]["text"]
                        .as_str()
                        .unwrap_or_default()
                        .to_owned(),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn focus(harness: &mut Harness<'_, Page>) {
    harness
        .get_by_role_and_label(Role::MultilineTextInput, "Notes")
        .focus();
    harness.run();
}

fn type_text(harness: &mut Harness<'_, Page>, text: &str) {
    harness
        .get_by_role_and_label(Role::MultilineTextInput, "Notes")
        .type_text(text);
    harness.run();
}

fn press(harness: &mut Harness<'_, Page>, modifiers: Modifiers, key: Key) {
    harness.key_press_modifiers(modifiers, key);
    harness.run();
}

/// Puts the caret at the end of the document.
fn caret_to_end(harness: &mut Harness<'_, Page>) {
    press(harness, Modifiers::COMMAND, Key::End);
}

fn options(harness: &Harness<'_, Page>) -> Vec<String> {
    harness.get_by_role_and_label(Role::ListBox, "Insert commands");
    harness
        .get_all_by_role(Role::ListBoxOption)
        .filter_map(|node| node.accesskit_node().label())
        .collect()
}

// RC-RICH-TEXT-EDITOR-8.1: entries match by label or keyword, best first.
#[test]
fn insert_items_match_by_label_and_keyword() {
    let items = insert_items([]);
    let labels = |query: &str| -> Vec<String> {
        match_insert_items(&items, query)
            .into_iter()
            .map(|item| item.label.clone())
            .collect()
    };
    assert_eq!(labels("head")[..3], ["Heading 1", "Heading 2", "Heading 3"]);
    assert_eq!(labels("todo"), ["Task list"]);
    assert_eq!(labels("hr")[0], "Divider");
    assert_eq!(labels("").len(), items.len());
    assert_eq!(labels("zzz"), Vec::<String>::new());
}

// RC-RICH-TEXT-EDITOR-8.1, 8.2: typing / opens the insert commands, filtered by the query; the
// document keeps focus and names the active entry.
#[test]
fn a_slash_opens_the_insert_menu() {
    let mut harness = harness(json!([paragraph("Intro")]));
    focus(&mut harness);
    caret_to_end(&mut harness);
    type_text(&mut harness, " /");
    assert_eq!(options(&harness).len(), insert_items([]).len());
    type_text(&mut harness, "quo");
    assert_eq!(options(&harness), ["Quote"]);
    // Focus stays in the document, which names the active entry as its active descendant.
    assert!(
        harness
            .get_by_role_and_label(Role::ListBoxOption, "Quote")
            .is_focused()
    );
}

// RC-RICH-TEXT-EDITOR-8.1: a slash inside a word or in a code block opens nothing.
#[test]
fn a_slash_inside_a_word_opens_nothing() {
    let mut harness = harness(json!([paragraph("either")]));
    focus(&mut harness);
    caret_to_end(&mut harness);
    type_text(&mut harness, "/or");
    assert!(
        harness
            .query_by_role_and_label(Role::ListBox, "Insert commands")
            .is_none()
    );
}

// RC-RICH-TEXT-EDITOR-8.2: Enter replaces the slash and query with the entry, as one edit that
// one undo takes back.
#[test]
fn enter_inserts_the_active_entry_as_one_edit() {
    let mut harness = harness(json!([paragraph("Intro"), paragraph("")]));
    focus(&mut harness);
    caret_to_end(&mut harness);
    type_text(&mut harness, "/div");
    assert_eq!(options(&harness)[0], "Divider");
    press(&mut harness, Modifiers::NONE, Key::Enter);
    assert_eq!(texts(&harness), ["Intro", "---", ""]);
    assert!(
        harness
            .query_by_role_and_label(Role::ListBox, "Insert commands")
            .is_none()
    );
    press(&mut harness, Modifiers::COMMAND, Key::Z);
    assert_eq!(texts(&harness), ["Intro", "/div"]);
}

// RC-RICH-TEXT-EDITOR-8.2: arrows move the active entry (wrapping) and Tab inserts it.
#[test]
fn arrows_move_the_active_entry() {
    let mut harness = harness(json!([paragraph("")]));
    focus(&mut harness);
    type_text(&mut harness, "/head");
    press(&mut harness, Modifiers::NONE, Key::ArrowDown);
    press(&mut harness, Modifiers::NONE, Key::ArrowUp);
    press(&mut harness, Modifiers::NONE, Key::ArrowUp);
    let active = harness
        .get_all_by_role(Role::ListBoxOption)
        .find(|node| node.accesskit_node().is_selected() == Some(true))
        .and_then(|node| node.accesskit_node().label());
    assert_eq!(active.as_deref(), Some("Heading 3"));
    press(&mut harness, Modifiers::NONE, Key::Tab);
    assert_eq!(content(&harness)[0]["type"], "heading");
    assert_eq!(content(&harness)[0]["attrs"]["level"], 3);
    assert_eq!(texts(&harness), [""]);
}

// RC-RICH-TEXT-EDITOR-8.2: Escape closes the menu until that slash query ends.
#[test]
fn escape_closes_the_menu_for_that_slash() {
    let mut harness = harness(json!([paragraph("")]));
    focus(&mut harness);
    type_text(&mut harness, "/h");
    press(&mut harness, Modifiers::NONE, Key::Escape);
    assert!(
        harness
            .query_by_role_and_label(Role::ListBox, "Insert commands")
            .is_none()
    );
    type_text(&mut harness, "e");
    assert!(
        harness
            .query_by_role_and_label(Role::ListBox, "Insert commands")
            .is_none()
    );
    type_text(&mut harness, " /");
    assert!(
        harness
            .query_by_role_and_label(Role::ListBox, "Insert commands")
            .is_some()
    );
}

// RC-RICH-TEXT-EDITOR-8.3: the insert button's menu runs an entry at the selection and returns
// focus to the document.
#[test]
fn the_insert_button_inserts_at_the_selection() {
    let mut harness = harness(json!([paragraph("Title")]));
    focus(&mut harness);
    harness
        .get_by_role_and_label(Role::Button, "Insert")
        .click();
    harness.run();
    harness.get_by_label("Heading 2").click();
    harness.run();
    assert_eq!(content(&harness)[0]["type"], "heading");
    assert_eq!(content(&harness)[0]["attrs"]["level"], 2);
    assert!(
        harness
            .get_by_role_and_label(Role::MultilineTextInput, "Notes")
            .is_focused()
    );
}

// RC-RICH-TEXT-EDITOR-5.5: Alt+Shift+Up and Down move the block, keeping the caret in it.
#[test]
fn alt_shift_arrows_move_the_block() {
    let mut harness = harness(json!([
        paragraph("One"),
        paragraph("Two"),
        paragraph("Three")
    ]));
    focus(&mut harness);
    caret_to_end(&mut harness);
    press(
        &mut harness,
        Modifiers::ALT | Modifiers::SHIFT,
        Key::ArrowUp,
    );
    assert_eq!(texts(&harness), ["One", "Three", "Two"]);
    press(
        &mut harness,
        Modifiers::ALT | Modifiers::SHIFT,
        Key::ArrowUp,
    );
    assert_eq!(texts(&harness), ["Three", "One", "Two"]);
    // Refused at the top; the caret is still in the moved block.
    press(
        &mut harness,
        Modifiers::ALT | Modifiers::SHIFT,
        Key::ArrowUp,
    );
    type_text(&mut harness, "!");
    assert_eq!(texts(&harness), ["Three!", "One", "Two"]);
}

fn block_actions(harness: &mut Harness<'_, Page>) {
    harness
        .get_by_role_and_label(Role::Button, "Block actions")
        .click();
    harness.run();
}

// RC-RICH-TEXT-EDITOR-9.1, 9.3: with focus in the document, the handle stands at the selected
// block; its menu duplicates, moves and deletes it.
#[test]
fn the_block_menu_acts_on_its_block() {
    let mut harness = harness(json!([paragraph("One"), paragraph("Two")]));
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Block actions")
            .is_none()
    );
    focus(&mut harness);
    block_actions(&mut harness);
    harness.get_by_label("Duplicate").click();
    harness.run();
    assert_eq!(texts(&harness), ["One", "One", "Two"]);
    // The selection moved into the copy.
    type_text(&mut harness, "+");
    assert_eq!(texts(&harness), ["One", "+One", "Two"]);
    block_actions(&mut harness);
    harness.get_by_label("Move down").click();
    harness.run();
    assert_eq!(texts(&harness), ["One", "Two", "+One"]);
    block_actions(&mut harness);
    let move_down = harness.get_by_label("Move down");
    assert!(move_down.accesskit_node().is_disabled());
    harness.get_by_label("Delete").click();
    harness.run();
    assert_eq!(texts(&harness), ["One", "Two"]);
}

// RC-RICH-TEXT-EDITOR-5.5: deleting every block leaves an empty paragraph.
#[test]
fn deleting_the_whole_document_leaves_a_paragraph() {
    let mut harness = harness(json!([paragraph("Only")]));
    focus(&mut harness);
    block_actions(&mut harness);
    harness.get_by_label("Delete").click();
    harness.run();
    assert_eq!(content(&harness), json!([{ "type": "paragraph" }]));
}

// RC-RICH-TEXT-EDITOR-9.3: "Turn into" changes the block's type.
#[test]
fn turn_into_changes_the_block_type() {
    let mut harness = harness(json!([paragraph("Point")]));
    focus(&mut harness);
    block_actions(&mut harness);
    harness.get_by_label("Turn into").hover();
    harness.run();
    harness
        .get_by_role_and_label(Role::MenuItem, "Bulleted list")
        .click();
    harness.run();
    assert_eq!(content(&harness)[0]["type"], "bulletList");
}

fn drag(harness: &mut Harness<'_, Page>, from: egui::Pos2, to: egui::Pos2) {
    harness.event(Event::PointerMoved(from));
    harness.run();
    harness.event(Event::PointerButton {
        pos: from,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    harness.run();
    for step in 1..=6 {
        let at = from + (to - from) * (step as f32 / 6.0);
        harness.event(Event::PointerMoved(at));
        harness.run();
    }
    harness.event(Event::PointerButton {
        pos: to,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    harness.run();
}

// RC-RICH-TEXT-EDITOR-9.2: the grip drags its block into the gap nearest the pointer, as one
// undo step.
#[test]
fn the_grip_drags_a_block() {
    let mut harness = harness(json!([
        paragraph("One"),
        paragraph("Two"),
        paragraph("Three")
    ]));
    focus(&mut harness);
    press(&mut harness, Modifiers::COMMAND, Key::Home);
    let menu = harness
        .get_by_role_and_label(Role::Button, "Block actions")
        .rect();
    let three = harness
        .get_by_role_and_label(Role::MultilineTextInput, "Notes")
        .rect()
        .bottom()
        - 4.0;
    // The grip stands before the menu button.
    let grip = egui::pos2(menu.left() - 7.0, menu.center().y);
    drag(&mut harness, grip, egui::pos2(grip.x + 40.0, three));
    assert_eq!(texts(&harness), ["Two", "Three", "One"]);
    press(&mut harness, Modifiers::COMMAND, Key::Z);
    assert_eq!(texts(&harness), ["One", "Two", "Three"]);
}

// RC-RICH-TEXT-EDITOR-9.4: without the grip, the handle keeps only its menu.
#[test]
fn a_handle_without_its_grip_keeps_the_menu() {
    let mut harness = harness_with(json!([paragraph("One"), paragraph("Two")]), false);
    focus(&mut harness);
    press(&mut harness, Modifiers::COMMAND, Key::Home);
    let menu = harness
        .get_by_role_and_label(Role::Button, "Block actions")
        .rect();
    let below = harness
        .get_by_role_and_label(Role::MultilineTextInput, "Notes")
        .rect()
        .bottom()
        - 4.0;
    drag(
        &mut harness,
        egui::pos2(menu.left() - 2.0, menu.center().y),
        egui::pos2(menu.left() + 40.0, below),
    );
    assert_eq!(texts(&harness), ["One", "Two"]);
}

// RC-FOCUS-3.1, 3.2
#[test]
fn only_the_primary_button_drags_a_block_or_selects_text() {
    let make = || {
        let mut harness = harness(json!([
            paragraph("One"),
            paragraph("Two"),
            paragraph("Three")
        ]));
        focus(&mut harness);
        press(&mut harness, Modifiers::COMMAND, Key::Home);
        harness
    };
    super::drags::assert_only_the_primary_button_drags(
        "block",
        make,
        |harness| {
            let menu = harness
                .get_by_role_and_label(Role::Button, "Block actions")
                .rect();
            let page = harness
                .get_by_role_and_label(Role::MultilineTextInput, "Notes")
                .rect();
            let grip = egui::pos2(menu.left() - 7.0, menu.center().y);
            (grip, egui::pos2(grip.x + 40.0, page.bottom() - 4.0))
        },
        |harness| texts(harness).join(" "),
    );
    super::drags::assert_only_the_primary_button_drags(
        "text",
        make,
        |harness| {
            let page = harness
                .get_by_role_and_label(Role::MultilineTextInput, "Notes")
                .rect();
            let menu = harness
                .get_by_role_and_label(Role::Button, "Block actions")
                .rect();
            (
                egui::pos2(page.right() - 30.0, menu.center().y),
                egui::pos2(page.right() - 30.0, page.bottom() - 8.0),
            )
        },
        |harness| selected(harness).to_string(),
    );
}
