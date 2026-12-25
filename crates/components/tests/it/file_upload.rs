//! Behaviour of the file upload and the file field, driven through their accessibility tree by
//! role and label, with keys and clicks as a user would. The harness stands in for the system
//! file chooser: a press of the command offers the files queued in its state.

use std::sync::Arc;

use egui::{Key, Modifiers, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    FileField, FileFieldItem, FileUpload, FileUploadItem, FileUploadMove, FileUploadVariant,
    FileVerdict, OfferedFile, RejectionReason,
};

use super::support::{Drive as _, drop_file, primary};

#[derive(Default)]
struct UploadState {
    files: Vec<FileUploadItem>,
    chooser: Vec<OfferedFile>,
    offer: Vec<OfferedFile>,
    selected: Vec<String>,
    refused: Vec<(String, RejectionReason)>,
    moves: Vec<FileUploadMove>,
    max_files: Option<usize>,
}

fn upload(state: UploadState) -> Harness<'static, UploadState> {
    Harness::new_ui_state(
        |ui, state: &mut UploadState| {
            let mut upload = FileUpload::new("Upload files")
                .accepted_file_types(&[".pdf", "image/*"])
                .max_size(1000)
                .allows_multiple(true)
                .files(&state.files)
                .offer(std::mem::take(&mut state.offer))
                .removable(true)
                .reorderable(true)
                .validate_file(|file, _| {
                    if file.name.starts_with("taken") {
                        FileVerdict::Refuse("is already listed".to_owned())
                    } else {
                        FileVerdict::Accept
                    }
                });
            if let Some(max) = state.max_files {
                upload = upload.max_files(max);
            }
            let response = upload.show(ui);
            if response.browse_requested {
                state.offer = std::mem::take(&mut state.chooser);
            }
            state
                .selected
                .extend(response.selected.iter().map(|file| file.name.clone()));
            state.refused.extend(
                response
                    .rejected
                    .iter()
                    .map(|refusal| (refusal.file.name.clone(), refusal.reason)),
            );
            if let Some(removed) = response.removed {
                state.files.retain(|file| file.id != removed);
            }
            if let Some(moved) = response.moved {
                moved.apply(&mut state.files, |file| file.id.as_str());
                state.moves.push(moved);
            }
        },
        state,
    )
}

fn listed(names: &[&str]) -> Vec<FileUploadItem> {
    names
        .iter()
        .map(|name| {
            FileUploadItem::new(*name, *name)
                .mime("application/pdf")
                .size(10)
        })
        .collect()
}

/// RC-FILE-UPLOAD-1.2, RC-FILE-UPLOAD-2.1 to 2.3, RC-FILE-UPLOAD-2.7: the description names the
/// accepted kinds and limits; the chooser's files are checked by type, size and the owner's
/// check, and the refusals are named below the command.
#[test]
fn checks_offered_files_and_names_the_refusals() {
    let mut harness = upload(UploadState {
        chooser: vec![
            OfferedFile::new("report.pdf", "application/pdf", 100),
            OfferedFile::new("notes.txt", "text/plain", 100),
            OfferedFile::new("huge.png", "image/png", 5000),
            OfferedFile::new("taken.pdf", "application/pdf", 100),
        ],
        ..UploadState::default()
    });
    let button = harness.get_by_role_and_label(Role::Button, "Upload files");
    assert_eq!(
        button.accesskit_node().description().as_deref(),
        Some("PDF or images · Up to 1,000 B")
    );
    button.click();
    harness.run();
    let state = harness.state();
    assert_eq!(state.selected, ["report.pdf"]);
    assert_eq!(
        state.refused,
        [
            ("notes.txt".to_owned(), RejectionReason::Type),
            ("huge.png".to_owned(), RejectionReason::Size),
            ("taken.pdf".to_owned(), RejectionReason::Invalid),
        ]
    );
    harness.get_by_role_and_label(
        Role::Alert,
        "notes.txt is not an accepted type. huge.png is too large. taken.pdf: is already listed",
    );
}

/// RC-FILE-UPLOAD-2.6: the count limit counts the listed files and the files handed on until
/// the owner gives a new list.
#[test]
fn counts_listed_and_handed_on_files_against_the_limit() {
    let mut harness = upload(UploadState {
        files: listed(&["a.pdf"]),
        chooser: vec![
            OfferedFile::new("b.pdf", "application/pdf", 10),
            OfferedFile::new("c.pdf", "application/pdf", 10),
        ],
        max_files: Some(2),
        ..UploadState::default()
    });
    harness.click(Role::Button, "Upload files").run();
    assert_eq!(harness.state().selected, ["b.pdf"]);
    assert_eq!(
        harness.state().refused,
        [("c.pdf".to_owned(), RejectionReason::Count)]
    );
    // The owner has not listed b.pdf yet: the place it took stays counted.
    harness.state_mut().chooser = vec![OfferedFile::new("d.pdf", "application/pdf", 10)];
    harness.click(Role::Button, "Upload files").run();
    assert_eq!(harness.state().selected, ["b.pdf"]);
    harness.get_by_role_and_label(Role::Alert, "1 file is over the file limit.");
}

/// RC-FILE-UPLOAD-3.1, RC-FILE-UPLOAD-3.4: the files are listed by name under `Attachments`;
/// a remove button reports its file, and focus moves to the next file's remove button.
#[test]
fn removes_a_file_and_keeps_focus_in_the_list() {
    let mut harness = upload(UploadState {
        files: listed(&["one.pdf", "two.pdf", "three.pdf"]),
        ..UploadState::default()
    });
    harness.get_by_role_and_label(Role::List, "Attachments");
    assert_eq!(harness.query_all_by_role(Role::ListItem).count(), 3);
    harness.click(Role::Button, "Remove two.pdf").run();
    let names: Vec<String> = harness
        .state()
        .files
        .iter()
        .map(|file| file.name.clone())
        .collect();
    assert_eq!(names, ["one.pdf", "three.pdf"]);
    assert!(harness.has_focus(Role::Button, "Remove three.pdf"));
}

