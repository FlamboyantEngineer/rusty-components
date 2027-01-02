//! Behaviour of the code editor, driven through its accessibility tree by role and label, with
//! keys and typing as a user would.

use std::sync::Arc;

use egui::{Event, Key, Modifiers, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    CodeDiagnostic, CodeEditor, CodeResize, Completion, CompletionAnswer, CompletionRequest, Input,
};

use super::drawing::{painted_rects, painted_texts, paths, rects, texts};
use super::support::{
    Drive as _, drag, names_of, page_of, primary, type_letters, wheel_event, window, window_of,
};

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
    page_of(
        Source {
            text: text.to_owned(),
            ..Source::default()
        },
        move |ui, source| {
            let response = build(CodeEditor::new(&mut source.text).label("Source")).show(ui);
            if response.changed {
                source.changes += 1;
            }
            source.submitted.extend(response.submitted);
            source.selection = response.selection;
            ui.add(Input::new(&mut source.other).label("Other"));
        },
    )
}

fn multiline() -> impl Fn(CodeEditor<'_>) -> CodeEditor<'_> + 'static {
    |editor| editor.indent_with_tab(true).auto_close_brackets(true)
}

/// Focuses the editor with the caret at the end of its source.
fn focus(harness: &mut Harness<'_, Source>, role: Role) {
    harness.focus(role, "Source").run();
    harness.press_with(Modifiers::COMMAND, Key::End).run();
}

// RC-CODE-EDITOR-1.1: the text area is named by its label; typing edits the source and reports
// a change.
#[test]
fn typing_edits_the_source() {
    let mut harness = harness("", |editor| editor);
    focus(&mut harness, Role::MultilineTextInput);
    type_letters(&mut harness, "let a");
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
    harness.press(Key::ArrowLeft).run();
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().text, "  if (x) {\n    \n  }");
    type_letters(&mut harness, "y");
    assert_eq!(harness.state().text, "  if (x) {\n    y\n  }");
}

// RC-CODE-EDITOR-6.3: Tab indents and Shift+Tab outdents while focus stays; after Escape, Tab
// leaves the editor.
#[test]
fn tab_indents_until_escape() {
    let mut harness = harness("a", multiline());
    focus(&mut harness, Role::MultilineTextInput);
    harness.press(Key::Home).run();
    harness.press(Key::Tab).run();
    assert_eq!(harness.state().text, "  a");
    assert!(harness.has_focus(Role::MultilineTextInput, "Source"));
    harness.press_with(Modifiers::SHIFT, Key::Tab).run();
    assert_eq!(harness.state().text, "a");
    harness.press(Key::Escape).run();
    harness.press(Key::Tab).run();
    harness.run();
    assert_eq!(harness.state().text, "a");
    assert!(harness.get_by_label("Other").is_focused());
}

// RC-CODE-EDITOR-6.3: without indent_with_tab, Tab moves focus and inserts nothing.
#[test]
fn tab_moves_focus_by_default() {
    let mut harness = harness("a", |editor| editor);
    focus(&mut harness, Role::MultilineTextInput);
    harness.press(Key::Tab).run();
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
    type_letters(&mut harness, "f(\"a");
    assert_eq!(harness.state().text, "f(\"a\")");
    type_letters(&mut harness, "\")");
    assert_eq!(harness.state().text, "f(\"a\")");
    assert_eq!(harness.state().selection, Some(6..6));
    type_letters(&mut harness, " [");
    assert_eq!(harness.state().text, "f(\"a\") []");
    harness.press(Key::Backspace).run();
    assert_eq!(harness.state().text, "f(\"a\") ");
}

// RC-CODE-EDITOR-6.4: a quote after a word character goes in alone; a closer the editor did not
// insert is typed, not stepped over.
#[test]
fn pairs_respect_words_and_foreign_closers() {
    let mut harness = harness("it)", multiline());
    focus(&mut harness, Role::MultilineTextInput);
    harness.press(Key::ArrowLeft).run();
    type_letters(&mut harness, "'");
    assert_eq!(harness.state().text, "it')");
    type_letters(&mut harness, ")");
    assert_eq!(harness.state().text, "it'))");
}

// RC-CODE-EDITOR-1.7, 1.9: a single-line editor inserts no line break; Enter submits.
#[test]
fn single_line_enter_submits() {
    let mut harness = harness("a = 1", |editor| editor.multiline(false).submits(true));
    focus(&mut harness, Role::TextInput);
    harness.press(Key::Enter).run();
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
    harness.press_with(Modifiers::COMMAND, Key::Enter).run();
    assert_eq!(harness.state().submitted, ["x"]);
    assert_eq!(harness.state().text, "x");
}

// RC-CODE-EDITOR-1.6: a read-only editor refuses edits and never submits.
#[test]
fn read_only_refuses_edits() {
    let mut harness = harness("x", |editor| editor.read_only(true).submits(true));
    focus(&mut harness, Role::MultilineTextInput);
    type_letters(&mut harness, "y");
    harness.press_with(Modifiers::COMMAND, Key::Enter).run();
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
    assert!(harness.is_invalid(Role::MultilineTextInput, "Source"));
}

// RC-CODE-EDITOR-6.1: the editor's own edits undo one at a time.
#[test]
fn editor_edits_undo() {
    let mut harness = harness("", multiline());
    focus(&mut harness, Role::MultilineTextInput);
    type_letters(&mut harness, "(");
    assert_eq!(harness.state().text, "()");
    harness.press_with(Modifiers::COMMAND, Key::Z).run();
    assert_eq!(harness.state().text, "");
}

const PROBLEMS: &str = "let a = 1;\nlet b = c;\nlet d = e;\n";

/// An error at `c` (line 2) and a warning at `e` (line 3) of [`PROBLEMS`].
fn problems() -> &'static [CodeDiagnostic] {
    Box::leak(Box::new([
        CodeDiagnostic::error(2, "Unknown name c").column(9),
        CodeDiagnostic::warning(3, "Unused e").column(9),
    ]))
}

/// An editor that marks `diagnostics` in its source without listing them.
fn marked(
    diagnostics: &'static [CodeDiagnostic],
) -> impl Fn(CodeEditor<'_>) -> CodeEditor<'_> + 'static {
    move |editor| editor.diagnostics(diagnostics).list_diagnostics(false)
}

fn status(harness: &Harness<'_, Source>) -> String {
    harness
        .get_by_role(Role::Status)
        .accesskit_node()
        .label()
        .unwrap_or_default()
}

// RC-CODE-EDITOR-3.1, 3.2: the problems are listed below the source; an error marks the text
// area invalid.
#[test]
fn diagnostics_are_listed_and_invalidate() {
    let diagnostics = problems();
    let mut harness = harness(PROBLEMS, move |editor| editor.diagnostics(diagnostics));
    harness.run();
    assert!(harness.shows_label("2:9 Unknown name c"));
    assert!(harness.shows_label("3:9 Unused e"));
    assert!(harness.is_invalid(Role::MultilineTextInput, "Source"));
}

// RC-CODE-EDITOR-3.1, 3.2: warnings alone leave the editor valid; list_diagnostics(false) drops
// the list.
#[test]
fn warnings_leave_the_editor_valid() {
    let diagnostics: &'static [CodeDiagnostic] =
        Box::leak(Box::new([CodeDiagnostic::warning(3, "Unused e").column(9)]));
    let mut harness = harness(PROBLEMS, marked(diagnostics));
    harness.run();
    assert!(!harness.shows_label("3:9 Unused e"));
    assert!(!harness.is_invalid(Role::MultilineTextInput, "Source"));
}

