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

use super::support::{Drive as _, primary, wheel_event};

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

pub(super) fn focus<S>(harness: &mut Harness<'_, S>) {
    harness.focus(Role::MultilineTextInput, "Notes").run();
}

pub(super) fn type_text<S>(harness: &mut Harness<'_, S>, text: &str) {
    harness
        .type_in(Role::MultilineTextInput, "Notes", text)
        .run();
}

pub(super) fn press<S>(harness: &mut Harness<'_, S>, modifiers: Modifiers, key: Key) {
    harness.press_with(modifiers, key).run();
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
    // AccessKit tells it of an empty document only.
    let node = node.accesskit_node();
    assert_eq!(node.data().placeholder(), Some("Write…"));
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

    harness.focus(Role::TextInput, "Other").run();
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
    harness.click(Role::MultilineTextInput, "Notes").run();
    assert!(harness.has_focus(Role::MultilineTextInput, "Notes"));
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
    harness.click(Role::ListBoxOption, "Text").run();
    assert_eq!(content(&harness)[0]["type"], "paragraph");
}

// RC-RICH-TEXT-EDITOR-6.1, 5.1: the list and quote toggles wrap the selection, turn one list into
// another, and unwrap it.
#[test]
fn the_list_buttons_wrap_and_unwrap() {
    let mut harness = with_toolbars(paragraph("Peas"));
    focus(&mut harness);
    harness.click_label("Bulleted list").run();
    assert_eq!(content(&harness)[0]["type"], "bulletList");
    harness.click_label("Task list").run();
    assert_eq!(content(&harness)[0]["type"], "taskList");
    harness.click_label("Task list").run();
    assert_eq!(content(&harness)[0]["type"], "paragraph");
    harness.click_label("Quote").run();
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
        .type_in(Role::TextInput, "Link address", "example.org")
        .run();
    press(&mut harness, Modifiers::NONE, Key::Enter);
    assert_eq!(
        content(&harness)[0]["content"][0]["marks"],
        json!([{ "type": "link", "attrs": { "href": "https://example.org" } }])
    );
    press(&mut harness, Modifiers::NONE, Key::ArrowLeft);
    formatting(&harness).get_by_label("Link").click();
    harness.run();
    harness.click_label("Remove link").run();
    assert_eq!(content(&harness)[0]["content"][0].get("marks"), None);
}

// RC-RICH-TEXT-EDITOR-5.4: at a caret outside any link, the address goes in as linked text.
#[test]
fn a_link_at_a_caret_inserts_the_address() {
    let mut harness = with_toolbars(json!({ "type": "doc", "content": [{ "type": "paragraph" }] }));
    focus(&mut harness);
    harness.click_label("Link").run();
    harness
        .type_in(Role::TextInput, "Link address", "name@example.org")
        .run();
    harness.click_label("Apply").run();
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
    read_only.click(Role::CheckBox, "Task done").run();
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
    assert!(!harness.shows(Role::Toolbar, "Selection formatting"));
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
    assert!(!harness.shows(Role::Toolbar, "Selection formatting"));
    assert!(harness.has_focus(Role::MultilineTextInput, "Notes"));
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
    assert!(harness.has_focus(Role::MultilineTextInput, "Notes"));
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
    harness.click(Role::TextInput, "Other").run();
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
    harness.click(Role::TextInput, "Other").run();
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
    let rect = harness.rect_of(Role::MultilineTextInput, "Notes");
    let at = rect.left_top() + egui::vec2(12.0, 20.0);
    let mut interrupted = false;
    harness.hover_at(at);
    harness.step();
    for pressed in [true, false] {
        harness.event(primary(at, pressed));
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
        harness.press(Key::Tab).run();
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
        assert!(harness.shows_label(&format!("Bold ({bold})")), "{bold}");
    }
}

