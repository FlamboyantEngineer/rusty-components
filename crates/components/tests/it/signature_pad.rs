//! Behaviour of the signature pad, driven through its accessibility tree by role and label, with
//! pointer strokes, keys and clicks as a user would. The harness stands in for the owner that
//! reads image files and the clipboard.

use egui::{Event, Key, Modifiers, PointerButton, Pos2, Role, pos2, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    DrawnSignature, SIGNATURE_SPACE, SignatureMode, SignaturePad, SignatureValue,
    format_signature_svg, without_last_stroke,
};

#[derive(Default)]
struct PadState {
    value: Option<SignatureValue>,
    committed: Option<SignatureValue>,
    modes: Option<Vec<SignatureMode>>,
    offer: Option<(Vec<u8>, String)>,
    no_paste: bool,
    commits: usize,
    uploads: usize,
    pastes: usize,
    read_only: bool,
}

fn pad(state: PadState) -> Harness<'static, PadState> {
    Harness::new_ui_state(
        |ui, state: &mut PadState| {
            let mut pad = SignaturePad::new("Signature", &mut state.value)
                .committed(state.committed.clone())
                .max_image_size(400)
                .read_only(state.read_only)
                .show_restore_button(true);
            if let Some(modes) = &state.modes {
                pad = pad.modes(modes);
            }
            if let Some((bytes, mime)) = state.offer.take() {
                pad = pad.offer_image(bytes, mime);
            }
            if std::mem::take(&mut state.no_paste) {
                pad = pad.no_image_pasted();
            }
            let response = pad.show(ui);
            if response.committed {
                state.commits += 1;
            }
            state.uploads += usize::from(response.upload_requested);
            state.pastes += usize::from(response.paste_requested);
        },
        state,
    )
}

fn press(harness: &Harness<'_, PadState>, at: Pos2, pressed: bool) {
    harness.event(Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    });
}

/// Draws a stroke across the drawing area through `points`, given as fractions of its size.
fn stroke(harness: &mut Harness<'_, PadState>, points: &[(f32, f32)]) {
    let rect = harness
        .get_by_role_and_label(Role::Image, "Signature")
        .rect();
    let at = |(x, y): (f32, f32)| {
        pos2(
            rect.min.x + rect.width() * x,
            rect.min.y + rect.height() * y,
        )
    };
    harness.event(Event::PointerMoved(at(points[0])));
    harness.run();
    press(harness, at(points[0]), true);
    harness.run();
    for point in &points[1..] {
        harness.event(Event::PointerMoved(at(*point)));
        harness.run();
    }
    press(harness, at(points[points.len() - 1]), false);
    harness.run();
}

fn drawing(harness: &Harness<'_, PadState>) -> DrawnSignature {
    match &harness.state().value {
        Some(SignatureValue::Drawn(drawing)) => drawing.clone(),
        other => panic!("expected a drawing, got {other:?}"),
    }
}

/// A one-pixel PNG header claiming 40 by 20 pixels: enough for the pad to read its size.
fn png(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13];
    bytes.extend_from_slice(b"IHDR");
    bytes.extend_from_slice(&width.to_be_bytes());
    bytes.extend_from_slice(&height.to_be_bytes());
    bytes.extend_from_slice(&[8, 6, 0, 0, 0]);
    bytes
}

#[test]
fn a_pointer_stroke_becomes_one_smoothed_path_in_the_signature_space() {
    // RC-SIGNATURE-PAD-1.1, 1.2, 1.3
    let mut harness = pad(PadState::default());
    harness.run();
    stroke(
        &mut harness,
        &[(0.1, 0.5), (0.3, 0.4), (0.5, 0.6), (0.8, 0.5)],
    );
    let first = drawing(&harness);
    assert_eq!((first.width, first.height), SIGNATURE_SPACE);
    assert_eq!(first.paths.len(), 1);
    assert!(first.paths[0].starts_with("M60 100"), "{}", first.paths[0]);
    assert!(first.paths[0].contains('Q'), "{}", first.paths[0]);
    assert_eq!(harness.state().commits, 1);
    let area = harness.get_by_role_and_label(Role::Image, "Signature");
    assert_eq!(area.value().as_deref(), Some("Drawing area, 1 stroke"));

    stroke(&mut harness, &[(0.2, 0.8), (0.7, 0.8)]);
    assert_eq!(drawing(&harness).paths.len(), 2);
    let area = harness.get_by_role_and_label(Role::Image, "Signature");
    assert_eq!(area.value().as_deref(), Some("Drawing area, 2 strokes"));
}