// RC-CODE-EDITOR-3.4, 3.5: F8 selects the next marked word after the caret, wrapping, Shift+F8
// the previous one, and the status reads the problem out.
#[test]
fn f8_steps_through_problems() {
    let mut harness = harness(PROBLEMS, marked(problems()));
    focus(&mut harness, Role::MultilineTextInput);
    harness.press(Key::F8).run();
    assert_eq!(harness.state().selection, Some(19..20));
    assert_eq!(status(&harness), "Unknown name c");
    harness.press(Key::F8).run();
    assert_eq!(harness.state().selection, Some(30..31));
    assert_eq!(status(&harness), "Unused e");
    harness.press_with(Modifiers::SHIFT, Key::F8).run();
    assert_eq!(harness.state().selection, Some(19..20));
}

// RC-CODE-EDITOR-3.6: F8 shows the problem's tip; Escape closes it and goes no further, so the
// text area keeps focus.
#[test]
fn escape_closes_the_tip() {
    let mut harness = harness(PROBLEMS, marked(problems()));
    focus(&mut harness, Role::MultilineTextInput);
    harness.press(Key::F8).run();
    let tip = harness.get_by_role(Role::Tooltip);
    assert!(tip.query_by_label("Unknown name c").is_some());
    harness.press(Key::Escape).run();
    assert!(harness.query_by_role(Role::Tooltip).is_none());
    assert!(harness.has_focus(Role::MultilineTextInput, "Source"));
}

// RC-CODE-EDITOR-3.6: an edit closes the tip.
#[test]
fn an_edit_closes_the_tip() {
    let mut harness = harness(PROBLEMS, marked(problems()));
    focus(&mut harness, Role::MultilineTextInput);
    harness.press(Key::F8).run();
    assert!(harness.query_by_role(Role::Tooltip).is_some());
    type_letters(&mut harness, "x");
    assert!(harness.query_by_role(Role::Tooltip).is_none());
}

fn searchable() -> impl Fn(CodeEditor<'_>) -> CodeEditor<'_> + 'static {
    |editor| editor.allows_search(true)
}

const FRUIT: &str = "apple pear\nApple plum\nAPPLE";

// RC-CODE-EDITOR-7.1, 7.2: Ctrl+F opens the find box seeded with a one-line selection; the count
// reads the current match of the total and Enter moves on, wrapping.
#[test]
fn ctrl_f_finds_the_selection() {
    let mut harness = harness(FRUIT, searchable());
    harness.focus(Role::MultilineTextInput, "Source").run();
    harness.key_press_modifiers(Modifiers::CTRL, Key::Home);
    harness.key_press_modifiers(Modifiers::SHIFT, Key::ArrowRight);
    harness.key_press_modifiers(Modifiers::SHIFT, Key::ArrowRight);
    harness.key_press_modifiers(Modifiers::SHIFT, Key::ArrowRight);
    harness.key_press_modifiers(Modifiers::SHIFT, Key::ArrowRight);
    harness.press_with(Modifiers::SHIFT, Key::ArrowRight).run();
    harness.press_with(Modifiers::COMMAND, Key::F).run();
    harness.run();
    let find = harness.get_by_role_and_label(Role::SearchInput, "Find");
    assert!(find.is_focused());
    assert_eq!(find.accesskit_node().value().as_deref(), Some("apple"));
    assert!(harness.shows_label("1 of 3"));
    harness.press(Key::Enter).run();
    assert!(harness.shows_label("2 of 3"));
    harness.key_press_modifiers(Modifiers::SHIFT, Key::Enter);
    harness.press_with(Modifiers::SHIFT, Key::Enter).run();
    assert!(harness.shows_label("3 of 3"));
}

/// Opens the find row and types `query` into its find box.
fn open_find(harness: &mut Harness<'_, Source>, query: &str) {
    harness.focus(Role::MultilineTextInput, "Source").run();
    harness.key_press_modifiers(Modifiers::CTRL, Key::Home);
    harness.press_with(Modifiers::COMMAND, Key::F).run();
    harness.run();
    type_letters(harness, query);
}

// RC-CODE-EDITOR-7.3: Replace takes the current match and moves on; Replace all replaces the rest
// in one edit, and focus moves to the find box when no match is left.
#[test]
fn replace_and_replace_all() {
    let mut harness = harness(FRUIT, searchable());
    open_find(&mut harness, "apple");
    harness.focus(Role::TextInput, "Replace with").run();
    type_letters(&mut harness, "fig");
    harness.click(Role::Button, "Replace").run();
    assert_eq!(harness.state().text, "fig pear\nApple plum\nAPPLE");
    assert!(harness.shows_label("1 of 2"));
    harness.click(Role::Button, "Replace all").run();
    harness.run();
    assert_eq!(harness.state().text, "fig pear\nfig plum\nfig");
    assert!(harness.has_focus(Role::SearchInput, "Find"));
    // One undo step takes the whole Replace all back.
    harness.focus(Role::MultilineTextInput, "Source").run();
    harness.press_with(Modifiers::COMMAND, Key::Z).run();
    assert_eq!(harness.state().text, "fig pear\nApple plum\nAPPLE");
}

// RC-CODE-EDITOR-7.3: a read-only editor finds but offers no replacing.
#[test]
fn read_only_finds_without_replacing() {
    let mut harness = harness(FRUIT, |editor| editor.allows_search(true).read_only(true));
    open_find(&mut harness, "plum");
    assert!(harness.shows_label("1 of 1"));
    assert!(!harness.shows_label("Replace with"));
}

// RC-CODE-EDITOR-7.4: Escape closes the row and gives focus back with the current match selected.
#[test]
fn escape_closes_the_find_row() {
    let mut harness = harness(FRUIT, searchable());
    open_find(&mut harness, "plum");
    harness.press(Key::Escape).run();
    harness.run();
    assert!(harness.query_by_role(Role::SearchInput).is_none());
    assert!(harness.has_focus(Role::MultilineTextInput, "Source"));
    assert_eq!(harness.state().selection, Some(17..21));
}

/// Words to complete: two that start with "to", one whose word starts with it, and a snippet.
fn vocabulary() -> &'static [Completion] {
    Box::leak(Box::new([
        Completion::new("total").kind("variable"),
        Completion::new("toggle")
            .kind("function")
            .description("Flips a flag"),
        Completion::new("rowTotal").kind("field"),
        Completion::new("forOf")
            .kind("snippet")
            .insert_text("for (const ${item} of ${items}) {\n  ${}\n}"),
    ]))
}

fn completing() -> impl Fn(CodeEditor<'_>) -> CodeEditor<'_> + 'static {
    let words = vocabulary();
    move |editor| editor.completions(words)
}

fn active_option(harness: &Harness<'_, Source>) -> Option<String> {
    harness
        .query_all_by_role(Role::ListBoxOption)
        .find(|node| node.accesskit_node().data().is_selected() == Some(true))
        .and_then(|node| node.accesskit_node().label())
}

// RC-CODE-EDITOR-4.1, 4.2: typing opens the list of matches, prefixes before word starts, with
// the first one active.
#[test]
fn typing_opens_the_matches() {
    let mut harness = harness("", completing());
    focus(&mut harness, Role::MultilineTextInput);
    type_letters(&mut harness, "to");
    harness.run();
    assert!(harness.shows(Role::ListBox, "Suggestions"));
    assert_eq!(
        names_of(&harness, Role::ListBoxOption),
        ["total", "toggle Flips a flag", "rowTotal"]
    );
    assert_eq!(active_option(&harness).as_deref(), Some("total"));
}