/// RC-FILE-UPLOAD-3.10: Alt+ArrowDown on a row's handle moves the file one place.
#[test]
fn moves_a_file_with_alt_and_the_arrow_keys() {
    let mut harness = upload(UploadState {
        files: listed(&["one.pdf", "two.pdf"]),
        ..UploadState::default()
    });
    harness.focus_label("Move one.pdf").run();
    harness.press_with(Modifiers::ALT, Key::ArrowDown).run();
    let state = harness.state();
    let names: Vec<&str> = state.files.iter().map(|file| file.name.as_str()).collect();
    assert_eq!(names, ["two.pdf", "one.pdf"]);
    assert_eq!(state.moves[0].target_key, "two.pdf");
}

/// RC-FILE-UPLOAD-1.1: the drop zone's Browse button opens the chooser, named by its text and
/// described by the zone's title.
#[test]
fn the_drop_zone_offers_browse() {
    let mut harness = Harness::new_ui_state(
        |ui, asked: &mut bool| {
            let response = FileUpload::new("Import contacts")
                .variant(FileUploadVariant::Dropzone)
                .accepted_file_types(&[".csv"])
                .show(ui);
            *asked |= response.browse_requested;
        },
        false,
    );
    let browse = harness.get_by_role_and_label(Role::Button, "Browse");
    assert_eq!(
        browse.accesskit_node().description().as_deref(),
        Some("Import contacts CSV")
    );
    browse.click();
    harness.run();
    assert!(*harness.state());
}

#[derive(Default)]
struct FieldState {
    value: Vec<FileFieldItem>,
    committed: Vec<FileFieldItem>,
    offer: Vec<OfferedFile>,
    selected: Vec<String>,
}

fn stored(id: &str) -> FileFieldItem {
    FileFieldItem::new(id, format!("{id}.pdf"))
        .mime("application/pdf")
        .size(2048)
        .download_url(format!("https://example.com/{id}"))
}

fn field(value: &[&str], committed: &[&str]) -> Harness<'static, FieldState> {
    Harness::new_ui_state(
        |ui, state: &mut FieldState| {
            let response = FileField::new("Attachments", &mut state.value)
                .committed(state.committed.clone())
                .allows_multiple(true)
                .show_restore_button(true)
                .offer(std::mem::take(&mut state.offer))
                .show(ui);
            state
                .selected
                .extend(response.selected.iter().map(|file| file.name.clone()));
        },
        FieldState {
            value: value.iter().map(|id| stored(id)).collect(),
            committed: committed.iter().map(|id| stored(id)).collect(),
            ..FieldState::default()
        },
    )
}

/// RC-FILE-FIELD-1.1, RC-FILE-FIELD-2.1: the command is named by the field's label and its own
/// text; each held file has a download link.
#[test]
fn names_the_command_and_offers_downloads() {
    let harness = field(&["report"], &["report"]);
    harness.get_by_role_and_label(Role::Button, "Attachments Add files");
    harness.get_by_role_and_label(Role::Link, "Download report.pdf");
    harness.get_by_role_and_label(Role::List, "Attachments");
}

/// RC-FILE-FIELD-2.3, RC-FILE-FIELD-3.2: removing a held file commits the value without it, and
/// the removed file is listed with a restore button that puts it back in its committed place.
#[test]
fn removes_and_restores_a_file() {
    let mut harness = field(&["a", "b", "c"], &["a", "b", "c"]);
    harness.click(Role::Button, "Remove b.pdf").run();
    let ids = |harness: &Harness<'_, FieldState>| -> Vec<String> {
        harness
            .state()
            .value
            .iter()
            .map(|item| item.id.clone())
            .collect()
    };
    assert_eq!(ids(&harness), ["a", "c"]);
    harness.get_by_role_and_label(Role::Group, "Removed files");
    harness.click(Role::Button, "Restore b.pdf").run();
    assert_eq!(ids(&harness), ["a", "b", "c"]);
    assert!(!harness.shows(Role::Group, "Removed files"));
}

/// RC-FILE-FIELD-1.2: a single-file field takes one file and reads `Add a file`.
#[test]
fn a_single_file_field_takes_one_file() {
    let mut harness = Harness::new_ui_state(
        |ui, state: &mut FieldState| {
            let response = FileField::new("Photo", &mut state.value)
                .offer(std::mem::take(&mut state.offer))
                .show(ui);
            state
                .selected
                .extend(response.selected.iter().map(|file| file.name.clone()));
        },
        FieldState {
            offer: vec![
                OfferedFile::new("one.png", "image/png", 10),
                OfferedFile::new("two.png", "image/png", 10),
            ],
            ..FieldState::default()
        },
    );
    harness.run();
    assert_eq!(harness.state().selected, ["one.png"]);
    harness.get_by_role_and_label(Role::Button, "Photo Add a file");
}

#[derive(Default)]
struct Drops {
    selected: Vec<OfferedFile>,
    refused: Vec<RejectionReason>,
}

impl Drops {
    fn take(&mut self, response: rusty_components::FileUploadResponse) {
        self.selected.extend(response.selected);
        self.refused
            .extend(response.rejected.iter().map(|refusal| refusal.reason));
    }

    fn names(&self) -> Vec<&str> {
        self.selected
            .iter()
            .map(|file| file.name.as_str())
            .collect()
    }
}

/// RC-FILE-UPLOAD-2.1, RC-FILE-UPLOAD-2.4: a dropped document passes by the type of its
/// extension; one whose extension says nothing passes by the type its drag told.
#[test]
fn a_drop_zone_takes_documents_by_their_type() {
    let mut harness = Harness::new_ui_state(
        |ui, state: &mut Drops| {
            let response = FileUpload::new("Upload")
                .variant(FileUploadVariant::Dropzone)
                .allows_multiple(true)
                .accepted_file_types(&[
                    "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
                    "model/*",
                ])
                .show(ui);
            state.take(response);
        },
        Drops::default(),
    );
    harness.get_by_label("Browse").hover();
    harness.run();
    drop_file(&mut harness, "/tmp/report.docx");
    harness.input_mut().hovered_files.push(egui::HoveredFile {
        mime: "model/part".to_owned(),
        ..egui::HoveredFile::default()
    });
    harness.step();
    harness.input_mut().hovered_files.clear();
    drop_file(&mut harness, "/tmp/bracket.part");
    drop_file(&mut harness, "/tmp/notes.txt");
    let state = harness.state();
    assert_eq!(state.names(), ["report.docx", "bracket.part"]);
    assert_eq!(state.refused, [RejectionReason::Type]);
}