#[test]
fn a_press_without_movement_draws_a_dot() {
    // RC-SIGNATURE-PAD-1.2
    let mut harness = pad(PadState::default());
    harness.run();
    stroke(&mut harness, &[(0.5, 0.5)]);
    assert_eq!(
        drawing(&harness).paths,
        vec!["M300 100 L300 100".to_owned()]
    );
}

#[test]
fn undo_stroke_drops_the_last_stroke_and_clear_empties_the_pad() {
    // RC-SIGNATURE-PAD-2.1, 2.2, 2.3
    let mut harness = pad(PadState::default());
    harness.run();
    let undo = harness.get_by_role_and_label(Role::Button, "Undo stroke");
    assert!(undo.accesskit_node().is_disabled());
    stroke(&mut harness, &[(0.1, 0.5), (0.4, 0.5)]);
    stroke(&mut harness, &[(0.5, 0.5), (0.9, 0.5)]);
    let first = drawing(&harness).paths[0].clone();

    harness
        .get_by_role_and_label(Role::Button, "Undo stroke")
        .click();
    harness.run();
    assert_eq!(drawing(&harness).paths, vec![first]);

    harness
        .get_by_role_and_label(Role::Button, "Undo stroke")
        .click();
    harness.run();
    assert_eq!(harness.state().value, None);

    stroke(&mut harness, &[(0.1, 0.5), (0.4, 0.5)]);
    harness.get_by_role_and_label(Role::Button, "Clear").click();
    harness.run();
    assert_eq!(harness.state().value, None);
    assert!(
        harness
            .get_by_role_and_label(Role::Button, "Clear")
            .accesskit_node()
            .is_disabled()
    );
}

#[test]
fn a_read_only_pad_ignores_strokes() {
    // RC-SIGNATURE-PAD-1.4
    let mut harness = pad(PadState {
        read_only: true,
        ..PadState::default()
    });
    harness.run();
    stroke(&mut harness, &[(0.1, 0.5), (0.6, 0.5)]);
    assert_eq!(harness.state().value, None);
}

#[test]
fn the_method_choice_switches_modes_and_drops_the_other_modes_value() {
    // RC-SIGNATURE-PAD-3.1
    let mut harness = pad(PadState::default());
    harness.run();
    let draw = harness.get_by_role_and_label(Role::RadioButton, "Draw");
    assert_eq!(
        draw.accesskit_node().toggled(),
        Some(egui::accesskit::Toggled::True)
    );
    stroke(&mut harness, &[(0.1, 0.5), (0.6, 0.5)]);
    assert!(harness.state().value.is_some());

    harness
        .get_by_role_and_label(Role::RadioButton, "Type")
        .click();
    harness.run();
    assert_eq!(harness.state().value, None);
    harness
        .get_by_role_and_label(Role::TextInput, "Signature")
        .focus();
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Undo stroke")
            .is_none()
    );
}

#[test]
fn a_typed_name_commits_on_enter() {
    // RC-SIGNATURE-PAD-3.2
    let mut harness = pad(PadState {
        modes: Some(vec![SignatureMode::Type]),
        ..PadState::default()
    });
    harness.run();
    assert!(harness.query_by_label("Signature method").is_none());
    harness
        .get_by_role_and_label(Role::TextInput, "Signature")
        .focus();
    harness.run();
    harness
        .get_by_role_and_label(Role::TextInput, "Signature")
        .type_text("Ada Lane");
    harness.run();
    assert_eq!(
        harness.state().value,
        Some(SignatureValue::Typed("Ada Lane".to_owned()))
    );
    assert_eq!(harness.state().commits, 0);
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().commits, 1);
}