// RC-CODE-EDITOR-4.3, 4.4: the arrows move the active option, wrapping, and Enter inserts it in
// place of the word, closing the list.
#[test]
fn arrows_and_enter_insert() {
    let mut harness = harness("let a = ", completing());
    focus(&mut harness, Role::MultilineTextInput);
    type_letters(&mut harness, "to");
    harness.run();
    harness.press(Key::ArrowUp).run();
    assert_eq!(active_option(&harness).as_deref(), Some("rowTotal"));
    harness.key_press(Key::ArrowDown);
    harness.press(Key::ArrowDown).run();
    assert_eq!(
        active_option(&harness).as_deref(),
        Some("toggle Flips a flag")
    );
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().text, "let a = toggle");
    assert!(harness.query_by_role(Role::ListBox).is_none());
    assert_eq!(harness.state().selection, Some(14..14));
}

// RC-CODE-EDITOR-4.3: Escape closes the list until the next edit; Ctrl+Space opens every
// completion for an empty word.
#[test]
fn escape_and_ctrl_space() {
    let mut harness = harness("", completing());
    focus(&mut harness, Role::MultilineTextInput);
    type_letters(&mut harness, "to");
    harness.run();
    harness.press(Key::Escape).run();
    assert!(harness.query_by_role(Role::ListBox).is_none());
    assert!(harness.has_focus(Role::MultilineTextInput, "Source"));
    type_letters(&mut harness, "t");
    harness.run();
    assert_eq!(
        names_of(&harness, Role::ListBoxOption),
        ["total", "rowTotal"]
    );
    type_letters(&mut harness, " ");
    harness.run();
    assert!(harness.query_by_role(Role::ListBox).is_none());
    harness.press_with(Modifiers::CTRL, Key::Space).run();
    assert_eq!(names_of(&harness, Role::ListBoxOption).len(), 4);
}

// RC-CODE-EDITOR-4.3: without indent_with_tab, Tab shows the list after Escape, the next Tab
// inserts, and the one after that leaves.
#[test]
fn tab_shows_then_inserts_then_leaves() {
    let mut harness = harness("", completing());
    focus(&mut harness, Role::MultilineTextInput);
    type_letters(&mut harness, "rowT");
    harness.run();
    harness.press(Key::Escape).run();
    harness.press(Key::Tab).run();
    assert_eq!(names_of(&harness, Role::ListBoxOption), ["rowTotal"]);
    harness.press(Key::Tab).run();
    assert_eq!(harness.state().text, "rowTotal");
    harness.press(Key::Tab).run();
    assert!(harness.get_by_label("Other").is_focused());
}

// RC-CODE-EDITOR-4.3: pressing an option inserts it and keeps focus in the text area.
#[test]
fn pressing_an_option_inserts_it() {
    let mut harness = harness("", completing());
    focus(&mut harness, Role::MultilineTextInput);
    type_letters(&mut harness, "to");
    harness.run();
    harness.click(Role::ListBoxOption, "rowTotal").run();
    harness.run();
    assert_eq!(harness.state().text, "rowTotal");
    assert!(harness.has_focus(Role::MultilineTextInput, "Source"));
}

// RC-CODE-EDITOR-4.8: a snippet goes in indented like its line with its first field selected;
// Tab steps through the fields (moved along by typing in one) and then to the end, and the next
// Tab leaves.
#[test]
fn snippets_step_through_fields() {
    let mut harness = harness("  ", completing());
    focus(&mut harness, Role::MultilineTextInput);
    type_letters(&mut harness, "forO");
    harness.run();
    harness.press(Key::Enter).run();
    assert_eq!(
        harness.state().text,
        "  for (const item of items) {\n    \n  }"
    );
    assert_eq!(harness.state().selection, Some(13..17));
    type_letters(&mut harness, "x");
    harness.press(Key::Tab).run();
    assert_eq!(harness.state().selection, Some(18..23));
    harness.press(Key::Tab).run();
    assert_eq!(harness.state().selection, Some(31..31));
    harness.press_with(Modifiers::SHIFT, Key::Tab).run();
    assert_eq!(harness.state().selection, Some(18..23));
    harness.press(Key::Tab).run();
    harness.press(Key::Tab).run();
    assert_eq!(harness.state().selection, Some(35..35));
    harness.press(Key::Tab).run();
    assert!(harness.get_by_label("Other").is_focused());
}

fn mentions(request: &CompletionRequest<'_>) -> Option<CompletionAnswer> {
    let at = request.value[..request.caret].rfind('@')?;
    let typed = &request.value[at + 1..request.caret];
    let options = ["ada", "grace"]
        .into_iter()
        .filter(|name| name.starts_with(typed))
        .map(|name| Completion::new(format!("@{name}")))
        .collect();
    Some(CompletionAnswer::new(options).from(at).filter(false))
}

// RC-CODE-EDITOR-4.6: a source answers its options and the text they replace.
#[test]
fn a_source_names_what_it_replaces() {
    let mut harness = harness("ask ", |editor| editor.completion_source(&mentions));
    focus(&mut harness, Role::MultilineTextInput);
    type_letters(&mut harness, "@g");
    harness.run();
    assert_eq!(names_of(&harness, Role::ListBoxOption), ["@grace"]);
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().text, "ask @grace");
}

// RC-CODE-EDITOR-1.11: a source replaced from outside closes the tip, whose place was in the
// source before.
#[test]
fn a_source_from_outside_closes_the_tip() {
    let diagnostics: &'static [CodeDiagnostic] =
        Box::leak(Box::new([CodeDiagnostic::error(1, "Unknown name")]));
    let mut harness = harness(" x = 1", marked(diagnostics));
    focus(&mut harness, Role::MultilineTextInput);
    harness.press(Key::F8).run();
    assert!(harness.query_by_role(Role::Tooltip).is_some());
    harness.state_mut().text = "é = 1".to_owned();
    harness.run();
    assert!(harness.query_by_role(Role::Tooltip).is_none());
}

// RC-CODE-EDITOR-1.11, 4.4: an edit made while the pointer holds an option closes the list.
#[test]
fn an_edit_while_an_option_is_held_closes_the_list() {
    let mut harness = harness("é", completing());
    focus(&mut harness, Role::MultilineTextInput);
    harness.press_with(Modifiers::COMMAND, Key::Home).run();
    type_letters(&mut harness, "t");
    harness.run();
    let option = harness.rect_of(Role::ListBoxOption, "total").center();
    harness.event(Event::PointerMoved(option));
    harness.event(primary(option, true));
    harness.step();
    harness.press(Key::Backspace).step();
    harness.step();
    assert_eq!(harness.state().text, "é");
    assert!(harness.query_by_role(Role::ListBox).is_none());
}

// RC-CODE-EDITOR-4.6: a source's range that cuts a character takes the whole character.
#[test]
fn a_source_range_inside_a_character_takes_it_whole() {
    let mut harness = harness("éaλ", |editor| {
        editor.completion_source(&|request| {
            (request.caret == 3).then(|| {
                CompletionAnswer::new(vec![Completion::new("done")])
                    .from(1)
                    .to(4)
                    .filter(false)
            })
        })
    });
    focus(&mut harness, Role::MultilineTextInput);
    harness.press(Key::ArrowLeft).run();
    assert_eq!(names_of(&harness, Role::ListBoxOption), ["done"]);
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().text, "done");
}

/// The laid-out source holding `text` as drawn in the last frame, and where.
fn drawn(harness: &Harness<'_, Source>, text: &str) -> (Arc<egui::Galley>, egui::Pos2) {
    texts(&harness.output().shapes)
        .find(|shape| shape.galley.text().contains(text))
        .map(|shape| (shape.galley.clone(), shape.pos))
        .expect("the source is drawn")
}

