//! Which widget takes a dropped file when a page holds several that could: at most one, the one
//! under the pointer or, when egui does not know the pointer, the one the reader works in.

use egui::{Event, Role, vec2};
use egui_kittest::{Harness, kittest::Queryable as _};
use rusty_components::{CommentComposer, FileUpload, FileUploadVariant, MessageComposer};

use super::support::{Drive as _, drop_file, wheel_event};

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

/// RC-FILE-UPLOAD-2.9, RC-MESSAGE-COMPOSER-3.2, RC-COMMENT-COMPOSER-3.2: without a pointer a
/// drop goes to the place that holds focus, else to the one the pointer was last over, else to
/// none of several.
#[test]
fn a_drop_without_a_pointer_goes_to_one_place() {
    let mut harness = page(Page::default());
    harness.event(Event::PointerGone);
    harness.run();
    drop_file(&mut harness, "/tmp/a.png");
    assert_eq!(harness.state().taken(), [0, 0, 0, 0]);

    let photo = places(&harness)[1];
    harness.event(Event::PointerMoved(photo));
    harness.run();
    harness.event(Event::PointerGone);
    harness.run();
    drop_file(&mut harness, "/tmp/a.png");
    assert_eq!(harness.state().taken(), [0, 1, 0, 0]);

    harness.focus(Role::MultilineTextInput, "Comment").run();
    drop_file(&mut harness, "/tmp/a.png");
    assert_eq!(harness.state().taken(), [0, 1, 0, 1]);

    harness.focus(Role::MultilineTextInput, "Message").run();
    drop_file(&mut harness, "/tmp/a.png");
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
    drop_file(&mut harness, "/tmp/a.png");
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
        drop_file(&mut harness, "/tmp/a.png");
    }
    assert_eq!(harness.state().taken(), [0, 0, 0, 0]);
    let taken = harness.state().dialog;
    harness.event(Event::PointerGone);
    harness.run();
    drop_file(&mut harness, "/tmp/a.png");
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
    drop_file(&mut harness, "/tmp/a.png");
    harness.event(Event::PointerGone);
    harness.run();
    drop_file(&mut harness, "/tmp/a.png");
    assert_eq!(*harness.state(), 0);
}

/// Two host panels that take files beside an upload and a composer, all in one registry.
#[derive(Default)]
struct Panels {
    inbox: usize,
    archive: usize,
    upload: usize,
    message: usize,
    /// Passes in which `file_drop_taken` was true.
    taken: usize,
    /// Whether the archive saw files hover over it in the last pass.
    archive_hovered: bool,
}

impl Panels {
    fn counts(&self) -> [usize; 4] {
        [self.inbox, self.archive, self.upload, self.message]
    }
}

fn panel(ui: &mut egui::Ui, label: &str) -> rusty_components::FileDropResponse<()> {
    rusty_components::FileDropZone::new(label)
        .label(label)
        .show(ui, |ui| {
            ui.allocate_space(vec2(300.0, 100.0));
        })
}

fn panels() -> Harness<'static, Panels> {
    Harness::builder()
        .with_size(vec2(500.0, 900.0))
        .build_ui_state(
            |ui, panels: &mut Panels| {
                panels.inbox += panel(ui, "Inbox").dropped.len();
                let archive = panel(ui, "Archive");
                panels.archive += archive.dropped.len();
                panels.archive_hovered = archive.files_hovered;
                panels.upload += zone(ui, "Contract");
                panels.message += MessageComposer::new("message")
                    .label("Message")
                    .accepts_files(true)
                    .show(ui)
                    .dropped
                    .len();
                panels.taken += usize::from(rusty_components::file_drop_taken(ui.ctx()));
            },
            Panels::default(),
        )
}

fn centre_of(harness: &Harness<'_, Panels>, role: Role, label: &str) -> egui::Pos2 {
    harness.get_by_role_and_label(role, label).rect().center()
}