/// An editor whose toolbar holds the caller's own "Shout" control and whose chrome holds the
/// selection toolbar and a "Make bold" control of its own.
fn own_controls(json: Value) -> Harness<'static, Page> {
    let mut harness = Harness::new_ui_state(
        |ui, page: &mut Page| {
            let _ = RichTextEditor::new("Notes", &mut page.doc)
                .toolbar(|ui, editor| {
                    if ui.add(rusty_components::Button::new("Shout")).clicked() {
                        editor.run(rusty_components::RichTextCommand::InsertText {
                            text: "!".to_owned(),
                        });
                    }
                })
                .chrome(|ui, editor| {
                    SelectionToolbar::new().show(ui, editor);
                    if ui.add(rusty_components::Button::new("Make bold")).clicked() {
                        editor.run(rusty_components::RichTextCommand::ToggleMark {
                            mark: "bold".to_owned(),
                        });
                    }
                })
                .show(ui);
        },
        Page {
            doc: doc(json),
            ..Page::default()
        },
    );
    harness.run();
    harness
}

// RC-RICH-TEXT-EDITOR-1.5: `toolbar` draws a row above the document, padded 4 by 6 with a border
// below, and `chrome` draws after the document.
#[test]
fn the_toolbar_row_sits_above_and_the_chrome_below() {
    let harness = own_controls(paragraph("Plant the peas"));
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let shout = harness.rect_of(Role::Button, "Shout");
    let document = harness.rect_of(Role::MultilineTextInput, "Notes");
    let bold = harness.rect_of(Role::Button, "Make bold");
    assert!(shout.bottom() < document.top(), "{shout:?} {document:?}");
    assert!(bold.top() >= document.bottom(), "{bold:?} {document:?}");
    let rule = harness
        .output()
        .shapes
        .iter()
        .find_map(|clipped| {
            if let egui::Shape::LineSegment { points, stroke } = &clipped.shape
                && stroke.color == theme.border()
                && (points[0].y - points[1].y).abs() < 0.01
                && points[0].y > shout.bottom()
                && points[0].y <= document.top()
            {
                Some((points[0].y, points[0].x.min(points[1].x)))
            } else {
                None
            }
        })
        .expect("a border under the toolbar row");
    let (rule, left) = rule;
    assert!(
        (rule - shout.bottom() - 4.0).abs() < 0.5,
        "4 px under: {rule} {shout:?}"
    );
    assert!(
        (shout.left() - left - 6.0).abs() < 0.5,
        "6 px in from the row's start: {shout:?} {left}"
    );
}

// RC-RICH-TEXT-EDITOR-5.3: a caller's own controls drive the editor through the controller in
// `toolbar` or `chrome`, beside the toolbars.
#[test]
fn own_controls_drive_the_editor() {
    let mut harness = own_controls(paragraph("Plant the peas"));
    focus(&mut harness);
    press(&mut harness, Modifiers::NONE, Key::End);
    harness.click(Role::Button, "Shout").run();
    assert_eq!(
        content(&harness)[0]["content"],
        json!([{ "type": "text", "text": "Plant the peas!" }]),
        "the caller's toolbar control inserts at the caret"
    );
    select_all(&mut harness);
    harness.click(Role::Button, "Make bold").run();
    assert_eq!(
        content(&harness)[0]["content"][0]["marks"],
        json!([{ "type": "bold" }]),
        "the caller's chrome control formats the selection"
    );
}

/// A paragraph's text in letters only, so it paints as one run: "Paragraph ab".
fn name(n: usize) -> String {
    let letter = |k: usize| char::from(b'a' + u8::try_from(k % 26).unwrap_or(0));
    format!("Paragraph {}{}", letter(n / 26), letter(n))
}

fn numbered_paragraphs(count: usize) -> RichTextDocument {
    let content: Vec<Value> = (0..count)
        .map(|n| json!({ "type": "paragraph", "content": [{ "type": "text", "text": name(n) }] }))
        .collect();
    doc(json!({ "type": "doc", "content": content }))
}

/// An editor of `count` paragraphs: bounded by `max_height`, or in a page that scrolls 300 tall.
fn long_editor(count: usize, max_height: Option<f32>) -> Harness<'static, Page> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(600.0, 400.0))
        .build_ui_state(
            move |ui, page: &mut Page| {
                egui::ScrollArea::vertical()
                    .id_salt("page")
                    .max_height(300.0)
                    .show(ui, |ui| {
                        let mut editor = RichTextEditor::new("Notes", &mut page.doc);
                        if let Some(height) = max_height {
                            editor = editor.max_height(height);
                        }
                        let _ = editor.show(ui);
                    });
            },
            Page {
                doc: numbered_paragraphs(count),
                ..Page::default()
            },
        );
    harness.run();
    harness
}

