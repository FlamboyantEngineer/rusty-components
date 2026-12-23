//! Behaviour of image hotspots, driven by role and label as a user would.

use std::sync::Arc;

use egui::{
    ColorImage, Context, Key, Role,
    accesskit::Toggled,
    load::{ImageLoadResult, ImageLoader, ImagePoll, LoadError, SizeHint},
    vec2,
};
use egui_kittest::{Harness, kittest::NodeT as _, kittest::Queryable as _};

use rusty_components::{Hotspot, HotspotRect, ImageHotspots, ImageStatus, Tone};

/// Serves `test://ok` as a 400 by 200 picture; every other `test://` address fails.
struct TestImages;

impl ImageLoader for TestImages {
    fn id(&self) -> &'static str {
        "hotspot-test-images"
    }

    fn load(&self, _ctx: &Context, uri: &str, _size_hint: SizeHint) -> ImageLoadResult {
        match uri {
            "test://ok" => Ok(ImagePoll::Ready {
                image: Arc::new(ColorImage::filled([400, 200], egui::Color32::BLUE)),
            }),
            other if other.starts_with("test://") => Err(LoadError::Loading("missing".to_owned())),
            _ => Err(LoadError::NotSupported),
        }
    }

    fn forget(&self, _uri: &str) {}

    fn forget_all(&self) {}

    fn byte_size(&self) -> usize {
        0
    }
}

struct Host {
    source: String,
    hotspots: Vec<Hotspot>,
    zoom: f64,
    actions: Vec<String>,
    status: ImageStatus,
    wheel: bool,
}

fn harness(source: &str, hotspots: Vec<Hotspot>) -> Harness<'static, Host> {
    Harness::builder()
        .with_size(vec2(600.0, 420.0))
        .build_ui_state(
            |ui, host: &mut Host| {
                ui.ctx().add_image_loader(Arc::new(TestImages));
                let response = ImageHotspots::new(
                    host.source.clone(),
                    "A test card",
                    vec2(400.0, 200.0),
                    &host.hotspots,
                )
                .label("Card")
                .zoom(&mut host.zoom)
                .show_zoom_reset(true)
                .zooms_on_wheel(host.wheel)
                .show(ui);
                host.status = response.status;
                if let Some(id) = response.action {
                    host.actions.push(id);
                }
            },
            Host {
                source: source.to_owned(),
                hotspots,
                zoom: 100.0,
                actions: Vec::new(),
                status: ImageStatus::Loading,
                wheel: false,
            },
        )
}

fn sample() -> Vec<Hotspot> {
    vec![
        Hotspot::new("left", "Left half", [0.0, 0.0, 50.0, 100.0]),
        Hotspot::new("corner", "Top right", [75.0, 0.0, 25.0, 25.0]).pressed(true),
        Hotspot::new("locked", "Bottom right", [75.0, 75.0, 25.0, 25.0])
            .disabled(true)
            .tone(Tone::Warning)
            .message("Locked for review"),
    ]
}

// RC-IMAGE-HOTSPOTS-1.1, 1.4: hotspots are buttons named by their labels after the named viewport;
// a press reports the hotspot's key and changes nothing itself.
#[test]
fn hotspots_report_presses() {
    let mut harness = harness("test://ok", sample());
    harness.run();
    assert_eq!(harness.state().status, ImageStatus::Loaded);
    harness.get_by_role_and_label(Role::Group, "Card");
    harness.get_by_role_and_label(Role::Image, "A test card");
    harness
        .get_by_role_and_label(Role::Button, "Left half")
        .click();
    harness.run();
    assert_eq!(harness.state().actions, vec!["left".to_owned()]);
    let corner = harness.get_by_role_and_label(Role::Button, "Top right");
    assert_eq!(corner.accesskit_node().toggled(), Some(Toggled::True));
    let left = harness.get_by_role_and_label(Role::Button, "Left half");
    assert_eq!(left.accesskit_node().toggled(), None);
}