#[test]
fn an_offered_image_is_checked_and_refusals_are_announced() {
    // RC-SIGNATURE-PAD-4.1, 4.2, 4.3
    let mut harness = pad(PadState {
        modes: Some(vec![SignatureMode::Image, SignatureMode::Draw]),
        ..PadState::default()
    });
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Upload image")
        .click();
    harness.run();
    assert_eq!(harness.state().uploads, 1);

    harness.state_mut().offer = Some((b"plain text".to_vec(), "text/plain".to_owned()));
    harness.run();
    assert_eq!(harness.state().value, None);
    harness.get_by_role_and_label(Role::Status, "Choose a PNG, JPEG, WebP or GIF image.");

    harness.state_mut().offer = Some((vec![0; 500], "image/png".to_owned()));
    harness.run();
    assert!(
        harness
            .get_by_role(Role::Status)
            .accesskit_node()
            .label()
            .is_some_and(|label| label.contains("or less")),
    );

    harness.state_mut().offer = Some((png(40, 20), "image/png".to_owned()));
    harness.run();
    let Some(SignatureValue::Image(image)) = &harness.state().value else {
        panic!("expected an image");
    };
    assert_eq!((image.width, image.height), (40, 20));
    assert!(image.src.starts_with("data:image/png;base64,"));
    assert!(harness.query_by_role(Role::Status).is_none());
    let area = harness.get_by_role_and_label(Role::Image, "Signature");
    assert_eq!(area.value().as_deref(), Some("40 × 20"));

    harness
        .get_by_role_and_label(Role::Button, "Paste image")
        .click();
    harness.run();
    assert_eq!(harness.state().pastes, 1);
    harness.state_mut().no_paste = true;
    harness.run();
    harness.get_by_role_and_label(Role::Status, "The clipboard holds no image.");
}

#[test]
fn restoring_brings_back_the_committed_signature() {
    // RC-SIGNATURE-PAD-5.1
    let saved = SignatureValue::Typed("Ada Lane".to_owned());
    let mut harness = pad(PadState {
        value: Some(SignatureValue::Typed("Someone".to_owned())),
        committed: Some(saved.clone()),
        ..PadState::default()
    });
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Restore Signature")
        .click();
    harness.run();
    assert_eq!(harness.state().value, Some(saved));
}

#[test]
fn signatures_export_as_svg_and_undo_by_value() {
    // RC-SIGNATURE-PAD-1.3, 2.1
    let drawing = DrawnSignature {
        width: 600.0,
        height: 200.0,
        paths: vec!["M1 1 L2 2".to_owned(), "M3 3 L4 4".to_owned()],
    };
    let svg = format_signature_svg(&drawing);
    assert!(svg.contains("viewBox=\"0 0 600 200\""), "{svg}");
    assert!(svg.contains("d=\"M3 3 L4 4\""), "{svg}");
    let fewer = without_last_stroke(&drawing).expect("one stroke stays");
    assert_eq!(fewer.paths, vec!["M1 1 L2 2".to_owned()]);
}

#[test]
fn a_held_image_stays_shown_across_frames_and_follows_a_new_one() {
    // RC-SIGNATURE-PAD-4.1, 4.2
    let mut harness = pad(PadState {
        modes: Some(vec![SignatureMode::Image]),
        ..PadState::default()
    });
    harness.run();
    harness.state_mut().offer = Some((png(40, 20), "image/png".to_owned()));
    harness.run();
    for _ in 0..4 {
        harness.step();
        let area = harness.get_by_role_and_label(Role::Image, "Signature");
        assert_eq!(area.value().as_deref(), Some("40 × 20"));
    }
    harness.state_mut().offer = Some((png(90, 30), "image/png".to_owned()));
    harness.run();
    let area = harness.get_by_role_and_label(Role::Image, "Signature");
    assert_eq!(area.value().as_deref(), Some("90 × 30"));
    let Some(SignatureValue::Image(image)) = &harness.state().value else {
        panic!("expected an image");
    };
    assert_eq!((image.width, image.height), (90, 30));

    harness.get_by_role_and_label(Role::Button, "Clear").click();
    harness.run();
    assert_eq!(harness.state().value, None);
    let area = harness.get_by_role_and_label(Role::Image, "Signature");
    assert_eq!(
        area.value().as_deref(),
        Some("No image yet. Upload or paste one.")
    );
}