/// The paragraphs painted this frame, top to bottom, each line's words joined, with where they
/// stand.
fn painted_paragraphs(harness: &Harness<'_, Page>) -> Vec<(String, egui::Rect)> {
    let mut words = crate::drawing::painted_texts(harness);
    words.sort_by(|a, b| {
        (a.rect.top(), a.rect.left())
            .partial_cmp(&(b.rect.top(), b.rect.left()))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut lines: Vec<(String, egui::Rect)> = Vec::new();
    for word in words {
        match lines.last_mut() {
            Some((text, rect)) if (rect.top() - word.rect.top()).abs() < 1.0 => {
                text.push_str(&word.text);
                *rect = rect.union(word.rect);
            }
            Some(_) | None => lines.push((word.text, word.rect)),
        }
    }
    lines.retain(|(text, _)| text.starts_with("Paragraph "));
    lines
}

fn wheel_at(harness: &mut Harness<'_, Page>, at: egui::Pos2, delta: f32) {
    harness.hover_at(at);
    harness.event(wheel_event(egui::vec2(0.0, delta)));
    harness.run();
}

// RC-RICH-TEXT-EDITOR-12.1: `max_height` bounds the document: past it the document scrolls
// inside the frame with the wheel and keeps the caret in view, under an overlay thumb; without it
// the field grows, and an enclosing scroll area keeps the caret in view.
#[test]
fn a_bounded_document_scrolls_inside_its_frame() {
    let mut harness = long_editor(40, Some(160.0));
    let field = harness.rect_of(Role::MultilineTextInput, "Notes");
    assert!(field.height() <= 161.0, "bounded: {field:?}");
    let first = painted_paragraphs(&harness);
    wheel_at(&mut harness, field.center(), -60.0);
    let scrolled = painted_paragraphs(&harness);
    let top = |painted: &[(String, egui::Rect)]| painted.first().map(|(text, _)| text.clone());
    assert_ne!(
        top(&first),
        top(&scrolled),
        "the wheel scrolls inside: {scrolled:?}"
    );
    assert_eq!(
        harness.rect_of(Role::MultilineTextInput, "Notes"),
        field,
        "the frame stays"
    );
    focus(&mut harness);
    press(&mut harness, Modifiers::COMMAND, Key::End);
    let last = painted_paragraphs(&harness)
        .into_iter()
        .find(|(text, _)| *text == name(39))
        .expect("the caret's paragraph comes into view");
    assert!(field.contains_rect(last.1), "{last:?} in {field:?}");
    let thumb = harness.output().shapes.iter().any(|clipped| {
        matches!(&clipped.shape, egui::Shape::Rect(rect)
            if rect.rect.width() <= 10.0 && rect.rect.height() > 4.0 && rect.rect.right() <= field.right() + 0.5 && rect.rect.right() > field.right() - 12.0)
    });
    assert!(thumb, "an overlay thumb along the frame's edge");

    let mut grown = long_editor(40, None);
    let field = grown.rect_of(Role::MultilineTextInput, "Notes");
    assert!(field.height() > 400.0, "grows with its document: {field:?}");
    focus(&mut grown);
    press(&mut grown, Modifiers::COMMAND, Key::End);
    grown.run();
    let last = painted_paragraphs(&grown)
        .into_iter()
        .find(|(text, _)| *text == name(39))
        .expect("the page scrolled the caret in");
    assert!(last.1.bottom() <= 8.0 + 300.0 + 0.5, "{last:?}");
}

// RC-RICH-TEXT-EDITOR-1.6: only the part of the document in view is laid out and drawn; blocks
// out of view keep estimated heights until they scroll in.
#[test]
fn only_the_part_in_view_is_drawn() {
    let mut harness = long_editor(300, None);
    let drawn = painted_paragraphs(&harness);
    assert!(
        !drawn.is_empty() && drawn.len() < 40,
        "the part in view: {}",
        drawn.len()
    );
    let field = harness.rect_of(Role::MultilineTextInput, "Notes");
    assert!(
        field.height() > 300.0 * 10.0,
        "the rest keeps an estimated height: {field:?}"
    );
    let first = drawn.first().map(|(text, _)| text.clone());
    for _ in 0..5 {
        wheel_at(&mut harness, egui::pos2(300.0, 150.0), -400.0);
    }
    let later = painted_paragraphs(&harness);
    assert!(!later.is_empty() && later.len() < 40, "{}", later.len());
    assert_ne!(
        later.first().map(|(text, _)| text.clone()),
        first,
        "scrolled in"
    );
}

fn word<'a>(painted: &'a [crate::drawing::Painted], text: &str) -> &'a crate::drawing::Painted {
    painted
        .iter()
        .find(|run| run.text.contains(text))
        .unwrap_or_else(|| panic!("{text} is painted"))
}