// RC-IMAGE-HOTSPOTS-1.5, 1.6: a disabled hotspot stays focusable, refuses presses and is described
// by its message.
#[test]
fn disabled_hotspots_refuse_presses() {
    let mut harness = harness("test://ok", sample());
    harness.run();
    let locked = harness.get_by_role_and_label(Role::Button, "Bottom right");
    assert!(locked.accesskit_node().is_disabled());
    assert_eq!(
        locked.accesskit_node().description().as_deref(),
        Some("Locked for review")
    );
    locked.focus();
    harness.run();
    assert!(
        harness
            .get_by_role_and_label(Role::Button, "Bottom right")
            .is_focused()
    );
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().actions, Vec::<String>::new());
}

// RC-IMAGE-HOTSPOTS-1.2, 1.3: the zoom keys and control scale the canvas, and hotspots keep their
// share of the image.
#[test]
fn zoom_scales_hotspots_with_the_image() {
    let mut harness = harness("test://ok", sample());
    harness.run();
    let before = harness
        .get_by_role_and_label(Role::Button, "Left half")
        .rect();
    harness.get_by_role_and_label(Role::Group, "Card").focus();
    harness.run();
    harness.key_press(Key::Equals);
    harness.run();
    assert!(harness.state().zoom > 100.0);
    let zoomed = harness.state().zoom;
    let after = harness
        .get_by_role_and_label(Role::Button, "Left half")
        .rect();
    let ratio = after.height() / before.height();
    assert!(
        (f64::from(ratio) - zoomed / 100.0).abs() < 0.02,
        "ratio {ratio}"
    );
    // The point at the viewport's centre stays there: the image's middle.
    let viewport = harness.get_by_role_and_label(Role::Group, "Card").rect();
    assert!((after.max.x - viewport.center().x).abs() < 1.0);
    harness.key_press(Key::Minus);
    harness.run();
    assert!((harness.state().zoom - 100.0).abs() < f64::EPSILON);
    harness
        .get_by_role_and_label(Role::Button, "Zoom in")
        .click();
    harness.run();
    assert!((harness.state().zoom - zoomed).abs() < f64::EPSILON);
    harness
        .get_by_role_and_label(Role::Button, "Reset zoom")
        .click();
    harness.run();
    assert!((harness.state().zoom - 100.0).abs() < f64::EPSILON);
}

// RC-IMAGE-HOTSPOTS-1.7: a failed or empty source shows an alert and keeps the hotspots.
#[test]
fn failed_images_say_so() {
    let mut harness = harness("test://gone", sample());
    harness.run();
    assert_eq!(harness.state().status, ImageStatus::Error);
    let alert = harness.get_by_role(Role::Alert);
    assert_eq!(
        alert.accesskit_node().label().as_deref(),
        Some("\u{201c}A test card\u{201d} could not be loaded.")
    );
    harness.get_by_role_and_label(Role::Button, "Left half");
    harness.state_mut().source = "  ".to_owned();
    harness.run();
    assert_eq!(harness.state().status, ImageStatus::Error);
}

// RC-IMAGE-HOTSPOTS-1.3: rectangles stay on the image.
#[test]
fn rectangles_stay_on_the_image() {
    let rect = HotspotRect {
        x: 90.0,
        y: -5.0,
        width: 30.0,
        height: f32::NAN,
    }
    .clamped();
    assert_eq!(
        rect,
        HotspotRect {
            x: 90.0,
            y: 0.0,
            width: 10.0,
            height: 0.0
        }
    );
}

// RC-IMAGE-HOTSPOTS-1.2: two images in one place zoom apart without a salt of their own.
#[test]
fn two_images_zoom_apart() {
    let mut harness = Harness::builder()
        .with_size(vec2(600.0, 900.0))
        .build_ui_state(
            |ui, zoom: &mut (f64, f64)| {
                ui.ctx().add_image_loader(Arc::new(TestImages));
                for zoom in [&mut zoom.0, &mut zoom.1] {
                    ImageHotspots::new("test://image", "A test card", vec2(400.0, 200.0), &[])
                        .zoom(zoom)
                        .show(ui);
                }
            },
            (100.0, 100.0),
        );
    harness.run_steps(3);
    let sliders: Vec<_> = harness.get_all_by_role(Role::Slider).collect();
    assert_eq!(sliders.len(), 2);
    sliders[0].focus();
    drop(sliders);
    harness.run_steps(3);
    harness.key_press(egui::Key::ArrowRight);
    harness.run_steps(3);
    assert_eq!(*harness.state(), (125.0, 100.0));
}

