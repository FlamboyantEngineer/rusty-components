//! Behaviour of the rich text editor, driven through its accessibility tree by role and label,
//! with typing, keys and focus as a user would.

use egui::{Key, Modifiers, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{RichTextDocument, RichTextEditor, TextField, ValidationStatus};
use serde_json::{Value, json};

#[derive(Default)]
struct Page {
    doc: RichTextDocument,
    other: String,
    commits: Vec<RichTextDocument>,
    status: ValidationStatus,
    read_only: bool,
    required: bool,
}

fn harness(doc: RichTextDocument) -> Harness<'static, Page> {
    harness_with(Page {
        doc,
        ..Page::default()
    })
}

fn harness_with(page: Page) -> Harness<'static, Page> {
    Harness::new_ui_state(
        |ui, page: &mut Page| {
            let edit = RichTextEditor::new("Notes", &mut page.doc)
                .placeholder("Write…")
                .read_only(page.read_only)
                .required(page.required)
                .show(ui);
            if let Some(committed) = edit.committed {
                page.commits.push(committed);
            }
            page.status = edit.validation.status;
            let _ = TextField::new("Other", &mut page.other).show(ui);
        },
        page,
    )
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

fn doc(json: Value) -> RichTextDocument {
    RichTextDocument::from_json(json).expect("the schema reads it")
}

fn content(harness: &Harness<'_, Page>) -> Value {
    harness.state().doc.json()["content"].clone()
}

// RC-RICH-TEXT-EDITOR-1.1: the document is a multi-line text box named by the field label, whose
// value is its text; RC-RICH-TEXT-EDITOR-1.4: it names its placeholder.
#[test]
fn the_document_is_a_labelled_multiline_text_box() {
    let harness = harness(doc(json!({ "type": "doc", "content": [
        { "type": "paragraph", "content": [{ "type": "text", "text": "Hello" }] },
    ]})));
    let node = harness.get_by_role_and_label(Role::MultilineTextInput, "Notes");
    assert_eq!(node.accesskit_node().value().as_deref(), Some("Hello"));
    assert_eq!(node.accesskit_node().placeholder(), Some("Write…"));
}

// RC-RICH-TEXT-EDITOR-1.3: typing reports the document as ProseMirror JSON, without the engine's
// block ids.
#[test]
fn typing_reports_prosemirror_json() {
    let mut harness = harness(RichTextDocument::empty());
    focus(&mut harness);
    type_text(&mut harness, "Hello");
    assert_eq!(
        content(&harness),
        json!([{ "type": "paragraph", "content": [{ "type": "text", "text": "Hello" }] }])
    );
}

// RC-RICH-TEXT-EDITOR-3.1: shortcuts format the selection.
#[test]
fn shortcuts_format_the_selection() {
    let mut harness = harness(RichTextDocument::empty());
    focus(&mut harness);
    type_text(&mut harness, "bold");
    press(&mut harness, Modifiers::COMMAND, Key::A);
    press(&mut harness, Modifiers::COMMAND, Key::B);
    assert_eq!(
        content(&harness),
        json!([{ "type": "paragraph", "content": [
            { "type": "text", "text": "bold", "marks": [{ "type": "bold" }] },
        ]}])
    );
}

// RC-RICH-TEXT-EDITOR-3.2: Markdown shortcuts at the start of a block make headings and lists.
#[test]
fn markdown_shortcuts_make_headings_and_lists() {
    let mut harness = harness(RichTextDocument::empty());
    focus(&mut harness);
    type_text(&mut harness, "## Plan");
    press(&mut harness, Modifiers::NONE, Key::Enter);
    type_text(&mut harness, "- first");
    let content = content(&harness);
    assert_eq!(content[0]["type"], "heading");
    assert_eq!(content[0]["attrs"]["level"], 2);
    assert_eq!(content[0]["content"][0]["text"], "Plan");
    assert_eq!(content[1]["type"], "bulletList");
    assert_eq!(
        content[1]["content"][0]["content"][0]["content"][0]["text"],
        "first"
    );
}