/// Whether a horizontal line of `color` runs across `rect` at `share` of its height or below it
/// (an underline, or a strike through the middle).
fn line_across(
    harness: &Harness<'_, Page>,
    rect: egui::Rect,
    color: egui::Color32,
    share: f32,
) -> bool {
    let from = rect.top() + rect.height() * (share - 0.25);
    let to = rect.bottom() + 3.0;
    harness.output().shapes.iter().any(|clipped| {
        let line = match &clipped.shape {
            egui::Shape::LineSegment { points, stroke } if stroke.color == color => {
                Some(egui::Rect::from_two_pos(points[0], points[1]))
            }
            egui::Shape::Rect(drawn) if drawn.fill == color => Some(drawn.rect),
            egui::Shape::Noop
            | egui::Shape::Vec(_)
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
            | egui::Shape::Clear(_) => None,
        };
        line.is_some_and(|line| {
            line.height() < 2.5
                && line.center().y >= from
                && line.center().y <= to
                && line.left() <= rect.left() + 1.0
                && line.right() >= rect.right() - 1.0
        })
    })
}

// RC-RICH-TEXT-EDITOR-1.2: the document draws in the engine's look: lines 1.55 tall, headings at
// 1.6, 1.3 and 1.1 times the body size, quotes muted, code in the mono face at 0.9 times, links in
// the accent ink underlined, a 1-point strong divider, and done tasks muted and struck.
#[test]
fn the_document_draws_in_the_editors_look() {
    let text = |text: &str| json!({ "type": "text", "text": text });
    let mut harness = Harness::builder()
        .with_size(egui::vec2(600.0, 900.0))
        .build_ui_state(
            |ui, page: &mut Page| {
                let _ = RichTextEditor::new("Notes", &mut page.doc).show(ui);
            },
            Page {
                doc: doc(json!({ "type": "doc", "content": [
                    { "type": "heading", "attrs": { "level": 1 }, "content": [text("Garden")] },
                    { "type": "heading", "attrs": { "level": 2 }, "content": [text("Beds")] },
                    { "type": "heading", "attrs": { "level": 3 }, "content": [text("Paths")] },
                    { "type": "paragraph", "content": [
                        text("Water "),
                        { "type": "text", "text": "daily", "marks": [{ "type": "code" }] },
                        text(" and read "),
                        { "type": "text", "text": "notes", "marks": [{ "type": "link", "attrs": { "href": "https://example.com" } }] },
                    ]},
                    { "type": "paragraph", "content": [text("Mulch")] },
                    { "type": "blockquote", "content": [{ "type": "paragraph", "content": [text("Quietly")] }] },
                    { "type": "horizontalRule" },
                    { "type": "paragraph", "content": [text("Under")] },
                    { "type": "bulletList", "content": [
                        { "type": "listItem", "content": [{ "type": "paragraph", "content": [text("Rake")] }] },
                    ]},
                    { "type": "codeBlock", "content": [text("let beds = 4;")] },
                    { "type": "heading", "attrs": { "level": 2 }, "content": [text("Tools")] },
                    { "type": "taskList", "content": [
                        { "type": "taskItem", "attrs": { "checked": true },
                          "content": [{ "type": "paragraph", "content": [text("Dig")] }] },
                    ]},
                ]})),
                ..Page::default()
            },
        );
    harness.run();
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let painted = crate::drawing::painted_texts(&harness);
    let body = word(&painted, "Water");
    let size = body.format.font_id.size;
    for (heading, scale) in [("Garden", 1.6), ("Beds", 1.3), ("Paths", 1.1)] {
        let drawn = word(&painted, heading).format.font_id.size;
        assert!(
            (drawn - size * scale).abs() < 0.05,
            "{heading}: {drawn} for {size}"
        );
    }
    // Lines 1.55 tall, then the paragraph's 0.6em margin.
    let pitch = word(&painted, "Mulch").rect.top() - body.rect.top();
    assert!(
        (pitch - size * (1.55 + 0.6)).abs() < 0.6,
        "paragraphs step {pitch} for {size}"
    );
    let code = word(&painted, "daily");
    assert!(
        format!("{:?}", code.format.font_id.family).contains("Mono"),
        "{:?}",
        code.format
    );
    assert!(
        (code.format.font_id.size - size * 0.9).abs() < 0.05,
        "{:?}",
        code.format
    );
    let link = word(&painted, "notes");
    assert_eq!(link.color, theme.accent_ink(), "{:?}", link.format);
    assert!(
        link.format.underline.width > 0.0 || line_across(&harness, link.rect, link.color, 0.7),
        "the link is underlined"
    );
    assert_eq!(word(&painted, "Quietly").color, theme.muted());
    let done = word(&painted, "Dig");
    assert_eq!(done.color, theme.muted());
    assert!(
        done.format.strikethrough.width > 0.0 || line_across(&harness, done.rect, done.color, 0.5),
        "the done task is struck"
    );
    let strong = theme.border_strong();
    let near = |what: &str, found: f32, expected: f32| {
        assert!(
            (found - expected).abs() < 0.6,
            "{what}: {found} for {expected}"
        );
    };
    // Boxes as they stand: a line's words are painted in the middle of its height.
    let row = |word: &str, height: f32| {
        let center = self::word(&painted, word).rect.center().y;
        (center - height / 2.0, center + height / 2.0)
    };
    let text_row = size * 1.55;
    let start = body.rect.left();
    // The quote: its 3 px bar in the border color, its text 12 px after it.
    let quiet = word(&painted, "Quietly");
    let bars = crate::drawing::painted_rects(&harness.output().shapes);
    let bar = bars
        .iter()
        .find(|bar| {
            bar.fill == theme.border()
                && bar.rect.width() < 6.0
                && bar.rect.y_range().contains(quiet.rect.center().y)
        })
        .expect("the quote's bar");
    near("the bar's width", bar.rect.width(), 3.0);
    near(
        "the quote's text",
        quiet.rect.left() - bar.rect.right(),
        12.0,
    );
    // The list: 1.5 em in.
    near(
        "the list's text",
        word(&painted, "Rake").rect.left() - start,
        1.5 * size,
    );
    // The code block: a bordered box 10 by 8 px around its text, at 0.9 em.
    let code = word(&painted, "let");
    near("the code's size", code.format.font_id.size, 0.9 * size);
    let code_box = bars
        .iter()
        .find(|code_box| {
            code_box.fill == theme.surface()
                && code_box.rect.contains_rect(code.rect)
                && code_box.rect.width() > 300.0
        })
        .expect("the code block's box");
    near(
        "the code's inset",
        code.rect.left() - code_box.rect.left(),
        10.0,
    );
    let (top, bottom) = row("let", 0.9 * text_row);
    near("over the code", top - code_box.rect.top(), 8.0);
    near("under the code", code_box.rect.bottom() - bottom, 8.0);
    assert!(
        crate::drawing::rings_in(&harness.output().shapes, theme.border())
            .iter()
            .any(
                |(ring, width)| (ring.size() - code_box.rect.size()).length() < 2.5
                    && (width - 1.0).abs() < 0.01
            ),
        "the code block's border"
    );
    // A heading: its own em over it.
    let (tools, _) = row("Tools", 1.3 * size * 1.25);
    near(
        "over the heading",
        tools - code_box.rect.bottom(),
        1.3 * size,
    );
    // The divider: 12 px on both sides.
    let rule = harness
        .output()
        .shapes
        .iter()
        .find_map(|clipped| {
            let bounds = clipped.shape.visual_bounding_rect();
            let between = quiet.rect.bottom()..word(&painted, "Under").rect.top();
            (bounds.width() > 100.0
                && bounds.height() <= 2.0
                && between.contains(&bounds.center().y))
            .then_some(bounds.center().y)
        })
        .expect("the divider");
    near("over the divider", rule - row("Quietly", text_row).1, 12.5);
    near("under the divider", row("Under", text_row).0 - rule, 12.5);
    let divider = harness
        .output()
        .shapes
        .iter()
        .any(|clipped| match &clipped.shape {
            egui::Shape::Rect(rect) => {
                rect.fill == strong
                    && (rect.rect.height() - 1.0).abs() < 0.01
                    && rect.rect.width() > 100.0
            }
            egui::Shape::LineSegment { stroke, .. } => {
                stroke.color == strong && (stroke.width - 1.0).abs() < 0.01
            }
            egui::Shape::Noop
            | egui::Shape::Vec(_)
            | egui::Shape::Circle(_)
            | egui::Shape::Ellipse(_)
            | egui::Shape::Path(_)
            | egui::Shape::Text(_)
            | egui::Shape::Mesh(_)
            | egui::Shape::QuadraticBezier(_)
            | egui::Shape::CubicBezier(_)
            | egui::Shape::Callback(_)
            | egui::Shape::Band(_)
            | egui::Shape::Clear(_) => false,
        });
    assert!(divider, "a 1-point strong divider");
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
        harness.shows(Role::Toolbar, "Selection formatting")
    };
    let text = harness.get_by_role_and_label(Role::MultilineTextInput, "Notes");
    text.focus();
    let over = text.rect().center();
    harness.run();
    for _ in 0..3 {
        harness.press_with(Modifiers::NONE, Key::ArrowDown).run();
    }
    harness.press_with(Modifiers::SHIFT, Key::ArrowRight).run();
    harness.run();
    assert!(shown(&harness));
    harness.press_with(Modifiers::ALT, Key::F10).run();
    harness.press(Key::Escape).run();
    assert!(!shown(&harness));
    harness.event(Event::PointerMoved(over));
    harness.event(wheel_event(egui::vec2(0.0, -20.0)));
    harness.run();
    harness.run();
    assert!(!shown(&harness), "the same selection, scrolled");
    harness.press_with(Modifiers::SHIFT, Key::ArrowRight).run();
    harness.run();
    assert!(shown(&harness), "another selection");
}

