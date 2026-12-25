//! Behaviour of the input, the text field and the field around it, driven through their
//! accessibility tree by role and label, with keys, pastes and clicks as a user would.

use egui::{Event, ImeEvent, Key, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    Button, ColorField, Decimal, InlineEdit, InlineTextField, Input, InputGroup, Issue,
    MaskedTextField, NumberField, SearchField, TextField, TextFieldType, Textarea, Validation,
    ValidationMode, ValidationStatus, Validity,
};

use super::drawing::painted_rects;
use super::support::{Drive as _, primary};

#[derive(Default)]
struct Form {
    value: String,
    other: String,
    commits: Vec<String>,
    reverts: u32,
    status: ValidationStatus,
    message: Option<String>,
    dirty: bool,
}

fn field_harness(
    value: &str,
    build: impl Fn(TextField<'_>) -> TextField<'_> + 'static,
) -> Harness<'static, Form> {
    Harness::new_ui_state(
        move |ui, form: &mut Form| {
            let edit = build(TextField::new("Host", &mut form.value)).show(ui);
            if let Some(value) = edit.committed {
                form.commits.push(value);
            }
            if edit.reverted {
                form.reverts += 1;
            }
            form.status = edit.validation.status;
            form.message = edit.validation.message;
            form.dirty = edit.dirty;
            let _ = TextField::new("Other", &mut form.other).show(ui);
        },
        Form {
            value: value.to_owned(),
            ..Form::default()
        },
    )
}

fn type_into(harness: &mut Harness<'_, Form>, label: &str, text: &str) {
    harness.focus(Role::TextInput, label).run();
    harness.type_in(Role::TextInput, label, text).run();
}

// RC-TEXT-FIELD-1.1: the text box is named by the field label; typing changes the value without
// committing it.
#[test]
fn typing_changes_the_value_without_committing() {
    let mut harness = field_harness("", |field| field);
    type_into(&mut harness, "Host", "alpha");
    assert_eq!(harness.state().value, "alpha");
    assert_eq!(harness.state().commits, Vec::<String>::new());
    assert!(harness.state().dirty);
}

// RC-TEXT-FIELD-2.1: Enter commits once; a second Enter and the blur after it commit nothing.
#[test]
fn enter_commits_once() {
    let mut harness = field_harness("", |field| field);
    type_into(&mut harness, "Host", "alpha");
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().commits, ["alpha"]);
    assert!(!harness.state().dirty);
    assert!(
        harness.has_focus(Role::TextInput, "Host"),
        "Enter keeps focus in the field"
    );
    harness.press(Key::Enter).run();
    harness.press(Key::Tab).run();
    assert_eq!(harness.state().commits, ["alpha"]);
}

// RC-TEXT-FIELD-2.1: focus leaving the field commits an edit.
#[test]
fn leaving_the_field_commits() {
    let mut harness = field_harness("old", |field| field);
    type_into(&mut harness, "Host", "-new");
    assert_eq!(harness.state().commits, Vec::<String>::new());
    harness.press(Key::Tab).run();
    assert_eq!(harness.state().commits, ["old-new"]);
    assert!(harness.has_focus(Role::TextInput, "Other"));
}

// RC-TEXT-FIELD-2.1: an Enter inside an input method composition is the input method's.
#[test]
fn enter_inside_a_composition_does_not_commit() {
    let mut harness = field_harness("", |field| field);
    harness.focus(Role::TextInput, "Host").run();
    harness.event(Event::Ime(ImeEvent::Preedit {
        text: "e".to_owned(),
        active_range_chars: None,
    }));
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().commits, Vec::<String>::new());
    harness.event(Event::Ime(ImeEvent::Commit("é".to_owned())));
    harness.run();
    assert_eq!(harness.state().value, "é");
    assert_eq!(harness.state().commits, Vec::<String>::new());
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().commits, ["é"]);
}

// RC-TEXT-FIELD-2.2: Escape puts the committed value back and keeps focus.
#[test]
fn escape_reverts_and_keeps_focus() {
    let mut harness = field_harness("kept", |field| field);
    type_into(&mut harness, "Host", "-typed");
    assert_eq!(harness.state().value, "kept-typed");
    harness.press(Key::Escape).run();
    assert_eq!(harness.state().value, "kept");
    assert_eq!(harness.state().reverts, 1);
    assert!(harness.has_focus(Role::TextInput, "Host"));
    harness.press(Key::Tab).run();
    assert_eq!(
        harness.state().commits,
        Vec::<String>::new(),
        "nothing left to commit"
    );
}

// RC-TEXT-FIELD-2.1: a field given its committed value stays dirty after a commit until the
// caller passes the new one.
#[test]
fn a_controlled_committed_value_stays_until_the_caller_passes_it() {
    let mut harness = Harness::new_ui_state(
        |ui, form: &mut Form| {
            let edit = TextField::new("Host", &mut form.value)
                .committed("saved")
                .show(ui);
            form.dirty = edit.dirty;
            if let Some(value) = edit.committed {
                form.commits.push(value);
            }
        },
        Form {
            value: "saved".to_owned(),
            ..Form::default()
        },
    );
    type_into(&mut harness, "Host", "!");
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().commits, ["saved!"]);
    assert!(harness.state().dirty);
}

// RC-TEXT-FIELD-2.3: a pasted text longer than the maximum length stays and is reported.
#[test]
fn too_long_text_is_reported_not_cut() {
    let mut harness = field_harness("", |field| field.max_length(5).show_count(true));
    harness.focus(Role::TextInput, "Host").run();
    harness.event(Event::Paste("abcdefgh".to_owned()));
    harness.run();
    assert_eq!(harness.state().value, "abcdefgh");
    assert_eq!(harness.state().status, ValidationStatus::Invalid);
    assert_eq!(
        harness.state().message.as_deref(),
        Some("Use 5 characters or fewer.")
    );
    let control = harness.get_by_role_and_label(Role::TextInput, "Host");
    let description = control.accesskit_node().description().unwrap_or_default();
    assert!(description.contains("8/5"), "{description}");
}

// RC-TEXT-FIELD-2.3: email and URL fields check their format; empty text is not checked.
#[test]
fn email_and_url_fields_check_their_format() {
    let mut harness = field_harness("", |field| field.kind(TextFieldType::Email));
    assert_eq!(harness.state().status, ValidationStatus::Valid);
    type_into(&mut harness, "Host", "someone");
    assert_eq!(
        harness.state().message.as_deref(),
        Some("Enter an email address.")
    );
    harness
        .type_in(Role::TextInput, "Host", "@example.invalid")
        .run();
    assert_eq!(harness.state().status, ValidationStatus::Valid);

    let mut harness = field_harness("", |field| field.kind(TextFieldType::Url));
    type_into(&mut harness, "Host", "//example.com");
    assert_eq!(harness.state().status, ValidationStatus::Invalid);
}

