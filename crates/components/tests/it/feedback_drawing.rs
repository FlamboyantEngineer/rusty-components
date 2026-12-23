//! What the feedback widgets (inline errors, banners, empty states) draw: their tone glyphs,
//! chrome, line heights and spacing, read from the shapes egui paints.

use crate::drawing::{assert_draws_glyph, outline, painted_text};
use egui::{Color32, Pos2, Rect, Shape, epaint::ClippedShape};
use egui_kittest::{Harness, kittest::Queryable as _};
use rusty_components::{Banner, Button, EmptyState, Glyph, InlineError, Size, Tone};
use rusty_theme::Theme;

/// The rectangles painted with `fill`, and their stroke colors.
fn filled_frames(shapes: &[ClippedShape], fill: Color32) -> Vec<Color32> {
    shapes
        .iter()
        .filter_map(|clipped| {
            if let Shape::Rect(rect) = &clipped.shape
                && rect.fill == fill
            {
                Some(rect.stroke.color)
            } else {
                None
            }
        })
        .collect()
}

const TONE_GLYPHS: [(Tone, Glyph); 4] = [
    (Tone::Info, Glyph::InformationCircle),
    (Tone::Success, Glyph::CheckCircle),
    (Tone::Warning, Glyph::WarningTriangle),
    (Tone::Danger, Glyph::ExclamationCircle),
];

// RC-INLINE-ERROR-1.2: the glyph is the tone's, drawn in the tone color, and adds no node.
#[test]
fn inline_error_draws_its_tone_glyph() {
    for (tone, glyph) in TONE_GLYPHS.into_iter().skip(1) {
        let mut harness = Harness::new_ui(move |ui| {
            let _shown = InlineError::new("Could not save").tone(tone).show(ui);
        });
        harness.run();
        let theme = Theme::of_ctx(&harness.ctx);
        let color = tone.color(&theme);
        let drawn = outline(&harness.output().shapes, color);
        assert_draws_glyph(&drawn, glyph, theme.tokens.icon_size_lg, color, "message");
        assert_eq!(
            harness.query_all_by_role(egui::Role::Image).count(),
            0,
            "the glyph is decorative"
        );
    }
}

// RC-INLINE-ERROR-1.7: each line of the message is 1.5 times the body size tall.
#[test]
fn inline_error_lines_take_the_body_line_height() {
    let long = "The file could not be saved because the folder is read only right now";
    let mut harness = Harness::new_ui(move |ui| {
        let _short = InlineError::new("Could not save").show(ui);
        ui.set_max_width(160.0);
        let _long = InlineError::new(long).show(ui);
    });
    harness.run();
    let tokens = Theme::of_ctx(&harness.ctx).tokens;
    let line = (tokens.font_size * 1.5).round();
    let short = painted_text(&harness, "Could not save").rect;
    assert!((short.height() - line).abs() < 0.01, "{short:?} vs {line}");
    let wrapped = painted_text(&harness, long).rect;
    let lines = (wrapped.height() / line).round();
    assert!(lines >= 2.0, "the long message wraps: {wrapped:?}");
    assert!(
        (wrapped.height() - lines * line).abs() < 0.01,
        "{wrapped:?} is {lines} lines of {line}"
    );
}