/// RC-FILE-FIELD-2.4, RC-FORM-1.1: a form waits for a file field's upload and says why.
#[test]
fn a_form_waits_for_a_running_upload() {
    use rusty_components::{Button, Form};
    #[derive(Default)]
    struct State {
        value: Vec<FileFieldItem>,
        uploads: Vec<FileUploadItem>,
        submitted: usize,
        blocked: usize,
    }
    let mut harness = Harness::new_ui_state(
        |ui, state: &mut State| {
            let form = Form::new("record").show(ui, |ui, form| {
                let field = FileField::new("Files", &mut state.value)
                    .uploads(&state.uploads)
                    .show(ui);
                let _ = field;
                if ui.add(Button::new("Save")).clicked() {
                    form.submit();
                }
            });
            state.submitted += usize::from(form.submitted);
            state.blocked += usize::from(form.blocked);
        },
        State {
            uploads: vec![FileUploadItem::new("u1", "big.pdf").progress(40.0)],
            ..State::default()
        },
    );
    harness.click(Role::Button, "Save").run();
    assert_eq!((harness.state().submitted, harness.state().blocked), (0, 1));
    harness.get_by_label_contains("Validating");
    harness.state_mut().uploads.clear();
    harness.run();
    harness.click(Role::Button, "Save").run();
    assert_eq!((harness.state().submitted, harness.state().blocked), (1, 1));
}

/// RC-FILE-UPLOAD-2.2, RC-FILE-UPLOAD-2.10: a file whose size the system does not tell passes the
/// size limits, says so, and comes with egui's handle to read it.
#[test]
fn a_dropped_file_of_unknown_size_is_not_refused_for_it() {
    let mut harness = Harness::new_ui_state(
        |ui, state: &mut Drops| {
            let response = FileUpload::new("Upload")
                .variant(FileUploadVariant::Dropzone)
                .min_size(1)
                .max_size(10)
                .show(ui);
            state.take(response);
        },
        Drops::default(),
    );
    harness.get_by_label("Browse").hover();
    harness.run();
    drop_file(&mut harness, "/nowhere/unread.txt");
    let state = harness.state();
    assert_eq!(state.refused, []);
    assert_eq!(state.names(), ["unread.txt"]);
    let file = &state.selected[0];
    assert!(file.size_unknown);
    let handle = file.handle.as_ref().expect("the drop's handle");
    assert_eq!(handle.bytes(), Ok(Vec::new()));
}

/// RC-FILE-UPLOAD-1.5: a link inside a dropped folder that leads nowhere, or out of the folder,
/// is passed over; the folder's own files are taken.
#[cfg(unix)]
#[test]
fn a_dropped_folder_passes_over_links_it_cannot_follow() {
    use std::os::unix::fs::symlink;
    let root = std::env::temp_dir().join(format!("rc-dropped-folder-{}", std::process::id()));
    let folder = root.join("photos");
    let outside = root.join("private");
    std::fs::create_dir_all(folder.join("inner")).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(folder.join("a.png"), "a").unwrap();
    std::fs::write(folder.join("inner/b.png"), "b").unwrap();
    std::fs::write(outside.join("secret.png"), "c").unwrap();
    symlink(root.join("missing"), folder.join("broken.png")).unwrap();
    symlink(&folder, folder.join("inner/up")).unwrap();
    symlink(&outside, folder.join("elsewhere")).unwrap();
    symlink(folder.join("a.png"), folder.join("same.png")).unwrap();
    let mut harness = Harness::new_ui_state(
        |ui, state: &mut Drops| {
            let response = FileUpload::new("Upload")
                .variant(FileUploadVariant::Dropzone)
                .accept_directory(true)
                .show(ui);
            assert_eq!(response.read_failure, None);
            state.take(response);
        },
        Drops::default(),
    );
    harness.get_by_label("Browse").hover();
    harness.run();
    drop_file(&mut harness, &folder.to_string_lossy());
    assert_eq!(harness.state().names(), ["a.png", "b.png", "same.png"]);
    std::fs::remove_dir_all(&root).unwrap();
}

/// RC-FILE-UPLOAD-3.1: the check of a complete upload is the library's glyph, so it needs no font
/// that holds one; the harness panics for a character without a glyph.
#[test]
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "an egui enum: only the named variants act here, and egui adds more"
)]
fn a_complete_upload_shows_its_check_without_a_font_for_it() {
    let files = [FileUploadItem::new("1", "a.pdf").progress(100.0)];
    let mut harness = Harness::new_ui(|ui| {
        let _ = FileUpload::new("Files").files(&files).show(ui);
    });
    harness.run();
    let success = rusty_theme::Theme::of_ctx(&harness.ctx)
        .tokens
        .success
        .color();
    let strokes = |harness: &Harness<'_>| {
        let shapes = &harness.output().shapes;
        shapes
            .iter()
            .filter(|clipped| match &clipped.shape {
                egui::Shape::Path(path) => {
                    path.stroke.color == egui::epaint::ColorMode::Solid(success)
                }
                egui::Shape::Text(text) => text.galley.job.text.contains('\u{2713}'),
                _ => false,
            })
            .count()
    };
    assert_eq!(strokes(&harness), 1);
}

// RC-FILE-UPLOAD-3.10: a file removed while its handle drags it ends the drag: listed again, it is
// drawn as any other and shows no place to land.
#[test]
fn a_file_removed_during_its_drag_is_not_dragged_when_it_returns() {
    fn accent_strokes(harness: &Harness<'_, UploadState>) -> usize {
        let accent = rusty_theme::Theme::of_ctx(&harness.ctx).accent();
        let shapes = &harness.output().shapes;
        shapes
            .iter()
            .filter(|clipped| {
                matches!(&clipped.shape, egui::Shape::LineSegment { stroke, .. } if stroke.color == accent)
            })
            .count()
    }
    let files = listed(&["one.pdf", "two.pdf", "three.pdf"]);
    let mut harness = upload(UploadState {
        files: files.clone(),
        ..UploadState::default()
    });
    harness.run();
    let from = harness.rect_of_label("Move one.pdf").center();
    let to = harness.rect_of_label("Move three.pdf").center();
    harness.event(egui::Event::PointerMoved(from));
    harness.event(primary(from, true));
    harness.step();
    harness.event(egui::Event::PointerMoved(to));
    harness.step();
    harness.step();
    assert_eq!(accent_strokes(&harness), 1);
    harness.state_mut().files = files[1..].to_vec();
    harness.step();
    harness.event(primary(to, false));
    harness.step();
    harness.state_mut().files = files;
    harness.step();
    harness.step();
    assert_eq!(accent_strokes(&harness), 0);
    assert_eq!(harness.state().moves, []);
}

