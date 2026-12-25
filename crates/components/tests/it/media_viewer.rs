//! Behaviour of the media viewer, driven by role and label as a user would.

use std::sync::Arc;

use egui::{
    ColorImage, Context, Key, Role,
    load::{ImageLoadResult, ImageLoader, ImagePoll, LoadError, SizeHint},
    vec2,
};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{MediaItem, MediaStatus, MediaViewer, MediaViewerResponse};

use super::support::{Drive as _, TestImages, focused_label};

struct Host {
    items: Vec<MediaItem>,
    open: bool,
    selected: String,
    events: Vec<MediaViewerResponse>,
    status: MediaStatus,
}

fn items() -> Vec<MediaItem> {
    vec![
        MediaItem::new("wide", "wide.png", "test://400x200")
            .caption("A wide picture")
            .download("https://example.com/wide.png"),
        MediaItem::new("tall", "tall.png", "test://100x300").alt("A tall picture"),
        MediaItem::new("gone", "gone.png", "test://gone"),
        MediaItem::new("notes", "notes.pdf", "test://notes.pdf").media_type("application/pdf"),
    ]
}

fn harness(items: Vec<MediaItem>) -> Harness<'static, Host> {
    let mut harness = Harness::builder()
        .with_size(vec2(900.0, 700.0))
        .build_ui_state(
            |ui, host: &mut Host| {
                ui.ctx().add_image_loader(Arc::new(TestImages));
                let response = MediaViewer::new("viewer", &host.items)
                    .selected(&mut host.selected)
                    .show_zoom_reset(true)
                    .host_downloads(true)
                    .show(ui.ctx(), &mut host.open);
                host.status = response.status;
                if response != MediaViewerResponse::default()
                    && response
                        != (MediaViewerResponse {
                            status: response.status,
                            ..MediaViewerResponse::default()
                        })
                {
                    host.events.push(response);
                }
            },
            Host {
                items,
                open: true,
                selected: String::new(),
                events: Vec::new(),
                status: MediaStatus::Loading,
            },
        );
    harness.run();
    harness
}

// RC-MEDIA-VIEWER-1.1, 4.1: a dialog titled by the shown item, its stage focused and named.
#[test]
fn opens_on_the_first_item_with_its_stage_focused() {
    let harness = harness(items());
    let dialog = harness.get_by_role_and_label(Role::Dialog, "wide.png");
    assert_eq!(
        dialog.accesskit_node().description().as_deref(),
        Some("A wide picture")
    );
    assert_eq!(focused_label(&harness).as_deref(), Some("wide.png, viewer"));
    harness.get_by_role_and_label(Role::Image, "wide.png");
    assert_eq!(harness.state().status, MediaStatus::Loaded);
    harness.get_by_label("1 of 4");
}

// RC-MEDIA-VIEWER-1.2, 1.3, 1.4: buttons, thumbnails and keys move through the set; the ends
// disable their button but keep it focusable.
#[test]
fn moves_through_the_set() {
    let mut harness = harness(items());
    let previous = harness.get_by_role_and_label(Role::Button, "Previous");
    assert!(previous.accesskit_node().is_disabled());
    harness.click(Role::Button, "Next").run();
    assert_eq!(harness.state().selected, "tall");
    harness.get_by_role_and_label(Role::Image, "A tall picture");
    harness.press(Key::ArrowRight).run();
    assert_eq!(harness.state().selected, "gone");
    harness.press(Key::PageUp).run();
    assert_eq!(harness.state().selected, "tall");
    harness.click(Role::Button, "notes.pdf").run();
    assert_eq!(harness.state().selected, "notes");
    harness.get_by_label("No preview is available for this file.");
    let next = harness.get_by_role_and_label(Role::Button, "Next");
    assert!(next.accesskit_node().is_disabled());
    harness.get_by_role_and_label(Role::Group, "Thumbnails");
}

