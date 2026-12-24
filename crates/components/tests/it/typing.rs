//! Typing into the text fields as a real host delivers it: input method compositions, several key
//! presses in one frame, right-to-left text and undo (specs/FIELD.md, RC-FIELD-6).

use egui::{Event, ImeEvent, Key, Modifiers, accesskit::Role};
use egui_kittest::{Harness, kittest::Queryable as _};
use rusty_components::{
    Button, CodeEditor, Combobox, Command, CommandEntry, CommandPalette, DateTimeField, Decimal,
    ExpressionField, InlineEdit, InlineTextField, InputGroup, MaskedTextField, NumberField,
    PickerOption, RichTextDocument, RichTextEditor, SearchField, SelectField, TagsInput, TextField,
    Textarea,
};

/// What two fields of one kind hold and reported.
#[derive(Default)]
struct Pair {
    values: [String; 2],
    tags: [Vec<String>; 2],
    reported: Vec<String>,
}

fn preedit(text: &str) -> Event {
    Event::Ime(ImeEvent::Preedit {
        text: text.to_owned(),
        active_range_chars: None,
    })
}

fn key_event(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

/// Composes in the box named A, presses the box named B before the composition ends, and types
/// there.
fn cut_a_composition_off(harness: &mut Harness<'_, Pair>) {
    harness.run();
    harness
        .get_by(|node| node.is_text_input() && node.label().as_deref() == Some("A"))
        .focus();
    harness.run();
    harness.event(preedit("ka"));
    harness.run();
    harness
        .get_by(|node| node.is_text_input() && node.label().as_deref() == Some("B"))
        .click();
    harness.run();
    harness.event(Event::Text("x".to_owned()));
    harness.run();
}

// RC-FIELD-6.2: a composition that a press on another field cut off holds no key of that field.
#[test]
fn a_composition_cut_off_leaves_the_other_text_field_its_keys() {
    let mut harness = Harness::new_ui_state(
        |ui, pair: &mut Pair| {
            let [a, b] = &mut pair.values;
            for (name, value) in [("A", a), ("B", b)] {
                let edit = TextField::new(name, value).show(ui);
                pair.reported.extend(edit.committed);
            }
        },
        Pair::default(),
    );
    cut_a_composition_off(&mut harness);
    harness.state_mut().reported.clear();
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().reported, ["x"]);
    harness.event(Event::Text("y".to_owned()));
    harness.run();
    harness.key_press(Key::Escape);
    harness.run();
    assert_eq!(harness.state().values[1], "x", "Escape reverts");
    assert_eq!(harness.state().reported, ["x"]);
}

// RC-FIELD-6.2: the same when the reader comes back to the field the composition was in.
#[test]
fn a_composition_cut_off_ends_in_every_field() {
    fn back_and_enter(harness: &mut Harness<'_, Pair>) -> Vec<String> {
        cut_a_composition_off(harness);
        harness
            .get_by(|node| node.is_text_input() && node.label().as_deref() == Some("A"))
            .click();
        harness.run();
        harness.event(Event::Text("one".to_owned()));
        harness.run();
        harness.state_mut().reported.clear();
        harness.key_press(Key::Enter);
        harness.run();
        harness.state().reported.clone()
    }
    let mut search = Harness::new_ui_state(
        |ui, pair: &mut Pair| {
            let [a, b] = &mut pair.values;
            for (name, value) in [("A", a), ("B", b)] {
                let search = SearchField::new(name, value).show(ui);
                pair.reported.extend(search.submitted);
            }
        },
        Pair::default(),
    );
    assert_eq!(back_and_enter(&mut search).len(), 1);
    let mut inline = Harness::new_ui_state(
        |ui, pair: &mut Pair| {
            for name in ["A", "B"] {
                let edit = InlineTextField::new(name, "").show(ui);
                pair.reported.extend(edit.committed);
            }
        },
        Pair::default(),
    );
    assert_eq!(back_and_enter(&mut inline).len(), 1);
    let mut tags = Harness::new_ui_state(
        |ui, pair: &mut Pair| {
            let [a, b] = &mut pair.tags;
            for (name, value) in [("A", a), ("B", b)] {
                TagsInput::new(name, value).show(ui);
            }
        },
        Pair::default(),
    );
    back_and_enter(&mut tags);
    assert_eq!(tags.state().tags[0].len(), 1);
}

/// Texts egui lays out with more glyphs than characters.
const MISCOUNTED: [&str; 4] = ["שלום abc", "مرحبا", "\u{301}abc", "\u{fe0f}abc"];