// RC-FIELD-3.1: a required field left empty is invalid, and the text box says so.
#[test]
fn a_required_empty_field_is_invalid() {
    let harness = field_harness("", |field| field.required(true));
    assert_eq!(
        harness.state().message.as_deref(),
        Some("A value is required.")
    );
    let control = harness.get_by_role_and_label(Role::TextInput, "Host");
    assert!(control.accesskit_node().is_required());
    assert!(control.accesskit_node().data().invalid().is_some());
}

// RC-FIELD-3.1: the caller's issues show after the field's own, errors before warnings.
#[test]
fn caller_issues_show() {
    let harness = field_harness("taken", |field| {
        field.validate(|value| {
            if value == "taken" {
                vec![
                    Issue::warning("Unusual."),
                    Issue::error("That name is taken."),
                ]
            } else {
                Vec::new()
            }
        })
    });
    assert_eq!(harness.state().status, ValidationStatus::Invalid);
    assert_eq!(
        harness.state().message.as_deref(),
        Some("That name is taken.")
    );
}

// RC-FIELD-3.3: with the blur mode, validation shows once focus has left the field.
#[test]
fn blur_mode_waits_for_focus_to_leave() {
    let mut harness = field_harness("", |field| {
        field.required(true).validation_mode(ValidationMode::Blur)
    });
    assert_eq!(harness.state().status, ValidationStatus::Valid);
    harness.focus(Role::TextInput, "Host").run();
    assert_eq!(harness.state().status, ValidationStatus::Valid);
    harness.press(Key::Tab).run();
    assert_eq!(harness.state().status, ValidationStatus::Invalid);
}

// RC-TEXT-FIELD-1.3: a read-only field refuses typing and never commits; its text is the
// control's value, so it can be selected and copied.
#[test]
fn read_only_field_refuses_edits() {
    let mut harness = field_harness("fixed.example.invalid", |field| field.read_only(true));
    type_into(&mut harness, "Host", "x");
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().value, "fixed.example.invalid");
    assert_eq!(harness.state().commits, Vec::<String>::new());
    let control = harness.get_by_role_and_label(Role::TextInput, "Host");
    assert!(control.accesskit_node().is_read_only());
    assert_eq!(control.value().as_deref(), Some("fixed.example.invalid"));
}

// RC-TEXT-FIELD-1.3: a disabled field takes no focus, no text and commits nothing.
#[test]
fn disabled_field_cannot_submit() {
    let mut harness = field_harness("idle", |field| field.enabled(false));
    harness.focus(Role::TextInput, "Host").run();
    harness.event(egui::Event::Text("x".to_owned()));
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().value, "idle");
    assert_eq!(harness.state().commits, Vec::<String>::new());
}

#[derive(Default)]
struct Secret {
    value: String,
    last: String,
}

fn secret_harness() -> Harness<'static, Secret> {
    Harness::new_ui_state(
        |ui, secret: &mut Secret| {
            let edit = TextField::new("Access key", &mut secret.value)
                .kind(TextFieldType::Password)
                .allows_reveal(true)
                .show(ui);
            secret.last = format!("{edit:?}");
        },
        Secret::default(),
    )
}

fn tree_mentions(harness: &Harness<'_, Secret>, text: &str) -> bool {
    let text = text.to_owned();
    harness
        .query_all_by(move |node| {
            [node.label(), node.value(), node.description()]
                .into_iter()
                .flatten()
                .any(|part| part.contains(&text))
        })
        .next()
        .is_some()
}

// RC-TEXT-FIELD-3.2: masked text never reaches the accessibility tree or the response's debug
// output; the reveal button shows it and keeps focus in the text.
#[test]
fn masked_text_stays_hidden_until_revealed() {
    let mut harness = secret_harness();
    harness.focus(Role::PasswordInput, "Access key").run();
    harness.type_in(Role::PasswordInput, "Access key", "hunter22");
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().value, "hunter22");
    assert!(!tree_mentions(&harness, "hunter22"));
    assert!(
        !harness.state().last.contains("hunter22"),
        "{}",
        harness.state().last
    );

    harness.click(Role::Button, "Show Access key").run();
    assert!(tree_mentions(&harness, "hunter22"));
    assert!(
        harness.has_focus(Role::TextInput, "Access key"),
        "a pointer press keeps focus in the text"
    );
}

// RC-TEXT-FIELD-3.2: copying or cutting masked text puts nothing on the clipboard.
#[test]
fn masked_text_is_never_copied() {
    let mut harness = secret_harness();
    harness.focus(Role::PasswordInput, "Access key").run();
    harness
        .type_in(Role::PasswordInput, "Access key", "hunter22")
        .run();
    harness.key_press_modifiers(egui::Modifiers::COMMAND, Key::A);
    harness.event(Event::Copy);
    harness.step();
    let copied = harness.output().platform_output.commands.iter().any(
        |command| matches!(command, egui::OutputCommand::CopyText(text) if text.contains("hunter")),
    );
    assert!(!copied);
}

// RC-TEXT-FIELD-2.4: the restore button shows while dirty and puts the committed value back.
#[test]
fn restore_button_puts_the_committed_value_back() {
    let mut harness = field_harness("first", |field| field.show_restore_button(true));
    assert!(!harness.shows(Role::Button, "Restore Host"));
    type_into(&mut harness, "Host", "!");
    harness.click(Role::Button, "Restore Host").run();
    assert_eq!(harness.state().value, "first");
    assert_eq!(harness.state().commits, Vec::<String>::new());
    assert!(!harness.shows(Role::Button, "Restore Host"));
}

// RC-TEXT-FIELD-2.1: each field keeps its own draft.
#[test]
fn two_fields_keep_their_own_values() {
    let mut harness = field_harness("", |field| field);
    type_into(&mut harness, "Host", "one");
    type_into(&mut harness, "Other", "two");
    assert_eq!(harness.state().value, "one");
    assert_eq!(harness.state().other, "two");
    assert_eq!(harness.state().commits, ["one"]);
}

// RC-INPUT-1.1: the plain input edits its value and is named by its label.
#[test]
fn input_edits_its_value() {
    let mut harness = Harness::new_ui_state(
        |ui, value: &mut String| {
            let _ = ui.add(Input::new(value).label("Search").placeholder("Find…"));
            let _go = ui.add(Button::new("Go"));
        },
        String::new(),
    );
    harness.focus(Role::TextInput, "Search").run();
    harness.type_in(Role::TextInput, "Search", "query").run();
    assert_eq!(harness.state(), "query");
}

// RC-FIELD-3.1: the order the field decides its status in.
#[test]
fn validation_order() {
    let required = Validation::decide(true, true, vec![Issue::error("x")], true);
    assert_eq!(required.status, ValidationStatus::Invalid);
    assert_eq!(required.issues[0].validity, Some(Validity::ValueMissing));
    let pending = Validation::decide(false, false, vec![Issue::warning("w")], true);
    assert_eq!(pending.status, ValidationStatus::Pending);
    let warning = Validation::decide(false, false, vec![Issue::warning("w")], false);
    assert_eq!(warning.status, ValidationStatus::Warning);
    assert_eq!(warning.message.as_deref(), Some("w"));
}