// RC-MEDIA-VIEWER-2.1, 2.2, 2.3: zoom and turn the image, then another item starts afresh.
#[test]
fn zooms_turns_and_starts_afresh() {
    let mut harness = harness(items());
    let before = harness.rect_of(Role::Image, "wide.png");
    harness.press(Key::Equals).run();
    let zoomed = harness.rect_of(Role::Image, "wide.png");
    assert!(zoomed.width() > before.width() * 1.1);
    harness.click(Role::Button, "Reset zoom").run();
    harness.click(Role::Button, "Rotate clockwise").run();
    let turned = harness.rect_of(Role::Image, "wide.png");
    assert!(turned.height() > turned.width());
    harness.click(Role::Button, "Next").run();
    harness.click(Role::Button, "Previous").run();
    let again = harness.rect_of(Role::Image, "wide.png");
    assert!(again.width() > again.height());
}

// RC-MEDIA-VIEWER-2.4: a failed image says so once, with Retry.
#[test]
fn reports_a_failed_image() {
    let mut harness = harness(items());
    harness.state_mut().selected = "gone".to_owned();
    harness.run();
    assert_eq!(harness.state().status, MediaStatus::Failed);
    harness.get_by_role(Role::Alert);
    harness.get_by_role_and_label(Role::Button, "Retry");
    let failures: Vec<_> = harness
        .state()
        .events
        .iter()
        .filter_map(|event| event.image_failed.clone())
        .collect();
    assert_eq!(failures, vec!["gone".to_owned()]);
}

// RC-MEDIA-VIEWER-4.2, 1.1: Download reports the item to a host that downloads; Escape closes.
#[test]
fn downloads_and_closes() {
    let mut harness = harness(items());
    harness.click(Role::Button, "Download wide.png").run();
    assert!(
        harness
            .state()
            .events
            .iter()
            .any(|event| event.downloaded.as_deref() == Some("wide"))
    );
    harness.press(Key::Escape).run();
    assert!(!harness.state().open);
}

// RC-MEDIA-VIEWER-4.2: Download opens web addresses only; the host may save any other.
#[test]
fn download_opens_web_addresses_only() {
    for (url, opens) in [
        ("https://example.com/page.html", true),
        ("http://example.com/page.html", true),
        // Nothing but a web page resolves a relative address (RC-ATTACHMENT-1.6).
        ("/files/page.html", cfg!(target_arch = "wasm32")),
        ("data:text/html,<p>Hello</p>", false),
        ("blob:https://example.com/1", false),
        ("bytes://page", false),
        ("file:///etc/hosts", false),
    ] {
        for host_downloads in [false, true] {
            let mut harness = Harness::new_ui(|ui| {
                let items = [MediaItem::new("p", "page.pdf", "")
                    .media_type("application/pdf")
                    .download(url)];
                let _ = MediaViewer::new("viewer", &items)
                    .host_downloads(host_downloads)
                    .show(ui.ctx(), &mut true);
            });
            harness.run();
            let button = harness.query_by_role_and_label(Role::Button, "Download page.pdf");
            assert_eq!(button.is_some(), opens || host_downloads, "{url}");
        }
    }
}

// RC-MEDIA-VIEWER-1.4: the focused zoom slider keeps its keys, and presses with a modifier, such
// as a browser's Alt+Left, move nothing.
#[test]
fn the_slider_and_modified_presses_leave_the_set_alone() {
    let mut harness = harness(items());
    harness.focus(Role::Slider, "Zoom level").run();
    harness.press(Key::ArrowRight).run();
    let asked: Vec<f64> = harness
        .state()
        .events
        .iter()
        .filter_map(|event| event.zoom_requested)
        .collect();
    assert_eq!(asked, [125.0]);
    assert_eq!(harness.state().selected, "");

    let mut harness = self::harness(items());
    for modifiers in [egui::Modifiers::ALT, egui::Modifiers::SHIFT] {
        harness.key_press_modifiers(modifiers, Key::ArrowRight);
        harness.press_with(modifiers, Key::PageDown).run();
        assert_eq!(harness.state().selected, "", "{modifiers:?}");
    }
}

