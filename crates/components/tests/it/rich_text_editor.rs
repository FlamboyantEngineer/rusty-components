//! Behaviour of the rich text editor, driven through its accessibility tree by role and label,
//! with typing, keys and focus as a user would.

use egui::{Event, ImeEvent, Key, Modifiers, Role, accesskit};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    FormatToolbar, RichTextDocument, RichTextEditor, SelectionToolbar, TextField, ValidationStatus,
};
use serde_json::{Value, json};

#[derive(Default)]
struct Page {
    doc: RichTextDocument,
    other: String,
    commits: Vec<RichTextDocument>,
    status: ValidationStatus,
    read_only: bool,
    required: bool,
    toolbars: bool,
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
            let mut editor = RichTextEditor::new("Notes", &mut page.doc)
                .placeholder("Write…")
                .read_only(page.read_only)
                .required(page.required);
            if page.toolbars {
                editor = editor
                    .toolbar(|ui, editor| FormatToolbar::new().show(ui, editor))
                    .chrome(|ui, editor| SelectionToolbar::new().show(ui, editor));
            }
            let edit = editor.show(ui);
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
    RichTextDocument::from_json(json!({ "type": "doc", "content": [{ "type": "table" }] }))
        .expect_err("a node the schema lacks is refused");
    RichTextDocument::from_json(json!({ "type": "paragraph" }))
        .expect_err("a document must start at a doc node");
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

fn with_toolbars(json: Value) -> Harness<'static, Page> {
    harness_with(Page {
        doc: doc(json),
        toolbars: true,
        ..Page::default()
    })
}

fn paragraph(text: &str) -> Value {
    json!({ "type": "doc", "content": [
        { "type": "paragraph", "content": [{ "type": "text", "text": text }] },
    ]})
}

/// The format toolbar, whose buttons the selection toolbar repeats.
fn formatting<'a>(harness: &'a Harness<'_, Page>) -> egui_kittest::Node<'a> {
    harness.get_by_role_and_label(Role::Toolbar, "Text formatting")
}

fn select_all(harness: &mut Harness<'_, Page>) {
    focus(harness);
    press(harness, Modifiers::COMMAND, Key::A);
}

// RC-RICH-TEXT-EDITOR-6.1: the format toolbar is a toolbar named "Text formatting" whose buttons
// run commands at the selection (RC-RICH-TEXT-EDITOR-5.1, 5.2); a mark's toggle is pressed while the
// selection has it, and undo is disabled with nothing to undo.
#[test]
fn the_format_toolbar_formats_the_selection() {
    let mut harness = with_toolbars(paragraph("Plant the peas"));
    harness.run();
    let _toolbar = harness.get_by_role_and_label(Role::Toolbar, "Text formatting");
    assert!(harness.get_by_label("Undo").accesskit_node().is_disabled());
    select_all(&mut harness);
    formatting(&harness).get_by_label("Bold").click();
    harness.run();
    assert_eq!(
        content(&harness)[0]["content"][0]["marks"],
        json!([{ "type": "bold" }])
    );
    assert_eq!(
        formatting(&harness)
            .get_by_label("Bold")
            .accesskit_node()
            .toggled(),
        Some(accesskit::Toggled::True)
    );
    assert!(!harness.get_by_label("Undo").accesskit_node().is_disabled());
}

// RC-RICH-TEXT-EDITOR-6.2: the block type select shows the selection's block type, and choosing
// another turns the selected blocks into it.
#[test]
fn the_block_type_select_changes_the_block() {
    let mut harness = with_toolbars(json!({ "type": "doc", "content": [
        { "type": "heading", "attrs": { "level": 2 }, "content": [{ "type": "text", "text": "Plan" }] },
    ]}));
    focus(&mut harness);
    let select = harness.get_by_label("Block type");
    assert_eq!(
        select.accesskit_node().value().as_deref(),
        Some("Heading 2")
    );
    select.click();
    harness.run();
    harness
        .get_by_role_and_label(Role::ListBoxOption, "Text")
        .click();
    harness.run();
    assert_eq!(content(&harness)[0]["type"], "paragraph");
}

