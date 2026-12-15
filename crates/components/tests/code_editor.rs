//! Behaviour of the code editor, driven through its accessibility tree by role and label, with
//! keys and typing as a user would.

use egui::{Event, Key, Modifiers, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{CodeEditor, Input};

#[derive(Default)]
struct Source {
    text: String,
    other: String,
    changes: usize,
    submitted: Vec<String>,
    selection: Option<std::ops::Range<usize>>,
}

fn harness(
    text: &str,
    build: impl Fn(CodeEditor<'_>) -> CodeEditor<'_> + 'static,
) -> Harness<'static, Source> {
    Harness::new_ui_state(
        move |ui, source: &mut Source| {
            let response = build(CodeEditor::new(&mut source.text).label("Source")).show(ui);
            if response.changed {
                source.changes += 1;
            }
            source.submitted.extend(response.submitted);
            source.selection = response.selection;
            ui.add(Input::new(&mut source.other).label("Other"));
        },
        Source {
            text: text.to_owned(),
            ..Source::default()
        },
    )
}

fn multiline() -> impl Fn(CodeEditor<'_>) -> CodeEditor<'_> + 'static {
    |editor| editor.indent_with_tab(true).auto_close_brackets(true)
}

/// Focuses the editor with the caret at the end of its source.
fn focus(harness: &mut Harness<'_, Source>, role: Role) {
    harness.get_by_role_and_label(role, "Source").focus();
    harness.run();
    harness.key_press_modifiers(Modifiers::COMMAND, Key::End);
    harness.run();
}

fn type_text(harness: &mut Harness<'_, Source>, text: &str) {
    for c in text.chars() {
        harness.event(Event::Text(c.to_string()));
        harness.run();
    }
}

// RC-CODE-EDITOR-1.1: the text area is named by its label; typing edits the source and reports
// a change.
#[test]
fn typing_edits_the_source() {
    let mut harness = harness("", |editor| editor);
    focus(&mut harness, Role::MultilineTextInput);
    type_text(&mut harness, "let a");
    assert_eq!(harness.state().text, "let a");
    assert!(harness.state().changes > 0);
}

// RC-CODE-EDITOR-1.1: imported CRLF and CR read as LF.
#[test]
fn imported_line_breaks_read_as_line_feeds() {
    let mut harness = harness("a\r\nb\rc", |editor| editor);
    harness.run();
    assert_eq!(harness.state().text, "a\nb\nc");
}

// RC-CODE-EDITOR-6.2: Enter keeps the indentation, goes a level in after an opener and moves the
// matching closer to a line of its own.
#[test]
fn enter_keeps_the_indentation() {
    let mut harness = harness("  if (x) {}", multiline());
    focus(&mut harness, Role::MultilineTextInput);
    harness.key_press(Key::ArrowLeft);
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().text, "  if (x) {\n    \n  }");
    type_text(&mut harness, "y");
    assert_eq!(harness.state().text, "  if (x) {\n    y\n  }");
}

// RC-CODE-EDITOR-6.3: Tab indents and Shift+Tab outdents while focus stays; after Escape, Tab
// leaves the editor.
#[test]
fn tab_indents_until_escape() {
    let mut harness = harness("a", multiline());
    focus(&mut harness, Role::MultilineTextInput);
    harness.key_press(Key::Home);
    harness.run();
    harness.key_press(Key::Tab);
    harness.run();
    assert_eq!(harness.state().text, "  a");
    assert!(
        harness
            .get_by_role_and_label(Role::MultilineTextInput, "Source")
            .is_focused()
    );
    harness.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
    harness.run();
    assert_eq!(harness.state().text, "a");
    harness.key_press(Key::Escape);
    harness.run();
    harness.key_press(Key::Tab);
    harness.run();
    harness.run();
    assert_eq!(harness.state().text, "a");
    assert!(harness.get_by_label("Other").is_focused());
}

// RC-CODE-EDITOR-6.3: without indent_with_tab, Tab moves focus and inserts nothing.
#[test]
fn tab_moves_focus_by_default() {
    let mut harness = harness("a", |editor| editor);
    focus(&mut harness, Role::MultilineTextInput);
    harness.key_press(Key::Tab);
    harness.run();
    harness.run();
    assert_eq!(harness.state().text, "a");
    assert!(harness.get_by_label("Other").is_focused());
}