/// RC-FILE-UPLOAD-1.7: a file field names its drop zone's command by its label too.
#[test]
fn a_field_names_its_drop_zone_command() {
    let harness = Harness::new_ui_state(
        |ui, value: &mut Vec<FileFieldItem>| {
            let _ = FileField::new("Attachments", value)
                .variant(FileUploadVariant::Dropzone)
                .show(ui);
        },
        Vec::new(),
    );
    harness.get_by_role_and_label(Role::Button, "Attachments Browse");
    let plain = field(&[], &[]);
    plain.get_by_role_and_label(Role::Button, "Attachments Add files");
}

/// RC-FILE-UPLOAD-1.4: a disabled upload disables its command and remove buttons, and its drop
/// zone takes no drops.
#[test]
fn a_disabled_upload_takes_nothing() {
    let files = listed(&["report.pdf"]);
    let mut harness = Harness::new_ui_state(
        move |ui, drops: &mut Drops| {
            let response = FileUpload::new("Import contacts")
                .variant(FileUploadVariant::Dropzone)
                .files(&files)
                .removable(true)
                .enabled(false)
                .show(ui);
            drops.take(response);
        },
        Drops::default(),
    );
    assert!(harness.is_disabled(Role::Button, "Browse"));
    assert!(harness.is_disabled(Role::Button, "Remove report.pdf"));
    drop_file(&mut harness, "/tmp/contacts.csv");
    assert_eq!(harness.state().names(), Vec::<&str>::new());
}

/// RC-FILE-UPLOAD-1.6: a read-only upload lists its files with neither the command nor the
/// remove buttons.
#[test]
fn a_read_only_upload_only_lists() {
    let files = listed(&["report.pdf", "plan.pdf"]);
    let harness = Harness::new_ui(move |ui| {
        let _ = FileUpload::new("Upload files")
            .files(&files)
            .removable(true)
            .read_only(true)
            .show(ui);
    });
    harness.get_by_role_and_label(Role::ListItem, "report.pdf");
    harness.get_by_role_and_label(Role::ListItem, "plan.pdf");
    assert!(!harness.shows(Role::Button, "Upload files"));
    assert_eq!(
        harness
            .query_all_by_role(Role::Button)
            .filter(|button| button
                .accesskit_node()
                .label()
                .is_some_and(|label| label.starts_with("Remove")))
            .count(),
        0
    );
}

/// RC-FILE-UPLOAD-3.2, 3.3: an uploading file has a progress bar named by the file and its
/// value; a failed one shows its error in an alert.
#[test]
fn uploading_and_failed_files_say_so() {
    let files = vec![
        FileUploadItem::new("a", "report.pdf")
            .size(10)
            .progress(40.0),
        FileUploadItem::new("b", "plan.pdf")
            .size(10)
            .error("The server refused it"),
    ];
    let harness = Harness::new_ui(move |ui| {
        let _ = FileUpload::new("Upload files").files(&files).show(ui);
    });
    let bar = harness.get_by_role_and_label(Role::ProgressIndicator, "report.pdf");
    assert_eq!(
        bar.accesskit_node().numeric_value().map(f64::round),
        Some(40.0)
    );
    assert!(!harness.shows(Role::ProgressIndicator, "plan.pdf"));
    harness.get_by_role_and_label(Role::Alert, "The server refused it");
}

/// RC-FILE-UPLOAD-3.6, 3.8: the owner's preview replaces the glyph, and the owner's actions come
/// after the size and before the remove button.
#[test]
fn the_owners_preview_and_actions_take_their_places() {
    let row = |previewed: bool| {
        let files = listed(&["report.pdf"]);
        Harness::new_ui(move |ui| {
            let _ = FileUpload::new("Upload files")
                .files(&files)
                .removable(true)
                .file_preview(|ui, file| {
                    if previewed {
                        ui.label(format!("Cover of {}", file.name));
                    }
                    previewed
                })
                .file_actions(|ui, file| ui.button(format!("Share {}", file.name)).clicked())
                .show(ui);
        })
    };
    assert!(strokes_before_size(&row(false)) > 0, "a plain row's glyph");
    let harness = row(true);
    assert_eq!(
        strokes_before_size(&harness),
        0,
        "the preview's row has none"
    );
    let cover = harness.rect_of_label("Cover of report.pdf");
    let size = harness.rect_of_label("10 B");
    let share = harness.rect_of(Role::Button, "Share report.pdf");
    let remove = harness.rect_of(Role::Button, "Remove report.pdf");
    assert!(
        cover.min.x < size.min.x,
        "the preview leads the row: {cover:?} {size:?}"
    );
    assert!(size.max.x <= share.min.x, "the actions follow the size");
    assert!(
        share.max.x <= remove.min.x,
        "the remove button ends the row"
    );
}

#[derive(Default)]
struct Reorder {
    value: Vec<FileFieldItem>,
    commits: Vec<Vec<String>>,
}

/// A field of `ids` with the caller's actions and preview, reordering, and `uploads` running.
fn field_with_extras(ids: &[&str], uploads: Vec<FileUploadItem>) -> Harness<'static, Reorder> {
    let mut harness = Harness::new_ui_state(
        move |ui, state: &mut Reorder| {
            let response = FileField::new("Attachments", &mut state.value)
                .allows_multiple(true)
                .allows_reordering(true)
                .uploads(&uploads)
                .file_actions(|ui, file| {
                    ui.add(rusty_components::Button::new(format!(
                        "Share {}",
                        file.name
                    )));
                    true
                })
                .file_preview(|ui, file| {
                    ui.label(format!("Preview of {}", file.name));
                    true
                })
                .show(ui);
            if let Some(committed) = response.field.committed {
                state
                    .commits
                    .push(committed.iter().map(|file| file.id.clone()).collect());
            }
        },
        Reorder {
            value: ids.iter().map(|id| stored(id)).collect(),
            ..Reorder::default()
        },
    );
    harness.run();
    harness
}