fn drawn(width: f32, height: f32, paths: &[&str]) -> SignatureValue {
    SignatureValue::Drawn(DrawnSignature {
        width,
        height,
        paths: paths.iter().map(|path| (*path).to_owned()).collect(),
    })
}

/// A point of the drawing area, in pixels from its top left corner.
fn in_area(harness: &Harness<'_, PadState>, x: f32, y: f32) -> Pos2 {
    let area = harness.get_by_role_and_label(Role::Image, "Signature");
    area.rect().min + vec2(x, y)
}

/// The points of the last signature stroke painted, in pixels from the area's top left corner.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "an egui enum: only the named variants act here, and egui adds more"
)]
fn painted_stroke(harness: &Harness<'_, PadState>) -> Vec<Pos2> {
    let origin = in_area(harness, 0.0, 0.0);
    harness
        .output()
        .shapes
        .iter()
        .rev()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Path(path) if (path.stroke.width - 2.5).abs() < f32::EPSILON => Some(
                path.points
                    .iter()
                    .map(|at| (*at - origin).to_pos2())
                    .collect(),
            ),
            _ => None,
        })
        .expect("a painted stroke")
}

#[test]
fn a_stored_drawing_without_a_usable_space_takes_strokes_in_the_default_one() {
    // RC-SIGNATURE-PAD-1.3
    for (width, height) in [
        (-5.0, 200.0),
        (600.0, -5.0),
        (f32::NAN, 200.0),
        (600.0, f32::NEG_INFINITY),
        (f32::INFINITY, 200.0),
        (0.0, 0.0),
    ] {
        let mut harness = pad(PadState {
            value: Some(drawn(width, height, &["M1 1 L20 20"])),
            ..PadState::default()
        });
        harness.run();
        stroke(&mut harness, &[(0.5, 0.5)]);
        assert_eq!(
            harness.state().value,
            Some(drawn(600.0, 200.0, &["M1 1 L20 20", "M300 100 L300 100"])),
            "{width} by {height}"
        );
    }
}

#[test]
fn a_drawing_of_another_shape_is_stretched_over_the_area_and_strokes_follow_the_pen() {
    // RC-SIGNATURE-PAD-1.3
    for (width, height) in [(400.0, 200.0), (200.0, 200.0), (600.0, 100.0)] {
        let corner = format!("M0 0 L{width} {height}");
        let mut harness = pad(PadState {
            value: Some(drawn(width, height, &[&corner])),
            ..PadState::default()
        });
        harness.run();
        let area = harness
            .get_by_role_and_label(Role::Image, "Signature")
            .rect();
        let stored = painted_stroke(&harness);
        let end = stored[stored.len() - 1];
        assert!(end.distance(area.size().to_pos2()) < 0.1, "ends at {end}");

        stroke(&mut harness, &[(0.3, 0.5), (0.7, 0.9)]);
        let new = painted_stroke(&harness);
        let (from, to) = (new[0], new[new.len() - 1]);
        let pen = |x: f32, y: f32| pos2(area.width() * x, area.height() * y);
        assert!(from.distance(pen(0.3, 0.5)) < 0.1, "starts at {from}");
        assert!(to.distance(pen(0.7, 0.9)) < 0.1, "ends at {to}");
    }
}

/// Runs one frame that receives all of `events`, as a slow frame does (`Harness::event` gives
/// each event a frame of its own).
fn one_frame(harness: &mut Harness<'_, PadState>, events: Vec<Event>) {
    harness.input_mut().events.extend(events);
    harness.step();
}