// RC-MEDIA-VIEWER-1.4, 4.1: the keys that move through the set leave focus where it is: on the
// stage, whatever it shows, or on the control that holds it.
#[test]
fn moving_by_key_keeps_the_focus() {
    let mut harness = harness(items());
    for (key, item) in [
        (Key::ArrowRight, "tall"),
        (Key::ArrowLeft, "wide"),
        (Key::ArrowLeft, "wide"),
        (Key::PageDown, "tall"),
        (Key::PageDown, "gone"),
        (Key::ArrowRight, "notes"),
        (Key::ArrowRight, "notes"),
        (Key::PageUp, "gone"),
        (Key::ArrowLeft, "tall"),
    ] {
        harness.press(key).run();
        assert_eq!(harness.state().selected, item, "{key:?}");
        let name = &harness
            .state()
            .items
            .iter()
            .find(|shown| shown.id == item)
            .expect("a listed item")
            .name;
        assert_eq!(
            focused_label(&harness),
            Some(format!("{name}, viewer")),
            "{key:?}"
        );
    }
    for control in ["Next", "Close", "tall.png"] {
        harness.state_mut().selected = "wide".to_owned();
        harness.run();
        harness.focus(Role::Button, control).run();
        for (key, item) in [
            (Key::ArrowRight, "tall"),
            (Key::ArrowRight, "gone"),
            (Key::ArrowRight, "notes"),
            (Key::ArrowLeft, "gone"),
            (Key::ArrowLeft, "tall"),
        ] {
            harness.press(key).run();
            assert_eq!(harness.state().selected, item, "{control}, {key:?}");
            assert_eq!(focused_label(&harness).as_deref(), Some(control), "{key:?}");
        }
    }
}

// RC-MEDIA-VIEWER-1.4, 2.1: the arrows that pan a zoomed image keep the stage focused.
#[test]
fn panning_by_key_keeps_the_stage_focused() {
    let mut harness = harness(items());
    for _ in 0..6 {
        harness.press(Key::Equals).run();
    }
    let image = |harness: &Harness<'_, Host>| harness.rect_of(Role::Image, "wide.png").min;
    let before = image(&harness);
    for key in [Key::ArrowRight, Key::ArrowDown] {
        harness.press(key).run();
        assert_eq!(focused_label(&harness).as_deref(), Some("wide.png, viewer"));
    }
    let moved = image(&harness) - before;
    assert!((moved - vec2(-40.0, -40.0)).length() < 0.5, "{moved}");
}

// RC-MEDIA-VIEWER-1.4, 3.1: focus on what the stage showed moves to the stage when it is replaced.
#[test]
fn moving_away_from_a_failure_moves_focus_from_retry_to_the_stage() {
    let mut harness = harness(items());
    harness.state_mut().selected = "gone".to_owned();
    harness.run();
    harness.focus(Role::Button, "Retry").run();
    harness.press(Key::PageDown).run();
    assert_eq!(harness.state().selected, "notes");
    assert_eq!(
        focused_label(&harness).as_deref(),
        Some("notes.pdf, viewer")
    );
}

// RC-MEDIA-VIEWER-2.1: the stage has no border: its picture runs to its edge.
#[test]
fn the_stage_draws_no_border() {
    let harness = harness(items());
    let stage = harness
        .query_by(|node| node.is_focused() && node.label().is_some())
        .expect("the stage has focus")
        .rect();
    let border = rusty_components::Theme::of_ctx(&harness.ctx).border();
    let outlined = harness.output().shapes.iter().any(|shape| {
        matches!(&shape.shape, egui::Shape::Rect(rect)
            if rect.stroke.color == border && (rect.rect.min - stage.min).length() < 1.5
                && (rect.rect.max - stage.max).length() < 1.5)
    });
    assert!(!outlined, "a border around the stage at {stage:?}");
}