/// Presses End and then `key` with `modifiers`, in one frame or in two, in the only text box,
/// and checks that what is left is the start of the text: a word key at the end can take only the
/// last word.
fn assert_end_then_keeps_the_start(
    harness: &mut Harness<'_, String>,
    modifiers: Modifiers,
    key: Key,
    one_frame: bool,
) {
    harness.run();
    harness
        .get_by(|node| node.is_text_input() && node.raw_bounds().is_some())
        .focus();
    harness.run();
    for text in MISCOUNTED {
        text.clone_into(harness.state_mut());
        harness.run();
        let events = [
            key_event(Key::End, Modifiers::NONE),
            key_event(key, modifiers),
        ];
        if one_frame {
            harness.input_mut().events.extend(events);
            harness.run();
        } else {
            for event in events {
                harness.event(event);
                harness.run();
            }
        }
        let left = harness.state();
        assert!(
            text.starts_with(left.as_str()),
            "{key:?} on {text:?} left {left:?}"
        );
    }
}

// RC-FIELD-6.3: deleting or passing a word from the end of text egui miscounts is safe.
#[test]
fn word_keys_at_the_end_of_right_to_left_text_are_safe() {
    let shows: [fn(&mut egui::Ui, &mut String); 6] = [
        |ui, text| drop(TextField::new("Text", text).show(ui)),
        |ui, text| drop(TextField::new("Text", text).multiline(true).show(ui)),
        |ui, text| drop(SearchField::new("Text", text).show(ui)),
        |ui, text| drop(ui.add(InputGroup::input(text).label("Text"))),
        |ui, text| drop(CodeEditor::new(text).label("Text").show(ui)),
        |ui, text| {
            if let Some(changed) = InlineTextField::new("Text", text).show(ui).committed {
                *text = changed;
            }
        },
    ];
    for show in shows {
        for (modifiers, key) in [
            (Modifiers::COMMAND, Key::Delete),
            (Modifiers::COMMAND, Key::Backspace),
            (Modifiers::COMMAND, Key::ArrowLeft),
            (Modifiers::ALT, Key::ArrowLeft),
            (Modifiers::ALT, Key::Backspace),
        ] {
            for one_frame in [false, true] {
                let mut harness = Harness::new_ui_state(show, String::new());
                // The scripts need no font here: their layout miscounts without one too.
                harness
                    .ctx
                    .set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
                rusty_theme::install(&harness.ctx, rusty_theme::Flavor::Reference);
                assert_end_then_keeps_the_start(&mut harness, modifiers, key, one_frame);
            }
        }
    }
}

/// Delivers `events` in one frame, as a host does after a long one, then settles. The harness
/// itself runs a frame for each event it queues.
fn one_frame<S>(harness: &mut Harness<'_, S>, events: impl IntoIterator<Item = Event>) {
    harness.input_mut().events.extend(events);
    harness.run_steps(8);
}

fn text_event(text: &str) -> Event {
    Event::Text(text.to_owned())
}

fn press(key: Key) -> Event {
    key_event(key, Modifiers::NONE)
}

fn release(key: Key) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: false,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

fn focus_text<S>(harness: &mut Harness<'_, S>) {
    harness.run();
    harness
        .get_by(|node| node.is_text_input() && node.raw_bounds().is_some())
        .focus();
    harness.run();
}

/// A command palette over three commands and what ran.
fn palette() -> Harness<'static, Vec<String>> {
    let entries: Vec<CommandEntry> = ["Delete all", "Deploy", "Zoom"]
        .into_iter()
        .map(|label| Command::new(label, label).into())
        .collect();
    let mut harness = Harness::new_ui_state(
        move |ui, ran: &mut Vec<String>| {
            let mut open = true;
            let palette = CommandPalette::new("commands", &entries).show(ui.ctx(), &mut open);
            ran.extend(palette.action);
        },
        Vec::new(),
    );
    harness.run();
    harness
}

// RC-FIELD-6.1: Enter runs the command of the letters typed before it in the same frame, and an
// arrow before it moves first.
#[test]
fn letters_and_enter_in_one_frame_run_the_typed_command() {
    let mut harness = palette();
    one_frame(&mut harness, [text_event("de")]);
    one_frame(&mut harness, [text_event("p"), press(Key::Enter)]);
    assert_eq!(harness.state(), &["Deploy"]);
    let mut harness = palette();
    one_frame(
        &mut harness,
        [text_event("de"), press(Key::ArrowDown), press(Key::Enter)],
    );
    assert_eq!(harness.state(), &["Deploy"]);
}