// RC-RICH-TEXT-EDITOR-6.1, 5.1: the list and quote toggles wrap the selection, turn one list into
// another, and unwrap it.
#[test]
fn the_list_buttons_wrap_and_unwrap() {
    let mut harness = with_toolbars(paragraph("Peas"));
    focus(&mut harness);
    harness.get_by_label("Bulleted list").click();
    harness.run();
    assert_eq!(content(&harness)[0]["type"], "bulletList");
    harness.get_by_label("Task list").click();
    harness.run();
    assert_eq!(content(&harness)[0]["type"], "taskList");
    harness.get_by_label("Task list").click();
    harness.run();
    assert_eq!(content(&harness)[0]["type"], "paragraph");
    harness.get_by_label("Quote").click();
    harness.run();
    assert_eq!(content(&harness)[0]["type"], "blockquote");
}

// RC-RICH-TEXT-EDITOR-6.3, 5.4: the link editor links the selection to the typed address, read as a
// web address, and removes the link around the caret.
#[test]
fn the_link_editor_links_and_unlinks() {
    let mut harness = with_toolbars(paragraph("Guide"));
    select_all(&mut harness);
    formatting(&harness).get_by_label("Link").click();
    harness.run();
    harness
        .get_by_role_and_label(Role::TextInput, "Link address")
        .type_text("example.org");
    harness.run();
    press(&mut harness, Modifiers::NONE, Key::Enter);
    assert_eq!(
        content(&harness)[0]["content"][0]["marks"],
        json!([{ "type": "link", "attrs": { "href": "https://example.org" } }])
    );
    press(&mut harness, Modifiers::NONE, Key::ArrowLeft);
    formatting(&harness).get_by_label("Link").click();
    harness.run();
    harness.get_by_label("Remove link").click();
    harness.run();
    assert_eq!(content(&harness)[0]["content"][0].get("marks"), None);
}

// RC-RICH-TEXT-EDITOR-5.4: at a caret outside any link, the address goes in as linked text.
#[test]
fn a_link_at_a_caret_inserts_the_address() {
    let mut harness = with_toolbars(json!({ "type": "doc", "content": [{ "type": "paragraph" }] }));
    focus(&mut harness);
    harness.get_by_label("Link").click();
    harness.run();
    harness
        .get_by_role_and_label(Role::TextInput, "Link address")
        .type_text("name@example.org");
    harness.run();
    harness.get_by_label("Apply").click();
    harness.run();
    assert_eq!(
        content(&harness)[0]["content"][0],
        json!({ "type": "text", "text": "mailto:name@example.org",
            "marks": [{ "type": "link", "attrs": { "href": "mailto:name@example.org" } }] })
    );
}

fn tasks() -> Value {
    json!({ "type": "doc", "content": [{ "type": "taskList", "content": [
        { "type": "taskItem", "attrs": { "checked": false },
          "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Net the brassicas" }] }] },
    ]}]})
}

// RC-RICH-TEXT-EDITOR-2.3: a task's box is a checkbox named "Task done", described by the task,
// that ticks it; a read-only editor's boxes do not change.
#[test]
fn a_task_box_ticks_the_task() {
    let mut harness = harness(doc(tasks()));
    harness.run();
    let task = harness.get_by_role_and_label(Role::CheckBox, "Task done");
    assert_eq!(
        task.accesskit_node().description().as_deref(),
        Some("Net the brassicas")
    );
    task.click();
    harness.run();
    assert_eq!(content(&harness)[0]["content"][0]["attrs"]["checked"], true);

    let mut read_only = harness_with(Page {
        doc: doc(tasks()),
        read_only: true,
        ..Page::default()
    });
    read_only.run();
    read_only
        .get_by_role_and_label(Role::CheckBox, "Task done")
        .click();
    read_only.run();
    assert_eq!(
        content(&read_only)[0]["content"][0]["attrs"]["checked"],
        false
    );
}

