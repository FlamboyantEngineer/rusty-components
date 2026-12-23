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
    harness
        .get_by_role_and_label(Role::TextInput, label)
        .focus();
    harness.run();
    harness
        .get_by_role_and_label(Role::TextInput, label)
        .type_text(text);
    harness.run();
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
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().commits, ["alpha"]);
    assert!(!harness.state().dirty);
    assert!(
        harness
            .get_by_role_and_label(Role::TextInput, "Host")
            .is_focused(),
        "Enter keeps focus in the field"
    );
    harness.key_press(Key::Enter);
    harness.run();
    harness.key_press(Key::Tab);
    harness.run();
    assert_eq!(harness.state().commits, ["alpha"]);
}

// RC-TEXT-FIELD-2.1: focus leaving the field commits an edit.
#[test]
fn leaving_the_field_commits() {
    let mut harness = field_harness("old", |field| field);
    type_into(&mut harness, "Host", "-new");
    assert_eq!(harness.state().commits, Vec::<String>::new());
    harness.key_press(Key::Tab);
    harness.run();
    assert_eq!(harness.state().commits, ["old-new"]);
    assert!(
        harness
            .get_by_role_and_label(Role::TextInput, "Other")
            .is_focused()
    );
}

// RC-TEXT-FIELD-2.1: an Enter inside an input method composition is the input method's.
#[test]
fn enter_inside_a_composition_does_not_commit() {
    let mut harness = field_harness("", |field| field);
    harness
        .get_by_role_and_label(Role::TextInput, "Host")
        .focus();
    harness.run();
    harness.event(Event::Ime(ImeEvent::Preedit {
        text: "e".to_owned(),
        active_range_chars: None,
    }));
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().commits, Vec::<String>::new());
    harness.event(Event::Ime(ImeEvent::Commit("é".to_owned())));
    harness.run();
    assert_eq!(harness.state().value, "é");
    assert_eq!(harness.state().commits, Vec::<String>::new());
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().commits, ["é"]);
}

// RC-TEXT-FIELD-2.2: Escape puts the committed value back and keeps focus.
#[test]
fn escape_reverts_and_keeps_focus() {
    let mut harness = field_harness("kept", |field| field);
    type_into(&mut harness, "Host", "-typed");
    assert_eq!(harness.state().value, "kept-typed");
    harness.key_press(Key::Escape);
    harness.run();
    assert_eq!(harness.state().value, "kept");
    assert_eq!(harness.state().reverts, 1);
    assert!(
        harness
            .get_by_role_and_label(Role::TextInput, "Host")
            .is_focused()
    );
    harness.key_press(Key::Tab);
    harness.run();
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
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().commits, ["saved!"]);
    assert!(harness.state().dirty);
}

// RC-TEXT-FIELD-2.3: a pasted text longer than the maximum length stays and is reported.
#[test]
fn too_long_text_is_reported_not_cut() {
    let mut harness = field_harness("", |field| field.max_length(5).show_count(true));
    harness
        .get_by_role_and_label(Role::TextInput, "Host")
        .focus();
    harness.run();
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
        .get_by_role_and_label(Role::TextInput, "Host")
        .type_text("@example.invalid");
    harness.run();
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
    harness
        .get_by_role_and_label(Role::TextInput, "Host")
        .focus();
    harness.run();
    assert_eq!(harness.state().status, ValidationStatus::Valid);
    harness.key_press(Key::Tab);
    harness.run();
    assert_eq!(harness.state().status, ValidationStatus::Invalid);
}