/// Serves `slow://` addresses as still loading and `ready://wide` like `test://400x200`.
struct SlowImages;

impl ImageLoader for SlowImages {
    fn id(&self) -> &'static str {
        "media-test-slow-images"
    }

    fn load(&self, _ctx: &Context, uri: &str, _size_hint: SizeHint) -> ImageLoadResult {
        match uri {
            "ready://wide" => Ok(ImagePoll::Ready {
                image: Arc::new(ColorImage::filled([400, 200], egui::Color32::GREEN)),
            }),
            other if other.starts_with("slow://") => Ok(ImagePoll::Pending { size: None }),
            _ => Err(LoadError::NotSupported),
        }
    }

    fn forget(&self, _uri: &str) {}

    fn forget_all(&self) {}

    fn byte_size(&self) -> usize {
        0
    }
}

struct Held {
    items: Vec<MediaItem>,
    selected: String,
    zoom: f64,
    asked: Vec<f64>,
}

fn held(zoom: f64) -> Harness<'static, Held> {
    let mut harness = Harness::builder()
        .with_size(vec2(900.0, 700.0))
        .build_ui_state(
            |ui, host: &mut Held| {
                ui.ctx().add_image_loader(Arc::new(TestImages));
                ui.ctx().add_image_loader(Arc::new(SlowImages));
                let mut open = true;
                let response = MediaViewer::new("viewer", &host.items)
                    .selected(&mut host.selected)
                    .zoom(&mut host.zoom)
                    .show(ui.ctx(), &mut open);
                host.asked.extend(response.zoom_requested);
            },
            Held {
                items: items(),
                selected: String::new(),
                zoom,
                asked: Vec::new(),
            },
        );
    harness.run();
    harness
}

// RC-MEDIA-VIEWER-2.6: the caller holds the zoom; one that is not finite and above 0 shows as
// 100%; every request is reported, and moving to another item asks for the default.
#[test]
fn rc_media_viewer_2_6_the_caller_holds_the_zoom() {
    for broken in [f64::NAN, 0.0, -5.0, f64::INFINITY] {
        let harness = held(broken);
        crate::drawing::painted_text(&harness, "100%");
    }
    let mut harness = held(250.0);
    crate::drawing::painted_text(&harness, "250%");
    harness.press(Key::Equals).run();
    let asked = harness.state().asked.clone();
    assert_eq!(asked.len(), 1, "one request: {asked:?}");
    assert!(
        asked.first().is_some_and(|level| *level > 250.0),
        "{asked:?}"
    );
    harness.state_mut().zoom = 250.0;
    harness.run();
    crate::drawing::painted_text(&harness, "250%");
    harness.state_mut().asked.clear();
    harness.click(Role::Button, "Next").run();
    assert_eq!(
        harness.state().asked,
        [100.0],
        "the next item asks for the default"
    );
}

// RC-MEDIA-VIEWER-2.7: a new address for the same item keeps the zoom, the turn and the decoded
// size while it loads, and the view once it has.
#[test]
fn rc_media_viewer_2_7_a_refresh_keeps_the_view() {
    let mut harness = harness(items());
    harness.press(Key::Equals).run();
    harness.click(Role::Button, "Rotate clockwise").run();
    let zoom: Vec<String> = crate::drawing::painted_texts(&harness)
        .into_iter()
        .map(|text| text.text)
        .filter(|text| text.ends_with('%'))
        .collect();
    let before = harness.rect_of(Role::Image, "wide.png");
    assert!(before.height() > before.width(), "turned: {before:?}");
    harness.ctx.add_image_loader(Arc::new(SlowImages));
    if let Some(item) = harness.state_mut().items.first_mut() {
        item.src = "slow://wide".to_owned();
    }
    harness.run();
    assert_eq!(harness.state().status, MediaStatus::Loading);
    let loading: Vec<String> = crate::drawing::painted_texts(&harness)
        .into_iter()
        .map(|text| text.text)
        .filter(|text| text.ends_with('%'))
        .collect();
    assert_eq!(loading, zoom, "the zoom stays while it loads");
    if let Some(item) = harness.state_mut().items.first_mut() {
        item.src = "ready://wide".to_owned();
    }
    harness.run();
    harness.run();
    let after = harness.rect_of(Role::Image, "wide.png");
    assert!(
        (after.center() - before.center()).length() < 1.0
            && (after.size() - before.size()).length() < 1.0,
        "the same view: {before:?} then {after:?}"
    );
}