// RC-FIELD-1.7: help shows inline before the description and describes the control by default; with a help button, the
// button named "Help for <label>" carries it instead and the control's description leaves it out.
#[test]
fn field_help_is_inline_unless_a_button_shows_it() {
    let mut harness = Harness::new_ui_state(
        |ui, values: &mut [String; 2]| {
            let [inline, button] = values;
            let _ = TextField::new("Street", inline)
                .description("Where it goes.")
                .help("No house number.")
                .show(ui);
            let _ = TextField::new("Town", button)
                .description("Where it goes.")
                .help("The post town.")
                .help_button(true)
                .show(ui);
        },
        [String::new(), String::new()],
    );
    harness.run();
    let street = harness.get_by_role_and_label(Role::TextInput, "Street");
    assert_eq!(
        street.accesskit_node().description().as_deref(),
        Some("No house number. Where it goes.")
    );
    assert!(!harness.shows_label("Help for Street"));

    let town = harness.get_by_role_and_label(Role::TextInput, "Town");
    assert_eq!(
        town.accesskit_node().description().as_deref(),
        Some("Where it goes.")
    );
    let help = harness.get_by_role_and_label(Role::Button, "Help for Town");
    assert_eq!(
        help.accesskit_node().description().as_deref(),
        Some("The post town.")
    );
}

// RC-FIELD-1.8: the label line is `line-height: 1.5` of the label's type, as in the document.
#[test]
fn field_label_takes_a_css_line() {
    let mut harness = Harness::new_ui_state(
        |ui, line: &mut f32| {
            let theme = rusty_theme::Theme::of(ui);
            *line = theme.line_height(
                theme
                    .control_font(rusty_theme::Size::Md, rusty_theme::Weight::Medium)
                    .size,
            );
            let mut value = String::new();
            let _ = TextField::new("Name", &mut value).show(ui);
        },
        0.0,
    );
    harness.run();
    let line = *harness.state();
    let label = harness.rect_of(Role::Label, "Name");
    assert!((label.height() - line).abs() < 0.01, "{label:?} vs {line}");
}

/// Where each run of `text` puts its first glyph's baseline.
fn baselines(harness: &Harness<'_>, text: &str) -> Vec<f32> {
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "an egui enum: only the named variants act here, and egui adds more"
    )]
    fn walk(shape: &egui::Shape, text: &str, found: &mut Vec<f32>) {
        match shape {
            egui::Shape::Text(run) if run.galley.job.text == text => {
                let row = &run.galley.rows[0];
                found.push(run.pos.y + row.pos.y + row.glyphs[0].pos.y);
            }
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, text, found)),
            _ => {}
        }
    }
    let mut found = Vec::new();
    for clipped in &harness.output().shapes {
        walk(&clipped.shape, text, &mut found);
    }
    found
}