// RC-TEXT-FIELD-1.3: a read-only field refuses typing and never commits; its text is the
// control's value, so it can be selected and copied.
#[test]
fn read_only_field_refuses_edits() {
    let mut harness = field_harness("fixed.example.invalid", |field| field.read_only(true));
    type_into(&mut harness, "Host", "x");
    harness.key_press(Key::Enter);
    harness.run();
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
    harness
        .get_by_role_and_label(Role::TextInput, "Host")
        .focus();
    harness.run();
    harness
        .get_by_role_and_label(Role::TextInput, "Host")
        .type_text("x");
    harness.key_press(Key::Enter);
    harness.run();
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
    harness
        .get_by_role_and_label(Role::PasswordInput, "Access key")
        .focus();
    harness.run();
    harness
        .get_by_role_and_label(Role::PasswordInput, "Access key")
        .type_text("hunter22");
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().value, "hunter22");
    assert!(!tree_mentions(&harness, "hunter22"));
    assert!(
        !harness.state().last.contains("hunter22"),
        "{}",
        harness.state().last
    );

    harness
        .get_by_role_and_label(Role::Button, "Show Access key")
        .click();
    harness.run();
    assert!(tree_mentions(&harness, "hunter22"));
    assert!(
        harness
            .get_by_role_and_label(Role::TextInput, "Access key")
            .is_focused(),
        "a pointer press keeps focus in the text"
    );
}

// RC-TEXT-FIELD-3.2: copying or cutting masked text puts nothing on the clipboard.
#[test]
fn masked_text_is_never_copied() {
    let mut harness = secret_harness();
    harness
        .get_by_role_and_label(Role::PasswordInput, "Access key")
        .focus();
    harness.run();
    harness
        .get_by_role_and_label(Role::PasswordInput, "Access key")
        .type_text("hunter22");
    harness.run();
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
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Restore Host")
            .is_none()
    );
    type_into(&mut harness, "Host", "!");
    harness
        .get_by_role_and_label(Role::Button, "Restore Host")
        .click();
    harness.run();
    assert_eq!(harness.state().value, "first");
    assert_eq!(harness.state().commits, Vec::<String>::new());
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Restore Host")
            .is_none()
    );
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
    harness
        .get_by_role_and_label(Role::TextInput, "Search")
        .focus();
    harness.run();
    harness
        .get_by_role_and_label(Role::TextInput, "Search")
        .type_text("query");
    harness.run();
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
    assert!(harness.query_by_label("Help for Street").is_none());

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
    let label = harness.get_by_role_and_label(Role::Label, "Name").rect();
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
    harness
        .get_by_role_and_label(Role::Button, "Second")
        .click();
    harness.run();
    assert!(!harness.state().dirty, "another record is no edit");
    harness
        .get_by_role_and_label(Role::TextInput, "Field")
        .focus();
    harness.run();
    harness.key_press(Key::Escape);
    harness.run();
    harness.get_by_role_and_label(Role::Button, "First").focus();
    harness.run();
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
    harness
        .get_by_role_and_label(Role::Button, "Second")
        .click();
    harness.run();
    let field = harness.get_by_role_and_label(Role::TextInput, "Field");
    field.focus();
    field.type_text("!");
    harness.run();
    assert!(harness.state().dirty);
    harness.key_press(Key::Escape);
    harness.run();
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
    harness
        .get_by_role_and_label(Role::TextInput, "Name")
        .focus();
    harness.run();
    harness.key_press(Key::Backspace);
    harness.run();
    harness
        .get_by_role_and_label(Role::TextInput, "Count")
        .focus();
    harness.run();
    harness.event(Event::Text("12x".to_owned()));
    harness.run();
    harness
        .get_by_role_and_label(Role::TextInput, "Name")
        .focus();
    harness.run();
    harness.key_press(Key::Tab);
    harness.run();
    let message = harness.state().message.clone();
    assert!(message.is_some(), "the empty name shows its message");
    harness.state_mut().shown = false;
    harness.run_steps(200);
    harness.state_mut().shown = true;
    harness.run();
    assert_eq!(harness.state().message, message);
    assert_eq!(
        harness
            .get_by_role_and_label(Role::TextInput, "Count")
            .value()
            .as_deref(),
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
    harness.key_press(Key::Tab);
    harness.run();
    let control = harness.get_by_role_and_label(Role::TextInput, "Host");
    assert!(control.accesskit_node().data().invalid().is_none());
    assert_eq!(
        control.accesskit_node().description().as_deref(),
        Some("Where the server runs.")
    );
}