// RC-MEDIA-VIEWER-3.2: without a renderer, or when it draws nothing, the stage shows the type's
// glyph and says no preview is available; a renderer that draws replaces them.
#[test]
fn rc_media_viewer_3_2_no_preview() {
    for draws in [false, true] {
        let mut harness = Harness::builder()
            .with_size(vec2(900.0, 700.0))
            .build_ui_state(
                move |ui, host: &mut Host| {
                    let mut render = |ui: &mut egui::Ui, item: &MediaItem| {
                        if draws {
                            ui.label(format!("Pages of {}", item.name));
                        }
                        draws
                    };
                    let _ = MediaViewer::new("viewer", &host.items)
                        .selected(&mut host.selected)
                        .render_item(&mut render)
                        .show(ui.ctx(), &mut host.open);
                },
                Host {
                    items: items(),
                    open: true,
                    selected: "notes".to_owned(),
                    events: Vec::new(),
                    status: MediaStatus::Loading,
                },
            );
        harness.run();
        harness.run();
        let message = harness.query_by_label("No preview is available for this file.");
        let rendered = harness.query_by_label("Pages of notes.pdf");
        assert_eq!(
            message.is_some(),
            !draws,
            "the message (renderer draws {draws})"
        );
        assert_eq!(rendered.is_some(), draws);
        if !draws {
            let text =
                crate::drawing::painted_text(&harness, "No preview is available for this file.");
            // The 24 px glyph sits centred 8 px above the message.
            let glyph = egui::Rect::from_center_size(
                egui::pos2(text.rect.center().x, text.rect.top() - 8.0 - 12.0),
                vec2(26.0, 26.0),
            );
            let drawn = harness
                .output()
                .shapes
                .iter()
                .filter(|clipped| {
                    let bounds = clipped.shape.visual_bounding_rect();
                    bounds.is_positive() && glyph.contains_rect(bounds)
                })
                .count();
            assert!(drawn > 0, "the type glyph above the message");
        }
    }
}

// RC-DIALOG-1.2, RC-MEDIA-VIEWER-1.2: the count and the controls of the header stand on one line.
#[test]
fn the_header_controls_stand_on_one_line() {
    let mut harness = harness(items());
    harness.run();
    let button = |name: &str| {
        harness
            .get_by_role_and_label(Role::Button, name)
            .rect()
            .center()
            .y
    };
    let close = button("Close");
    let count = crate::drawing::painted_text(&harness, "1 of 4").rect;
    for (what, middle) in [
        ("count", count.center().y),
        ("Zoom in", button("Zoom in")),
        ("Rotate clockwise", button("Rotate clockwise")),
        ("Download", button("Download wide.png")),
    ] {
        assert!(
            (middle - close).abs() <= 1.0,
            "{what} at {middle}, Close at {close}"
        );
    }
}

/// Three files beside a dialog that can stand above the viewer, each file drawn as tabs or a list.
#[derive(Default)]
struct Files {
    shown: String,
    tab: String,
    list: bool,
    above: bool,
    choice: String,
}

