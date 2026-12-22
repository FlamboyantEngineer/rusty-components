//! Which widget takes a dropped file when a page holds several that could: at most one, the one
//! under the pointer or, when egui does not know the pointer, the one the reader works in.

use std::{path::PathBuf, sync::Arc};

use egui::{Event, Role, vec2};
use egui_kittest::{Harness, kittest::Queryable as _};
use rusty_components::{CommentComposer, FileUpload, FileUploadVariant, MessageComposer};

/// A file dropped on the window, known by its path alone.
#[derive(Debug)]
struct Dropped(PathBuf);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &std::path::Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        Ok(Vec::new())
    }
}

#[derive(Default)]
struct Page {
    /// Draws only the first upload.
    alone: bool,
    contract: usize,
    photo: usize,
    message: usize,
    comment: usize,
    dialog: usize,
    /// A dialog with an upload of its own is open over the page.
    open: bool,
}

impl Page {
    fn taken(&self) -> [usize; 4] {
        [self.contract, self.photo, self.message, self.comment]
    }
}

fn zone(ui: &mut egui::Ui, label: &str) -> usize {
    FileUpload::new(label)
        .variant(FileUploadVariant::Dropzone)
        .width(300.0)
        .show(ui)
        .selected
        .len()
}

fn page(state: Page) -> Harness<'static, Page> {
    Harness::builder()
        .with_size(vec2(500.0, 900.0))
        .build_ui_state(
            |ui, page: &mut Page| {
                page.contract += zone(ui, "Contract");
                if page.alone {
                    return;
                }
                page.photo += zone(ui, "Photo");
                page.message += MessageComposer::new("message")
                    .label("Message")
                    .accepts_files(true)
                    .show(ui)
                    .dropped
                    .len();
                page.comment += CommentComposer::new("comment")
                    .label("Comment")
                    .images(&|_| Some("https://example.com/a.png".to_owned()))
                    .show(ui)
                    .images
                    .dropped
                    .len();
                if page.open {
                    egui::Modal::new(egui::Id::unique("dialog")).show(ui.ctx(), |ui| {
                        ui.set_min_size(vec2(400.0, 600.0));
                        page.dialog += zone(ui, "Attachment");
                    });
                }
            },
            state,
        )
}

/// Where the page's four places that take files are.
fn places(harness: &Harness<'_, Page>) -> [egui::Pos2; 4] {
    let browse: Vec<egui::Pos2> = harness
        .get_all_by_role_and_label(Role::Button, "Browse")
        .map(|button| button.rect().center())
        .collect();
    let text = |label| {
        let input = harness.get_by_role_and_label(Role::MultilineTextInput, label);
        input.rect().center()
    };
    [browse[0], browse[1], text("Message"), text("Comment")]
}

fn drop_file<S>(harness: &mut Harness<'_, S>) {
    harness
        .input_mut()
        .dropped_files
        .push(Arc::new(Dropped("/tmp/a.png".into())));
    harness.run();
}

/// RC-FILE-UPLOAD-2.9, RC-MESSAGE-COMPOSER-3.2, RC-COMMENT-COMPOSER-3.2: without a pointer a
/// drop goes to the place that holds focus, else to the one the pointer was last over, else to
/// none of several.
#[test]
fn a_drop_without_a_pointer_goes_to_one_place() {
    let mut harness = page(Page::default());
    harness.event(Event::PointerGone);
    harness.run();
    drop_file(&mut harness);
    assert_eq!(harness.state().taken(), [0, 0, 0, 0]);

    let photo = places(&harness)[1];
    harness.event(Event::PointerMoved(photo));
    harness.run();
    harness.event(Event::PointerGone);
    harness.run();
    drop_file(&mut harness);
    assert_eq!(harness.state().taken(), [0, 1, 0, 0]);

    harness
        .get_by_role_and_label(Role::MultilineTextInput, "Comment")
        .focus();
    harness.run();
    drop_file(&mut harness);
    assert_eq!(harness.state().taken(), [0, 1, 0, 1]);

    harness
        .get_by_role_and_label(Role::MultilineTextInput, "Message")
        .focus();
    harness.run();
    drop_file(&mut harness);
    assert_eq!(harness.state().taken(), [0, 1, 1, 1]);
}

/// RC-FILE-UPLOAD-2.9: the only place on the page that takes files takes a drop without a
/// pointer.
#[test]
fn a_drop_without_a_pointer_goes_to_the_only_place() {
    let mut harness = page(Page {
        alone: true,
        ..Page::default()
    });
    harness.event(Event::PointerGone);
    harness.run();
    drop_file(&mut harness);
    assert_eq!(harness.state().contract, 1);
}

/// RC-FILE-UPLOAD-2.9: a file dropped on a dialog stays in the dialog, also when it lands beside
/// the dialog's own drop zone or egui does not know where it landed.
#[test]
fn a_drop_on_a_dialog_never_reaches_the_page_behind() {
    let mut harness = page(Page::default());
    harness.run();
    let places = places(&harness);
    harness.state_mut().open = true;
    harness.run();
    for place in places {
        harness.event(Event::PointerMoved(place));
        harness.run();
        drop_file(&mut harness);
    }
    assert_eq!(harness.state().taken(), [0, 0, 0, 0]);
    let taken = harness.state().dialog;
    harness.event(Event::PointerGone);
    harness.run();
    drop_file(&mut harness);
    assert_eq!(harness.state().taken(), [0, 0, 0, 0]);
    assert_eq!(harness.state().dialog, taken + 1);
}

/// RC-FILE-UPLOAD-2.9: a zone scrolled out of sight takes nothing dropped where it would be.
#[test]
fn a_zone_scrolled_out_of_sight_takes_nothing() {
    let mut harness = Harness::builder()
        .with_size(vec2(400.0, 700.0))
        .build_ui_state(
            |ui, taken: &mut usize| {
                egui::ScrollArea::vertical()
                    .max_height(300.0)
                    .show(ui, |ui| {
                        ui.add_space(550.0);
                        *taken += zone(ui, "Contract");
                    });
            },
            0,
        );
    harness.run();
    harness.event(Event::PointerMoved(egui::pos2(100.0, 578.0)));
    harness.run();
    drop_file(&mut harness);
    harness.event(Event::PointerGone);
    harness.run();
    drop_file(&mut harness);
    assert_eq!(*harness.state(), 0);
}