// RC-RICH-TEXT-EDITOR-7.1: selected text shows the selection toolbar, whose buttons format it;
// RC-RICH-TEXT-EDITOR-7.2: Alt+F10 moves focus into it and Escape hides it, back in the document.
#[test]
fn the_selection_toolbar_floats_over_selected_text() {
    let mut harness = with_toolbars(paragraph("Plant the peas"));
    focus(&mut harness);
    assert!(
        harness
            .query_by_role_and_label(Role::Toolbar, "Selection formatting")
            .is_none()
    );
    press(&mut harness, Modifiers::COMMAND, Key::A);
    harness.run();
    let _toolbar = harness.get_by_role_and_label(Role::Toolbar, "Selection formatting");
    press(&mut harness, Modifiers::ALT, Key::F10);
    harness.run();
    assert!(
        harness
            .get_by_role_and_label(Role::Toolbar, "Selection formatting")
            .get_by_label("Bold")
            .accesskit_node()
            .is_focused()
    );
    press(&mut harness, Modifiers::NONE, Key::Escape);
    harness.run();
    assert!(
        harness
            .query_by_role_and_label(Role::Toolbar, "Selection formatting")
            .is_none()
    );
    assert!(
        harness
            .get_by_role_and_label(Role::MultilineTextInput, "Notes")
            .accesskit_node()
            .is_focused()
    );
}

// RC-RICH-TEXT-EDITOR-7.1, 7.2: a selection toolbar button formats the selection and sends focus
// back to the document, where Escape keeps it.
#[test]
fn a_selection_toolbar_button_returns_focus() {
    let mut harness = with_toolbars(paragraph("Plant the peas"));
    select_all(&mut harness);
    press(&mut harness, Modifiers::ALT, Key::F10);
    press(&mut harness, Modifiers::NONE, Key::Space);
    harness.run();
    assert_eq!(
        content(&harness)[0]["content"][0]["marks"],
        json!([{ "type": "bold" }])
    );
    press(&mut harness, Modifiers::NONE, Key::Escape);
    harness.run();
    assert!(
        harness
            .get_by_role_and_label(Role::MultilineTextInput, "Notes")
            .accesskit_node()
            .is_focused()
    );
}

fn compose(harness: &mut Harness<'_, Page>, text: &str) {
    harness.event(Event::Ime(ImeEvent::Preedit {
        text: text.to_owned(),
        active_range_chars: None,
    }));
    harness.run();
}

// RC-RICH-TEXT-EDITOR-3.6: focus leaving in the middle of a composition keeps the composed text
// and ends the composition, so the editor takes typing and keys again when focus returns.
#[test]
fn a_composition_ends_when_focus_leaves() {
    let mut harness = harness(RichTextDocument::empty());
    focus(&mut harness);
    type_text(&mut harness, "abc ");
    compose(&mut harness, "n");
    harness
        .get_by_role_and_label(Role::TextInput, "Other")
        .click();
    harness.run();
    focus(&mut harness);
    type_text(&mut harness, "hello");
    press(&mut harness, Modifiers::NONE, Key::Backspace);
    press(&mut harness, Modifiers::NONE, Key::Enter);
    assert_eq!(
        content(&harness),
        json!([
            { "type": "paragraph", "content": [{ "type": "text", "text": "abc nhell" }] },
            { "type": "paragraph" },
        ])
    );
}

// RC-RICH-TEXT-EDITOR-3.7: text an input method commits becomes one paragraph per line, and a line
// break alone, which its Enter key brings again, ends the composition only.
#[test]
fn a_committed_line_break_is_not_text() {
    let paragraphs = |lines: &[&str]| -> Value {
        lines
            .iter()
            .map(|line| json!({ "type": "paragraph", "content": [{ "type": "text", "text": line }] }))
            .collect()
    };
    let commit = |harness: &mut Harness<'_, Page>, text: &str| {
        harness.event(Event::Ime(ImeEvent::Commit(text.to_owned())));
        harness.run();
    };
    for composed in ["", "one"] {
        let mut harness = self::harness(RichTextDocument::empty());
        focus(&mut harness);
        type_text(&mut harness, "a ");
        if !composed.is_empty() {
            compose(&mut harness, composed);
        }
        commit(&mut harness, "one\ntwo");
        assert_eq!(
            content(&harness),
            paragraphs(&["a one", "two"]),
            "{composed}"
        );
        type_text(&mut harness, "!");
        assert_eq!(
            content(&harness),
            paragraphs(&["a one", "two!"]),
            "{composed}"
        );
    }
    let mut harness = harness(RichTextDocument::empty());
    focus(&mut harness);
    compose(&mut harness, "one");
    commit(&mut harness, "\n");
    assert_eq!(content(&harness), paragraphs(&["one"]));
    type_text(&mut harness, "!");
    assert_eq!(content(&harness), paragraphs(&["one!"]));
    // Left in the middle of a composition, the text it showed has no line break either.
    compose(&mut harness, "x\ny");
    harness
        .get_by_role_and_label(Role::TextInput, "Other")
        .click();
    harness.run();
    assert_eq!(content(&harness), paragraphs(&["one!x y"]));
}

