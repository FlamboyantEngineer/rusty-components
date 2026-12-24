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

/// Serves `test://wide` (400 by 200) and `test://tall` (100 by 300); other `test://` addresses
/// fail.
struct TestImages;

impl ImageLoader for TestImages {
    fn id(&self) -> &'static str {
        "media-test-images"
    }

    fn load(&self, _ctx: &Context, uri: &str, _size_hint: SizeHint) -> ImageLoadResult {
        let size = match uri {
            "test://wide" => [400, 200],
            "test://tall" => [100, 300],
            other if other.starts_with("test://") => {
                return Err(LoadError::Loading("missing".to_owned()));
            }
            _ => return Err(LoadError::NotSupported),
        };
        Ok(ImagePoll::Ready {
            image: Arc::new(ColorImage::filled(size, egui::Color32::BLUE)),
        })
    }

    fn forget(&self, _uri: &str) {}

    fn forget_all(&self) {}

    fn byte_size(&self) -> usize {
        0
    }
}

struct Host {
    items: Vec<MediaItem>,
    open: bool,
    selected: String,
    events: Vec<MediaViewerResponse>,
    status: MediaStatus,
}

fn items() -> Vec<MediaItem> {
    vec![
        MediaItem::new("wide", "wide.png", "test://wide")
            .caption("A wide picture")
            .download("https://example.com/wide.png"),
        MediaItem::new("tall", "tall.png", "test://tall").alt("A tall picture"),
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

fn focused(harness: &Harness<'_, Host>) -> Option<String> {
    harness
        .query_by(|node| node.is_focused() && node.label().is_some())
        .and_then(|node| node.accesskit_node().label())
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
    assert_eq!(focused(&harness).as_deref(), Some("wide.png, viewer"));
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
    harness.get_by_role_and_label(Role::Button, "Next").click();
    harness.run();
    assert_eq!(harness.state().selected, "tall");
    harness.get_by_role_and_label(Role::Image, "A tall picture");
    harness.key_press(Key::ArrowRight);
    harness.run();
    assert_eq!(harness.state().selected, "gone");
    harness.key_press(Key::PageUp);
    harness.run();
    assert_eq!(harness.state().selected, "tall");
    harness
        .get_by_role_and_label(Role::Button, "notes.pdf")
        .click();
    harness.run();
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
    let before = harness
        .get_by_role_and_label(Role::Image, "wide.png")
        .rect();
    harness.key_press(Key::Equals);
    harness.run();
    let zoomed = harness
        .get_by_role_and_label(Role::Image, "wide.png")
        .rect();
    assert!(zoomed.width() > before.width() * 1.1);
    harness
        .get_by_role_and_label(Role::Button, "Reset zoom")
        .click();
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Rotate clockwise")
        .click();
    harness.run();
    let turned = harness
        .get_by_role_and_label(Role::Image, "wide.png")
        .rect();
    assert!(turned.height() > turned.width());
    harness.get_by_role_and_label(Role::Button, "Next").click();
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Previous")
        .click();
    harness.run();
    let again = harness
        .get_by_role_and_label(Role::Image, "wide.png")
        .rect();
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
    harness
        .get_by_role_and_label(Role::Button, "Download wide.png")
        .click();
    harness.run();
    assert!(
        harness
            .state()
            .events
            .iter()
            .any(|event| event.downloaded.as_deref() == Some("wide"))
    );
    harness.key_press(Key::Escape);
    harness.run();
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
    harness
        .get_by_role_and_label(Role::Slider, "Zoom level")
        .focus();
    harness.run();
    harness.key_press(Key::ArrowRight);
    harness.run();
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
        harness.key_press_modifiers(modifiers, Key::PageDown);
        harness.run();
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
        harness.key_press(key);
        harness.run();
        assert_eq!(harness.state().selected, item, "{key:?}");
        let name = &harness
            .state()
            .items
            .iter()
            .find(|shown| shown.id == item)
            .expect("a listed item")
            .name;
        assert_eq!(
            focused(&harness),
            Some(format!("{name}, viewer")),
            "{key:?}"
        );
    }
    for control in ["Next", "Close", "tall.png"] {
        harness.state_mut().selected = "wide".to_owned();
        harness.run();
        harness.get_by_role_and_label(Role::Button, control).focus();
        harness.run();
        for (key, item) in [
            (Key::ArrowRight, "tall"),
            (Key::ArrowRight, "gone"),
            (Key::ArrowRight, "notes"),
            (Key::ArrowLeft, "gone"),
            (Key::ArrowLeft, "tall"),
        ] {
            harness.key_press(key);
            harness.run();
            assert_eq!(harness.state().selected, item, "{control}, {key:?}");
            assert_eq!(focused(&harness).as_deref(), Some(control), "{key:?}");
        }
    }
}

// RC-MEDIA-VIEWER-1.4, 2.1: the arrows that pan a zoomed image keep the stage focused.
#[test]
fn panning_by_key_keeps_the_stage_focused() {
    let mut harness = harness(items());
    for _ in 0..6 {
        harness.key_press(Key::Equals);
        harness.run();
    }
    let image = |harness: &Harness<'_, Host>| {
        harness
            .get_by_role_and_label(Role::Image, "wide.png")
            .rect()
            .min
    };
    let before = image(&harness);
    for key in [Key::ArrowRight, Key::ArrowDown] {
        harness.key_press(key);
        harness.run();
        assert_eq!(focused(&harness).as_deref(), Some("wide.png, viewer"));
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
    harness.get_by_role_and_label(Role::Button, "Retry").focus();
    harness.run();
    harness.key_press(Key::PageDown);
    harness.run();
    assert_eq!(harness.state().selected, "notes");
    assert_eq!(focused(&harness).as_deref(), Some("notes.pdf, viewer"));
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

/// Serves `slow://` addresses as still loading and `ready://wide` like `test://wide`.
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
    harness.key_press(Key::Equals);
    harness.run();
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
    harness.get_by_role_and_label(Role::Button, "Next").click();
    harness.run();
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
    harness.key_press(Key::Equals);
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Rotate clockwise")
        .click();
    harness.run();
    let zoom: Vec<String> = crate::drawing::painted_texts(&harness)
        .into_iter()
        .map(|text| text.text)
        .filter(|text| text.ends_with('%'))
        .collect();
    let before = harness
        .get_by_role_and_label(Role::Image, "wide.png")
        .rect();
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
    let after = harness
        .get_by_role_and_label(Role::Image, "wide.png")
        .rect();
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