// RC-CODE-EDITOR-1.12: the text is laid out again for a screen of another scale and once egui
// clears its font atlas, and only then.
#[test]
fn the_text_follows_the_scale_and_the_font_atlas() {
    let mut harness = harness("print(answer);", |editor| editor);
    harness.run();
    let before = drawn(&harness, "answer").0;
    harness.run();
    assert!(Arc::ptr_eq(&before, &drawn(&harness, "answer").0));
    harness.set_pixels_per_point(2.0);
    harness.run();
    let sharp = drawn(&harness, "answer").0.pixels_per_point;
    assert!((sharp - 2.0).abs() < f32::EPSILON);
    harness.set_pixels_per_point(1.0);
    harness.run();
    let before = drawn(&harness, "answer").0;
    for size in 20..200 {
        harness.ctx.fonts_mut(|fonts| {
            fonts.layout_no_wrap(
                "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789".into(),
                egui::FontId::proportional(size as f32),
                egui::Color32::WHITE,
            );
        });
        harness.step();
        if !Arc::ptr_eq(&before, &drawn(&harness, "answer").0) {
            break;
        }
    }
    assert!(!Arc::ptr_eq(&before, &drawn(&harness, "answer").0));
}

// RC-CODE-EDITOR-3.6: a hover source is given the text its offset belongs to, also in the frame
// of an edit.
#[test]
fn a_hover_source_reads_the_edited_text() {
    let mut harness = harness("", |editor| {
        editor.hover(&|source, offset| Some(format!("{offset}: {source}")))
    });
    focus(&mut harness, Role::MultilineTextInput);
    type_letters(&mut harness, "ab");
    let at = drawn(&harness, "ab").0;
    let place = harness.rect_of(Role::MultilineTextInput, "Source").min
        + egui::vec2(8.0 + at.size().x * 0.75, 16.0);
    harness.hover_at(place);
    harness.run();
    assert!(harness.shows_label("1: ab"));
    harness.key_press_modifiers(Modifiers::CTRL, Key::Home);
    harness.event(Event::Text("é".to_owned()));
    harness.run();
    assert!(harness.shows_label("2: éab"));
}

// RC-FOCUS-3.1, 3.2
#[test]
fn only_the_primary_button_resizes_the_editor() {
    let editor =
        |harness: &Harness<'static, Source>| harness.rect_of(Role::TextInput, "Other").top();
    super::drags::assert_only_the_primary_button_drags(
        "grip",
        || harness("one\ntwo", |editor| editor),
        |harness| {
            let source = harness.rect_of(Role::MultilineTextInput, "Source");
            let from = source.max - egui::vec2(6.0, 6.0);
            (from, from + egui::vec2(0.0, 60.0))
        },
        |harness| format!("{:.1}", editor(harness)),
    );
}

// RC-CODE-EDITOR-1.4: the size sets the starting height: 120, 180 and 280.
#[test]
fn size_sets_the_starting_height() {
    for (size, expected) in [
        (rusty_components::Size::Sm, 120.0),
        (rusty_components::Size::Md, 180.0),
        (rusty_components::Size::Lg, 280.0),
    ] {
        let mut harness = self::harness("let a = 1;", move |editor| editor.size(size));
        harness.run();
        let height = surface(&harness).height();
        assert!((height - expected).abs() < 2.5, "{size:?} {height}");
    }
}

// RC-CODE-EDITOR-1.14: the height given takes the place of the size's, down to 72, and the grip
// starts from it.
#[test]
fn a_given_height_is_the_height_of_the_source() {
    for (height, expected) in [(400.0, 400.0), (20.0, 72.0)] {
        let mut harness = self::harness("let a = 1;", move |editor| {
            editor
                .height(height)
                .resize(rusty_components::CodeResize::None)
        });
        harness.run();
        let shown = surface(&harness).height();
        assert!((shown - expected).abs() < 2.5, "{height} {shown}");
    }
    let mut harness = self::harness("let a = 1;", |editor| editor.height(200.0));
    harness.run();
    let grip = surface(&harness).max - egui::vec2(4.0, 4.0);
    drag(&mut harness, grip, grip + egui::vec2(0.0, 60.0), 4);
    let taller = surface(&harness).height();
    assert!((taller - 260.0).abs() < 8.0, "{taller}");
}

// RC-CODE-EDITOR-1.5: the toolbar draws above the source.
#[test]
fn the_toolbar_draws_above_the_source() {
    let mut harness = self::harness("let a = 1;", |editor| {
        editor.toolbar(|ui| {
            let _run = ui.button("Run");
        })
    });
    harness.run();
    let run = harness.rect_of(Role::Button, "Run");
    assert!(run.bottom() <= surface(&harness).top(), "{run:?}");
}

// RC-CODE-EDITOR-1.8: the grip at the bottom end resizes the height, at least 72; with `None`
// there is no grip.
#[test]
fn the_grip_resizes_the_height() {
    let mut harness = self::harness("let a = 1;", |editor| editor);
    harness.run();
    let before = surface(&harness);
    let grip = before.max - egui::vec2(4.0, 4.0);
    drag(&mut harness, grip, grip + egui::vec2(0.0, 60.0), 4);
    let taller = surface(&harness);
    assert!(
        taller.height() > before.height() + 40.0,
        "{before:?} {taller:?}"
    );
    let grip = taller.max - egui::vec2(4.0, 4.0);
    drag(&mut harness, grip, grip - egui::vec2(0.0, 400.0), 4);
    let least = surface(&harness);
    // The text area is the surface less its 1 px border on both sides.
    assert!((least.height() - 72.0).abs() < 2.5, "{least:?}");
    let mut harness = self::harness("let a = 1;", |editor| {
        editor.resize(rusty_components::CodeResize::None)
    });
    harness.run();
    let before = surface(&harness);
    let grip = before.max - egui::vec2(4.0, 4.0);
    drag(&mut harness, grip, grip + egui::vec2(0.0, 60.0), 4);
    assert!((surface(&harness).height() - before.height()).abs() < 0.5);
}

/// The numbers the gutter painted, with the heights of their centres on screen.
fn gutter_numbers(harness: &Harness<'_, Source>) -> Vec<(String, f32)> {
    painted_texts(harness)
        .into_iter()
        .filter(|text| !text.text.is_empty() && text.text.chars().all(|c| c.is_ascii_digit()))
        .map(|text| (text.text, text.rect.center().y))
        .collect()
}

// RC-CODE-EDITOR-2.1, 2.3: line numbers count each line from `first_line_number`.
#[test]
fn line_numbers_count_from_the_first() {
    let mut harness = self::harness("a\nb\nc", |editor| editor.line_numbers(true));
    harness.run();
    let numbers: Vec<String> = gutter_numbers(&harness)
        .into_iter()
        .map(|(n, _)| n)
        .collect();
    assert_eq!(numbers, ["1", "2", "3"]);
    let mut harness = self::harness("a\nb", |editor| {
        editor.line_numbers(true).first_line_number(41)
    });
    harness.run();
    let numbers: Vec<String> = gutter_numbers(&harness)
        .into_iter()
        .map(|(n, _)| n)
        .collect();
    assert_eq!(numbers, ["41", "42"]);
}