// RC-RICH-TEXT-EDITOR-3.3: Enter splits the block.
#[test]
fn enter_splits_the_block() {
    let mut harness = harness(RichTextDocument::empty());
    focus(&mut harness);
    type_text(&mut harness, "one");
    press(&mut harness, Modifiers::NONE, Key::Enter);
    type_text(&mut harness, "two");
    assert_eq!(
        content(&harness),
        json!([
            { "type": "paragraph", "content": [{ "type": "text", "text": "one" }] },
            { "type": "paragraph", "content": [{ "type": "text", "text": "two" }] },
        ])
    );
}

// RC-RICH-TEXT-EDITOR-3.4: undo steps back through the edits.
#[test]
fn undo_steps_back() {
    let mut harness = harness(RichTextDocument::empty());
    focus(&mut harness);
    type_text(&mut harness, "draft");
    press(&mut harness, Modifiers::COMMAND, Key::Z);
    assert!(harness.state().doc.is_empty());
}

// RC-RICH-TEXT-EDITOR-4.2: a value changed from outside replaces the document as one undo step,
// so undo brings the earlier document back; focus leaving the field commits.
#[test]
fn outside_changes_are_one_undo_step_and_blur_commits() {
    let mut harness = harness(RichTextDocument::empty());
    focus(&mut harness);
    type_text(&mut harness, "mine");
    harness.state_mut().doc = doc(json!({ "type": "doc", "content": [
        { "type": "paragraph", "content": [{ "type": "text", "text": "theirs" }] },
    ]}));
    harness.run();
    let node = harness.get_by_role_and_label(Role::MultilineTextInput, "Notes");
    assert_eq!(node.accesskit_node().value().as_deref(), Some("theirs"));
    focus(&mut harness);
    press(&mut harness, Modifiers::COMMAND, Key::Z);
    assert_eq!(content(&harness)[0]["content"][0]["text"], "mine");

    harness
        .get_by_role_and_label(Role::TextInput, "Other")
        .focus();
    harness.run();
    assert_eq!(harness.state().commits.len(), 1);
    assert_eq!(
        harness.state().commits[0].json()["content"][0]["content"][0]["text"],
        "mine"
    );
}

// RC-RICH-TEXT-EDITOR-4.1: a read-only editor refuses edits; a required one is invalid while
// its document is only structure.
#[test]
fn read_only_refuses_edits_and_required_needs_content() {
    let mut harness = harness_with(Page {
        read_only: true,
        required: true,
        doc: doc(json!({ "type": "doc", "content": [
            { "type": "paragraph", "content": [{ "type": "text", "text": "  " }] },
            { "type": "bulletList", "content": [{ "type": "listItem", "content": [{ "type": "paragraph" }] }] },
        ]})),
        ..Page::default()
    });
    focus(&mut harness);
    type_text(&mut harness, "nope");
    press(&mut harness, Modifiers::NONE, Key::Enter);
    assert!(harness.state().doc.is_empty());
    assert_eq!(harness.state().status, ValidationStatus::Invalid);
    let node = harness.get_by_role_and_label(Role::MultilineTextInput, "Notes");
    assert!(node.accesskit_node().is_read_only());
}

// RC-RICH-TEXT-EDITOR-2.1: a document the schema cannot read is refused.
#[test]
fn unreadable_documents_are_refused() {
    assert!(
        RichTextDocument::from_json(json!({ "type": "doc", "content": [{ "type": "table" }] }))
            .is_err()
    );
    assert!(RichTextDocument::from_json(json!({ "type": "paragraph" })).is_err());
}

// RC-RICH-TEXT-EDITOR-3.5: a press in the document focuses it and puts the caret there.
#[test]
fn a_press_focuses_the_document() {
    let mut harness = harness(doc(json!({ "type": "doc", "content": [
        { "type": "paragraph", "content": [{ "type": "text", "text": "Hello" }] },
    ]})));
    harness
        .get_by_role_and_label(Role::MultilineTextInput, "Notes")
        .click();
    harness.run();
    assert!(
        harness
            .get_by_role_and_label(Role::MultilineTextInput, "Notes")
            .is_focused()
    );
    type_text(&mut harness, "!");
    assert_eq!(
        content(&harness)[0]["content"][0]["text"]
            .as_str()
            .map(|t| t.contains('!')),
        Some(true)
    );
}