// RC-RICH-TEXT-EDITOR-3.6: a read-only turn ends a composition too.
#[test]
fn a_composition_ends_when_the_editor_turns_read_only() {
    let mut harness = harness(RichTextDocument::empty());
    focus(&mut harness);
    compose(&mut harness, "n");
    harness.state_mut().read_only = true;
    harness.run();
    harness.state_mut().read_only = false;
    harness.run();
    focus(&mut harness);
    type_text(&mut harness, "o");
    assert_eq!(*harness.state().doc.json(), paragraph("no"));
}

// RC-RICH-TEXT-EDITOR-3.6: a press that moves the caret ends the composition and tells the input
// method; its empty commit afterwards changes nothing.
#[test]
fn a_press_ends_the_composition() {
    let mut harness = harness(RichTextDocument::empty());
    focus(&mut harness);
    type_text(&mut harness, "abc ");
    compose(&mut harness, "n");
    let rect = harness
        .get_by_role_and_label(Role::MultilineTextInput, "Notes")
        .rect();
    let at = rect.left_top() + egui::vec2(12.0, 20.0);
    let mut interrupted = false;
    harness.hover_at(at);
    harness.step();
    for pressed in [true, false] {
        harness.event(Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        harness.step();
        interrupted |= harness
            .output()
            .platform_output
            .ime
            .is_some_and(|ime| ime.should_interrupt_composition);
    }
    assert!(interrupted, "the input method is told");
    press(&mut harness, Modifiers::COMMAND, Key::A);
    harness.event(Event::Ime(ImeEvent::Commit(String::new())));
    harness.run();
    assert_eq!(*harness.state().doc.json(), paragraph("abc n"));
    press(&mut harness, Modifiers::NONE, Key::Home);
    type_text(&mut harness, "x");
    assert_eq!(*harness.state().doc.json(), paragraph("xabc n"));
}

// RC-RICH-TEXT-EDITOR-3.5: an input method's deletion around the caret (Backspace and
// corrections on an Android keyboard) deletes those characters, joining blocks where it reaches
// past the block's start.
#[test]
fn an_input_method_deletes_around_the_caret() {
    let mut harness = harness(RichTextDocument::empty());
    focus(&mut harness);
    type_text(&mut harness, "tex");
    let delete = |harness: &mut Harness<'_, Page>, before_chars, after_chars| {
        harness.event(Event::Ime(ImeEvent::DeleteSurrounding {
            before_chars,
            after_chars,
        }));
    };
    delete(&mut harness, 3, 0);
    type_text(&mut harness, "Texas é");
    assert_eq!(*harness.state().doc.json(), paragraph("Texas é"));
    delete(&mut harness, 1, 0);
    harness.run();
    assert_eq!(*harness.state().doc.json(), paragraph("Texas "));
    press(&mut harness, Modifiers::NONE, Key::ArrowLeft);
    delete(&mut harness, 1, 1);
    harness.run();
    assert_eq!(*harness.state().doc.json(), paragraph("Texa"));
    press(&mut harness, Modifiers::NONE, Key::Enter);
    delete(&mut harness, 1, 0);
    harness.run();
    assert_eq!(*harness.state().doc.json(), paragraph("Texa"));
}

// RC-RICH-TEXT-EDITOR-3.5: a deletion while composing keeps the composed text.
#[test]
fn an_input_method_deletes_around_the_composition() {
    let mut harness = harness(RichTextDocument::empty());
    focus(&mut harness);
    type_text(&mut harness, "abc");
    compose(&mut harness, "no");
    harness.event(Event::Ime(ImeEvent::DeleteSurrounding {
        before_chars: 2,
        after_chars: 0,
    }));
    harness.event(Event::Ime(ImeEvent::Commit("not".to_owned())));
    harness.run();
    assert_eq!(*harness.state().doc.json(), paragraph("anot"));
}