// RC-CODE-EDITOR-2.2: a wrapped line keeps one number, and the next line's number stands level
// with that line, below the wrapped rows.
#[test]
fn a_wrapped_line_keeps_one_number() {
    let long = "word ".repeat(24);
    let mut harness = self::harness(&format!("{long}\nend"), |editor| {
        editor.line_numbers(true).width(300.0)
    });
    harness.run();
    let numbers = gutter_numbers(&harness);
    assert_eq!(
        numbers.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(),
        ["1", "2"]
    );
    let gap = numbers.get(1).map(|(_, y)| *y).unwrap_or_default()
        - numbers.first().map(|(_, y)| *y).unwrap_or_default();
    assert!(
        gap > 40.0,
        "the second number sits below the wrapped rows: {numbers:?}"
    );
}

/// A scrolled editor over `lines` lines of JavaScript, `diagnostics` marked.
fn long_source(lines: usize, diagnostics: &'static [CodeDiagnostic]) -> Harness<'static, Source> {
    let text = (0..lines)
        .map(|n| format!("let v{n} = {n};\n"))
        .collect::<Vec<_>>()
        .concat();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(500.0, 300.0))
        .with_step_dt(1.0 / 60.0)
        .build_ui_state(
            move |ui, source: &mut Source| {
                rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
                egui::ScrollArea::vertical()
                    .id_salt("page")
                    .max_height(200.0)
                    .show(ui, |ui| {
                        let _ = CodeEditor::new(&mut source.text)
                            .label("Source")
                            .language("javascript")
                            .line_numbers(true)
                            .diagnostics(diagnostics)
                            .show(ui);
                    });
            },
            Source {
                text,
                ..Source::default()
            },
        );
    harness.run_steps(4);
    harness
}

/// The colors the job gives line `line` (from 0).
fn line_colors(galley: &egui::Galley, line: usize) -> Vec<egui::Color32> {
    let text = galley.text();
    let start: usize = text.split_inclusive('\n').take(line).map(str::len).sum();
    let end = start + text.split_inclusive('\n').nth(line).map_or(0, str::len);
    let mut colors: Vec<egui::Color32> = galley
        .job
        .sections
        .iter()
        .filter(|section| section.byte_range.start.0 < end && section.byte_range.end.0 > start)
        .map(|section| section.format.color)
        .collect();
    colors.dedup();
    colors
}

fn scroll_by(harness: &Harness<'_, Source>, delta: f32) {
    harness.event(Event::PointerMoved(egui::pos2(250.0, 100.0)));
    harness.event(wheel_event(egui::vec2(0.0, delta)));
}

// RC-CODE-EDITOR-1.10: only the lines within a viewport of the visible ones draw their tokens;
// the window follows scrolling; a frame without an edit lays nothing out again.
#[test]
fn tokens_draw_near_the_view_only() {
    let mut harness = long_source(400, &[]);
    let (galley, _) = drawn(&harness, &harness.state().text);
    assert!(
        line_colors(&galley, 0).len() > 1,
        "a line in view is coloured"
    );
    assert_eq!(
        line_colors(&galley, 300).len(),
        1,
        "a far line is one plain run"
    );
    harness.run();
    let (again, _) = drawn(&harness, &harness.state().text);
    assert!(Arc::ptr_eq(&galley, &again), "nothing laid out again");
    for _ in 0..3 {
        scroll_by(&harness, -4000.0);
        harness.run_steps(2);
    }
    harness.run_steps(20);
    let (scrolled, _) = drawn(&harness, &harness.state().text);
    assert!(
        line_colors(&scrolled, 399).len() > 1,
        "the window followed: {:?}",
        line_colors(&scrolled, 399)
    );
    assert_eq!(line_colors(&scrolled, 0).len(), 1, "the top is plain now");
}

// RC-CODE-EDITOR-1.3: the gutter follows the text's scroll offset in the same frame.
#[test]
fn the_gutter_follows_the_scroll_in_the_same_frame() {
    let mut harness = long_source(120, &[]);
    scroll_by(&harness, -137.0);
    harness.step();
    let (galley, pos) = drawn(&harness, &harness.state().text);
    let numbers = gutter_numbers(&harness);
    assert!(numbers.len() > 5, "{numbers:?}");
    for (number, y) in numbers {
        let number: usize = number.parse().expect("a line number");
        let row = galley.rows.get(number - 1).expect("one row a line");
        let row_y = pos.y + row.pos.y + row.rect().height() / 2.0;
        assert!(
            (y - row_y).abs() < 1.0,
            "line {number}: {y} against {row_y}"
        );
    }
}

// RC-CODE-EDITOR-12.3: a multiline editor with diagnostics marks each range along the source's
// right edge, at least 2 px tall, the danger tone for errors and the warning fill for warnings, at
// the range's place in the whole source; F8 still reaches each one.
#[test]
fn scroll_marks_place_each_problem() {
    let diagnostics: &'static [CodeDiagnostic] = Box::leak(Box::new([
        CodeDiagnostic::error(10, "Unknown name").column(5),
        CodeDiagnostic::warning(90, "Unused").column(5),
    ]));
    let mut harness = long_source(100, diagnostics);
    let tokens = rusty_theme::Theme::of_ctx(&harness.ctx).tokens;
    let marks = |color: egui::Color32| {
        rects(&harness.output().shapes)
            .filter(|rect| rect.fill == color && rect.rect.width() <= 6.0)
            .map(|rect| rect.rect)
            .collect::<Vec<_>>()
    };
    let [error] = marks(tokens.danger.color())[..] else {
        panic!("one error mark: {:?}", marks(tokens.danger.color()));
    };
    let [warning] = marks(tokens.warning_fill.color())[..] else {
        panic!("one warning mark");
    };
    // One line of a hundred would be under 2 px of the track.
    for mark in [error, warning] {
        assert!((mark.height() - 2.0).abs() < 0.8, "{mark:?}");
    }
    let editor = harness.rect_of(Role::MultilineTextInput, "Source");
    assert!(error.top() < warning.top(), "in source order");
    assert!(
        warning.top() > error.top() + 100.0,
        "spread over the whole source: {error:?} {warning:?} {editor:?}"
    );
    // The scroll to a problem takes seven passes, more than `run` waits for.
    harness
        .focus(Role::MultilineTextInput, "Source")
        .run_steps(8);
    harness.press(Key::F8).run_steps(8);
    harness.press(Key::F8).run_steps(8);
    assert!(status(&harness).contains("Unused"), "{}", status(&harness));
}

// RC-CODE-EDITOR-1.10: the laid-out lines outlast frames without an edit, so a key typed after a
// pause lays out its own line and not the document.
#[test]
fn a_pause_keeps_the_laid_out_lines() {
    let text = (0..300)
        .map(|index| format!("let line_{index} = {index};"))
        .collect::<Vec<_>>()
        .join("\n");
    let mut harness = harness(&text, |editor| editor.language("ts"));
    focus(&mut harness, Role::MultilineTextInput);
    for _ in 0..4 {
        harness.step();
    }
    let all_kept = harness
        .ctx
        .fonts(|fonts| fonts.num_galleys_in_cache() >= 300);
    assert!(all_kept, "a key would lay all 300 lines out again");
}

/// The filled rectangles painted with `fill` and outlined in `outline`, at any depth.
fn outlined_boxes(
    harness: &Harness<'_, Source>,
    fill: egui::Color32,
    outline: egui::Color32,
) -> Vec<egui::Rect> {
    let rects = painted_rects(&harness.output().shapes);
    rects
        .iter()
        .filter(|rect| rect.fill == fill)
        .map(|rect| rect.rect)
        .filter(|inner| {
            rects.iter().any(|rect| {
                rect.rect == *inner && rect.stroke.color == outline && rect.stroke.width > 0.0
            })
        })
        .collect()
}