// RC-IMAGE-HOTSPOTS-1.1: a height that is no length, as the rest of a page that scrolls is, keeps
// the viewport at its own height.
#[test]
fn a_viewport_without_a_usable_height_keeps_its_own() {
    for height in [f32::INFINITY, f32::NAN, -5.0] {
        let mut harness = Harness::builder()
            .with_size(vec2(600.0, 900.0))
            .build_ui(move |ui| {
                ui.ctx().add_image_loader(Arc::new(TestImages));
                let hotspots = sample();
                ImageHotspots::new("test://image", "A test card", vec2(400.0, 200.0), &hotspots)
                    .label("Card")
                    .height(height)
                    .show(ui);
            });
        harness.run_steps(3);
        let viewport = harness.get_by_role_and_label(Role::Group, "Card").rect();
        assert!(
            (viewport.height() - 320.0).abs() < 1.0,
            "{height}: {viewport:?}"
        );
    }
}

/// The zoom after `events` over the image, from 100%, with the wheel zooming.
fn zoom_after(events: Vec<egui::Event>) -> f64 {
    let mut harness = harness("test://ok", sample());
    harness.state_mut().wheel = true;
    harness.run();
    let at = harness
        .get_by_role_and_label(Role::Image, "A test card")
        .rect()
        .center();
    harness.hover_at(at);
    harness.run();
    for event in events {
        harness.event(event);
        harness.run();
    }
    harness.state().zoom
}

fn wheel(points: f32, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, points),
        source: egui::MouseWheelSource::Wheel,
        phase: egui::TouchPhase::Move,
        modifiers,
    }
}

// RC-IMAGE-HOTSPOTS-1.2, RC-MEDIA-VIEWER-2.5: a pinch and the wheel with Ctrl step the zoom as the
// plain wheel does; 50 points are a notch, and a change of direction starts afresh.
#[test]
fn a_pinch_and_small_wheel_deltas_step_the_zoom() {
    use egui::{Event, Modifiers};
    let plain = |points| wheel(points, Modifiers::NONE);
    assert!((zoom_after(vec![Event::Zoom(1.5)]) - 125.0).abs() < 0.01);
    assert!((zoom_after(vec![Event::Zoom(1.1); 3]) - 125.0).abs() < 0.01);
    assert!((zoom_after(vec![Event::Zoom(0.7)]) - 75.0).abs() < 0.01);
    assert!((zoom_after(vec![wheel(60.0, Modifiers::COMMAND)]) - 125.0).abs() < 0.01);
    assert!((zoom_after(vec![plain(83.0)]) - 125.0).abs() < 0.01);
    assert!((zoom_after(vec![plain(34.0)]) - 100.0).abs() < 0.01);
    assert!((zoom_after(vec![plain(34.0), plain(-30.0), plain(-30.0)]) - 75.0).abs() < 0.01);
}

fn far_hotspots() -> Vec<Hotspot> {
    vec![
        Hotspot::new("first", "First", [0.0, 0.0, 10.0, 10.0]),
        Hotspot::new("wide", "Wide", [5.0, 40.0, 90.0, 10.0]),
        Hotspot::new("last", "Last", [90.0, 90.0, 10.0, 10.0]),
    ]
}

// RC-IMAGE-HOTSPOTS-1.2: the view follows the keyboard focus to a hotspot, and stays where a
// hotspot larger than it already fills it.
#[test]
fn a_focused_hotspot_is_brought_into_view() {
    let mut harness = harness("test://ok", far_hotspots());
    harness.state_mut().zoom = 400.0;
    harness.run();
    let view = harness.get_by_role_and_label(Role::Group, "Card").rect();
    let rect = |harness: &Harness<'_, Host>, label: &str| {
        harness.get_by_role_and_label(Role::Button, label).rect()
    };
    harness.get_by_role_and_label(Role::Group, "Card").focus();
    harness.run();
    for label in ["First", "Wide", "Last"] {
        harness.key_press(Key::Tab);
        harness.run();
        assert!(
            harness
                .get_by_role_and_label(Role::Button, label)
                .is_focused()
        );
        let at = rect(&harness, label);
        assert!(view.y_range().contains(at.center().y), "{label} at {at:?}");
        if label == "Wide" {
            assert!(at.width() > view.width() && at.intersects(view));
        } else {
            assert!(view.expand(0.5).contains_rect(at), "{label} at {at:?}");
        }
    }
    harness.key_press_modifiers(egui::Modifiers::SHIFT, Key::Tab);
    harness.run();
    let wide = rect(&harness, "Wide");
    assert!(view.y_range().contains(wide.center().y));
}

