//! Which widget takes a dropped file when a page holds several that could: at most one, the one
//! under the pointer or, when egui does not know the pointer, the one the reader works in.

use egui::{Event, Role, vec2};
use egui_kittest::{Harness, kittest::Queryable as _};
use rusty_components::{CommentComposer, FileUpload, FileUploadVariant, MessageComposer};

use super::drawing::rects;
use super::support::{Drive as _, drop_file, wheel_event, window_of};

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
    window_of(vec2(500.0, 900.0), state, |ui, page: &mut Page| {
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
    })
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
/// drop goes to the place the pointer was over when it was last seen, else to the one that holds
/// focus, else to none of several.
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
    assert_eq!(harness.state().taken(), [0, 2, 0, 0]);

    // The pointer goes on to a part of the page that takes no files, and leaves from there.
    harness.event(Event::PointerMoved(egui::pos2(490.0, 890.0)));
    harness.run();
    harness.event(Event::PointerGone);
    harness.run();
    drop_file(&mut harness, "/tmp/a.png");
    assert_eq!(harness.state().taken(), [0, 2, 0, 1]);

    harness.focus(Role::MultilineTextInput, "Message").run();
    drop_file(&mut harness, "/tmp/a.png");
    assert_eq!(harness.state().taken(), [0, 2, 1, 1]);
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
    let mut harness = window_of(vec2(400.0, 700.0), 0, |ui, taken: &mut usize| {
        egui::ScrollArea::vertical()
            .max_height(300.0)
            .show(ui, |ui| {
                ui.add_space(550.0);
                *taken += zone(ui, "Contract");
            });
    });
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
    window_of(vec2(500.0, 900.0), Panels::default(), |ui, panels| {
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
    })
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

/// Holds one file over the drop zone named "Panel" and gives its place.
fn drag_over_the_panel<S>(harness: &mut Harness<'_, S>) -> egui::Rect {
    let rect = harness.rect_of(Role::Group, "Panel");
    harness.event(Event::PointerMoved(rect.center()));
    let files = &mut harness.input_mut().hovered_files;
    files.push(egui::HoveredFile::default());
    // A drag repaints every pass while it lasts.
    harness.run_steps(3);
    rect
}