fn button(at: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

#[test]
fn every_position_between_two_frames_joins_the_stroke() {
    // RC-SIGNATURE-PAD-1.2
    let mut harness = pad(PadState::default());
    harness.run();
    let at = [
        (20.0, 20.0),
        (60.0, 20.0),
        (100.0, 90.0),
        (150.0, 20.0),
        (200.0, 90.0),
    ]
    .map(|(x, y)| in_area(&harness, x, y));
    let whole = "M40 40 Q120 40 160 110 Q200 180 250 110 Q300 40 350 110 L400 180".to_owned();
    let moved = |index: usize| Event::PointerMoved(at[index]);

    // The press and two moves arrive in one frame, two more moves and the release in the next.
    one_frame(&mut harness, vec![moved(0)]);
    one_frame(&mut harness, vec![button(at[0], true), moved(1), moved(2)]);
    one_frame(&mut harness, vec![moved(3), moved(4), button(at[4], false)]);
    harness.run();
    assert_eq!(drawing(&harness).paths, vec![whole.clone()]);

    // The whole stroke arrives in one frame.
    one_frame(
        &mut harness,
        vec![
            moved(0),
            button(at[0], true),
            moved(1),
            moved(2),
            moved(3),
            moved(4),
            button(at[4], false),
        ],
    );
    harness.run();
    assert_eq!(drawing(&harness).paths, vec![whole.clone(), whole]);
    assert_eq!(harness.state().commits, 2);
}

#[test]
fn a_press_outside_the_area_that_ends_inside_it_draws_nothing() {
    // RC-SIGNATURE-PAD-1.2
    let mut harness = pad(PadState::default());
    harness.run();
    let outside = in_area(&harness, 20.0, -4.0);
    let inside = in_area(&harness, 60.0, 40.0);
    one_frame(
        &mut harness,
        vec![
            Event::PointerMoved(outside),
            button(outside, true),
            Event::PointerMoved(inside),
        ],
    );
    one_frame(&mut harness, vec![button(inside, false)]);
    harness.run();
    assert_eq!(harness.state().value, None);
}

#[test]
fn a_value_replaced_during_a_stroke_drops_the_stroke() {
    // RC-SIGNATURE-PAD-1.6
    let replacements = [
        Some(drawn(600.0, 200.0, &["M1 1 L2 2"])),
        Some(drawn(300.0, 100.0, &["M9 9 L30 30"])),
        None,
    ];
    for replacement in replacements {
        let mut harness = pad(PadState {
            value: Some(drawn(600.0, 200.0, &["M9 9 L30 30"])),
            ..PadState::default()
        });
        harness.run();
        let (start, middle, end) = (
            in_area(&harness, 20.0, 20.0),
            in_area(&harness, 50.0, 50.0),
            in_area(&harness, 80.0, 50.0),
        );
        harness.event(Event::PointerMoved(start));
        harness.run();
        press(&harness, start, true);
        harness.run();
        harness.event(Event::PointerMoved(middle));
        harness.run();
        harness.state_mut().value.clone_from(&replacement);
        harness.run();
        harness.event(Event::PointerMoved(end));
        harness.run();
        press(&harness, end, false);
        harness.run();
        assert_eq!(harness.state().value, replacement);
        assert_eq!(harness.state().commits, 0);
    }
}

#[test]
fn an_image_is_read_by_its_content_whatever_type_it_is_offered_as() {
    // RC-SIGNATURE-PAD-4.2
    for mime in ["image/jpeg", "image/jpg", "application/octet-stream", ""] {
        let mut harness = pad(PadState {
            modes: Some(vec![SignatureMode::Image]),
            offer: Some((png(40, 20), mime.to_owned())),
            ..PadState::default()
        });
        harness.run();
        let Some(SignatureValue::Image(image)) = &harness.state().value else {
            panic!("{mime:?} was refused");
        };
        assert_eq!(image.mime, "image/png");
        assert!(image.src.starts_with("data:image/png;base64,"));
    }
}

// RC-SIGNATURE-PAD-1.4: a read-only typed name takes focus and refuses typing.
#[test]
fn a_read_only_typed_name_takes_focus() {
    let saved = SignatureValue::Typed("Ada Lane".to_owned());
    let mut harness = pad(PadState {
        value: Some(saved.clone()),
        read_only: true,
        ..PadState::default()
    });
    harness.run();
    let name = harness.get_by_role_and_label(Role::TextInput, "Signature");
    name.focus();
    harness.run();
    let name = harness.get_by_role_and_label(Role::TextInput, "Signature");
    assert!(name.is_focused());
    name.type_text("x");
    harness.run();
    assert_eq!(harness.state().value, Some(saved));
    assert_eq!(harness.state().commits, 0);
}

// RC-SIGNATURE-PAD-4.2: egui's loaders keep a pad's image only while a pad shows it.
#[test]
fn a_pad_that_is_gone_leaves_no_image_behind() {
    let held = |ctx: &egui::Context| -> usize {
        let loaders = ctx.loaders();
        let bytes = loaders.bytes.lock();
        bytes.iter().map(|loader| loader.byte_size()).sum()
    };
    let mut harness = Harness::new_ui_state(
        |ui, (shown, value, offer): &mut (bool, Option<SignatureValue>, Option<Vec<u8>>)| {
            if *shown {
                let mut pad = SignaturePad::new("Signature", value)
                    .max_image_size(4000)
                    .modes(&[SignatureMode::Image]);
                if let Some(bytes) = offer.take() {
                    pad = pad.offer_image(bytes, "image/png");
                }
                let _ = pad.show(ui);
            }
        },
        (false, None, None),
    );
    harness.run();
    let before = held(&harness.ctx);
    let mut image = png(40, 20);
    image.resize(3000, 0);
    *harness.state_mut() = (true, None, Some(image));
    harness.run_steps(70);
    assert_eq!(held(&harness.ctx), before + 3000, "a shown image stays");
    harness.state_mut().0 = false;
    harness.run_steps(70);
    assert_eq!(held(&harness.ctx), before);
    // A pad that comes back shows its image again.
    harness.state_mut().0 = true;
    harness.run_steps(3);
    assert_eq!(held(&harness.ctx), before + 3000);
}

// RC-SIGNATURE-PAD-1.5: the SVG is a standalone document in the signature space, unfilled
// `currentColor` strokes 3 units wide with round caps and joins, one path a stroke; the data URL is
// the same document percent-encoded.
#[test]
fn rc_signature_pad_1_5_the_svg_document() {
    let drawing = DrawnSignature {
        width: 600.0,
        height: 200.0,
        paths: vec!["M1 1 L2 2".to_owned(), "M3 3 L4 4".to_owned()],
    };
    let svg = format_signature_svg(&drawing);
    assert!(svg.starts_with("<svg"), "{svg}");
    assert!(
        svg.contains("xmlns=\"http://www.w3.org/2000/svg\""),
        "{svg}"
    );
    assert!(svg.contains("viewBox=\"0 0 600 200\""), "{svg}");
    assert_eq!(svg.matches("<path").count(), 2, "one path a stroke: {svg}");
    for attribute in [
        "fill=\"none\"",
        "stroke=\"currentColor\"",
        "stroke-width=\"3\"",
        "stroke-linecap=\"round\"",
        "stroke-linejoin=\"round\"",
    ] {
        assert!(svg.contains(attribute), "{attribute} in {svg}");
    }
    let url = rusty_components::format_signature_data_url(&drawing);
    let encoded = url.strip_prefix("data:image/svg+xml,").unwrap_or_default();
    assert!(
        !encoded.contains('<') && !encoded.contains('"'),
        "percent-encoded: {url}"
    );
    let decoded = percent_decoded(encoded);
    assert_eq!(decoded, svg, "the same document");
}

/// Reads `%XX` escapes back into bytes.
fn percent_decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut index = 0;
    while let Some(&byte) = bytes.get(index) {
        let hex = bytes
            .get(index + 1..index + 3)
            .and_then(|pair| std::str::from_utf8(pair).ok())
            .and_then(|pair| u8::from_str_radix(pair, 16).ok());
        if let (b'%', Some(value)) = (byte, hex) {
            out.push(value);
            index += 3;
        } else {
            out.push(byte);
            index += 1;
        }
    }
    String::from_utf8(out).unwrap_or_default()
}