// RC-IMAGE-HOTSPOTS-1.2: the zoom keys work from a focused hotspot too.
#[test]
fn zoom_keys_work_on_a_focused_hotspot() {
    let mut harness = harness("test://ok", far_hotspots());
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Last").focus();
    harness.run();
    harness.key_press(Key::Equals);
    harness.run();
    assert!(harness.state().zoom > 100.0);
    harness.key_press(Key::Minus);
    harness.run();
    assert!((harness.state().zoom - 100.0).abs() < f64::EPSILON);
    assert!(
        harness
            .get_by_role_and_label(Role::Button, "Last")
            .is_focused()
    );
}

// RC-IMAGE-HOTSPOTS-1.2: the wheel scrolls the zoomed image to its edge, then the page around it.
#[test]
fn the_wheel_goes_on_to_the_page_at_the_edge_of_the_image() {
    let mut harness = Harness::builder()
        .with_size(vec2(600.0, 420.0))
        .build_ui_state(
            |ui, scrolled: &mut egui::Vec2| {
                ui.ctx().add_image_loader(Arc::new(TestImages));
                let mut zoom = 300.0;
                let page = egui::ScrollArea::both().show(ui, |ui| {
                    ui.set_width(1200.0);
                    ImageHotspots::new("test://ok", "A test card", vec2(400.0, 200.0), &[])
                        .label("Card")
                        .zoom(&mut zoom)
                        .show(ui);
                    ui.allocate_space(vec2(1200.0, 2000.0));
                });
                *scrolled = page.state.clamped_offset();
            },
            egui::Vec2::ZERO,
        );
    harness.run();
    let image = |harness: &Harness<'_, egui::Vec2>| {
        let image = harness.get_by_role_and_label(Role::Image, "A test card");
        image.rect().top() + harness.state().y
    };
    let start = image(&harness);
    harness.event(egui::Event::PointerMoved(egui::pos2(300.0, 200.0)));
    let mut wheel = |delta: egui::Vec2| {
        harness.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta,
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run();
        (image(&harness), *harness.state())
    };
    // 300% of 200 is 600 in a stage of 318: there is room for 282.
    let (inner, page) = wheel(vec2(0.0, -200.0));
    assert!((start - inner - 200.0).abs() < 1.0, "the image moved first");
    assert!(page.length() < 0.5, "the page stayed: {page}");
    let (inner, page) = wheel(vec2(0.0, -200.0));
    assert!((start - inner - 282.0).abs() < 1.0, "to its edge: {inner}");
    assert!((page.y - 118.0).abs() < 1.0, "the rest: {page}");
    let (_, page) = wheel(vec2(0.0, -50.0));
    assert!((page.y - 168.0).abs() < 1.0, "then the page: {page}");
}

// RC-FOCUS-3.1: the zoomed image pans with the primary button alone.
#[test]
fn only_the_primary_button_pans_the_zoomed_image() {
    super::drags::assert_only_the_primary_button_drags(
        "zoomed image",
        || {
            let spot = Hotspot::new("a", "Pump", [40.0, 40.0, 20.0, 20.0]);
            let mut harness = harness("test://ok", vec![spot]);
            harness.state_mut().zoom = 400.0;
            harness.run_steps(4);
            harness
        },
        |harness| {
            let card = harness.get_by_role_and_label(Role::Group, "Card").rect();
            let from = card.center() + vec2(0.0, 60.0);
            (from, from + vec2(50.0, 20.0))
        },
        |harness| {
            let spot = harness.get_by_role_and_label(Role::Button, "Pump").rect();
            format!("{:.0?}", spot.center())
        },
    );
}