/// RC-FILE-UPLOAD-4.1, RC-FILE-UPLOAD-4.3: without a pointer, the panel the pointer was last
/// over takes the drop, the other none, and `file_drop_taken` tells the window's handler so.
#[test]
fn a_drop_zone_last_hovered_takes_a_drop_without_a_pointer() {
    let mut harness = panels();
    harness.run();
    let archive = centre_of(&harness, Role::Group, "Archive");
    harness.event(Event::PointerMoved(archive));
    harness
        .input_mut()
        .hovered_files
        .push(egui::HoveredFile::default());
    // A drag repaints every pass while it lasts.
    harness.run_steps(3);
    assert!(harness.state().archive_hovered);
    harness.event(Event::PointerGone);
    harness.input_mut().hovered_files.clear();
    harness.run();
    assert_eq!(harness.state().taken, 0);
    drop_file(&mut harness, "/tmp/a.png");
    assert_eq!(harness.state().counts(), [0, 1, 0, 0]);
    assert_eq!(harness.state().taken, 1);
    assert!(!harness.state().archive_hovered);
}

/// RC-FILE-UPLOAD-4.1, RC-FILE-UPLOAD-2.9: the panels, the upload and the composer share one
/// registry: each takes only what is dropped on it.
#[test]
fn drop_zones_share_the_registry_with_the_upload_and_the_composer() {
    let mut harness = panels();
    harness.run();
    let places = [
        centre_of(&harness, Role::Group, "Inbox"),
        centre_of(&harness, Role::Group, "Archive"),
        centre_of(&harness, Role::Button, "Browse"),
        centre_of(&harness, Role::MultilineTextInput, "Message"),
    ];
    let mut expected = [0; 4];
    for (index, place) in places.into_iter().enumerate() {
        harness.event(Event::PointerMoved(place));
        harness.run();
        drop_file(&mut harness, "/tmp/a.png");
        if let Some(count) = expected.get_mut(index) {
            *count += 1;
        }
        assert_eq!(harness.state().counts(), expected);
    }
    assert_eq!(harness.state().taken, 4);
}

/// RC-FILE-UPLOAD-4.2: a drag over a panel draws the drop zone's success border and tint; a
/// disabled panel takes nothing.
#[test]
fn a_drop_zone_shows_a_drag_and_a_disabled_one_takes_nothing() {
    let mut harness = Harness::builder()
        .with_size(vec2(400.0, 300.0))
        .build_ui_state(
            |ui, (enabled, taken): &mut (bool, usize)| {
                *taken += rusty_components::FileDropZone::new("panel")
                    .label("Panel")
                    .enabled(*enabled)
                    .show(ui, |ui| {
                        ui.allocate_space(vec2(300.0, 100.0));
                    })
                    .dropped
                    .len();
            },
            (true, 0),
        );
    harness.run();
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let success = theme.tokens.success.color();
    let rect = harness.get_by_role_and_label(Role::Group, "Panel").rect();
    harness.event(Event::PointerMoved(rect.center()));
    harness
        .input_mut()
        .hovered_files
        .push(egui::HoveredFile::default());
    // A drag repaints every pass while it lasts.
    harness.run_steps(3);
    let shapes = &harness.output().shapes;
    let tint = theme.tint(success, theme.tokens.tint_subtle);
    assert!(
        shapes.iter().any(|clipped| matches!(
            &clipped.shape,
            egui::Shape::Rect(fill) if fill.rect == rect && fill.fill == tint
        )),
        "the tint fills the panel"
    );
    assert_eq!(
        crate::drawing::rings_in(shapes, success),
        vec![(rect, 1.0)],
        "the success border rings the panel"
    );
    harness.input_mut().hovered_files.clear();
    harness.state_mut().0 = false;
    harness.run();
    drop_file(&mut harness, "/tmp/a.png");
    assert_eq!(harness.state().1, 0);
    harness.state_mut().0 = true;
    harness.run();
    drop_file(&mut harness, "/tmp/a.png");
    assert_eq!(harness.state().1, 1);
}

/// What stands in the panel that takes files.
#[derive(Clone, Copy)]
enum Inside {
    Composer,
    Upload,
    Zone,
    /// Text above the composer, as in a chat panel.
    TextAndComposer,
    /// A zone longer than the window, in a scroll area around both.
    LongZone,
}