/// RC-FILE-FIELD-2.2: the caller's actions follow each held file's download link and its preview
/// shows; an upload gets neither.
#[test]
fn caller_actions_and_previews_for_held_files() {
    let harness = field_with_extras(
        &["report"],
        vec![FileUploadItem::new("sending", "sending.pdf")],
    );
    let link = harness.rect_of(Role::Link, "Download report.pdf");
    let share = harness.rect_of(Role::Button, "Share report.pdf");
    assert!(
        share.left() >= link.right(),
        "{share:?} is not after {link:?}"
    );
    assert!(harness.shows_label("Preview of report.pdf"));
    assert!(!harness.shows_label("Share sending.pdf"));
    assert!(!harness.shows_label("Preview of sending.pdf"));
}

/// RC-FILE-FIELD-2.5: with reordering, Alt+ArrowDown on a held file's handle moves it and commits
/// the value in its new order.
#[test]
fn reordering_held_files_commits() {
    let mut harness = field_with_extras(&["one", "two"], Vec::new());
    harness.focus_label("Move one.pdf").run();
    harness.press_with(Modifiers::ALT, Key::ArrowDown).run();
    let order: Vec<&str> = harness
        .state()
        .value
        .iter()
        .map(|file| file.id.as_str())
        .collect();
    assert_eq!(order, ["two", "one"]);
    assert_eq!(harness.state().commits, [vec!["two", "one"]]);
}

/// RC-FILE-FIELD-3.1: while the value differs from the committed files, a held file not among them
/// is marked added: a success border.
#[test]
fn files_not_committed_are_marked_added() {
    let harness = field(&["report", "extra"], &["report"]);
    let success = rusty_theme::Theme::of_ctx(&harness.ctx)
        .tokens
        .success
        .color();
    let marked: Vec<egui::Rect> = harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| {
            if let egui::Shape::Rect(rect) = &clipped.shape
                && rect.stroke.color == success
            {
                Some(rect.rect)
            } else {
                None
            }
        })
        .collect();
    let extra = harness.rect_of(Role::Link, "Download extra.pdf");
    let report = harness.rect_of(Role::Link, "Download report.pdf");
    assert!(
        marked.iter().any(|row| row.contains_rect(extra)),
        "{marked:?}"
    );
    assert!(!marked.iter().any(|row| row.contains_rect(report)));
}

/// A file upload listing `files`, with the test pictures' loader.
fn listing(files: Vec<FileUploadItem>) -> Harness<'static, (Vec<FileUploadItem>, bool)> {
    let mut harness = Harness::new_ui_state(
        |ui, (files, installed): &mut (Vec<FileUploadItem>, bool)| {
            if !*installed {
                ui.ctx()
                    .add_image_loader(Arc::new(crate::collections::TestPictures::default()));
                *installed = true;
            }
            let _shown = FileUpload::new("Upload files").files(files).show(ui);
        },
        (files, false),
    );
    harness.run_steps(3);
    harness
}

/// The shapes painted in the row of the file named `name`, before its name.
fn before_name<S>(harness: &Harness<'_, S>, name: &str) -> Vec<egui::epaint::ClippedShape> {
    let text = crate::drawing::painted_text(harness, name).rect;
    harness
        .output()
        .shapes
        .iter()
        .filter(|clipped| {
            let bounds = clipped.shape.visual_bounding_rect();
            bounds.is_finite()
                && (bounds.center().y - text.center().y).abs() < 12.0
                && bounds.right() <= text.left()
                && bounds.width() < 40.0
        })
        .cloned()
        .collect()
}