/// What a braille display or a screen reader has of the editor: its text, by line, and the
/// characters the selection holds or the caret's place in them.
fn read_out(harness: &Harness<'_, Page>) -> (Vec<String>, Option<(usize, String)>) {
    let node = harness.get_by_role_and_label(Role::MultilineTextInput, "Notes");
    let node = node.accesskit_node();
    let lines = node
        .children()
        .filter(|child| child.role() == Role::TextRun)
        .map(|child| child.data().value().unwrap_or_default().to_owned())
        .collect();
    let selected = node.text_selection().map(|range| {
        let mut before = node.document_range();
        before.set_end(range.start());
        (before.text().chars().count(), range.text())
    });
    (lines, selected)
}

// RC-RICH-TEXT-EDITOR-1.7: the lines in view, the caret and the selection are told as text runs
// with a place for each character.
#[test]
fn the_text_the_caret_and_the_selection_are_told() {
    let mut harness = harness(doc(json!({ "type": "doc", "content": [
        { "type": "paragraph", "content": [
            { "type": "text", "text": "Rye " },
            { "type": "text", "text": "brød", "marks": [{ "type": "bold" }] },
        ] },
        { "type": "paragraph" },
        { "type": "bulletList", "content": [{ "type": "listItem", "content": [
            { "type": "paragraph", "content": [{ "type": "text", "text": "Salt" }] },
        ] }] },
    ]})));
    focus(&mut harness);
    press(&mut harness, Modifiers::COMMAND, Key::Home);
    let (lines, selected) = read_out(&harness);
    assert_eq!(lines, ["Rye brød\n", "\n", "Salt"], "without the bullet");
    assert_eq!(selected, Some((0, String::new())));
    for _ in 0..7 {
        press(&mut harness, Modifiers::NONE, Key::ArrowRight);
    }
    assert_eq!(read_out(&harness).1, Some((7, String::new())));
    press(&mut harness, Modifiers::NONE, Key::ArrowDown);
    assert_eq!(
        read_out(&harness).1,
        Some((9, String::new())),
        "the empty line"
    );
    press(&mut harness, Modifiers::COMMAND, Key::A);
    assert_eq!(
        read_out(&harness).1,
        Some((0, "Rye brød\n\nSalt".to_owned()))
    );

    let node = harness.get_by_role_and_label(Role::MultilineTextInput, "Notes");
    let first = node.accesskit_node().children().next().expect("a line");
    let (line, frame) = (first.bounding_box().expect("its place"), node.rect());
    assert!(line.x0 >= f64::from(frame.left()) && line.x1 <= f64::from(frame.right()));
    let widths = first.data().character_widths().expect("widths");
    assert_eq!(widths.len(), 9, "eight letters and the break");
    assert!(widths[..8].iter().all(|width| *width > 1.0), "{widths:?}");
    let last = first.data().character_positions().expect("places")[7] + widths[7];
    assert!((f64::from(last) - (line.x1 - line.x0)).abs() < 0.5);
}