// RC-BANNER-1.2: a tone washes the fill and border with its color and draws its glyph in the tone
// color; neutral draws none; `glyph` replaces it and `without_glyph` draws none.
#[test]
fn banner_tones_wash_the_chrome_and_draw_their_glyph() {
    type Change = fn(Banner) -> Banner;
    let draw = |tone: Tone, change: Change| {
        let mut harness = Harness::new_ui(move |ui| {
            let banner = Banner::new("note").tone(tone).title("Heads up");
            let _shown = change(banner).show(ui);
        });
        harness.run();
        harness
    };
    let keep: Change = |banner| banner;
    for (tone, glyph) in TONE_GLYPHS {
        let harness = draw(tone, keep);
        let theme = Theme::of_ctx(&harness.ctx);
        let tokens = theme.tokens;
        let shapes = &harness.output().shapes;
        let fill = Theme::mix(theme.canvas(), tone.fill(&theme), tokens.tint_subtle);
        let border = Theme::mix(theme.canvas(), tone.fill(&theme), tokens.tint_border);
        assert_eq!(filled_frames(shapes, fill), [border], "{tone:?} chrome");
        let color = tone.color(&theme);
        let what = format!("{tone:?} banner");
        assert_draws_glyph(
            &outline(shapes, color),
            glyph,
            tokens.icon_size_md,
            color,
            &what,
        );
    }
    let info = draw(Tone::Info, |banner| banner.glyph(Glyph::Plus));
    let theme = Theme::of_ctx(&info.ctx);
    let color = Tone::Info.color(&theme);
    assert_draws_glyph(
        &outline(&info.output().shapes, color),
        Glyph::Plus,
        theme.tokens.icon_size_md,
        color,
        "a given glyph",
    );
    let bare = draw(Tone::Info, Banner::without_glyph);
    assert_eq!(outline(&bare.output().shapes, color), Vec::<Pos2>::new());
    let neutral = draw(Tone::Neutral, keep);
    let neutral_color = Tone::Neutral.color(&theme);
    assert_eq!(
        outline(&neutral.output().shapes, neutral_color),
        Vec::<Pos2>::new(),
        "neutral draws no glyph"
    );
    assert_eq!(
        filled_frames(&neutral.output().shapes, theme.surface()),
        [theme.border()],
        "neutral keeps the surface chrome"
    );
}

const TITLE: &str = "Offline";
const DESCRIPTION: &str = "Changes are kept until you reconnect.";

fn banner_harness(inline: bool) -> Harness<'static, Rect> {
    let mut harness = Harness::new_ui_state(
        move |ui, at: &mut Rect| {
            *at = ui.available_rect_before_wrap();
            let _shown = Banner::new("offline")
                .tone(Tone::Warning)
                .title(TITLE)
                .description(DESCRIPTION)
                .inline(inline)
                .show(ui);
        },
        Rect::NOTHING,
    );
    harness.run();
    harness
}

// RC-BANNER-1.4: an inline banner drops the chrome; glyph, title and description run as one line,
// 4 px apart.
#[test]
fn inline_banner_runs_as_one_line() {
    let harness = banner_harness(true);
    let theme = Theme::of_ctx(&harness.ctx);
    let tokens = theme.tokens;
    let wash = Theme::mix(
        theme.canvas(),
        Tone::Warning.fill(&theme),
        tokens.tint_subtle,
    );
    assert_eq!(filled_frames(&harness.output().shapes, wash), Vec::new());
    let text = format!("{TITLE}{DESCRIPTION}");
    let rect = painted_text(&harness, &text).rect;
    let job = harness.output().shapes.iter().find_map(|clipped| {
        if let Shape::Text(shape) = &clipped.shape
            && shape.galley.text() == text
        {
            Some(shape.galley.job.clone())
        } else {
            None
        }
    });
    let gaps: Vec<f32> = job
        .iter()
        .flat_map(|job| job.sections.iter().map(|section| section.leading_space))
        .collect();
    assert_eq!(
        gaps,
        [0.0, 4.0],
        "the description follows the title 4 px on"
    );
    let at = *harness.state();
    let start = rect.left() - at.left();
    assert!(
        (start - (tokens.icon_size_md + 4.0)).abs() < 0.5,
        "the text starts 4 px after the glyph: {start}"
    );
}

// RC-BANNER-1.6: a banner's title and description lines are 1.4 of the md size; an inline
// banner's are the document's 1.5. egui snaps a line to whole pixels, so a line within half a pixel
// is that height.
#[test]
fn banner_lines_take_their_line_height() {
    let harness = banner_harness(false);
    let size = Theme::of_ctx(&harness.ctx).tokens.font_size_md;
    for text in [TITLE, DESCRIPTION] {
        let rect = painted_text(&harness, text).rect;
        assert!(
            (rect.height() - size * 1.4).abs() <= 0.5,
            "{text}: {rect:?} vs {}",
            size * 1.4
        );
    }
    let inline = banner_harness(true);
    let rect = painted_text(&inline, &format!("{TITLE}{DESCRIPTION}")).rect;
    assert!(
        (rect.height() - size * 1.5).abs() <= 0.5,
        "inline: {rect:?} vs {}",
        size * 1.5
    );
}

const EMPTY_TITLE: &str = "No files yet";
const EMPTY_DESCRIPTION: &str = "Upload a file to start.";