/// The box around the open list's options.
fn listed(harness: &Harness<'_, Source>) -> egui::Rect {
    harness
        .query_all_by_role(Role::ListBoxOption)
        .map(|option| option.rect())
        .reduce(egui::Rect::union)
        .unwrap_or(egui::Rect::NOTHING)
}

fn low_editor(flip: bool) -> Harness<'static, Source> {
    window_of(
        egui::vec2(640.0, 400.0),
        Source::default(),
        move |ui, source| {
            ui.add_space(300.0);
            let _ = CodeEditor::new(&mut source.text)
                .label("Source")
                .completions(vocabulary())
                .flip_completions(flip)
                .show(ui);
        },
    )
}

// RC-CODE-EDITOR-4.5: the list opens below the caret's line and follows the caret as the reader
// types; with more room above it opens above, unless `flip_completions(false)`.
#[test]
fn rc_code_editor_4_5_the_list_opens_at_the_caret() {
    let mut harness = harness("", completing());
    focus(&mut harness, Role::MultilineTextInput);
    type_letters(&mut harness, "to");
    harness.run_steps(4);
    let field = harness.rect_of(Role::MultilineTextInput, "Source");
    let first = listed(&harness);
    assert!(
        first.top() > field.top() + 10.0,
        "under the first line: {field:?} {first:?}"
    );
    type_letters(&mut harness, "tal + to");
    harness.run_steps(4);
    let later = listed(&harness);
    assert!(
        later.left() > first.left() + 20.0,
        "follows the caret: {first:?} {later:?}"
    );

    for flip in [true, false] {
        let mut low = low_editor(flip);
        focus(&mut low, Role::MultilineTextInput);
        type_letters(&mut low, "to");
        low.run_steps(4);
        let field = low.rect_of(Role::MultilineTextInput, "Source");
        let list = listed(&low);
        if flip {
            assert!(
                list.bottom() <= field.top() + 30.0,
                "above the caret: {field:?} {list:?}"
            );
        } else {
            assert!(
                list.bottom() > field.top() + 30.0,
                "kept below: {field:?} {list:?}"
            );
        }
    }
}

// RC-CODE-EDITOR-4.7: an option shows its kind as a tag; the active option's documentation shows
// with the list.
#[test]
fn rc_code_editor_4_7_kinds_and_documentation() {
    let words: &'static [Completion] = Box::leak(Box::new([
        Completion::new("total")
            .kind("variable")
            .documentation("The sum so far."),
        Completion::new("toggle").kind("function"),
    ]));
    let mut harness = harness("", move |editor| editor.completions(words));
    focus(&mut harness, Role::MultilineTextInput);
    type_letters(&mut harness, "to");
    harness.run_steps(4);
    let texts: Vec<String> = crate::drawing::painted_texts(&harness)
        .into_iter()
        .map(|text| text.text)
        .collect();
    assert!(
        texts.iter().any(|text| text == "variable") && texts.iter().any(|text| text == "function"),
        "kind tags: {texts:?}"
    );
    assert!(
        texts.iter().any(|text| text.contains("The sum so far.")),
        "{texts:?}"
    );
    harness.press(Key::ArrowDown).run_steps(3);
    assert!(
        crate::drawing::painted_texts(&harness)
            .iter()
            .all(|text| !text.text.contains("The sum so far.")),
        "toggle has none"
    );
}

// RC-CODE-EDITOR-3.6: the hover source is asked when the pointer reaches a character, not while it
// rests there, and again after an edit.
#[test]
fn a_hover_source_is_asked_once_for_each_character() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static ASKED: AtomicUsize = AtomicUsize::new(0);
    let asked = || ASKED.load(Ordering::Relaxed);
    let mut harness = harness("", |editor| {
        editor.hover(&|_, offset| {
            ASKED.fetch_add(1, Ordering::Relaxed);
            (offset != 1).then(|| format!("at {offset}"))
        })
    });
    focus(&mut harness, Role::MultilineTextInput);
    type_letters(&mut harness, "abc");
    let width = drawn(&harness, "abc").0.size().x / 3.0;
    let start = harness.rect_of(Role::MultilineTextInput, "Source").min;
    let mut hover = |character: f32| {
        harness.hover_at(start + egui::vec2(8.0 + width * (character + 0.5), 16.0));
        for _ in 0..8 {
            harness.step();
        }
        harness.query_by_label_contains("at ").is_some()
    };
    assert!(hover(0.0));
    assert_eq!(asked(), 1);
    assert!(hover(2.0));
    assert_eq!(asked(), 2);
    hover(1.0);
    assert_eq!(
        asked(),
        3,
        "a character without a tip is asked for once too"
    );
    harness.event(Event::Text("d".to_owned()));
    for _ in 0..8 {
        harness.step();
    }
    assert_eq!(asked(), 4, "an edit asks again");
}

// RC-CODE-EDITOR-3.5: among three problems Shift+F8 goes back, not on.
#[test]
fn shift_f8_goes_back_among_three_problems() {
    let diagnostics: &'static [CodeDiagnostic] = Box::leak(Box::new([
        CodeDiagnostic::error(1, "First").column(5),
        CodeDiagnostic::error(2, "Second").column(5),
        CodeDiagnostic::error(3, "Third").column(5),
    ]));
    let mut harness = harness(PROBLEMS, move |editor| editor.diagnostics(diagnostics));
    focus(&mut harness, Role::MultilineTextInput);
    let mut read = Vec::new();
    for modifiers in [
        Modifiers::NONE,
        Modifiers::NONE,
        Modifiers::SHIFT,
        Modifiers::SHIFT,
    ] {
        harness.press_with(modifiers, Key::F8).run();
        read.push(status(&harness));
    }
    // Back from the first goes round to the last.
    assert_eq!(read, ["First", "Second", "First", "Third"]);
}

// RC-CODE-EDITOR-2.1: a line in the border color parts the numbers from the source, whole inside
// what the gutter may paint.
#[test]
fn a_line_ends_the_gutter() {
    let mut harness = self::harness("a\nb\nc", |editor| editor.line_numbers(true));
    harness.run_steps(8);
    let whole = harness.output().shapes.iter().filter(|clipped| {
        let egui::Shape::LineSegment { points, stroke } = &clipped.shape else {
            return false;
        };
        let [from, to] = points;
        let half = egui::vec2(stroke.width / 2.0, 0.0);
        (from.x - to.x).abs() < 0.01
            && to.y - from.y > 40.0
            && clipped.clip_rect.contains(*from - half)
            && clipped.clip_rect.contains(*to + half)
    });
    assert_eq!(whole.count(), 1);
}

// RC-CODE-EDITOR-3.4: the wave under a long line is drawn where it shows.
#[test]
fn a_wave_under_a_long_line_is_drawn_where_it_shows() {
    let points = |length: usize| {
        let mut text = "x".repeat(length);
        let marks = [rusty_components::CodeDiagnostic::error(1, "bad")];
        let mut harness = window(egui::vec2(500.0, 300.0), move |ui| {
            let _ = rusty_components::CodeEditor::new(&mut text)
                .label("Source")
                .diagnostics(&marks)
                .show(ui);
        });
        harness.run();
        paths(&harness.output().shapes)
            .map(|path| path.points.len())
            .max()
            .unwrap_or(0)
    };
    let (shown, long) = (points(200), points(20_000));
    assert!(shown > 50, "the wave shows: {shown}");
    assert!(long < 400, "{long} points");
}