/// The files the panel took and those the place in it took.
fn nested(inside: Inside) -> Harness<'static, (usize, usize)> {
    let composer = |ui: &mut egui::Ui| {
        MessageComposer::new("message")
            .label("Message")
            .accepts_files(true)
            .show(ui)
            .dropped
            .len()
    };
    let around = move |ui: &mut egui::Ui| match inside {
        Inside::Composer => composer(ui),
        Inside::Upload => zone(ui, "Contract"),
        Inside::Zone => panel(ui, "Inner").dropped.len(),
        Inside::TextAndComposer => {
            ui.add_space(200.0);
            composer(ui)
        }
        Inside::LongZone => rusty_components::FileDropZone::new("inner")
            .label("Inner")
            .show(ui, |ui| ui.allocate_space(vec2(300.0, 2000.0)))
            .dropped
            .len(),
    };
    Harness::builder()
        .with_size(vec2(400.0, 500.0))
        .build_ui_state(
            move |ui, (outer, inner): &mut (usize, usize)| {
                let mut show = |ui: &mut egui::Ui| {
                    let panel = rusty_components::FileDropZone::new("panel")
                        .label("Panel")
                        .show(ui, around);
                    *outer += panel.dropped.len();
                    *inner += panel.inner;
                };
                if matches!(inside, Inside::LongZone) {
                    egui::ScrollArea::vertical().show(ui, show);
                } else {
                    show(ui);
                }
            },
            (0, 0),
        )
}

/// RC-FILE-UPLOAD-2.9, RC-FILE-UPLOAD-4.1: of a panel and a place in it that cover the same
/// area, the inner one takes the drop.
#[test]
fn the_inner_of_two_places_alike_takes_the_drop() {
    for (inside, role, label) in [
        (Inside::Composer, Role::MultilineTextInput, "Message"),
        (Inside::Upload, Role::Button, "Browse"),
        (Inside::Zone, Role::Group, "Inner"),
    ] {
        let mut harness = nested(inside);
        harness.run();
        let place = harness.get_by_role_and_label(role, label).rect().center();
        harness.event(Event::PointerMoved(place));
        harness.run();
        drop_file(&mut harness, "/tmp/a.png");
        assert_eq!(*harness.state(), (0, 1), "dropped on {label}");
    }
}

/// RC-FILE-UPLOAD-2.9: two nested places longer than the window show the same part of
/// themselves; the inner one takes the drop, scrolled or not.
#[test]
fn a_place_longer_than_the_window_takes_a_drop_once_scrolled() {
    let mut harness = nested(Inside::LongZone);
    let place = egui::pos2(100.0, 250.0);
    harness.event(Event::PointerMoved(place));
    harness.run();
    drop_file(&mut harness, "/tmp/a.png");
    assert_eq!(*harness.state(), (0, 1));
    harness.event(wheel_event(vec2(0.0, -600.0)));
    harness.run();
    drop_file(&mut harness, "/tmp/a.png");
    assert_eq!(*harness.state(), (0, 2));
}

/// RC-FILE-UPLOAD-2.9: without a pointer the composer that holds focus takes the drop, not the
/// panel around it.
#[test]
fn a_drop_without_a_pointer_goes_to_the_focused_composer_in_a_panel() {
    let mut harness = nested(Inside::TextAndComposer);
    harness.run();
    harness.event(Event::PointerGone);
    harness.focus(Role::MultilineTextInput, "Message").run();
    drop_file(&mut harness, "/tmp/a.png");
    assert_eq!(*harness.state(), (0, 1));
}

/// RC-FILE-UPLOAD-4.2: a zone in a disabled part of the page takes nothing and draws nothing, and
/// reads as unavailable.
#[test]
fn a_drop_zone_in_a_disabled_region_takes_nothing() {
    let mut harness = Harness::builder()
        .with_size(vec2(400.0, 300.0))
        .build_ui_state(
            |ui, taken: &mut usize| {
                ui.add_enabled_ui(false, |ui| {
                    *taken += rusty_components::FileDropZone::new("panel")
                        .label("Panel")
                        .show(ui, |ui| {
                            ui.allocate_space(vec2(300.0, 100.0));
                        })
                        .dropped
                        .len();
                });
            },
            0,
        );
    harness.run();
    assert!(harness.is_disabled(Role::Group, "Panel"));
    let rect = harness.get_by_role_and_label(Role::Group, "Panel").rect();
    harness.event(Event::PointerMoved(rect.center()));
    harness
        .input_mut()
        .hovered_files
        .push(egui::HoveredFile::default());
    harness.run_steps(3);
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let rings = crate::drawing::rings_in(&harness.output().shapes, theme.tokens.success.color());
    assert_eq!(rings, Vec::new(), "no border");
    harness.input_mut().hovered_files.clear();
    drop_file(&mut harness, "/tmp/a.png");
    assert_eq!(*harness.state(), 0);
}