fn files(files: Files) -> Harness<'static, Files> {
    let mut harness = Harness::builder()
        .with_size(vec2(900.0, 700.0))
        .build_ui_state(
            |ui, files: &mut Files| {
                let items = ["a", "b", "c"].map(|id| {
                    MediaItem::new(id, format!("{id}.pdf"), "").media_type("application/pdf")
                });
                let (tab, list) = (&mut files.tab, files.list);
                let mut render = |ui: &mut egui::Ui, _: &MediaItem| {
                    if list {
                        let rows: Vec<_> = (0..40)
                            .map(|at| {
                                rusty_components::ListViewEntry::Item(
                                    rusty_components::ListViewItem::new(
                                        format!("row{at}"),
                                        format!("Row {at}"),
                                    ),
                                )
                            })
                            .collect();
                        rusty_components::ListView::new("rows").label("Rows").show(
                            ui,
                            &rows,
                            &mut std::collections::BTreeSet::default(),
                            |_, _| {},
                        );
                    } else {
                        let tabs = ["x", "y", "z"].map(|tab| (tab.to_owned(), tab.to_owned()));
                        let _ = rusty_components::Tabs::new(tab, tabs).show(ui);
                    }
                    true
                };
                let mut open = true;
                let _ = MediaViewer::new("viewer", &items)
                    .selected(&mut files.shown)
                    .render_item(&mut render)
                    .show(ui.ctx(), &mut open);
                if files.above {
                    let choice = &mut files.choice;
                    let _ = rusty_components::Dialog::new("above").title("Rename").show(
                        ui.ctx(),
                        &mut open,
                        |ui, _| {
                            let kinds = ["p", "q"].map(|kind| (kind.to_owned(), kind.to_owned()));
                            ui.add(rusty_components::SegmentedChoice::new(choice, kinds));
                            ui.add(rusty_components::Button::new("Plain"));
                        },
                    );
                }
            },
            files,
        );
    harness.run_steps(12);
    harness
}

// RC-MEDIA-VIEWER-1.4: a control of a rendered file keeps the arrows and the page keys, and the
// stage still steps with them.
#[test]
fn a_control_of_a_file_keeps_its_keys() {
    let start = || Files {
        shown: "b".to_owned(),
        tab: "x".to_owned(),
        ..Files::default()
    };
    let mut harness = files(start());
    harness.focus(Role::Tab, "x").run_steps(3);
    harness.press(Key::ArrowRight).run_steps(4);
    assert_eq!(harness.state().tab, "y");
    assert_eq!(harness.state().shown, "b");

    let mut harness = files(Files {
        list: true,
        ..start()
    });
    let row = harness
        .get_all_by_role(Role::Row)
        .next()
        .expect("the list draws rows");
    row.focus();
    harness.run_steps(3);
    harness.press(Key::PageDown).run_steps(4);
    assert_eq!(harness.state().shown, "b");
    harness.focus(Role::Group, "b.pdf, viewer").run_steps(3);
    harness.press(Key::PageDown).run_steps(4);
    assert_eq!(harness.state().shown, "c");
}

// RC-MEDIA-VIEWER-1.4: presses in a dialog above the viewer are that dialog's.
#[test]
fn a_dialog_above_keeps_its_keys() {
    let mut harness = files(Files {
        shown: "b".to_owned(),
        choice: "p".to_owned(),
        above: true,
        ..Files::default()
    });
    let radio = harness
        .get_all_by_role(Role::RadioButton)
        .next()
        .expect("the dialog draws the choice");
    radio.focus();
    harness.run_steps(3);
    harness.press(Key::ArrowRight).run_steps(4);
    assert_eq!(harness.state().choice, "q");
    assert_eq!(harness.state().shown, "b");
    harness.focus(Role::Button, "Plain").run_steps(3);
    harness.press(Key::PageDown).run_steps(4);
    assert!(harness.has_focus(Role::Button, "Plain"));
    assert_eq!(harness.state().shown, "b");
}