fn fruits() -> Vec<PickerOption> {
    ["Apple", "Apricot", "Banana"]
        .into_iter()
        .map(|label| PickerOption::new(label, label))
        .collect()
}

fn combobox() -> Harness<'static, Option<String>> {
    let mut harness = Harness::new_ui_state(
        |ui, value: &mut Option<String>| {
            Combobox::single("fruit", value)
                .label("Fruit")
                .default_items(fruits())
                .auto_highlight(true)
                .show(ui);
        },
        None,
    );
    harness.run();
    harness
        .get_by_role_and_label(Role::ComboBox, "Fruit")
        .focus();
    harness.run();
    harness
}

fn filtered_select() -> Harness<'static, Option<String>> {
    let mut harness = Harness::new_ui_state(
        |ui, value: &mut Option<String>| {
            SelectField::single("Fruit", value)
                .options(fruits())
                .filterable(true)
                .show(ui);
        },
        None,
    );
    harness.run();
    harness
        .get_by_role_and_label(Role::ComboBox, "Fruit")
        .click();
    harness.run();
    harness
}

// RC-FIELD-6.1: Enter chooses among the suggestions for the letters typed before it.
#[test]
fn letters_and_enter_in_one_frame_choose_the_typed_option() {
    let mut harness = combobox();
    one_frame(&mut harness, [text_event("ap")]);
    one_frame(&mut harness, [text_event("r"), press(Key::Enter)]);
    assert_eq!(harness.state().as_deref(), Some("Apricot"));
    let mut harness = combobox();
    one_frame(&mut harness, [text_event("ban"), press(Key::Enter)]);
    assert_eq!(harness.state().as_deref(), Some("Banana"));
    let mut harness = filtered_select();
    one_frame(&mut harness, [text_event("b")]);
    one_frame(&mut harness, [text_event("an"), press(Key::Enter)]);
    assert_eq!(harness.state().as_deref(), Some("Banana"));
}

// RC-FIELD-6.1: a code editor that submits and an expression field keep the Enter after a letter.
#[test]
fn letters_and_enter_in_one_frame_submit_the_code() {
    let mut harness = Harness::new_ui_state(
        |ui, (source, sent): &mut (String, Vec<String>)| {
            let editor = CodeEditor::new(source)
                .label("Text")
                .multiline(false)
                .submits(true)
                .show(ui);
            sent.extend(editor.submitted);
        },
        Default::default(),
    );
    focus_text(&mut harness);
    one_frame(&mut harness, [text_event("i"), press(Key::Enter)]);
    assert_eq!(harness.state().1, ["i"]);
    let mut harness = Harness::new_ui_state(
        |ui, (source, sent): &mut (String, Vec<String>)| {
            sent.extend(ExpressionField::new("Area", source).show(ui).committed);
        },
        Default::default(),
    );
    focus_text(&mut harness);
    one_frame(&mut harness, [text_event("i"), press(Key::Enter)]);
    assert_eq!(harness.state().1, ["i"]);
}

// RC-FIELD-6.1: each of several deletions in one frame takes one character of a masked field.
#[test]
fn deletions_in_one_frame_all_count_in_a_masked_field() {
    for (count, left) in [(1, "1234"), (2, "123"), (3, "12"), (4, "1"), (7, "")] {
        let mut harness = Harness::new_ui_state(
            |ui, value: &mut String| drop(MaskedTextField::new("Code", value, "999-999").show(ui)),
            "12345".to_owned(),
        );
        focus_text(&mut harness);
        one_frame(&mut harness, [press(Key::End)]);
        one_frame(&mut harness, vec![press(Key::Backspace); count]);
        assert_eq!(harness.state(), left, "{count} deletions");
    }
}

// RC-FIELD-6.2: while an input method composes, Enter and the arrows are its own; after it
// commits, they are the field's again.
#[test]
fn keys_inside_a_composition_belong_to_the_input_method() {
    fn composed<S>(harness: &mut Harness<'_, S>, text: &str, key: Key) {
        one_frame(harness, [preedit(text)]);
        one_frame(harness, [press(key), release(key)]);
    }
    let mut harness = palette();
    composed(&mut harness, "zoom", Key::Enter);
    assert_eq!(harness.state().len(), 0);
    let mut harness = combobox();
    composed(&mut harness, "ban", Key::Enter);
    assert_eq!(harness.state(), &None);
    one_frame(&mut harness, [Event::Ime(ImeEvent::Commit("ban".into()))]);
    one_frame(&mut harness, [press(Key::Enter)]);
    assert_eq!(harness.state().as_deref(), Some("Banana"));
    let mut harness = filtered_select();
    composed(&mut harness, "ban", Key::Enter);
    assert_eq!(harness.state(), &None);
    for key in [Key::Enter, Key::ArrowUp] {
        let mut harness = Harness::new_ui_state(
            |ui, value: &mut Option<Decimal>| drop(NumberField::new("Count", value).show(ui)),
            None,
        );
        focus_text(&mut harness);
        composed(&mut harness, "12", key);
        assert_eq!(harness.state(), &None, "{key:?}");
    }
}