// RC-RICH-TEXT-EDITOR-1.7: a placeholder is no text of the document.
#[test]
fn a_placeholder_is_not_told_as_text() {
    let mut harness = harness(RichTextDocument::empty());
    focus(&mut harness);
    assert_eq!(
        read_out(&harness),
        (vec![String::new()], Some((0, String::new())))
    );
}

// RC-RICH-TEXT-EDITOR-1.7: a dictation program's text takes the selection's place, unless the
// document is read-only.
#[test]
fn dictated_text_replaces_the_selection() {
    for read_only in [false, true] {
        let mut harness = harness_with(Page {
            doc: doc(json!({ "type": "doc", "content": [
                { "type": "paragraph", "content": [{ "type": "text", "text": "Hello" }] },
            ]})),
            read_only,
            ..Page::default()
        });
        focus(&mut harness);
        press(&mut harness, Modifiers::COMMAND, Key::A);
        let (target_node, target_tree) = harness
            .get_by_role_and_label(Role::MultilineTextInput, "Notes")
            .accesskit_node()
            .locate();
        harness.event(Event::AccessKitActionRequest(accesskit::ActionRequest {
            action: accesskit::Action::ReplaceSelectedText,
            target_tree,
            target_node,
            data: Some(accesskit::ActionData::Value("Good day".into())),
        }));
        harness.run();
        let text = if read_only { "Hello" } else { "Good day" };
        assert_eq!(content(&harness)[0]["content"][0]["text"], text);
    }
}