/// The names of the focused controls as Tab moves through two editors with toolbars.
fn tab_stops(second_read_only: bool) -> Vec<String> {
    let mut harness = Harness::new_ui_state(
        move |ui, (one, two): &mut (RichTextDocument, RichTextDocument)| {
            let _before = ui.button("before");
            for (label, value, read_only) in [("One", one, false), ("Two", two, second_read_only)] {
                RichTextEditor::new(label, value)
                    .read_only(read_only)
                    .toolbar(|ui, editor| FormatToolbar::new().show(ui, editor))
                    .show(ui);
            }
            let _after = ui.button("after");
        },
        (RichTextDocument::empty(), RichTextDocument::empty()),
    );
    let mut stops = Vec::new();
    for _ in 0..40 {
        harness.key_press(Key::Tab);
        harness.run();
        let focused = harness
            .root()
            .children_recursive()
            .find(egui_kittest::Node::is_focused);
        stops.push(focused.map_or_else(String::new, |node| {
            node.accesskit_node().label().unwrap_or_default()
        }));
    }
    stops
}

// RC-RICH-TEXT-EDITOR-6.2: two editors with toolbars in one place are two sets of controls: Tab
// reaches each one's, also beside a read-only editor.
#[test]
fn tab_reaches_every_editor_with_a_toolbar() {
    for read_only in [false, true] {
        let stops = tab_stops(read_only);
        for name in ["before", "Block type", "One", "Two", "after"] {
            assert!(
                stops.iter().any(|stop| stop == name),
                "{name} with read_only {read_only}: {stops:?}"
            );
        }
        let selects = stops
            .iter()
            .take_while(|stop| *stop != "after")
            .filter(|stop| *stop == "Block type")
            .count();
        assert_eq!(selects, if read_only { 1 } else { 2 }, "{stops:?}");
    }
}

// RC-RICH-TEXT-EDITOR-6.1: the format toolbar is one Tab stop before its document, at the control
// that had focus last; Left and Right walk its controls.
#[test]
fn the_format_toolbar_is_one_tab_stop() {
    let mut harness = harness_with(Page {
        toolbars: true,
        ..Page::default()
    });
    let none = Modifiers::NONE;
    let mut seen = Vec::new();
    for (modifiers, key) in [
        (none, Key::Tab),
        (none, Key::ArrowRight),
        (none, Key::ArrowRight),
        (none, Key::Tab),
        (Modifiers::SHIFT, Key::Tab),
        (none, Key::ArrowLeft),
        (none, Key::ArrowLeft),
    ] {
        press(&mut harness, modifiers, key);
        let focused = harness
            .root()
            .children_recursive()
            .find(egui_kittest::Node::is_focused);
        seen.push(focused.and_then(|node| node.accesskit_node().label()));
    }
    let seen: Vec<&str> = seen
        .iter()
        .map(|name| name.as_deref().unwrap_or(""))
        .collect();
    assert_eq!(
        seen,
        [
            "Block type",
            "Bold",
            "Italic",
            "Notes",
            "Italic",
            "Bold",
            "Block type"
        ]
    );
}

// RC-RICH-TEXT-EDITOR-6.1, RC-SHORTCUT-1.2: a tool's tooltip names the keys of the platform, which
// are the ones that run it.
#[test]
fn a_tools_tooltip_names_the_platforms_keys() {
    use egui::os::OperatingSystem;
    for (os, modifiers) in [
        (
            OperatingSystem::Mac,
            Modifiers::MAC_CMD | Modifiers::COMMAND,
        ),
        (
            OperatingSystem::Windows,
            Modifiers::CTRL | Modifiers::COMMAND,
        ),
    ] {
        let mut harness = Harness::new_ui_state(
            move |ui, page: &mut Page| {
                ui.ctx().set_os(os);
                let _ = RichTextEditor::new("Notes", &mut page.doc)
                    .toolbar(|ui, editor| FormatToolbar::new().show(ui, editor))
                    .show(ui);
            },
            Page::default(),
        );
        focus(&mut harness);
        type_text(&mut harness, "word");
        press(&mut harness, modifiers, Key::A);
        press(&mut harness, modifiers, Key::B);
        assert_eq!(
            content(&harness)[0]["content"][0]["marks"][0]["type"],
            "bold"
        );
        press(&mut harness, Modifiers::NONE, Key::ArrowRight);
        harness.get_by_label("Bold").hover();
        harness.run_steps(20);
        let bold = egui::KeyboardShortcut::new(Modifiers::COMMAND, Key::B);
        let bold = harness.ctx.format_shortcut(&bold);
        assert_eq!(bold.contains("Ctrl"), os == OperatingSystem::Windows);
        assert!(
            harness.query_by_label(&format!("Bold ({bold})")).is_some(),
            "{bold}"
        );
    }
}