/// A field of the placeholder test: it shows its placeholder, or the same text typed.
type Sample = fn(&mut egui::Ui, &'static str, bool);

// RC-TEXT-FIELD-1.5: typing over a placeholder keeps the baseline, on one line and on several.
#[test]
fn typed_text_sits_on_the_placeholders_line() {
    let samples: [(&str, Sample); 8] = [
        ("input", |ui, text, typed| {
            ui.add(Input::new(&mut value_of(text, typed)).placeholder(text));
        }),
        ("textarea", |ui, text, typed| {
            ui.add(Textarea::new(&mut value_of(text, typed)).placeholder(text));
        }),
        ("search", |ui, text, typed| {
            let mut query = value_of(text, typed);
            let _ = SearchField::new("Search", &mut query)
                .placeholder(text)
                .show(ui);
        }),
        ("group", |ui, text, typed| {
            ui.add(InputGroup::input(&mut value_of(text, typed)).placeholder(text));
        }),
        ("group textarea", |ui, text, typed| {
            ui.add(InputGroup::textarea(&mut value_of(text, typed)).placeholder(text));
        }),
        ("number", |ui, text, typed| {
            let mut value = typed.then(|| Decimal::from(12));
            let _ = NumberField::new("Number", &mut value)
                .placeholder(text)
                .show(ui);
        }),
        ("color", |ui, text, typed| {
            let mut value = typed.then(|| text.to_owned());
            let _ = ColorField::new("Color", &mut value)
                .placeholder(text)
                .show(ui);
        }),
        ("inline", |ui, text, typed| {
            let _ = InlineTextField::new("Inline", &value_of(text, typed))
                .placeholder(text)
                .show(ui);
        }),
    ];
    let mut wrong = Vec::new();
    for (name, show) in samples {
        let text = match name {
            "color" => "#336699",
            _ => "12",
        };
        let baseline = |typed: bool| {
            let mut installed = false;
            let mut harness = Harness::builder()
                .with_size([400.0, 200.0])
                .build_ui(move |ui| {
                    if !installed {
                        rusty_components::theme::install(
                            ui.ctx(),
                            rusty_components::Flavor::Reference,
                        );
                        installed = true;
                    }
                    show(ui, text, typed);
                });
            harness.run();
            baselines(&harness, text)
        };
        let (placeholder, typed) = (baseline(false), baseline(true));
        // egui rounds typed text to whole pixels, not the placeholder.
        let same = matches!((&placeholder[..], &typed[..]), ([a], [b]) if (a - b).abs() <= 0.6);
        if !same {
            wrong.push(format!(
                "{name}: placeholder {placeholder:?}, typed {typed:?}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

fn value_of(text: &str, typed: bool) -> String {
    if typed {
        text.to_owned()
    } else {
        String::new()
    }
}

// RC-TEXT-FIELD-3.3: a number in the library's own words groups its thousands, as ui-components' messages
// do.
#[test]
fn counts_group_their_thousands() {
    let mut harness = Harness::new_ui_state(
        |ui, text: &mut String| {
            TextField::new("Note", text)
                .show_count(true)
                .max_length(5000)
                .show(ui);
        },
        "a".repeat(1234),
    );
    harness.run();
    harness.get_by_label_contains("1,234/5,000");
    assert_eq!(
        rusty_components::strings::selected_count(1234),
        "1,234 selected"
    );
    assert_eq!(
        rusty_components::strings::match_total(12_345),
        "12,345 matches"
    );
    assert_eq!(rusty_components::format_bytes(1000), "1,000 B");
    assert_eq!(rusty_components::format_bytes(1536), "1.5 KB");
}

/// Two records shown one at a time in one field, which `show` draws.
#[derive(Default)]
struct Records {
    texts: [String; 2],
    shown: usize,
    commits: Vec<String>,
    dirty: bool,
}

/// What a records field reports: its commit and whether it is dirty.
type RecordField = fn(&mut egui::Ui, &mut String) -> (Option<String>, bool);

fn records_harness(texts: [&str; 2], field: RecordField) -> Harness<'static, Records> {
    Harness::new_ui_state(
        move |ui, records: &mut Records| {
            for (at, name) in ["First", "Second"].into_iter().enumerate() {
                if ui.add(Button::new(name)).clicked() {
                    records.shown = at;
                }
            }
            let (committed, dirty) = field(ui, &mut records.texts[records.shown]);
            records.commits.extend(committed);
            records.dirty = dirty;
        },
        Records {
            texts: texts.map(str::to_owned),
            ..Records::default()
        },
    )
}

/// Shows the second record, then focuses the field, presses Escape and leaves it.
fn assert_another_record_commits(texts: [&str; 2], field: RecordField) {
    let mut harness = records_harness(texts, field);
    harness.run();
    harness.click(Role::Button, "Second").run();
    assert!(!harness.state().dirty, "another record is no edit");
    harness.focus(Role::TextInput, "Field").run();
    harness.press(Key::Escape).run();
    harness.focus(Role::Button, "First").run();
    assert_eq!(harness.state().texts, texts, "Escape restored the text");
    assert_eq!(
        harness.state().commits,
        Vec::<String>::new(),
        "leaving after Escape commits nothing"
    );
}

// RC-TEXT-FIELD-2.1: a value that changes while the field is not being edited is the committed
// one from then on, so Escape and leaving never bring back another record's text.
#[test]
fn another_records_value_is_the_committed_one() {
    assert_another_record_commits(["alpha", "beta"], |ui, text| {
        let edit = TextField::new("Field", text).show(ui);
        (edit.committed, edit.dirty)
    });
}

// RC-MASKED-TEXT-FIELD-1.1: the same through a mask.
#[test]
fn another_records_masked_value_is_the_committed_one() {
    assert_another_record_commits(["12", "34"], |ui, text| {
        let edit = rusty_components::MaskedTextField::new("Field", text, "99").show(ui);
        (edit.committed, edit.text.dirty)
    });
}

// RC-TEXT-FIELD-2.1: Escape still puts back the text the record had when its edit began.
#[test]
fn escape_reverts_to_the_shown_records_text() {
    let mut harness = records_harness(["alpha", "beta"], |ui, text| {
        let edit = TextField::new("Field", text).show(ui);
        (edit.committed, edit.dirty)
    });
    harness.click(Role::Button, "Second").run();
    let field = harness.get_by_role_and_label(Role::TextInput, "Field");
    field.focus();
    field.type_text("!");
    harness.run();
    assert!(harness.state().dirty);
    harness.press(Key::Escape).run();
    assert_eq!(harness.state().texts, ["alpha", "beta"]);
}

// RC-TEXT-FIELD-2.1: a text assistive technology sets without moving focus commits.
#[test]
fn a_text_set_without_focus_commits() {
    let mut harness = field_harness("one", |field| field);
    harness.run();
    harness
        .get_by_role_and_label(Role::TextInput, "Host")
        .set_text_value_accesskit("two");
    harness.run();
    assert_eq!(harness.state().commits, ["two"]);
    assert!(!harness.state().dirty);
}

// RC-FIELD-3.1: blank text counts as empty for the required check, trimmed or not.
#[test]
fn a_required_field_of_spaces_is_invalid() {
    let harness = field_harness("   ", |field| field.required(true));
    assert_eq!(
        harness.state().message.as_deref(),
        Some("A value is required.")
    );
}

// RC-TEXT-FIELD-2.3: a URL field reads a link as the URL standard does: a space is fine after the
// host, a host or port no address can have is not.
#[test]
fn url_fields_read_links_as_the_standard_does() {
    let status = |text: &str| {
        field_harness(text, |field| field.kind(TextFieldType::Url))
            .state()
            .status
    };
    for text in [
        "https://example.com",
        "https://example.com/My file.pdf",
        "http://a?b c",
        " https://example.com ",
        "http://user:pass@example.com:8080/",
        "http://example.com:/",
        "http://[::1]:80/",
        "http://127.0.0.1",
        "http://127.1",
        "http://b\u{fc}cher.example",
        "http://1.2.3.4.example",
        "mailto:someone@example.com",
        "file:///home/notes.txt",
    ] {
        assert_eq!(status(text), ValidationStatus::Valid, "{text}");
    }
    for text in [
        "example.com",
        "//example.com",
        "http://",
        "http://:80",
        "http://a b/",
        "http://example.com:99999",
        "http://a:x",
        "http://[::1",
        "http://[::1]x",
        "http://[1:2]",
        "http://1.2.3.256",
        "http://1.2.3.4.5",
        "http://a.09",
        "http://a<b",
        "http://a%zz",
        "http://a%20b",
    ] {
        assert_eq!(status(text), ValidationStatus::Invalid, "{text}");
    }
}

/// Growth of egui's memory for each new page of one field, over `pages` pages of ever new ids.
fn growth(mut field: impl FnMut(&mut egui::Ui) + 'static) -> usize {
    let mut harness = Harness::new_ui_state(
        move |ui, page: &mut usize| {
            ui.push_id(*page, |ui| field(ui));
        },
        0_usize,
    );
    let mut kept = |pages: usize| {
        for _ in 0..pages {
            *harness.state_mut() += 1;
            harness.step();
        }
        harness.ctx.data(egui::util::IdTypeMap::len)
    };
    let before = kept(200);
    let after = kept(200);
    (after - before) / 200
}

// RC-FIELD-6.6: fields under ever new ids, as rows that come and go have, leave nothing of theirs
// behind.
#[test]
fn fields_that_only_showed_a_value_leave_no_state() {
    // egui itself keeps the caret of every text edit.
    let one = |ui: &mut egui::Ui| {
        let label = ui.label("Host").id;
        ui.text_edit_singleline(&mut "1".to_owned())
            .labelled_by(label);
    };
    assert_eq!(growth(one), 1);
    let text = || "1".to_owned();
    assert_eq!(
        growth(move |ui| {
            let _ = TextField::new("Host", &mut text()).show(ui);
        }),
        1
    );
    assert_eq!(
        growth(|ui| {
            let _ = NumberField::new("Host", &mut Some(Decimal::from(1))).show(ui);
        }),
        1
    );
    assert_eq!(
        growth(move |ui| {
            let _ = MaskedTextField::new("Host", &mut text(), "99").show(ui);
        }),
        1
    );
    assert_eq!(
        growth(|ui| {
            let _ = InlineTextField::new("Host", "1").show(ui);
        }),
        1
    );
    assert_eq!(
        growth(move |ui| {
            let _ = ui.add(Textarea::new(&mut text()).label("Host"));
        }),
        // And where every scroll area stands.
        2
    );
    assert_eq!(
        growth(|ui| {
            let _ = InlineEdit::new("Host", "1").show(ui);
        }),
        0
    );
}

// RC-FIELD-6.6: what the reader left in a field out of view is there when it comes back.
#[test]
fn a_field_out_of_view_keeps_an_unread_draft_and_its_message() {
    struct Page {
        shown: bool,
        number: Option<Decimal>,
        text: String,
        message: Option<String>,
    }
    let mut harness = Harness::new_ui_state(
        |ui, page: &mut Page| {
            if page.shown {
                let _ = NumberField::new("Count", &mut page.number).show(ui);
                let edit = TextField::new("Name", &mut page.text)
                    .required(true)
                    .show(ui);
                page.message = edit.validation.message;
            }
        },
        Page {
            shown: true,
            number: None,
            text: "a".to_owned(),
            message: None,
        },
    );
    harness.run();
    harness.focus(Role::TextInput, "Name").run();
    harness.press(Key::Backspace).run();
    harness.focus(Role::SpinButton, "Count").run();
    harness.event(Event::Text("12x".to_owned()));
    harness.run();
    harness.focus(Role::TextInput, "Name").run();
    harness.press(Key::Tab).run();
    let message = harness.state().message.clone();
    assert!(message.is_some(), "the empty name shows its message");
    harness.state_mut().shown = false;
    harness.run_steps(200);
    harness.state_mut().shown = true;
    harness.run();
    assert_eq!(harness.state().message, message);
    assert_eq!(
        harness.value_of(Role::SpinButton, "Count").as_deref(),
        Some("12x")
    );
}

// RC-FIELD-1.1, RC-FIELD-1.3, RC-FIELD-1.4, RC-FIELD-3.4: the label names the control; a required
// field draws its asterisk and marks the control required; the description and the message
// describe the control, which is marked invalid while the field is.
#[test]
fn the_field_names_and_describes_its_control() {
    let mut harness = field_harness("", |field| {
        field.required(true).description("Where the server runs.")
    });
    harness.run();
    let control = harness.get_by_role_and_label(Role::TextInput, "Host");
    assert!(control.accesskit_node().is_required());
    assert!(control.accesskit_node().data().invalid().is_some());
    assert_eq!(
        control.accesskit_node().description().as_deref(),
        Some("Where the server runs. A value is required.")
    );
    let asterisk = harness.output().shapes.iter().any(|clipped| {
        matches!(&clipped.shape, egui::epaint::Shape::Text(text) if text.galley.text().trim() == "*")
    });
    assert!(asterisk, "the label is followed by an asterisk");
    type_into(&mut harness, "Host", "db1");
    harness.press(Key::Tab).run();
    let control = harness.get_by_role_and_label(Role::TextInput, "Host");
    assert!(control.accesskit_node().data().invalid().is_none());
    assert_eq!(
        control.accesskit_node().description().as_deref(),
        Some("Where the server runs.")
    );
}

// RC-TEXT-FIELD-1.4: each field keeps its draft under its label, or its `id_salt`, so two fields
// never share one: typing into the first leaves the second as it was.
#[test]
fn fields_keep_their_own_drafts() {
    let mut harness = Harness::new_ui_state(
        |ui, values: &mut [String; 4]| {
            let [street, town, first, second] = values;
            let _ = TextField::new("Street", street).show(ui);
            let _ = TextField::new("Town", town).show(ui);
            let _ = TextField::new("Name", first).id_salt("first").show(ui);
            let _ = TextField::new("Name", second).id_salt("second").show(ui);
        },
        [String::new(), String::new(), String::new(), String::new()],
    );
    harness.run();
    harness.focus(Role::TextInput, "Street").run();
    harness.type_in(Role::TextInput, "Street", "Elm").run();
    let names: Vec<_> = harness
        .get_all_by_role_and_label(Role::TextInput, "Name")
        .collect();
    if let Some(first) = names.first() {
        first.focus();
    }
    harness.run();
    let names: Vec<_> = harness
        .get_all_by_role_and_label(Role::TextInput, "Name")
        .collect();
    if let Some(first) = names.first() {
        first.type_text("Ada");
    }
    harness.run();
    let value = |node: &egui_kittest::Node<'_>| node.accesskit_node().value().unwrap_or_default();
    assert_eq!(
        value(&harness.get_by_role_and_label(Role::TextInput, "Street")),
        "Elm"
    );
    assert_eq!(
        value(&harness.get_by_role_and_label(Role::TextInput, "Town")),
        ""
    );
    let names: Vec<String> = harness
        .get_all_by_role_and_label(Role::TextInput, "Name")
        .map(|node| value(&node))
        .collect();
    assert_eq!(names, ["Ada", ""]);
}

// RC-TEXT-FIELD-1.2: one line by default; `multiline` shows 3 rows in a frame 64 px high at
// least; rows set with `rows` size the area by its text alone, without that minimum, and stop
// growing at their maximum, where it scrolls.
#[test]
fn multiline_fields_size_by_their_rows() {
    #[derive(Default)]
    struct Page {
        values: [String; 4],
        /// Each field's whole height, label included.
        heights: [f32; 4],
    }
    let mut harness = Harness::new_ui_state(
        |ui, page: &mut Page| {
            let [one, default, short, three] = &mut page.values;
            let heights = [
                ui.scope(|ui| TextField::new("One", one).show(ui)),
                ui.scope(|ui| TextField::new("Default", default).multiline(true).show(ui)),
                ui.scope(|ui| {
                    TextField::new("Short", short)
                        .multiline(true)
                        .rows(1, Some(3))
                        .show(ui)
                }),
                ui.scope(|ui| {
                    TextField::new("Three", three)
                        .multiline(true)
                        .rows(3, Some(3))
                        .show(ui)
                }),
            ]
            .map(|shown| shown.response.rect.height());
            page.heights = heights;
        },
        Page::default(),
    );
    harness.run();
    let text =
        |harness: &Harness<'_, Page>, role, label: &str| harness.rect_of(role, label).height();
    // A one-line text box fills its frame, so the rest of its height is the label's.
    let one = text(&harness, Role::TextInput, "One");
    let label = harness.state().heights[0] - one;
    let frame = |harness: &Harness<'_, Page>, index: usize| harness.state().heights[index] - label;
    let short = text(&harness, Role::MultilineTextInput, "Short");
    let three = text(&harness, Role::MultilineTextInput, "Three");
    let default = text(&harness, Role::MultilineTextInput, "Default");
    assert!(
        (default - three).abs() < 0.5,
        "{default} vs three rows' {three}"
    );
    assert!(short < three - 10.0, "{short} vs {three}");
    assert!(frame(&harness, 1) >= 64.0 - 0.5, "{}", frame(&harness, 1));
    assert!(frame(&harness, 3) < 64.0, "{}", frame(&harness, 3));
    for label in ["Short", "Three"] {
        harness.focus(Role::MultilineTextInput, label).run();
        for line in ["a", "b", "c", "d", "e"] {
            harness.type_in(Role::MultilineTextInput, label, line).run();
            harness.press(Key::Enter).run();
        }
    }
    // The text runs past three rows, and both frames stop at three: the rest scrolls.
    let text_height = text(&harness, Role::MultilineTextInput, "Short");
    let (grown, most) = (frame(&harness, 2), frame(&harness, 3));
    assert!(text_height > most, "{text_height} vs {most}");
    assert!(
        (grown - most).abs() < 0.5,
        "five lines in at most three rows: {grown} vs {most}"
    );
}

/// Where a field's parts land in one layout: the label node, the text box and the painted
/// description, beside the whole field.
struct Parts {
    label: Option<egui::Rect>,
    input: egui::Rect,
    /// The words painted in the text box.
    words: Option<egui::Rect>,
    description: Option<egui::Rect>,
    field: egui::Rect,
}

/// Where `text` is painted, by its galley's rectangle.
fn painted_at<S>(harness: &Harness<'_, S>, text: &str) -> Option<egui::Rect> {
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "an egui enum: only the named variants act here, and egui adds more"
    )]
    fn walk(shape: &egui::Shape, text: &str) -> Option<egui::Rect> {
        match shape {
            egui::Shape::Text(run) if run.galley.job.text == text => {
                Some(run.galley.rect.translate(run.pos.to_vec2()))
            }
            egui::Shape::Vec(shapes) => shapes.iter().find_map(|shape| walk(shape, text)),
            _ => None,
        }
    }
    harness
        .output()
        .shapes
        .iter()
        .find_map(|clipped| walk(&clipped.shape, text))
}

fn laid_out(layout: rusty_components::LabelLayout) -> Parts {
    let mut harness = Harness::new_ui_state(
        move |ui, field: &mut egui::Rect| {
            let mut value = "Rye".to_owned();
            *field = ui
                .scope(|ui| {
                    let _ = TextField::new("Name", &mut value)
                        .label_layout(layout)
                        .description("As on the card.")
                        .show(ui);
                })
                .response
                .rect;
        },
        egui::Rect::NOTHING,
    );
    harness.run();
    Parts {
        label: harness
            .query_by_role_and_label(Role::Label, "Name")
            .or_else(|| harness.query_by_role_and_label(Role::Label, "Name:"))
            .map(|label| label.rect()),
        input: harness.rect_of(Role::TextInput, "Name"),
        words: painted_at(&harness, "Rye"),
        description: painted_at(&harness, "As on the card."),
        field: *harness.state(),
    }
}

// RC-FIELD-1.2: the label sits above the control by default, before it with a colon taking at
// most half the field, after it, or nowhere while still naming the text box.
#[test]
fn label_layouts_place_the_label() {
    use rusty_components::LabelLayout;
    let above = laid_out(LabelLayout::LabelControl);
    let label = above.label.expect("a label above");
    assert!(
        label.bottom() <= above.input.top(),
        "{label:?} {:?}",
        above.input
    );
    assert!((label.left() - above.field.left()).abs() < 0.5);

    let colon = laid_out(LabelLayout::LabelColonControl);
    let label = colon.label.expect("a label before");
    let colon_words = colon.words.expect("the value");
    assert!(
        label.right() <= colon.input.left(),
        "{label:?} {:?}",
        colon.input
    );
    assert!(
        (label.center().y - colon_words.center().y).abs() <= 1.0,
        "{label:?} beside {colon_words:?}"
    );
    assert!(label.width() <= colon.field.width() / 2.0 + 0.5);
    let description = colon.description.expect("a description");
    assert!(
        description.top() > label.center().y,
        "{description:?} under {label:?}"
    );
    assert!(
        description.left() >= label.right() - 0.5,
        "the description starts under the control: {description:?}"
    );

    let after = laid_out(LabelLayout::ControlLabel);
    let label = after.label.expect("a label after");
    let after_words = after.words.expect("the value");
    assert!(
        label.left() >= after.input.right(),
        "{label:?} {:?}",
        after.input
    );
    assert!(
        (label.center().y - after_words.center().y).abs() <= 1.0,
        "{label:?} beside {after_words:?}"
    );

    let none = laid_out(LabelLayout::ControlOnly);
    assert!(none.label.is_none(), "a hidden label still draws");
}

/// How tall a field stands, with or without a message.
fn field_height(density: rusty_components::Density, message: Option<&'static str>) -> f32 {
    let mut harness = Harness::new_ui_state(
        move |ui, height: &mut f32| {
            let mut value = String::new();
            *height = ui
                .scope(|ui| {
                    let _ = TextField::new("Name", &mut value)
                        .density(density)
                        .error(message)
                        .show(ui);
                })
                .response
                .rect
                .height();
        },
        0.0,
    );
    harness.run();
    *harness.state()
}

// RC-FIELD-1.5: the default density keeps the message line, so a message moves nothing; a
// compact field takes it only while a message shows.
#[test]
fn density_keeps_or_takes_the_message_line() {
    use rusty_components::Density;
    let resting = field_height(Density::Default, None);
    assert!((field_height(Density::Default, Some("Required.")) - resting).abs() < 0.5);
    let compact = field_height(Density::Compact, None);
    assert!(compact < resting, "{compact} vs {resting}");
    assert!(field_height(Density::Compact, Some("Required.")) > compact + 0.5);
}

// RC-FIELD-1.6: a field is 280 px wide, never wider than its space, unless `width` says.
#[test]
fn fields_are_280_wide_within_their_space() {
    let widths = [(None, 600.0), (None, 200.0), (Some(350.0), 600.0)].map(|(width, room)| {
        let mut harness = Harness::builder()
            .with_size(egui::vec2(room, 200.0))
            .build_ui_state(
                move |ui, drawn: &mut f32| {
                    let mut value = String::new();
                    *drawn = ui
                        .scope(|ui| {
                            let field = TextField::new("Name", &mut value);
                            let _ = match width {
                                Some(width) => field.width(width),
                                None => field,
                            }
                            .show(ui);
                        })
                        .response
                        .rect
                        .width();
                },
                0.0,
            );
        harness.run();
        (*harness.state(), harness.ctx.content_rect().width())
    });
    let [(wide, _), (narrow, room), (set, _)] = widths;
    assert!((wide - 280.0).abs() < 0.5, "{wide}");
    assert!(narrow < 280.0 && narrow <= room, "{narrow} in {room}");
    assert!((set - 350.0).abs() < 0.5, "{set}");
}

// RC-FIELD-3.2: an issue carries its severity, message and validity state; only errors make
// the field invalid.
#[test]
fn issues_carry_severity_message_and_validity() {
    let short = Issue::error("Too short.").with_validity(Validity::TooShort);
    assert_eq!(
        (short.severity, short.message.as_str(), short.validity),
        (
            rusty_components::Severity::Error,
            "Too short.",
            Some(Validity::TooShort)
        )
    );
    let unusual = Issue::warning("Unusual.");
    assert_eq!(
        (unusual.severity, unusual.validity),
        (rusty_components::Severity::Warning, None)
    );
    assert!(!Validation::decide(false, false, vec![unusual.clone()], false).is_invalid());
    let both = Validation::decide(false, false, vec![unusual, short], false);
    assert!(both.is_invalid());
    assert_eq!(both.message.as_deref(), Some("Too short."));
}

/// The control frame around the text input `label`: the smallest stroked rectangle holding it.
fn frame_around(harness: &Harness<'_, Form>, label: &str) -> egui::epaint::RectShape {
    let input = harness.rect_of(Role::TextInput, label);
    let rects = painted_rects(&harness.output().shapes);
    let frame = rects
        .iter()
        .filter(|rect| {
            rect.stroke.width > 0.0
                && rect.rect.x_range().contains(input.left())
                && rect.rect.x_range().contains(input.right())
                && rect.rect.y_range().contains(input.top())
        })
        .cloned()
        .min_by(|a, b| a.rect.area().total_cmp(&b.rect.area()));
    let Some(frame) = frame else {
        panic!("{label} has a frame around {input:?}: {rects:?}");
    };
    frame
}

// RC-TEXT-FIELD-3.1: adornments sit inside the frame before and after the text, 6 px from it;
// without them the text sits 8 px inside the frame; an invalid field's border is in danger; the
// reveal button sits before the end adornment; pressing the frame's padding focuses the text.
#[test]
fn adornments_padding_and_the_frame() {
    let mut harness = field_harness("12", |field| {
        field
            .start_adornment(|ui| drop(ui.label("$")))
            .end_adornment(|ui| drop(ui.label("kg")))
    });
    harness.run();
    let frame = frame_around(&harness, "Host").rect;
    let input = harness.rect_of(Role::TextInput, "Host");
    let start = crate::drawing::painted_text(&harness, "$").rect;
    let end = crate::drawing::painted_text(&harness, "kg").rect;
    assert!(
        (start.left() - frame.left() - 8.0).abs() < 0.5,
        "{start:?} in {frame:?}"
    );
    assert!(
        (input.left() - start.right() - 6.0).abs() < 0.5,
        "{input:?} after {start:?}"
    );
    assert!(
        (end.left() - input.right() - 6.0).abs() < 0.5,
        "{end:?} after {input:?}"
    );
    assert!(end.right() <= frame.right(), "inside the frame");
    let other = frame_around(&harness, "Other").rect;
    let plain = harness.rect_of(Role::TextInput, "Other");
    assert!(
        (plain.left() - other.left() - 8.0).abs() < 0.5,
        "{plain:?} in {other:?}"
    );
    assert!(
        (other.right() - plain.right() - 8.0).abs() < 0.5,
        "{plain:?} in {other:?}"
    );

    // A press on the padding focuses the text.
    let padding = egui::pos2(other.left() + 3.0, other.center().y);
    harness.hover_at(padding);
    harness.drag_at(padding);
    harness.drop_at(padding);
    harness.run();
    harness.run();
    assert!(harness.has_focus(Role::TextInput, "Other"));

    let mut invalid = field_harness("12", |field| field.error(Some("Not a host.")));
    invalid.run();
    let theme = rusty_theme::Theme::of_ctx(&invalid.ctx);
    assert_eq!(
        frame_around(&invalid, "Host").stroke.color,
        theme.tokens.danger.color(),
        "an invalid field's border is in danger"
    );

    let mut secret = field_harness("hunter", |field| {
        field
            .kind(TextFieldType::Password)
            .allows_reveal(true)
            .end_adornment(|ui| drop(ui.label("key")))
    });
    secret.run();
    let reveal = secret.rect_of(Role::Button, "Show Host");
    let adornment = crate::drawing::painted_text(&secret, "key").rect;
    assert!(
        reveal.right() <= adornment.left(),
        "the reveal button sits before the end adornment: {reveal:?}, {adornment:?}"
    );
}

// RC-FIELD-6.4: in a zoomed scene a press in the focused field stays in it, and one outside
// leaves it.
#[test]
fn a_press_in_a_zoomed_field_keeps_its_focus() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(600.0, 400.0))
        .build_ui_state(
            |ui, (text, rect): &mut (String, egui::Rect)| {
                egui::Scene::new()
                    .zoom_range(0.1..=4.0)
                    .show(ui, rect, |ui| {
                        let _ = TextField::new("Name", text).show(ui);
                    });
            },
            (
                "alpha".to_owned(),
                egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(300.0, 200.0)),
            ),
        );
    harness.run();
    let name = |harness: &Harness<'_, (String, egui::Rect)>| {
        let field = harness.get_by_role_and_label(Role::TextInput, "Name");
        (field.is_focused(), field.rect())
    };
    harness.focus(Role::TextInput, "Name").run();
    let ctx = harness.ctx.clone();
    let shown = name(&harness).1;
    let layer = ctx.memory(|memory| {
        memory
            .layer_ids()
            .find(|id| ctx.layer_transform_to_global(*id).is_some())
    });
    let place = layer
        .and_then(|layer| ctx.layer_transform_to_global(layer))
        .map_or(shown.center(), |transform| transform * shown.center());
    for (at, stays) in [(place, true), (egui::pos2(590.0, 390.0), false)] {
        harness.event(Event::PointerMoved(at));
        harness.run();
        harness.event(primary(at, true));
        harness.run();
        assert_eq!(name(&harness).0, stays, "pressed at {at}");
        harness.event(primary(at, false));
        harness.run();
    }
}