/// RC-FILE-UPLOAD-3.5: a file with a preview shows it as a 24 px thumbnail; one that cannot load
/// shows the type glyph.
#[test]
fn previews_show_a_thumbnail_or_the_type_glyph() {
    let harness = listing(vec![
        FileUploadItem::new("a", "harbor.png")
            .mime("image/png")
            .preview("pic://small"),
        FileUploadItem::new("b", "lost.png")
            .mime("image/png")
            .preview("pic://gone"),
        FileUploadItem::new("c", "notes.pdf").mime("application/pdf"),
    ]);
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let thumbnails: Vec<egui::Rect> = before_name(&harness, "harbor.png")
        .iter()
        .filter_map(|clipped| {
            if let egui::Shape::Rect(rect) = &clipped.shape
                && rect.brush.is_some()
            {
                Some(rect.rect)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(thumbnails.len(), 1, "{thumbnails:?}");
    assert!((thumbnails[0].size() - egui::Vec2::splat(24.0)).length() < 0.01);
    for (name, glyph) in [
        ("lost.png", rusty_components::Glyph::FileBadgeImage),
        ("notes.pdf", rusty_components::Glyph::Document),
    ] {
        crate::drawing::assert_draws_glyph(
            &crate::drawing::outline(&before_name(&harness, name), theme.muted()),
            glyph,
            theme.tokens.icon_size_lg,
            theme.muted(),
            name,
        );
    }
}

/// RC-FILE-UPLOAD-3.9: a file marked `added` has a success border and tint.
#[test]
fn an_added_file_has_a_success_border_and_tint() {
    let harness = listing(vec![
        FileUploadItem::new("a", "old.pdf").mime("application/pdf"),
        FileUploadItem::new("b", "new.pdf")
            .mime("application/pdf")
            .added(true),
    ]);
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let success = theme.tokens.success.color();
    let frame_of = |name: &str| {
        let text = crate::drawing::painted_text(&harness, name).rect;
        harness
            .output()
            .shapes
            .iter()
            .filter_map(|clipped| {
                if let egui::Shape::Rect(rect) = &clipped.shape
                    && rect.stroke.width > 0.0
                    && rect.rect.contains_rect(text)
                {
                    Some((rect.rect.area(), rect.fill, rect.stroke))
                } else {
                    None
                }
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, fill, stroke)| (fill, stroke))
    };
    assert_eq!(
        frame_of("new.pdf"),
        Some((
            theme.tint(success, theme.tokens.tint_subtle),
            egui::Stroke::new(1.0, success)
        ))
    );
    assert_eq!(
        frame_of("old.pdf"),
        Some((
            egui::Color32::TRANSPARENT,
            egui::Stroke::new(1.0, theme.border())
        ))
    );
}

// RC-FOCUS-3.3: a file let go while the list is not drawn stays where it was, and no line shows a
// place to land.
#[test]
fn a_file_let_go_unseen_stays() {
    super::drags::assert_a_drag_let_go_unseen_is_over(
        "file list",
        || {
            upload(UploadState {
                files: listed(&["one.pdf", "two.pdf", "three.pdf"]),
                ..UploadState::default()
            })
        },
        |harness| {
            let handle = |label| harness.rect_of_label(label).center();
            (handle("Move one.pdf"), handle("Move three.pdf"))
        },
        |harness| {
            let lines = harness
                .output()
                .shapes
                .iter()
                .filter(|clipped| matches!(clipped.shape, egui::Shape::LineSegment { .. }))
                .count();
            format!("{:?} {lines}", harness.state().moves)
        },
    );
}

/// How many lines, curves and dots, the strokes of a glyph, are painted before the size of the
/// one file in its row.
fn strokes_before_size(harness: &Harness<'_>) -> usize {
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "egui's shapes: only the named ones are strokes, and epaint adds more"
    )]
    fn count(shape: &egui::Shape, area: egui::Rect) -> usize {
        match shape {
            egui::Shape::Vec(shapes) => shapes.iter().map(|shape| count(shape, area)).sum(),
            egui::Shape::Path(_) | egui::Shape::LineSegment { .. } | egui::Shape::Circle(_) => {
                usize::from(area.contains(shape.visual_bounding_rect().center()))
            }
            _ => 0,
        }
    }
    let size = harness.rect_of_label("10 B");
    let area = egui::Rect::from_min_max(egui::pos2(0.0, size.top() - 4.0), size.left_bottom());
    let shapes = &harness.output().shapes;
    shapes
        .iter()
        .map(|clipped| count(&clipped.shape, area))
        .sum()
}

/// RC-FILE-UPLOAD-3.7: without a preview a file shows its MIME family's glyph: the image badge,
/// the film or the speaker, else the document.
#[test]
fn rc_file_upload_3_7_files_show_their_family_glyph() {
    let harness = listing(vec![
        FileUploadItem::new("a", "shore.png").mime("image/png"),
        FileUploadItem::new("b", "tide.mp4").mime("video/mp4"),
        FileUploadItem::new("c", "gulls.ogg").mime("AUDIO/ogg"),
        FileUploadItem::new("d", "notes.zip").mime("application/zip"),
    ]);
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    for (name, glyph) in [
        ("shore.png", rusty_components::Glyph::FileBadgeImage),
        ("tide.mp4", rusty_components::Glyph::Film),
        ("gulls.ogg", rusty_components::Glyph::SpeakerWave),
        ("notes.zip", rusty_components::Glyph::Document),
    ] {
        crate::drawing::assert_draws_glyph(
            &crate::drawing::outline(&before_name(&harness, name), theme.muted()),
            glyph,
            theme.tokens.icon_size_lg,
            theme.muted(),
            name,
        );
    }
}

/// What a configured file field did: the files it took and those it refused, by reason.
#[derive(Default)]
struct Checked {
    value: Vec<FileFieldItem>,
    offer: Vec<OfferedFile>,
    selected: Vec<String>,
    refused: Vec<(String, RejectionReason)>,
}

fn checked_field(
    value: &[&str],
    configure: impl for<'a> Fn(FileField<'a>) -> FileField<'a> + 'static,
) -> Harness<'static, Checked> {
    let mut harness = Harness::new_ui_state(
        move |ui, state: &mut Checked| {
            let offer = std::mem::take(&mut state.offer);
            let response = configure(FileField::new("Attachments", &mut state.value))
                .offer(offer)
                .show(ui);
            state
                .selected
                .extend(response.selected.iter().map(|file| file.name.clone()));
            state.refused.extend(
                response
                    .rejected
                    .iter()
                    .map(|refusal| (refusal.file.name.clone(), refusal.reason)),
            );
        },
        Checked {
            value: value.iter().map(|id| stored(id)).collect(),
            ..Checked::default()
        },
    );
    harness.run();
    harness
}

/// RC-FILE-FIELD-1.3: the upload's checks apply, `max_files` counting the held files and the
/// uploads.
#[test]
fn rc_file_field_1_3_the_limit_counts_held_files_and_uploads() {
    let uploads: &'static [FileUploadItem] = Vec::leak(vec![
        FileUploadItem::new("u", "sending.pdf").mime("application/pdf"),
    ]);
    let mut harness = checked_field(&["held"], move |field| {
        field
            .allows_multiple(true)
            .max_files(3)
            .max_size(100)
            .uploads(uploads)
    });
    harness.state_mut().offer = vec![
        OfferedFile::new("big.pdf", "application/pdf", 500),
        OfferedFile::new("one.pdf", "application/pdf", 10),
        OfferedFile::new("two.pdf", "application/pdf", 10),
    ];
    harness.run();
    assert_eq!(harness.state().selected, ["one.pdf"], "one place is left");
    assert_eq!(
        harness.state().refused,
        [
            ("big.pdf".to_owned(), RejectionReason::Size),
            ("two.pdf".to_owned(), RejectionReason::Count)
        ]
    );
}

/// RC-FILE-FIELD-1.4: a required field with no file is invalid, `validate` checks the list, and
/// an invalid drop zone has a danger border.
#[test]
fn rc_file_field_1_4_required_and_validated() {
    let harness = checked_field(&[], |field| {
        field.required(true).variant(FileUploadVariant::Dropzone)
    });
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    harness.get_by_label_contains("A value is required.");
    let danger = rusty_components::Tone::Danger.color(&theme);
    assert!(
        !crate::drawing::rings_in(&harness.output().shapes, danger).is_empty()
            || harness.output().shapes.iter().any(|clipped| matches!(
                &clipped.shape,
                egui::Shape::LineSegment { stroke, .. } if stroke.color == danger
            )),
        "the drop zone's border is the danger color"
    );
    let checked = checked_field(&["a", "b"], |field| {
        field.validate(|files| {
            if files.len() > 1 {
                vec![rusty_components::Issue::error("Keep one file.")]
            } else {
                Vec::new()
            }
        })
    });
    checked.get_by_label_contains("Keep one file.");
}