// RC-CODE-EDITOR-4.3, 6.3: the open list takes its plain keys only: with Shift they stay the
// editor's, so Enter breaks the line, Tab takes a level off and the arrows select.
#[test]
fn shifted_keys_pass_the_open_list() {
    for (key, text) in [
        (Key::ArrowUp, "x\n  to"),
        (Key::Tab, "x\nto"),
        (Key::Enter, "x\n  to\n"),
    ] {
        let words = vocabulary();
        let mut harness = harness("x\n  ", move |editor| {
            editor.indent_with_tab(true).completions(words)
        });
        focus(&mut harness, Role::MultilineTextInput);
        type_letters(&mut harness, "to");
        harness.run_steps(8);
        assert!(harness.shows(Role::ListBox, "Suggestions"));
        harness.press_with(Modifiers::SHIFT, key).run_steps(8);
        assert_eq!(harness.state().text, text, "{key:?}");
        let selects = (harness.state().selection.as_ref()).is_some_and(|range| !range.is_empty());
        assert_eq!(selects, key == Key::ArrowUp, "{key:?}");
    }
}

// RC-CODE-EDITOR-2.1: the numbers stop at the largest one.
#[test]
fn a_line_number_stops_at_the_largest() {
    let mut harness = harness("a\nb", |editor| {
        editor.line_numbers(true).first_line_number(usize::MAX)
    });
    harness.run();
    let largest = usize::MAX.to_string();
    let shown = super::drawing::painted_texts(&harness);
    assert_eq!(shown.iter().filter(|text| text.text == largest).count(), 2);
}

/// An editor resized both ways in a room as wide as the second value.
fn both_ways(room: f32) -> Harness<'static, (String, f32)> {
    let mut harness = window_of(
        egui::vec2(900.0, 700.0),
        ("let a = 1;".to_owned(), room),
        |ui, (text, room): &mut (String, f32)| {
            ui.set_max_width(*room);
            let _ = CodeEditor::new(text)
                .label("Source")
                .resize(rusty_components::CodeResize::Both)
                .show(ui);
        },
    );
    harness.run();
    harness
}

fn surface<S>(harness: &Harness<'_, S>) -> egui::Rect {
    harness.rect_of(Role::MultilineTextInput, "Source")
}

/// Drags the grip of the surface through `points`, each from where it was pressed, and lets go.
fn drag_grip<S>(harness: &mut Harness<'_, S>, points: &[egui::Vec2]) {
    let from = surface(harness).max - egui::vec2(4.0, 4.0);
    harness.event(Event::PointerMoved(from));
    harness.run();
    harness.event(primary(from, true));
    harness.run();
    for by in points {
        harness.event(Event::PointerMoved(from + *by));
        harness.run();
    }
    let end = from + points.last().copied().unwrap_or_default();
    harness.event(primary(end, false));
    harness.run();
}

// RC-CODE-EDITOR-1.8: with `Both` the grip sizes the width too, from 200 up to the room beside
// it; a room that narrows later takes the editor with it, and gives the width back.
#[test]
fn both_resizes_the_width_within_its_room() {
    let mut harness = both_ways(800.0);
    let left = surface(&harness).left();
    drag_grip(
        &mut harness,
        &[egui::vec2(120.0, 0.0), egui::vec2(250.0, 0.0)],
    );
    let wide = surface(&harness).width();
    assert!((wide - 670.0).abs() < 2.5, "{wide}");
    harness.state_mut().1 = 300.0;
    harness.run();
    let narrow = surface(&harness);
    assert!(narrow.right() <= left + 300.5, "{narrow:?}");
    harness.state_mut().1 = 800.0;
    harness.run();
    assert!((surface(&harness).width() - wide).abs() < 0.5);
    drag_grip(&mut harness, &[egui::vec2(900.0, 0.0)]);
    let most = surface(&harness).width();
    assert!((most - 800.0).abs() < 2.5, "{most}");
    drag_grip(&mut harness, &[egui::vec2(-700.0, 0.0)]);
    let least = surface(&harness).width();
    assert!((least - 200.0).abs() < 2.5, "{least}");
}

// RC-CODE-EDITOR-1.8: the grip stays with the pointer: one that ran past the smallest size and
// came back leaves the editor as large as it was.
#[test]
fn the_grip_meets_a_pointer_that_ran_past_the_smallest_size() {
    let mut harness = both_ways(800.0);
    let before = surface(&harness).size();
    drag_grip(
        &mut harness,
        &[
            egui::vec2(-150.0, -150.0),
            egui::vec2(-300.0, -300.0),
            egui::vec2(-150.0, -150.0),
            egui::vec2(0.0, 0.0),
        ],
    );
    let after = surface(&harness).size();
    assert!((after - before).length() < 1.0, "{before:?} {after:?}");
}

// RC-CODE-EDITOR-1.5: the caller's text in the toolbar is muted small type, in a row at least
// 28 px tall.
#[test]
fn the_toolbar_writes_muted_small_type() {
    let mut harness = self::harness("let a = 1;", |editor| {
        editor.toolbar(|ui| drop(ui.label("main.rs")))
    });
    harness.run();
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let text = super::drawing::painted_text(&harness, "main.rs");
    assert_eq!(text.color, theme.muted());
    let small = theme.font(theme.tokens.font_size_sm, rusty_theme::Weight::Regular);
    assert_eq!(text.format.font_id, small);
    let row = 2.0 * (surface(&harness).top() - text.rect.center().y);
    assert!((28.0..=31.0).contains(&row), "{row}");
}

// RC-CODE-EDITOR-1.4: soft wrapping breaks a long line, `Off` keeps it on one row.
#[test]
fn wrap_off_keeps_a_long_line_on_one_row() {
    let long: &'static str = "let harvest = pears + plums + figs + quinces + medlars; "
        .repeat(8)
        .leak();
    let rows = |wrap: rusty_components::CodeWrap| {
        let mut harness = self::harness(long, move |editor| editor.wrap(wrap));
        harness.run();
        drawn(&harness, "harvest").0.rows.len()
    };
    assert!(rows(rusty_components::CodeWrap::Soft) > 1);
    assert_eq!(rows(rusty_components::CodeWrap::Off), 1);
}

// RC-CODE-EDITOR-2.1, RC-CODE-EDITOR-3.3: the gutter is three digits and its padding wide, more for
// longer numbers, each number at its end; the number of a line with problems takes the tone of
// the worst.
#[test]
fn the_gutter_places_and_tones_its_numbers() {
    static PROBLEMS: std::sync::LazyLock<[CodeDiagnostic; 3]> = std::sync::LazyLock::new(|| {
        [
            CodeDiagnostic::warning(2, "Unused").column(1),
            CodeDiagnostic::warning(3, "Unused").column(1),
            CodeDiagnostic::error(3, "Unknown name").column(1),
        ]
    });
    for (first, digits) in [(1, 3.0), (99_996, 5.0)] {
        let mut harness = self::harness("aa\nbb\ncc", move |editor| {
            let editor = editor.line_numbers(true).first_line_number(first);
            if first == 1 {
                editor.diagnostics(&*PROBLEMS)
            } else {
                editor
            }
        });
        harness.run();
        let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
        // `calc(3ch + 2 * 8px)` in md type, whose digits are 0.6 em wide.
        let width = digits * 0.6 * theme.tokens.font_size_md + 16.0;
        // The source starts after the gutter and its own 8 px.
        let left = surface(&harness).left() - width;
        let number =
            |line: usize| crate::drawing::painted_text(&harness, &(first + line).to_string());
        for line in 0..3 {
            let end = number(line).rect.right();
            assert!(
                (end - (left + width - 8.0)).abs() < 1.5,
                "{first}: {end} from {left}"
            );
        }
        let rule = crate::drawing::dash_ends_in(&harness, theme.border());
        assert!(
            rule.iter().any(|end| (end.x - left - width).abs() < 1.5),
            "{first}: a rule {width} in: {rule:?}"
        );
        // Its ground, inside the frame's 1 px border.
        let ground = crate::drawing::fills_in(&harness, theme.surface());
        assert!(
            ground
                .iter()
                .any(|fill| (fill.width() - (width - 2.0)).abs() < 0.5),
            "{first}: {width} wide: {ground:?}"
        );
        if first == 1 {
            assert_eq!(number(0).color, theme.muted());
            assert_eq!(number(1).color, theme.tokens.warning.color());
            assert_eq!(number(2).color, theme.tokens.danger.color());
        }
    }
}