/// Two records behind one form, and what the form reported with the record shown at that time.
#[derive(Default)]
struct Records {
    shown: usize,
    texts: [String; 2],
    numbers: [Option<Decimal>; 2],
    commits: Vec<(usize, String)>,
}

/// A list of the two records before a form that shows one of them.
fn records(form: impl Fn(&mut egui::Ui, &mut Records) + 'static) -> Harness<'static, Records> {
    let mut harness = Harness::new_ui_state(
        move |ui, state: &mut Records| {
            for (index, name) in ["First", "Second"].into_iter().enumerate() {
                if ui.add(Button::new(name)).clicked() {
                    state.shown = index;
                }
            }
            form(ui, state);
        },
        Records {
            texts: ["alpha".into(), "beta".into()],
            numbers: [Some(Decimal::from(5)), Some(Decimal::from(5))],
            ..Records::default()
        },
    );
    harness.run();
    harness
}

fn choose_second(harness: &mut Harness<'_, Records>) {
    harness
        .get_by_role_and_label(Role::Button, "Second")
        .click();
    harness.run();
}

// RC-FIELD-6.4: pressing another record ends the edit before the press can change what the form
// shows, so the draft goes to the record it was typed in.
#[test]
fn choosing_another_record_commits_the_draft_to_the_first() {
    let mut harness = records(|ui, state| {
        let shown = state.shown;
        let edit = NumberField::new("Count", &mut state.numbers[shown]).show(ui);
        if edit.committed {
            state.commits.push((shown, "number".into()));
        }
    });
    focus_text(&mut harness);
    one_frame(&mut harness, [key_event(Key::A, Modifiers::COMMAND)]);
    one_frame(&mut harness, [text_event("77")]);
    choose_second(&mut harness);
    let state = harness.state();
    assert_eq!(
        state.numbers,
        [Some(Decimal::from(77)), Some(Decimal::from(5))]
    );
    assert_eq!(state.commits, [(0, "number".to_owned())]);

    let forms: [fn(&mut egui::Ui, &mut Records); 4] = [
        |ui, state| {
            let shown = state.shown;
            let edit = TextField::new("Name", &mut state.texts[shown]).show(ui);
            state
                .commits
                .extend(edit.committed.map(|text| (shown, text)));
        },
        |ui, state| {
            let shown = state.shown;
            let edit = InlineTextField::new("Name", &state.texts[shown]).show(ui);
            if let Some(text) = edit.committed {
                state.texts[shown].clone_from(&text);
                state.commits.push((shown, text));
            }
        },
        |ui, state| {
            let shown = state.shown;
            let edit = InlineEdit::new("Name", &state.texts[shown]).show(ui);
            if let Some(text) = edit.save {
                state.texts[shown].clone_from(&text);
                state.commits.push((shown, text));
            }
        },
        |ui, state| {
            let shown = state.shown;
            let edit = MaskedTextField::new("Name", &mut state.texts[shown], "aaaaaaaaaa").show(ui);
            state
                .commits
                .extend(edit.committed.map(|text| (shown, text)));
        },
    ];
    for (index, form) in forms.into_iter().enumerate() {
        let mut harness = records(form);
        if index == 2 {
            harness.get_by_label("Edit Name alpha").click();
            harness.run();
        }
        focus_text(&mut harness);
        one_frame(&mut harness, [press(Key::End)]);
        one_frame(&mut harness, [text_event("x")]);
        choose_second(&mut harness);
        let state = harness.state();
        assert_eq!(state.commits, [(0, "alphax".to_owned())], "form {index}");
        assert_eq!(state.texts, ["alphax", "beta"], "form {index}");
    }
}

/// Two records of a document and a date, and the commits with the record shown at that time.
struct Pages {
    shown: usize,
    documents: [RichTextDocument; 2],
    dates: [Option<String>; 2],
    commits: Vec<(usize, String)>,
}

fn document(text: &str) -> RichTextDocument {
    let read = RichTextDocument::from_json(serde_json::json!({
        "type": "doc",
        "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": text }] }],
    }));
    let document = read.unwrap_or_else(|_| RichTextDocument::empty());
    assert_eq!(text_of(&document), text, "the schema reads the document");
    document
}