/// RC-FILE-FIELD-1.5: a read-only field lists its files with their download links, without the
/// command or removal; a disabled one disables both and dashes the rows.
#[test]
fn rc_file_field_1_5_read_only_and_disabled() {
    let read_only = checked_field(&["report"], |field| field.read_only(true));
    read_only.get_by_role_and_label(Role::Link, "Download report.pdf");
    assert!(!read_only.shows(Role::Button, "Attachments Add a file"));
    assert!(!read_only.shows(Role::Button, "Remove report.pdf"));

    let enabled = checked_field(&["report"], |field| field);
    let disabled = checked_field(&["report"], |field| field.enabled(false));
    for name in ["Attachments Add a file", "Remove report.pdf"] {
        assert!(disabled.is_disabled(Role::Button, name), "{name}");
    }
    let row = |harness: &Harness<'_, Checked>| harness.rect_of(Role::ListItem, "report.pdf");
    let border = |harness: &Harness<'_, Checked>| {
        crate::drawing::frame_over(&harness.output().shapes, row(harness))
            .map_or(0.0, |(_, stroke)| stroke.width)
    };
    assert!((border(&enabled) - 1.0).abs() < 0.01, "a solid border");
    assert!(border(&disabled) < 0.01, "no solid border");
    let dashes = disabled
        .output()
        .shapes
        .iter()
        .filter(|clipped| {
            matches!(&clipped.shape, egui::Shape::LineSegment { points, .. }
            if row(&disabled).expand(1.0).contains(points[0]))
        })
        .count();
    assert!(dashes > 8, "a dashed border: {dashes}");
}

/// RC-FILE-UPLOAD-2.8: a drag over the zone shows whether its files would pass: a success border
/// and tint, else a danger border and tint with the no-drop cursor; more files than it takes do
/// not pass.
#[test]
fn rc_file_upload_2_8_a_drag_shows_whether_its_files_pass() {
    let mut harness = Harness::new_ui(|ui| {
        let _ = FileUpload::new("Import contacts")
            .variant(FileUploadVariant::Dropzone)
            .accepted_file_types(&["text/csv"])
            .multiple_file_behavior(rusty_components::MultipleFileBehavior::Reject)
            .show(ui);
    });
    harness.get_by_label("Browse").hover();
    harness.run();
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let drag = |harness: &mut Harness<'_>, mimes: &[&str]| {
        harness.input_mut().hovered_files = mimes
            .iter()
            .map(|mime| egui::HoveredFile {
                mime: (*mime).to_owned(),
                ..egui::HoveredFile::default()
            })
            .collect();
        harness.step();
        harness.step();
    };
    let border_in = |harness: &Harness<'_>, color: egui::Color32| {
        !crate::drawing::rings_in(&harness.output().shapes, color).is_empty()
    };
    let tinted =
        |harness: &Harness<'_>, color: egui::Color32| {
            harness.output().shapes.iter().any(|clipped| matches!(
            &clipped.shape,
            egui::Shape::Rect(rect) if rect.fill == theme.tint(color, theme.tokens.tint_subtle)
        ))
        };
    let success = theme.tokens.success.color();
    let danger = theme.tokens.danger.color();
    drag(&mut harness, &["text/csv"]);
    assert!(
        border_in(&harness, success) && tinted(&harness, success),
        "a file that passes"
    );
    assert_ne!(
        harness.output().platform_output.cursor_icon,
        egui::CursorIcon::NoDrop
    );
    drag(&mut harness, &["image/png"]);
    assert!(
        border_in(&harness, danger) && tinted(&harness, danger),
        "a type it refuses"
    );
    assert_eq!(
        harness.output().platform_output.cursor_icon,
        egui::CursorIcon::NoDrop
    );
    drag(&mut harness, &["text/csv", "text/csv"]);
    assert!(
        border_in(&harness, danger),
        "two files for a single-file upload that refuses more"
    );
}

/// A scrolling page with `count` removable files, the owner's preview counting the rows drawn.
fn long_list(count: usize) -> Harness<'static, (Vec<FileUploadItem>, usize)> {
    let files = (0..count)
        .map(|index| {
            let file = FileUploadItem::new(format!("f{index}"), format!("file {index}.pdf"));
            match index % 7 {
                3 => file.error("The server refused it"),
                5 => file.progress(40.0),
                _ => file.size(10),
            }
        })
        .collect();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(500.0, 400.0))
        .build_ui_state(
            |ui, (files, drawn): &mut (Vec<FileUploadItem>, usize)| {
                let count = std::cell::Cell::new(0);
                let removed = egui::ScrollArea::vertical()
                    .show(ui, |ui| {
                        FileUpload::new("Upload files")
                            .files(files)
                            .removable(true)
                            .reorderable(true)
                            .file_preview(|_, _| {
                                count.set(count.get() + 1);
                                false
                            })
                            .show(ui)
                            .removed
                    })
                    .inner;
                *drawn = count.get();
                if let Some(removed) = removed {
                    files.retain(|file| file.id != removed);
                }
            },
            (files, 0),
        );
    harness.run_steps(4);
    harness
}

/// The name of the focused button.
fn focused_button<S>(harness: &Harness<'_, S>) -> Option<String> {
    harness
        .query_all_by_role(Role::Button)
        .find(egui_kittest::Node::is_focused)
        .and_then(|node| node.accesskit_node().label())
}

// RC-FILE-UPLOAD-3.11: a list of more than 100 files draws the rows in view alone, as tall as with
// every row drawn.
#[test]
fn a_long_list_draws_the_rows_in_view() {
    for (count, windowed) in [(100, false), (400, true)] {
        let mut harness = long_list(count);
        let drawn = harness.state().1;
        assert_eq!(drawn < 20, windowed, "{drawn} of {count} rows");
        let list = harness.get_by_role(Role::List).rect();
        // Every row in view before the list was long enough to leave some out.
        harness.set_size(egui::vec2(500.0, 40_000.0));
        harness.run_steps(4);
        assert_eq!(harness.state().1, count);
        let whole = harness.get_by_role(Role::List).rect();
        assert!(
            (list.height() - whole.height()).abs() < 1.0,
            "{list:?} {whole:?}"
        );
    }
}

// RC-FILE-UPLOAD-3.4, RC-FILE-UPLOAD-3.11: Tab walks through a long list row by row, and removing a
// file moves the focus to the next one's button.
#[test]
fn tab_walks_through_a_long_list() {
    let mut harness = long_list(150);
    harness.focus_label("Remove file 0.pdf").run_steps(2);
    for index in 1..40 {
        for name in ["Move", "Remove"] {
            harness.press(Key::Tab).run_steps(2);
            let expected = format!("{name} file {index}.pdf");
            assert_eq!(focused_button(&harness), Some(expected));
        }
    }
    harness.press(Key::Enter).run_steps(4);
    assert_eq!(harness.state().0.len(), 149);
    assert_eq!(
        focused_button(&harness).as_deref(),
        Some("Remove file 40.pdf")
    );
}