// RC-CODE-EDITOR-6.5: while the text area has focus, and only then, the bracket before the caret
// and its own partner sit on the selected fill with a strong outline; one without a partner on the
// danger tint with a danger outline.
#[test]
fn matching_brackets_are_marked_in_place_while_focused() {
    let mut harness = harness("f(a[1])", multiline());
    harness.run();
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let boxes = |harness: &Harness<'_, Source>| {
        let mut boxes = outlined_boxes(harness, theme.selected(), theme.border_strong());
        boxes.sort_by(|a, b| a.left().total_cmp(&b.left()));
        boxes
    };
    assert_eq!(boxes(&harness), [], "nothing without focus");
    focus(&mut harness, Role::MultilineTextInput);
    harness.run();
    let pair = boxes(&harness);
    let [opener, closer] = pair[..] else {
        panic!("two boxes: {pair:?}");
    };
    // `(` is the second character and `)` the seventh.
    let char = 0.6 * theme.tokens.font_size_md;
    let apart = (closer.center().x - opener.center().x) / char;
    assert!((apart - 5.0).abs() < 0.3, "{apart} characters: {pair:?}");
    harness.focus(Role::TextInput, "Other").run();
    assert_eq!(boxes(&harness), [], "nothing once the focus left");
    let mut broken = self::harness("f(a]", multiline());
    focus(&mut broken, Role::MultilineTextInput);
    broken.run();
    let danger = theme.tokens.danger.color();
    let tint = rusty_theme::Theme::mix(egui::Color32::TRANSPARENT, danger, theme.tokens.tint);
    assert_eq!(
        outlined_boxes(&broken, tint, danger).len(),
        1,
        "a bracket alone"
    );
}

// RC-CODE-EDITOR-6.6: with tab characters a level is a tab: Tab inserts one at the caret or before
// each line, Shift+Tab takes one off, and Enter after an opening bracket adds one.
#[test]
fn a_level_can_be_a_tab_character() {
    let mut harness = harness("pears", |editor| {
        editor
            .indent_with_tab(true)
            .auto_close_brackets(true)
            .tab_characters(true)
    });
    focus(&mut harness, Role::MultilineTextInput);
    harness.press(Key::Tab).run();
    harness
        .type_in(Role::MultilineTextInput, "Source", "3")
        .run();
    assert_eq!(harness.state().text, "pears\t3");
    harness.press(Key::Enter).run();
    harness
        .type_in(Role::MultilineTextInput, "Source", "figs")
        .run();
    harness.press_with(Modifiers::COMMAND, Key::A).run();
    harness.press(Key::Tab).run();
    assert_eq!(harness.state().text, "\tpears\t3\n\tfigs");
    harness.press_with(Modifiers::SHIFT, Key::Tab).run();
    assert_eq!(harness.state().text, "pears\t3\nfigs");
    harness.press_with(Modifiers::COMMAND, Key::End).run();
    harness
        .type_in(Role::MultilineTextInput, "Source", "{")
        .run();
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().text, "pears\t3\nfigs{\n\t\n}");
}

// RC-CODE-EDITOR-6.7: Page Down and Page Up move the caret by the lines in view less one, the view
// with it; with Shift they select. They stop at the ends of the source.
#[test]
fn page_keys_move_the_caret_by_a_page() {
    let text = ["line"; 100].join("\n");
    let mut harness = harness(&text, |editor| {
        editor.height(200.0).resize(CodeResize::None)
    });
    harness.focus(Role::MultilineTextInput, "Source").run();
    harness
        .press_with(Modifiers::COMMAND | Modifiers::CTRL, Key::Home)
        .run();
    let line = |harness: &Harness<'_, Source>| {
        let caret = harness.state().selection.clone().expect("a caret");
        let up_to = |at: usize| text[..at].matches('\n').count();
        (up_to(caret.start), up_to(caret.end))
    };
    let top = |harness: &Harness<'_, Source>| drawn(harness, &harness.state().text).1.y;
    assert_eq!(line(&harness), (0, 0));
    let at_first = top(&harness);
    // 200 less 2 × 8 of padding holds ten lines of 18.
    harness.press(Key::PageDown).run();
    assert_eq!(line(&harness), (9, 9));
    harness.run_steps(30);
    let scrolled = at_first - top(&harness);
    assert!((scrolled - 9.0 * 18.0).abs() < 8.0, "{scrolled}");
    harness.press_with(Modifiers::SHIFT, Key::PageDown).run();
    assert_eq!(line(&harness), (9, 18));
    harness.press(Key::PageUp).run();
    assert_eq!(line(&harness), (9, 9));
    harness.press(Key::PageUp).run();
    harness.press(Key::PageUp).run();
    assert_eq!(line(&harness), (0, 0));
    for _ in 0..12 {
        harness.press(Key::PageDown).run();
    }
    assert_eq!(line(&harness), (99, 99));
    assert_eq!(harness.state().changes, 0);
}

// RC-CODE-EDITOR-7.5: Ctrl+H opens the find row at its replacement, also from the find box, and
// takes nothing from the source; on a Mac it is the system's own key.
#[test]
fn ctrl_h_opens_the_replacement() {
    let mut harness = harness(FRUIT, searchable());
    focus(&mut harness, Role::MultilineTextInput);
    harness.press_with(Modifiers::COMMAND, Key::H).run();
    harness.run();
    assert_eq!(harness.state().text, FRUIT);
    assert!(harness.has_focus(Role::TextInput, "Replace with"));
    harness.focus(Role::SearchInput, "Find").run();
    type_letters(&mut harness, "plum");
    harness.press_with(Modifiers::COMMAND, Key::H).run();
    harness.run();
    assert!(harness.has_focus(Role::TextInput, "Replace with"));
    assert_eq!(
        harness.value_of(Role::SearchInput, "Find").as_deref(),
        Some("plum")
    );
}

// RC-CODE-EDITOR-7.5: the keys a terminal deletes with are left to the page: they take no text.
#[test]
fn terminal_keys_delete_nothing() {
    let mut harness = window_of(
        egui::vec2(500.0, 400.0),
        (FRUIT.to_owned(), 0),
        |ui, (text, asked): &mut (String, usize)| {
            let _ = CodeEditor::new(text).label("Source").show(ui);
            if ui.input_mut(|input| input.consume_key(Modifiers::COMMAND, Key::K)) {
                *asked += 1;
            }
        },
    );
    harness.focus(Role::MultilineTextInput, "Source").run();
    harness.press_with(Modifiers::COMMAND, Key::End).run();
    for key in [Key::H, Key::U, Key::K] {
        harness
            .press_with(Modifiers::CTRL | Modifiers::COMMAND, key)
            .run();
    }
    assert_eq!(*harness.state(), (FRUIT.to_owned(), 1));
}