/// RC-FILE-UPLOAD-4.2: a drag over a panel draws the drop zone's success border and tint; a
/// disabled panel takes nothing.
#[test]
fn a_drop_zone_shows_a_drag_and_a_disabled_one_takes_nothing() {
    let mut harness = window_of(
        vec2(400.0, 300.0),
        (true, 0),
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
    );
    harness.run();
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let success = theme.tokens.success.color();
    let rect = drag_over_the_panel(&mut harness);
    let shapes = &harness.output().shapes;
    let tint = theme.tint(success, theme.tokens.tint_subtle);
    assert!(
        rects(shapes).any(|fill| fill.rect == rect && fill.fill == tint),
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
    window_of(
        vec2(400.0, 500.0),
        (0, 0),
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
    let mut harness = window_of(vec2(400.0, 300.0), 0, |ui, taken: &mut usize| {
        ui.add_enabled_ui(false, |ui| {
            *taken += rusty_components::FileDropZone::new("panel")
                .label("Panel")
                .show(ui, |ui| {
                    ui.allocate_space(vec2(300.0, 100.0));
                })
                .dropped
                .len();
        });
    });
    harness.run();
    assert!(harness.is_disabled(Role::Group, "Panel"));
    drag_over_the_panel(&mut harness);
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let rings = crate::drawing::rings_in(&harness.output().shapes, theme.tokens.success.color());
    assert_eq!(rings, Vec::new(), "no border");
    harness.input_mut().hovered_files.clear();
    drop_file(&mut harness, "/tmp/a.png");
    assert_eq!(*harness.state(), 0);
}

/// A panel that takes files only when pointed at, over a page whose window takes the rest.
#[derive(Default)]
struct Desk {
    text: String,
    panel: Vec<String>,
    folders: Vec<std::path::PathBuf>,
    window: Vec<std::path::PathBuf>,
    window_hovered: bool,
    /// Passes in which `file_drop_taken` was true once the window had its turn.
    taken: usize,
    modal: bool,
}

fn desk(state: Desk) -> Harness<'static, Desk> {
    let mut harness = window_of(vec2(500.0, 400.0), state, |ui, desk: &mut Desk| {
        let shown = rusty_components::FileDropZone::new("panel")
            .label("Panel")
            .only_when_pointed(true)
            .report_folders(true)
            .show(ui, |ui| {
                ui.set_min_size(vec2(300.0, 100.0));
                ui.add(rusty_components::Input::new(&mut desk.text).label("Name"));
            });
        desk.panel
            .extend(shown.dropped.into_iter().map(|file| file.name));
        let paths = |handles: Vec<egui::DroppedFileHandle>| {
            handles
                .into_iter()
                .map(|handle| handle.path().to_path_buf())
                .collect::<Vec<_>>()
        };
        desk.folders.extend(paths(shown.folders));
        if desk.modal {
            let mut open = true;
            let _ = rusty_components::Dialog::new("ask").title("Leave?").show(
                ui.ctx(),
                &mut open,
                |ui, _| ui.label("Unsaved work"),
            );
        }
        let window = rusty_components::FileDropOverlay::new("Drop files to open them")
            .description("Text and pictures")
            .glyph(rusty_components::Glyph::ArrowUpTray)
            .show(ui.ctx());
        desk.window_hovered = window.files_hovered;
        desk.window.extend(paths(window.dropped));
        desk.taken += usize::from(rusty_components::file_drop_taken(ui.ctx()));
    });
    harness.run();
    harness
}

const OVERLAY: &str = "Drop files to open them\nText and pictures";

/// RC-FILE-UPLOAD-4.4, RC-FILE-UPLOAD-5.1: the only zone in sight leaves a drop to the window until
/// it was the last place pointed at, also while it holds the focus.
#[test]
fn a_zone_that_wants_to_be_pointed_at_leaves_a_drop_to_the_window() {
    let mut harness = desk(Desk::default());
    harness.focus(Role::TextInput, "Name").run();
    harness.event(Event::PointerGone);
    harness.run();
    drop_file(&mut harness, "/tmp/a.txt");
    assert_eq!(harness.state().panel, Vec::<String>::new());
    assert_eq!(harness.state().window, [std::path::Path::new("/tmp/a.txt")]);
    assert_eq!(harness.state().taken, 1);

    let panel = harness.rect_of(Role::Group, "Panel").center();
    harness.event(Event::PointerMoved(panel));
    harness.run();
    harness.event(Event::PointerGone);
    harness.run();
    drop_file(&mut harness, "/tmp/b.txt");
    assert_eq!(harness.state().panel, ["b.txt"]);
    assert_eq!(harness.state().window.len(), 1);
    assert_eq!(harness.state().taken, 2);

    harness.event(Event::PointerMoved(egui::pos2(490.0, 390.0)));
    harness.run();
    harness.event(Event::PointerGone);
    harness.run();
    drop_file(&mut harness, "/tmp/c.txt");
    assert_eq!(harness.state().panel, ["b.txt"]);
    assert_eq!(harness.state().window.len(), 2);
}

/// RC-FILE-UPLOAD-4.5: a folder dropped on a zone that asks for folders is handed over whole.
#[test]
fn a_zone_reports_a_dropped_folder() {
    let mut harness = desk(Desk::default());
    let panel = harness.rect_of(Role::Group, "Panel").center();
    harness.event(Event::PointerMoved(panel));
    harness.run();
    let folder = std::env::temp_dir();
    let missing = std::path::PathBuf::from("/no/such/a.txt");
    for path in [folder.clone(), missing] {
        let file = std::sync::Arc::new(super::support::DroppedPath(path));
        harness.input_mut().dropped_files.push(file);
    }
    harness.run();
    assert_eq!(harness.state().folders, [folder]);
    assert_eq!(harness.state().panel, ["a.txt"]);
    assert_eq!(harness.state().window, Vec::<std::path::PathBuf>::new());
}

/// RC-FILE-UPLOAD-5.2: the overlay says where the files go while the window would take them, and
/// goes while a place on the page would.
#[test]
fn the_window_says_that_it_takes_the_files_dragged_over_it() {
    let mut harness = desk(Desk::default());
    assert!(!harness.shows(Role::Status, OVERLAY));
    let panel = harness.rect_of(Role::Group, "Panel").center();
    harness.event(Event::PointerMoved(egui::pos2(490.0, 390.0)));
    let files = &mut harness.input_mut().hovered_files;
    files.push(egui::HoveredFile::default());
    // A drag repaints every pass while it lasts.
    harness.run_steps(3);
    assert!(harness.state().window_hovered);
    let node = harness.get_by_role_and_label(Role::Status, OVERLAY);
    assert_eq!(
        egui_kittest::kittest::NodeT::accesskit_node(&node).live(),
        egui::accesskit::Live::Polite
    );
    assert_eq!(node.rect().size(), vec2(500.0, 400.0));

    harness.event(Event::PointerMoved(panel));
    harness.run_steps(3);
    assert!(!harness.state().window_hovered);
    assert!(!harness.shows(Role::Status, OVERLAY));

    harness.event(Event::PointerMoved(egui::pos2(490.0, 390.0)));
    harness.run_steps(3);
    assert!(harness.shows(Role::Status, OVERLAY));
    harness.input_mut().hovered_files.clear();
    harness.run();
    assert!(!harness.shows(Role::Status, OVERLAY));
}

/// RC-FILE-UPLOAD-5.1: a dialog over the page keeps files from the window behind it.
#[test]
fn the_window_behind_a_dialog_takes_no_files() {
    let mut harness = desk(Desk {
        modal: true,
        ..Desk::default()
    });
    let files = &mut harness.input_mut().hovered_files;
    files.push(egui::HoveredFile::default());
    harness.run_steps(3);
    assert!(!harness.state().window_hovered);
    harness.input_mut().hovered_files.clear();
    harness.run();
    drop_file(&mut harness, "/tmp/a.txt");
    assert_eq!(harness.state().window, Vec::<std::path::PathBuf>::new());
    assert_eq!(harness.state().taken, 0);
}