// RC-FIELD-3.5: a key that edits nothing is no change, so a field that shows its validation once
// its value changes stays quiet.
#[test]
fn a_key_that_edits_nothing_is_no_change() {
    let mut harness = Harness::new_ui_state(
        |ui, (value, changes, invalid): &mut (String, usize, bool)| {
            let shown = TextField::new("Host", value)
                .required(true)
                .validation_mode(ValidationMode::Change)
                .show(ui);
            *changes += usize::from(shown.changed || shown.response.changed());
            *invalid = shown.validation.is_invalid();
        },
        (String::new(), 0, false),
    );
    harness.run();
    harness.focus(Role::TextInput, "Host").run();
    for key in [Key::Backspace, Key::Delete, Key::ArrowLeft] {
        harness.press(key).run();
        assert_eq!(harness.state(), &(String::new(), 0, false), "{key:?}");
    }
    harness.type_in(Role::TextInput, "Host", "a").run();
    harness.press(Key::Backspace).run();
    assert_eq!(
        harness.state(),
        &(String::new(), 2, true),
        "real edits count"
    );
}

// RC-FIELD-2.1: an invalid control that takes the keyboard shows it in both flavors: its border
// keeps the danger color and the focus ring stands outside it.
#[test]
fn an_invalid_control_shows_the_focus() {
    use rusty_components::{FrameState, control_frame_shapes};
    use rusty_theme::{Flavor, Theme};
    let rect = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(100.0, 28.0));
    for flavor in [Flavor::Reference, Flavor::Shadcn] {
        for dark in [false, true] {
            let theme = Theme::new(flavor, dark);
            let strokes = |focused, status| -> Vec<(egui::Rect, egui::Color32)> {
                let state = FrameState {
                    focused,
                    status,
                    ..FrameState::default()
                };
                control_frame_shapes(rect, &theme, state)
                    .into_iter()
                    .filter_map(|shape| {
                        let egui::Shape::Rect(shape) = shape else {
                            return None;
                        };
                        (shape.stroke.width > 0.0).then_some((shape.rect, shape.stroke.color))
                    })
                    .collect()
            };
            let invalid = strokes(false, ValidationStatus::Invalid);
            let both = strokes(true, ValidationStatus::Invalid);
            let focused = strokes(true, ValidationStatus::Valid);
            assert_eq!(both.last(), invalid.last(), "{flavor:?} the danger border");
            assert_eq!(
                both[..both.len() - 1],
                focused[..focused.len() - 1],
                "{flavor:?} the focus ring"
            );
        }
    }
}