// RC-CODE-EDITOR-6.4: brackets and quotes close themselves, the inserted closer is stepped over,
// and Backspace in an empty pair deletes both.
#[test]
fn pairs_close_and_step_over() {
    let mut harness = harness("", multiline());
    focus(&mut harness, Role::MultilineTextInput);
    type_text(&mut harness, "f(\"a");
    assert_eq!(harness.state().text, "f(\"a\")");
    type_text(&mut harness, "\")");
    assert_eq!(harness.state().text, "f(\"a\")");
    assert_eq!(harness.state().selection, Some(6..6));
    type_text(&mut harness, " [");
    assert_eq!(harness.state().text, "f(\"a\") []");
    harness.key_press(Key::Backspace);
    harness.run();
    assert_eq!(harness.state().text, "f(\"a\") ");
}

// RC-CODE-EDITOR-6.4: a quote after a word character goes in alone; a closer the editor did not
// insert is typed, not stepped over.
#[test]
fn pairs_respect_words_and_foreign_closers() {
    let mut harness = harness("it)", multiline());
    focus(&mut harness, Role::MultilineTextInput);
    harness.key_press(Key::ArrowLeft);
    harness.run();
    type_text(&mut harness, "'");
    assert_eq!(harness.state().text, "it')");
    type_text(&mut harness, ")");
    assert_eq!(harness.state().text, "it'))");
}

// RC-CODE-EDITOR-1.7, 1.9: a single-line editor inserts no line break; Enter submits.
#[test]
fn single_line_enter_submits() {
    let mut harness = harness("a = 1", |editor| editor.multiline(false).submits(true));
    focus(&mut harness, Role::TextInput);
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().text, "a = 1");
    assert_eq!(harness.state().submitted, ["a = 1"]);
}

// RC-CODE-EDITOR-1.7: a paste with line breaks goes in as spaces.
#[test]
fn single_line_pastes_join_lines() {
    let mut harness = harness("", |editor| editor.multiline(false));
    focus(&mut harness, Role::TextInput);
    harness.event(Event::Paste("a\nb".to_owned()));
    harness.run();
    assert_eq!(harness.state().text, "a b");
}

// RC-CODE-EDITOR-1.9: Ctrl+Enter submits a multiline editor without a line break; Shift+Enter
// never submits.
#[test]
fn command_enter_submits_multiline() {
    let mut harness = harness("x", |editor| editor.submits(true));
    focus(&mut harness, Role::MultilineTextInput);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Enter);
    harness.run();
    assert_eq!(harness.state().submitted, ["x"]);
    assert_eq!(harness.state().text, "x");
}

// RC-CODE-EDITOR-1.6: a read-only editor refuses edits and never submits.
#[test]
fn read_only_refuses_edits() {
    let mut harness = harness("x", |editor| editor.read_only(true).submits(true));
    focus(&mut harness, Role::MultilineTextInput);
    type_text(&mut harness, "y");
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Enter);
    harness.run();
    assert_eq!(harness.state().text, "x");
    assert_eq!(harness.state().submitted, Vec::<String>::new());
    assert!(
        harness
            .get_by_role_and_label(Role::MultilineTextInput, "Source")
            .accesskit_node()
            .is_read_only()
    );
}

// RC-CODE-EDITOR-3.2: an invalid editor marks its text area invalid.
#[test]
fn invalid_marks_the_text_area() {
    let harness = harness("x", |editor| editor.invalid(true));
    let node = harness.get_by_role_and_label(Role::MultilineTextInput, "Source");
    assert!(node.accesskit_node().data().invalid().is_some());
}

// RC-CODE-EDITOR-6.1: the editor's own edits undo one at a time.
#[test]
fn editor_edits_undo() {
    let mut harness = harness("", multiline());
    focus(&mut harness, Role::MultilineTextInput);
    type_text(&mut harness, "(");
    assert_eq!(harness.state().text, "()");
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run();
    assert_eq!(harness.state().text, "");
}