fn text_of(document: &RichTextDocument) -> String {
    let json = document.json();
    let text = json.pointer("/content/0/content/0/text");
    text.and_then(|text| text.as_str())
        .unwrap_or_default()
        .to_owned()
}

fn start(form: impl Fn(&mut egui::Ui, &mut Pages) + 'static) -> Harness<'static, Pages> {
    let mut harness = Harness::new_ui_state(
        move |ui, state: &mut Pages| {
            for (index, name) in ["First", "Second"].into_iter().enumerate() {
                if ui.add(Button::new(name)).clicked() {
                    state.shown = index;
                }
            }
            form(ui, state);
        },
        Pages {
            shown: 0,
            documents: ["alpha", "beta"].map(document),
            dates: ["2026-03-05", "2026-04-06"].map(|date| Some(date.to_owned())),
            commits: Vec::new(),
        },
    );
    harness.run();
    harness
}

fn choose(harness: &mut Harness<'_, Pages>) {
    harness
        .get_by_role_and_label(Role::Button, "Second")
        .click();
    harness.run();
    assert_eq!(harness.state().shown, 1, "the second record shows");
}

// RC-FIELD-6.4: a document commits to the record it was edited in.
#[test]
fn choosing_another_record_commits_the_document_to_the_first() {
    let mut harness = start(|ui, state| {
        let shown = state.shown;
        let edit = RichTextEditor::new("Notes", &mut state.documents[shown]).show(ui);
        state
            .commits
            .extend(edit.committed.map(|document| (shown, text_of(&document))));
    });
    harness
        .get_by_role_and_label(Role::MultilineTextInput, "Notes")
        .focus();
    harness.run();
    one_frame(&mut harness, [text_event("x")]);
    choose(&mut harness);
    let state = harness.state();
    let edited = text_of(&state.documents[0]);
    assert!(edited.contains('x'), "{edited}");
    assert_eq!(state.commits, [(0, edited)]);
    assert_eq!(text_of(&state.documents[1]), "beta");
}

// RC-FIELD-6.4: a date commits to the record it was edited in, with its calendar open or not.
#[test]
fn choosing_another_record_commits_the_date_to_the_first() {
    for open in [false, true] {
        let mut harness = start(|ui, state| {
            let shown = state.shown;
            let edit = DateTimeField::date("Due", &mut state.dates[shown]).show(ui);
            if edit.committed {
                let date = state.dates[shown].clone().unwrap_or_default();
                state.commits.push((shown, date));
            }
        });
        harness
            .get_by_role_and_label(Role::SpinButton, "Day, Due")
            .focus();
        harness.run();
        one_frame(&mut harness, [press(Key::ArrowUp)]);
        if open {
            harness
                .get_by_role_and_label(Role::Button, "Calendar")
                .click();
            harness.run();
        }
        choose(&mut harness);
        let state = harness.state();
        assert_eq!(state.commits, [(0, "2026-03-06".to_owned())], "open {open}");
        assert_eq!(state.dates[1].as_deref(), Some("2026-04-06"));
    }
}

// RC-FIELD-6.5: undo stays within the text the field shows: it does not bring back the record
// shown before.
#[test]
fn undo_does_not_bring_back_another_record() {
    let forms: [fn(&mut egui::Ui, &mut String); 5] = [
        |ui, text| drop(TextField::new("Name", text).show(ui)),
        |ui, text| drop(ui.add(Textarea::new(text).label("Name"))),
        |ui, text| drop(CodeEditor::new(text).label("Name").show(ui)),
        |ui, text| drop(ExpressionField::new("Name", text).show(ui)),
        |ui, text| drop(MaskedTextField::new("Name", text, "aaaaaaaaaa").show(ui)),
    ];
    for (index, form) in forms.into_iter().enumerate() {
        let mut harness = records(move |ui, state| form(ui, &mut state.texts[state.shown]));
        focus_text(&mut harness);
        one_frame(&mut harness, [press(Key::End)]);
        for letter in ["x", "y"] {
            one_frame(&mut harness, [text_event(letter)]);
            harness.run_steps(8);
        }
        one_frame(&mut harness, [key_event(Key::Z, Modifiers::COMMAND)]);
        assert_ne!(
            harness.state().texts[0],
            "alphaxy",
            "undo works, form {index}"
        );
        choose_second(&mut harness);
        focus_text(&mut harness);
        for _ in 0..3 {
            one_frame(&mut harness, [key_event(Key::Z, Modifiers::COMMAND)]);
        }
        assert_eq!(harness.state().texts[1], "beta", "form {index}");
    }
}