// RC-TEXT-FIELD-2.4, 3.2: Tab goes from the text to the buttons after it, the restore button too,
// and commits once it leaves the field.
#[test]
fn tab_reaches_the_buttons_after_the_text() {
    let mut harness = field_harness("first", |field| {
        field
            .show_restore_button(true)
            .kind(TextFieldType::Password)
            .allows_reveal(true)
    });
    harness.focus(Role::PasswordInput, "Host").run();
    harness.type_in(Role::PasswordInput, "Host", "!").run();
    for name in ["Show Host", "Restore Host"] {
        harness.press(Key::Tab).run();
        assert!(harness.has_focus(Role::Button, name), "{name}");
        assert_eq!(harness.state().commits, Vec::<String>::new());
    }
    harness.press_with(egui::Modifiers::SHIFT, Key::Tab).run();
    harness.press_with(egui::Modifiers::SHIFT, Key::Tab).run();
    assert!(harness.has_focus(Role::PasswordInput, "Host"));
    let text = harness.rect_of(Role::PasswordInput, "Host");
    for name in ["Restore Host", "Show Host"] {
        assert!(harness.rect_of(Role::Button, name).left() >= text.right());
    }
}

/// The fields that pass their density to the field around them (RC-FIELD-1.5).
const DENSE_FIELDS: [&str; 7] = [
    "text", "number", "select", "combobox", "date", "time", "people",
];