// RC-FILE-UPLOAD-1.2, RC-FILE-UPLOAD-2.3: the description ends with the count limit; more than
// three refusals are counted by reason, and an offer whose files all pass removes the message.
#[test]
fn many_refusals_are_counted_until_a_clean_offer() {
    let mut harness = upload(UploadState {
        chooser: ["a", "b", "c", "d"]
            .map(|name| OfferedFile::new(format!("{name}.txt"), "text/plain", 100))
            .to_vec(),
        max_files: Some(5),
        ..UploadState::default()
    });
    let button = harness.get_by_role_and_label(Role::Button, "Upload files");
    assert_eq!(
        button.accesskit_node().description().as_deref(),
        Some("PDF or images · Up to 1,000 B · Up to 5 files")
    );
    harness.click(Role::Button, "Upload files").run();
    let alert = harness.get_by_role(Role::Alert);
    let text = alert.accesskit_node().label().unwrap_or_default();
    assert!(text.contains('4') && !text.contains("a.txt"), "{text}");
    harness.state_mut().chooser = vec![OfferedFile::new("e.pdf", "application/pdf", 100)];
    harness.click(Role::Button, "Upload files").run();
    assert!(harness.query_by_role(Role::Alert).is_none());
}

/// RC-FILE-UPLOAD-3.2, 3.3: a row is a line of small buttons in 4 px of padding and a border, and
/// an error stands right under it in the row's type size.
#[test]
fn rows_are_a_line_of_small_buttons_high() {
    let files = vec![
        FileUploadItem::new("a", "report.pdf").size(10),
        FileUploadItem::new("b", "plan.pdf")
            .size(10)
            .error("The server refused it"),
    ];
    let mut harness = Harness::new_ui(move |ui| {
        let _ = FileUpload::new("Upload files")
            .files(&files)
            .removable(true)
            .show(ui);
    });
    harness.run();
    let rows: Vec<egui::Rect> = (harness.get_all_by_role(Role::ListItem))
        .map(|row| row.rect())
        .collect();
    let [plain, failed] = rows[..] else {
        panic!("two rows: {rows:?}");
    };
    assert!((plain.height() - 34.0).abs() < 0.5, "{plain:?}");
    assert!((failed.height() - 53.5).abs() < 1.5, "{failed:?}");
    let error = super::drawing::painted_text(&harness, "The server refused it");
    assert!((error.format.font_id.size - 13.0).abs() < 0.01);
}

/// RC-FILE-UPLOAD-1.1: the drop zone is 56 px tall and centres its title over its description.
#[test]
fn the_drop_zone_centres_its_texts() {
    let mut harness = Harness::new_ui(|ui| {
        let _ = FileUpload::new("Import contacts")
            .variant(FileUploadVariant::Dropzone)
            .accepted_file_types(&[".csv"])
            .show(ui);
    });
    harness.run();
    let title = crate::drawing::painted_text(&harness, "Import contacts").rect;
    let hint = harness.get_by_label("CSV").rect();
    let browse = harness.rect_of(Role::Button, "Browse");
    let middle = title.union(hint).center().y;
    assert!(
        (middle - browse.center().y).abs() <= 1.0,
        "{title:?} {hint:?} {browse:?}"
    );
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let zone = crate::drawing::painted_rects(&harness.output().shapes)
        .into_iter()
        .find(|rect| rect.fill == theme.surface() && rect.rect.contains_rect(title))
        .map(|rect| rect.rect.height());
    assert_eq!(zone, Some(56.0));
}

/// RC-FILE-FIELD-3.2: a removed file's row cuts its name to the room its size, download link and
/// restore button leave at the row's end, in that order, and is drawn in the danger color.
#[test]
fn a_removed_row_keeps_its_commands_at_its_end() {
    let long = "a-very-long-report-name-that-does-not-fit-beside-its-commands-at-all";
    for id in [long, "b"] {
        let mut value = Vec::new();
        let committed = vec![stored(id)];
        let mut harness = Harness::builder()
            .with_size(egui::vec2(440.0, 400.0))
            .build_ui(move |ui| {
                ui.set_width(360.0);
                let _ = FileField::new("Attachments", &mut value)
                    .committed(committed.clone())
                    .allows_multiple(true)
                    .show_restore_button(true)
                    .show(ui);
            });
        harness.run();
        let row = harness.rect_of(Role::Group, "Removed files");
        let size = harness.rect_of_label("2.0 KB");
        let download = harness.rect_of(Role::Link, &format!("Download {id}.pdf"));
        let restore = harness.rect_of(Role::Button, &format!("Restore {id}.pdf"));
        assert!(row.width() <= 361.0, "{row:?}");
        assert!(
            size.right() <= download.left() && download.right() <= restore.left(),
            "{size:?} {download:?} {restore:?}"
        );
        assert!(
            (row.right() - restore.right()).abs() < 7.0,
            "{restore:?} in {row:?}"
        );
        let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
        let danger = theme.tokens.danger.color();
        assert_ne!(crate::drawing::dash_ends_in(&harness, danger), []);
        let struck = crate::drawing::painted_texts(&harness)
            .into_iter()
            .any(|text| text.color == danger && text.rect.right() <= size.left());
        assert!(struck, "{id}");
        // Tab goes on from the download link to Restore.
        harness
            .focus(Role::Link, &format!("Download {id}.pdf"))
            .run();
        harness.press(egui::Key::Tab).run();
        assert!(harness.has_focus(Role::Button, &format!("Restore {id}.pdf")));
    }
}

// RC-FILE-FIELD-1.2: a single-file field that holds its file takes no other.
#[test]
fn a_full_single_file_field_takes_no_more() {
    let mut harness = Harness::new_ui_state(
        |ui, state: &mut FieldState| {
            let response = FileField::new("Photo", &mut state.value)
                .offer(std::mem::take(&mut state.offer))
                .show(ui);
            let names = response.selected.iter().map(|file| file.name.clone());
            state.selected.extend(names);
        },
        FieldState {
            value: vec![stored("kept")],
            offer: vec![OfferedFile::new("one.png", "image/png", 10)],
            ..FieldState::default()
        },
    );
    harness.run();
    assert_eq!(harness.state().selected, Vec::<String>::new());
}