/// A document of one paragraph for each text.
fn paragraphs(texts: &[&str]) -> RichTextDocument {
    let content: Vec<Value> = texts
        .iter()
        .map(|text| json!({ "type": "paragraph", "content": [{ "type": "text", "text": text }] }))
        .collect();
    doc(json!({ "type": "doc", "content": content }))
}

// RC-RICH-TEXT-EDITOR-4.2: a document changed from outside keeps the caret where the reader
// writes: in another block than the changed one, before it, after it and in the changed text.
#[test]
fn an_outside_change_keeps_the_caret() {
    for (after, typed) in [
        (vec!["first", "SECOND"], vec!["fiYrst", "SECOND"]),
        (
            vec!["new", "first", "second"],
            vec!["new", "fiYrst", "second"],
        ),
        (vec!["first"], vec!["fiYrst"]),
        (
            vec!["first and more", "second"],
            vec!["fiYrst and more", "second"],
        ),
        (vec!["very first", "second"], vec!["very fiYrst", "second"]),
    ] {
        let mut harness = harness(paragraphs(&["first", "second"]));
        focus(&mut harness);
        press(&mut harness, Modifiers::COMMAND, Key::Home);
        for _ in 0..2 {
            press(&mut harness, Modifiers::NONE, Key::ArrowRight);
        }
        harness.state_mut().doc = paragraphs(&after);
        harness.run();
        type_text(&mut harness, "Y");
        assert_eq!(harness.state().doc, paragraphs(&typed));
        for _ in 0..2 {
            press(&mut harness, Modifiers::COMMAND, Key::Z);
        }
        assert_eq!(harness.state().doc, paragraphs(&["first", "second"]));
    }
}

// RC-RICH-TEXT-EDITOR-7.2: the toolbar dismissed with Escape stays hidden while the selected text
// scrolls, and comes back for another selection.
#[test]
fn a_dismissed_selection_toolbar_stays_hidden_while_the_text_scrolls() {
    let texts: Vec<String> = (0..60).map(|at| format!("Paragraph {at}")).collect();
    let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
    let mut harness = Harness::new_ui_state(
        |ui, notes: &mut RichTextDocument| {
            let _ = RichTextEditor::new("Notes", notes)
                .max_height(300.0)
                .chrome(|ui, editor| SelectionToolbar::new().show(ui, editor))
                .show(ui);
        },
        paragraphs(&texts),
    );
    let shown = |harness: &Harness<'_, RichTextDocument>| {
        harness
            .query_by_role_and_label(Role::Toolbar, "Selection formatting")
            .is_some()
    };
    let text = harness.get_by_role_and_label(Role::MultilineTextInput, "Notes");
    text.focus();
    let over = text.rect().center();
    harness.run();
    for _ in 0..3 {
        harness.key_press_modifiers(Modifiers::NONE, Key::ArrowDown);
        harness.run();
    }
    harness.key_press_modifiers(Modifiers::SHIFT, Key::ArrowRight);
    harness.run();
    harness.run();
    assert!(shown(&harness));
    harness.key_press_modifiers(Modifiers::ALT, Key::F10);
    harness.run();
    harness.key_press(Key::Escape);
    harness.run();
    assert!(!shown(&harness));
    harness.event(Event::PointerMoved(over));
    harness.event(Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -20.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    });
    harness.run();
    harness.run();
    assert!(!shown(&harness), "the same selection, scrolled");
    harness.key_press_modifiers(Modifiers::SHIFT, Key::ArrowRight);
    harness.run();
    harness.run();
    assert!(shown(&harness), "another selection");
}