// RC-RICH-TEXT-EDITOR-1.2: the bullets of nested lists draw as a disc, a circle and a square, which
// no font needs to have.
#[test]
fn nested_bullets_draw_as_shapes() {
    let item = |text: &str, nested: Option<serde_json::Value>| {
        let text = json!({ "type": "paragraph", "content": [{ "type": "text", "text": text }] });
        let content: Vec<serde_json::Value> = [text].into_iter().chain(nested).collect();
        let item = json!({ "type": "listItem", "content": content });
        json!({ "type": "bulletList", "content": [item] })
    };
    let list = item("one", Some(item("two", Some(item("three", None)))));
    let mut harness = harness(doc(json!({ "type": "doc", "content": [list] })));
    harness.run();
    let field = harness.rect_of(Role::MultilineTextInput, "Notes");
    let mut drawn = Vec::new();
    for clipped in &harness.output().shapes {
        if let egui::Shape::Circle(circle) = &clipped.shape
            && field.contains(circle.center)
        {
            let filled = circle.fill != egui::Color32::TRANSPARENT;
            drawn.push((circle.center.x, if filled { "disc" } else { "circle" }));
        } else if let egui::Shape::Rect(square) = &clipped.shape
            && square.rect.size() == egui::Vec2::splat(4.5)
        {
            drawn.push((square.rect.center().x, "square"));
        }
    }
    drawn.sort_by(|a, b| a.0.total_cmp(&b.0));
    let kinds: Vec<&str> = drawn.iter().map(|(_, kind)| *kind).collect();
    assert_eq!(kinds, ["disc", "circle", "square"]);
}