/// How tall the field of `kind` stands in `flavor`, and where the next widget would start.
fn dense_height(
    kind: &'static str,
    flavor: rusty_theme::Flavor,
    size: rusty_components::Size,
    (density, message): (rusty_components::Density, Option<&'static str>),
) -> f32 {
    use rusty_components::{Combobox, ComboboxField, DateTimeField, PeoplePicker, SelectField};
    let mut harness = Harness::builder()
        .with_size(egui::vec2(500.0, 300.0))
        .build_ui_state(
            move |ui, height: &mut f32| {
                rusty_theme::install(ui.ctx(), flavor);
                let top = ui.cursor().top();
                let (mut text, mut number) = (String::new(), None);
                let (mut choice, mut date) = (None, None);
                match kind {
                    "text" => drop(
                        TextField::new("Name", &mut text)
                            .size(size)
                            .density(density)
                            .error(message)
                            .show(ui),
                    ),
                    "number" => drop(
                        NumberField::new("Name", &mut number)
                            .size(size)
                            .density(density)
                            .error(message)
                            .show(ui),
                    ),
                    "select" => drop(
                        SelectField::single("Name", &mut choice)
                            .size(size)
                            .density(density)
                            .error(message)
                            .show(ui),
                    ),
                    "combobox" => drop(
                        ComboboxField::new("Name", Combobox::single("name", &mut choice))
                            .size(size)
                            .density(density)
                            .error(message)
                            .show(ui),
                    ),
                    "people" => drop(
                        PeoplePicker::single("Name", &mut choice)
                            .size(size)
                            .density(density)
                            .error(message)
                            .show(ui),
                    ),
                    _ => {
                        let field = if kind == "time" {
                            DateTimeField::time("Name", &mut date)
                        } else {
                            DateTimeField::date("Name", &mut date)
                        };
                        drop(field.size(size).density(density).error(message).show(ui));
                    }
                }
                *height = ui.cursor().top() - top;
            },
            0.0,
        );
    harness.run();
    *harness.state()
}

// RC-FIELD-1.5, RC-FIELD-1.2: the text, number, select, combobox, date and time and people
// fields each pass their density on, so that at one density and size all stand equally tall.
#[test]
fn every_dense_field_is_as_tall_as_a_text_field() {
    use rusty_components::{Density, Size};
    use rusty_theme::Flavor;
    for flavor in [Flavor::Reference, Flavor::Shadcn] {
        for size in [Size::Xs, Size::Sm, Size::Md, Size::Lg] {
            for state in [
                (Density::Default, None),
                (Density::Compact, None),
                (Density::Compact, Some("Required.")),
            ] {
                let heights = DENSE_FIELDS.map(|kind| dense_height(kind, flavor, size, state));
                for (kind, height) in DENSE_FIELDS.iter().zip(heights) {
                    // The combobox's frame is as tall as its text edit, 28 px at the least.
                    if matches!(size, Size::Xs | Size::Sm) && matches!(*kind, "combobox" | "people")
                    {
                        continue;
                    }
                    assert!(
                        (height - heights[0]).abs() < 0.5,
                        "{kind} {flavor:?} {size:?} {state:?}: {height} for {}",
                        heights[0]
                    );
                }
            }
        }
    }
}

// RC-FIELD-1.2: the control starts 4 px under its label, 8 px in the shadcn flavor.
#[test]
fn a_label_keeps_its_distance_from_the_control() {
    use rusty_theme::Flavor;
    for (flavor, gap) in [(Flavor::Reference, 4.0), (Flavor::Shadcn, 8.0)] {
        let mut harness = Harness::new_ui(move |ui| {
            rusty_theme::install(ui.ctx(), flavor);
            let mut value = String::new();
            let _ = TextField::new("Name", &mut value).show(ui);
        });
        harness.run();
        let label = harness.rect_of(Role::Label, "Name");
        let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
        let frames = crate::drawing::painted_rects(&harness.output().shapes);
        let height = rusty_components::Size::Md.control_height(theme.tokens);
        let frame = frames
            .iter()
            .find(|frame| (frame.rect.height() - height).abs() < 0.5)
            .map_or(egui::Rect::NOTHING, |frame| frame.rect);
        let apart = frame.top() - label.bottom();
        assert!((apart - gap).abs() < 0.5, "{flavor:?}: {apart}");
    }
}