fn empty_harness(size: Size, glyph: bool) -> Harness<'static, Rect> {
    let mut harness = Harness::new_ui_state(
        move |ui, at: &mut Rect| {
            *at = ui.available_rect_before_wrap();
            let mut state = EmptyState::new(EMPTY_TITLE)
                .description(EMPTY_DESCRIPTION)
                .size(size);
            if glyph {
                state = state.glyph(Glyph::Folder);
            }
            state.show(ui, |ui| {
                let _upload = ui.add(Button::new("Upload"));
                let _browse = ui.add(Button::new("Browse"));
            });
        },
        Rect::NOTHING,
    );
    harness.run();
    harness
}

fn title_rect<S>(harness: &Harness<'_, S>) -> Rect {
    harness
        .get_by_role_and_label(egui::Role::Heading, EMPTY_TITLE)
        .rect()
}

// RC-EMPTY-STATE-1.3: `Md` is centred with 24 px of padding over a 32 px illustration; `Sm` starts
// at the left with 4 px over a 20 px one.
#[test]
fn empty_state_sizes_place_and_scale_it() {
    let md = empty_harness(Size::Md, false);
    let at = *md.state();
    let title = title_rect(&md);
    assert!((title.top() - (at.top() + 24.0)).abs() < 0.5, "{title:?}");
    assert!(
        (title.center().x - at.center().x).abs() < 0.5,
        "centred: {title:?} in {at:?}"
    );
    let sm = empty_harness(Size::Sm, false);
    let at = *sm.state();
    let title = title_rect(&sm);
    assert!((title.top() - (at.top() + 4.0)).abs() < 0.5, "{title:?}");
    assert!((title.left() - at.left()).abs() < 0.5, "at the start");
    for (size, icon) in [(Size::Md, 32.0), (Size::Sm, 20.0)] {
        let harness = empty_harness(size, true);
        let muted = Theme::of_ctx(&harness.ctx).muted();
        let what = format!("{size:?} illustration");
        assert_draws_glyph(
            &outline(&harness.output().shapes, muted),
            Glyph::Folder,
            icon,
            muted,
            &what,
        );
    }
}

// RC-EMPTY-STATE-2.1: the illustration is muted and decorative, 4 px over the title (and the
// 4 px gap); the title is italic like the description.
#[test]
fn empty_state_illustration_sits_over_an_italic_title() {
    let harness = empty_harness(Size::Md, true);
    let at = *harness.state();
    let title = title_rect(&harness);
    let expected = at.top() + 24.0 + 32.0 + 4.0 + 4.0;
    assert!(
        (title.top() - expected).abs() < 0.5,
        "{title:?} vs {expected}"
    );
    assert_eq!(harness.query_all_by_role(egui::Role::Image).count(), 0);
    let title_format = painted_text(&harness, EMPTY_TITLE).format;
    let description_format = painted_text(&harness, EMPTY_DESCRIPTION).format;
    assert!(title_format.italics, "the title is italic");
    assert!(description_format.italics, "the description is italic");
}

// RC-EMPTY-STATE-2.2: the actions follow the description, 8 px apart, centred in `Md` and at the
// start in `Sm`.
#[test]
fn empty_state_actions_follow_the_description() {
    for (size, below) in [(Size::Md, 8.0), (Size::Sm, 4.0)] {
        let harness = empty_harness(size, false);
        let at = *harness.state();
        let description = painted_text(&harness, EMPTY_DESCRIPTION).rect;
        let upload = harness
            .get_by_role_and_label(egui::Role::Button, "Upload")
            .rect();
        let browse = harness
            .get_by_role_and_label(egui::Role::Button, "Browse")
            .rect();
        assert!(
            (upload.top() - (description.bottom() + below)).abs() < 0.5,
            "{size:?}: {upload:?} under {description:?}"
        );
        assert!(
            (browse.left() - upload.right() - 8.0).abs() < 0.5,
            "{size:?}: 8 px apart"
        );
        let row = upload.union(browse);
        if size == Size::Md {
            assert!(
                (row.center().x - at.center().x).abs() < 0.5,
                "centred: {row:?} in {at:?}"
            );
        } else {
            assert!((row.left() - at.left()).abs() < 0.5, "at the start");
        }
    }
}
