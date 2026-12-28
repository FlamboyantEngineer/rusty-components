//! What the basic widgets (buttons, badges, links, separators) draw at rest, hovered and pressed,
//! checked against the reference partials' rules.

use crate::drawing::{
    assert_draws_glyph, assert_draws_turned_glyph, circles_in, frame_over, outline, painted_text,
    painted_texts,
};
use egui::{Color32, Rect, Role, Shape};
use egui_kittest::{Harness, kittest::Queryable as _};
use rusty_components::{
    Badge, BadgeVariant, Button, DropdownMenu, Glyph, Link, Separator, Size, Tone, Underline,
    Variant,
};
use rusty_theme::{Flavor, Theme, Weight};

use super::support::Drive as _;

/// A button's frame fill, border and label color.
type Look = (Color32, Color32, Color32);

/// CSS `filter: brightness(1.08)` on an sRGB color.
fn brightened(color: Color32) -> Color32 {
    let [r, g, b, a] = color.to_srgba_unmultiplied();
    let up = |channel: u8| (f32::from(channel) * 1.08).round().min(255.0) as u8;
    Color32::from_rgba_unmultiplied(up(r), up(g), up(b), a)
}

/// The reference partial's look of each variant at rest and hovered (a press is hovered too).
fn reference_looks(theme: &Theme) -> Vec<(Variant, Look, Look)> {
    let tokens = theme.tokens;
    let clear = Color32::TRANSPARENT;
    // `.ui-button[data-hovered]`: a wash of the text over the surface.
    let washed = Theme::mix(theme.surface(), theme.text(), tokens.tint_subtle);
    let plain = (theme.surface(), theme.border(), theme.text());
    let accent = theme.accent();
    let success = tokens.success_fill.color();
    let danger = tokens.danger.color();
    vec![
        (
            Variant::Secondary,
            plain,
            (washed, theme.border(), theme.text()),
        ),
        (
            Variant::Primary,
            (accent, accent, theme.on_fill()),
            (brightened(accent), brightened(accent), theme.on_fill()),
        ),
        (
            Variant::Accent,
            (success, success, theme.on_fill()),
            (brightened(success), brightened(success), theme.on_fill()),
        ),
        (
            Variant::Outline,
            (clear, theme.border(), theme.text()),
            (theme.hover(), theme.border(), theme.text()),
        ),
        (
            Variant::Tertiary,
            (clear, theme.border(), theme.accent_ink()),
            (clear, theme.border(), theme.accent_ink()),
        ),
        (
            Variant::Destructive,
            (theme.surface(), danger, danger),
            (tokens.danger_fill.color(), danger, theme.on_fill()),
        ),
        (
            Variant::Ghost,
            (clear, clear, theme.text()),
            (theme.hover(), clear, theme.text()),
        ),
        (Variant::Chip, plain, (washed, theme.border(), theme.text())),
    ]
}

fn button_harness(variant: Variant) -> Harness<'static> {
    let mut harness = Harness::new_ui(move |ui| {
        let _save = ui.add(Button::new("Save").variant(variant));
    });
    harness.run();
    harness
}

/// The frame fill, border and label color the button "Save" draws.
fn drawn_look(harness: &Harness<'_>) -> Option<Look> {
    let rect = harness.rect_of(Role::Button, "Save");
    let (fill, stroke) = frame_over(&harness.output().shapes, rect)?;
    Some((fill, stroke.color, painted_text(harness, "Save").color))
}

// RC-BUTTON-1.2: every variant draws the reference partial's fill, border and label color at
// rest, hovered and pressed; a link has no frame and accent-ink text.
#[test]
fn variants_draw_their_rest_hover_and_press() {
    let theme = Theme::of_ctx(&button_harness(Variant::Secondary).ctx);
    for (variant, rest, hover) in reference_looks(&theme) {
        let mut harness = button_harness(variant);
        assert_eq!(drawn_look(&harness), Some(rest), "{variant:?} at rest");
        let center = harness.rect_of(Role::Button, "Save").center();
        harness.hover_at(center);
        harness.run();
        assert_eq!(drawn_look(&harness), Some(hover), "{variant:?} hovered");
        harness.drag_at(center);
        harness.run();
        assert_eq!(drawn_look(&harness), Some(hover), "{variant:?} pressed");
    }
    let link = button_harness(Variant::Link);
    let rect = link.rect_of(Role::Button, "Save");
    let frame = frame_over(&link.output().shapes, rect).filter(|(_, stroke)| stroke.width > 0.0);
    assert_eq!(frame, None, "no frame");
    assert_eq!(painted_text(&link, "Save").color, theme.accent_ink());
}

// RC-BUTTON-1.10: the fill eases to its hovered color over the fast duration; the label color
// changes at once.
#[test]
fn hover_eases_the_fill_and_switches_the_label() {
    let mut harness = Harness::builder().with_step_dt(0.02).build_ui(|ui| {
        let _delete = ui.add(Button::new("Save").variant(Variant::Destructive));
    });
    let theme = Theme::of_ctx(&harness.ctx);
    harness
        .ctx
        .all_styles_mut(|style| style.animation_time = theme.tokens.duration_fast);
    harness.run_steps(2);
    let rest = theme.surface();
    let hovered = theme.tokens.danger_fill.color();
    let center = harness.rect_of(Role::Button, "Save").center();
    harness.hover_at(center);
    harness.step();
    assert_eq!(painted_text(&harness, "Save").color, theme.on_fill());
    let steps = (theme.tokens.duration_fast / 0.02).ceil() as usize + 2;
    let fills: Vec<Color32> = (0..steps)
        .map(|_| {
            harness.step();
            drawn_look(&harness).map_or(Color32::TRANSPARENT, |(fill, _, _)| fill)
        })
        .collect();
    assert!(
        fills.iter().any(|fill| *fill != rest && *fill != hovered),
        "the fill passes between: {fills:?}"
    );
    assert_eq!(fills.last(), Some(&hovered), "{fills:?}");
}

// RC-BUTTON-1.11: a dropdown's caret turns half a turn while its menu is open.
#[test]
fn an_open_dropdown_turns_its_caret() {
    let mut harness = Harness::new_ui(|ui| {
        let _menu = DropdownMenu::new("Edit").show(ui, |menu| {
            let _undo = menu.item("Undo");
        });
    });
    harness.run();
    let theme = Theme::of_ctx(&harness.ctx);
    let icon = Size::Md.icon_size(theme.tokens);
    let color = theme.text();
    assert_draws_glyph(
        &outline(&harness.output().shapes, color),
        Glyph::ChevronDown,
        icon,
        color,
        "closed",
    );
    harness.click(Role::Button, "Edit").run();
    assert!(harness.shows_label("Undo"), "the menu opened");
    let trigger = harness.rect_of(Role::Button, "Edit");
    let caret: Vec<egui::Pos2> = {
        let clipped: Vec<egui::epaint::ClippedShape> = harness
            .output()
            .shapes
            .iter()
            .filter(|clipped| trigger.contains_rect(clipped.shape.visual_bounding_rect()))
            .cloned()
            .collect();
        outline(&clipped, color)
    };
    assert_draws_turned_glyph(&caret, (Glyph::ChevronDown, 0.5), icon, color, "open");
}

// RC-BUTTON-1.13: a disclosure's chevron points at the label, turns a quarter down while open, and
// the button says whether it is expanded.
#[test]
fn a_disclosure_turns_its_chevron_down_and_says_it_is_expanded() {
    let mut open = false;
    let mut harness = Harness::new_ui(move |ui| {
        if ui.add(Button::new("Layers").disclosure(open)).clicked() {
            open = !open;
        }
    });
    harness.run();
    let theme = Theme::of_ctx(&harness.ctx);
    let icon = Size::Md.icon_size(theme.tokens);
    let color = theme.text();
    let chevron = |harness: &Harness<'_>| outline(&harness.output().shapes, color);
    assert_eq!(harness.is_expanded(Role::Button, "Layers"), Some(false));
    assert_draws_glyph(
        &chevron(&harness),
        Glyph::ChevronRight,
        icon,
        color,
        "closed",
    );
    harness.click(Role::Button, "Layers").run();
    assert_eq!(harness.is_expanded(Role::Button, "Layers"), Some(true));
    let turned = (Glyph::ChevronRight, 0.25);
    assert_draws_turned_glyph(&chevron(&harness), turned, icon, color, "open");
}

/// The fill, stroke and text color of the badge named `name`.
fn badge_look(
    badge: impl Fn() -> Badge + 'static,
    name: &str,
) -> (Rect, Option<(Color32, egui::Stroke)>, Color32, Theme) {
    let shown = name.to_owned();
    let mut harness = Harness::new_ui(move |ui| {
        let _badge = ui.add(badge());
    });
    harness.run();
    let rect = harness.rect_of(Role::Label, &shown);
    let frame = frame_over(&harness.output().shapes, rect);
    let text = painted_texts(&harness)
        .into_iter()
        .find(|painted| rect.contains_rect(painted.rect))
        .map_or(Color32::TRANSPARENT, |painted| painted.color);
    (rect, frame, text, Theme::of_ctx(&harness.ctx))
}

// RC-BADGE-1.1: a pill 18, 22 or 26 px tall, its 1 px border inside its width, in each variant's
// fill, border and text, with an optional glyph in the text color.
#[test]
fn badges_take_their_size_and_variant() {
    for (size, height) in [(Size::Sm, 18.0), (Size::Md, 22.0), (Size::Lg, 26.0)] {
        let mut harness = Harness::new_ui(move |ui| {
            let _badge = ui.add(Badge::new("Beta").size(size));
        });
        harness.run();
        let rect = harness.rect_of(Role::Label, "Beta");
        let text = painted_text(&harness, "Beta").rect;
        assert!((rect.height() - height).abs() < 0.01, "{size:?}: {rect:?}");
        let padding = match size {
            Size::Xs | Size::Sm => 6.0,
            Size::Md => 8.0,
            Size::Lg => 10.0,
        };
        assert!(
            (rect.width() - (text.width() + 2.0 * padding + 2.0)).abs() < 0.5,
            "{size:?}: the border is inside the width"
        );
        let frame = frame_over(&harness.output().shapes, rect);
        assert!(
            frame.is_some_and(|(_, stroke)| (stroke.width - 1.0).abs() < 0.01),
            "a 1 px border"
        );
    }
    let (_, _, _, theme) = badge_look(|| Badge::new("Beta"), "Beta");
    let tokens = theme.tokens;
    let clear = Color32::TRANSPARENT;
    let info = Tone::Info.fill(&theme);
    let ink = Tone::Info.color(&theme);
    let looks = [
        (
            BadgeVariant::Subtle,
            theme.tint(info, tokens.tint_subtle),
            theme.tint(info, tokens.tint_border),
            theme.text(),
        ),
        (BadgeVariant::Solid, info, clear, Tone::Info.on_fill(&theme)),
        (BadgeVariant::Outline, clear, info, ink),
        (BadgeVariant::Ghost, clear, clear, ink),
    ];
    for (variant, fill, border, text) in looks {
        let badge = move || Badge::new("Beta").tone(Tone::Info).variant(variant);
        let (_, frame, drawn_text, _) = badge_look(badge, "Beta");
        assert_eq!(
            frame.map(|(fill, stroke)| (fill, stroke.color)),
            Some((fill, border)),
            "{variant:?}"
        );
        assert_eq!(drawn_text, text, "{variant:?} text");
    }
    let mut harness = Harness::new_ui(|ui| {
        let _badge = ui.add(Badge::new("Beta").glyph(Glyph::Star));
    });
    harness.run();
    let theme = Theme::of_ctx(&harness.ctx);
    let icon = theme.tokens.font_size_sm + 2.0;
    assert_draws_glyph(
        &outline(&harness.output().shapes, theme.text()),
        Glyph::Star,
        icon,
        theme.text(),
        "a badge glyph",
    );
}

// RC-BADGE-2.1: a count is grouped, centred in a pill at least as wide as it is tall, 6 px padded
// (4 px small); a subtle count has no border, a muted wash and muted text, or its tone's wash.
#[test]
fn count_badges_centre_a_grouped_count() {
    let (rect, frame, text, theme) = badge_look(move || Badge::count(1234), "1,234");
    let mut harness = Harness::new_ui(|ui| {
        let _badge = ui.add(Badge::count(1234));
    });
    harness.run();
    let painted = painted_text(&harness, "1,234").rect;
    assert!(
        (painted.center().x - rect.center().x).abs() < 0.5,
        "centred"
    );
    assert!(
        (rect.width() - (painted.width() + 2.0 * 6.0 + 2.0)).abs() < 0.5,
        "6 px padded: {rect:?}"
    );
    let wash = Theme::mix(theme.canvas(), theme.muted(), 0.12);
    assert_eq!(
        frame.map(|(fill, stroke)| (fill, stroke.color)),
        Some((wash, Color32::TRANSPARENT))
    );
    assert_eq!(text, theme.muted());
    let (small, _, _, _) = badge_look(move || Badge::count(1234).size(Size::Sm), "1,234");
    let mut harness = Harness::new_ui(|ui| {
        let _badge = ui.add(Badge::count(1234).size(Size::Sm));
    });
    harness.run();
    let painted = painted_text(&harness, "1,234").rect;
    assert!(
        (small.width() - (painted.width() + 2.0 * 4.0 + 2.0)).abs() < 0.5,
        "4 px padded small: {small:?}"
    );
    let (one, _, _, _) = badge_look(move || Badge::count(5), "5");
    assert!((one.width() - one.height()).abs() < 0.01, "square: {one:?}");
    let (_, frame, _, _) = badge_look(move || Badge::count(5).tone(Tone::Info), "5");
    let tone_wash = theme.tint(Tone::Info.fill(&theme), theme.tokens.tint_subtle);
    assert_eq!(
        frame.map(|(fill, stroke)| (fill, stroke.color)),
        Some((tone_wash, Color32::TRANSPARENT))
    );
}

/// The lines painted (the underline and glyph strokes) in `color`.
fn lines_in(harness: &Harness<'_>, color: Color32) -> usize {
    harness
        .output()
        .shapes
        .iter()
        .filter(|clipped| {
            if let Shape::LineSegment { stroke, .. } = &clipped.shape {
                stroke.color == color
            } else if let Shape::Path(path) = &clipped.shape {
                path.stroke.color == egui::epaint::ColorMode::Solid(color)
            } else {
                false
            }
        })
        .count()
}

// RC-LINK-1.1: a link is accent-ink text (secondary: the text color) that reports clicks and opens
// its URL in the same tab.
#[test]
fn links_report_clicks_and_open_their_url() {
    let mut harness = Harness::new_ui_state(
        |ui, clicks: &mut u32| {
            if ui
                .add(Link::new("Read the guide").url("https://example.com/guide"))
                .clicked()
            {
                *clicks += 1;
            }
            let _quiet = ui.add(Link::new("Quiet").secondary(true));
        },
        0,
    );
    harness.run();
    let theme = Theme::of_ctx(&harness.ctx);
    assert_eq!(
        painted_text(&harness, "Read the guide").color,
        theme.accent_ink()
    );
    assert_eq!(painted_text(&harness, "Quiet").color, theme.text());
    harness.click(Role::Link, "Read the guide").step();
    let opened = harness
        .output()
        .platform_output
        .commands
        .iter()
        .any(|command| {
            *command
                == egui::OutputCommand::OpenUrl(egui::OpenUrl::same_tab(
                    "https://example.com/guide",
                ))
        });
    assert!(opened, "the URL opens in the same tab");
    harness.run();
    assert_eq!(*harness.state(), 1);
}

/// A link to draw.
type Make = fn() -> Link;

fn link_harness(link: Make) -> Harness<'static> {
    let mut harness = Harness::new_ui(move |ui| {
        let _link = ui.add(link());
    });
    rusty_theme::install_fonts(&harness.ctx);
    harness.run();
    harness
}

// RC-LINK-1.2: underlines always, on hover or never; standalone links and links not always
// underlined are medium weight; external links end in an arrow; disabled links are muted.
#[test]
fn links_underline_weigh_and_mark_as_asked() {
    let always = link_harness(|| Link::new("Guide"));
    let theme = Theme::of_ctx(&always.ctx);
    let ink = theme.accent_ink();
    let size = theme.tokens.font_size;
    assert_eq!(lines_in(&always, ink), 1, "always underlined");
    assert_eq!(
        painted_text(&always, "Guide").format.font_id,
        theme.font(size, Weight::Regular)
    );
    let hovered: [(&str, Make, usize); 3] = [
        (
            "hover",
            || Link::new("Guide").underline(Underline::Hover),
            1,
        ),
        ("never", || Link::new("Guide").underline(Underline::None), 0),
        ("standalone", || Link::new("Guide").standalone(true), 1),
    ];
    for (what, make, under) in hovered {
        let mut harness = link_harness(make);
        assert_eq!(lines_in(&harness, ink), 0, "{what}: none at rest");
        assert_eq!(
            painted_text(&harness, "Guide").format.font_id,
            theme.font(size, Weight::Medium),
            "{what}: medium weight"
        );
        harness.get_by_role_and_label(Role::Link, "Guide").hover();
        harness.run();
        assert_eq!(lines_in(&harness, ink), under, "{what}: hovered");
    }
    let external = link_harness(|| Link::new("Guide").external(true).underline(Underline::None));
    let text = painted_text(&external, "Guide").rect;
    let arrow: Vec<egui::epaint::ClippedShape> = external
        .output()
        .shapes
        .iter()
        .filter(|clipped| clipped.shape.visual_bounding_rect().left() >= text.right())
        .cloned()
        .collect();
    assert_draws_glyph(
        &outline(&arrow, ink),
        Glyph::ArrowTopRightOnSquare,
        size * 0.9,
        ink,
        "external",
    );
    let mut disabled = Harness::new_ui(|ui| {
        ui.add_enabled_ui(false, |ui| {
            let _link = ui.add(Link::new("Guide"));
        });
    });
    disabled.run();
    // A disabled ui fades what it paints; the color under the fade is the muted one.
    let [r, g, b, _] = painted_text(&disabled, "Guide")
        .color
        .to_srgba_unmultiplied();
    let [mr, mg, mb, _] = theme.muted().to_srgba_unmultiplied();
    assert!(
        [(r, mr), (g, mg), (b, mb)]
            .iter()
            .all(|(drawn, muted)| drawn.abs_diff(*muted) <= 2),
        "muted: {r} {g} {b}"
    );
}

// RC-SEPARATOR-1.1: a one-pixel border-colored rule across the width or the row's height, with a
// muted label centred in a horizontal rule.
#[test]
fn separators_rule_the_width_with_a_centred_label() {
    let mut harness = Harness::new_ui_state(
        |ui, width: &mut Rect| {
            *width = ui.available_rect_before_wrap();
            let _plain = ui.add(Separator::horizontal());
            let _labelled = ui.add(Separator::horizontal().label("or"));
            ui.horizontal(|ui| {
                let _vertical = ui.add(Separator::vertical());
            });
        },
        Rect::NOTHING,
    );
    harness.run();
    let theme = Theme::of_ctx(&harness.ctx);
    let border = theme.border();
    let area = *harness.state();
    let rules: Vec<(egui::Pos2, egui::Pos2)> = harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| {
            if let Shape::LineSegment { points, stroke } = &clipped.shape
                && stroke.color == border
                && (stroke.width - 1.0).abs() < 0.01
            {
                Some((points[0], points[1]))
            } else {
                None
            }
        })
        .collect();
    let [whole, left, right, vertical] = rules.as_slice() else {
        panic!("four rules: {rules:?}");
    };
    assert!((whole.0.x - area.left()).abs() < 0.5 && (whole.1.x - area.right()).abs() < 0.5);
    let label = painted_text(&harness, "or");
    assert_eq!(label.color, theme.muted());
    assert!(
        (label.rect.center().x - area.center().x).abs() < 0.5,
        "centred"
    );
    assert!((left.0.x - area.left()).abs() < 0.5 && left.1.x < label.rect.left());
    assert!(right.0.x > label.rect.right() && (right.1.x - area.right()).abs() < 0.5);
    assert!(
        (vertical.0.x - vertical.1.x).abs() < 0.01 && vertical.1.y > vertical.0.y,
        "a vertical rule down the row: {vertical:?}"
    );
}

/// How far two colors stand apart, as WCAG counts contrast.
pub(crate) fn contrast(a: Color32, b: Color32) -> f32 {
    let luminance = |color: Color32| {
        let [r, g, b, _] = egui::Rgba::from(color).to_array();
        0.2126 * r + 0.7152 * g + 0.0722 * b
    };
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The four looks a widget draws in.
fn all_looks() -> [(Flavor, egui::Theme); 4] {
    [
        (Flavor::Reference, egui::Theme::Light),
        (Flavor::Reference, egui::Theme::Dark),
        (Flavor::Shadcn, egui::Theme::Light),
        (Flavor::Shadcn, egui::Theme::Dark),
    ]
}

fn harness_in(
    (flavor, theme): (Flavor, egui::Theme),
    show: impl FnMut(&mut egui::Ui) + 'static,
) -> Harness<'static> {
    let mut harness = Harness::new_ui(show);
    rusty_theme::install(&harness.ctx, flavor);
    harness.ctx.set_theme(theme);
    harness.run();
    harness
}

// RC-BUTTON-1.6, RC-THEME-2.6: a disabled filled button fades as one picture: its text is mixed
// with the canvas and stays readable on the paler fill.
#[test]
fn a_disabled_primary_button_stays_readable() {
    for look in all_looks() {
        for variant in [Variant::Primary, Variant::Accent] {
            let harness = harness_in(look, move |ui| {
                ui.add(Button::new("Save").variant(variant).enabled(false));
            });
            let theme = Theme::of_ctx(&harness.ctx);
            let (fill, _, ink) = drawn_look(&harness).expect("a frame");
            let ground = theme.canvas().blend(fill);
            let ink = ground.blend(ink);
            let mixed = Theme::mix(
                theme.canvas(),
                theme.on_fill(),
                theme.tokens.disabled_opacity,
            );
            assert!(contrast(ink, mixed) < 1.02, "{look:?} {variant:?}: {ink:?}");
            let least = if look == (Flavor::Reference, egui::Theme::Light) {
                2.2
            } else {
                1.5
            };
            let seen = contrast(ink, ground);
            assert!(seen >= least, "{look:?} {variant:?}: {seen}");
        }
    }
}

// RC-BUTTON-1.6, RC-THEME-2.5: a button in a disabled area looks as one disabled itself: its text
// is dimmed once, on a fill of its own and beside one.
#[test]
fn a_button_in_a_disabled_area_is_dimmed_once() {
    for look in all_looks() {
        for variant in [Variant::Primary, Variant::Accent, Variant::Destructive] {
            for selected in [false, true] {
                let button = move || Button::new("Save").variant(variant).selected(selected);
                let itself = harness_in(look, move |ui| {
                    ui.add(button().enabled(false));
                });
                let around = harness_in(look, move |ui| {
                    ui.add_enabled_ui(false, |ui| ui.add(button()));
                });
                let ink = |harness: &Harness<'_>| drawn_look(harness).expect("a frame").2;
                let canvas = Theme::of_ctx(&itself.ctx).canvas();
                let (one, other) = (canvas.blend(ink(&itself)), canvas.blend(ink(&around)));
                assert!(
                    contrast(one, other) < 1.03,
                    "{look:?} {variant:?} {selected}: {one:?} and {other:?}"
                );
            }
        }
    }
}

// RC-CHECKBOX-1.5, RC-THEME-2.6: so do the tick of a disabled box, the dot of a radio, the thumb of
// a switch and the text of a boolean field's button.
#[test]
fn disabled_marks_on_a_fill_are_mixed_with_the_canvas() {
    let harness = harness_in(all_looks()[1], |ui| {
        ui.add_enabled_ui(true, |ui| {
            ui.add_enabled(false, rusty_components::Checkbox::new(&mut true, "Tick"));
            ui.add_enabled(false, rusty_components::Switch::new(&mut true, "Switch"));
            ui.add_enabled(false, rusty_components::Radio::new(&mut 1, 1, "Dot"));
        });
    });
    let theme = Theme::of_ctx(&harness.ctx);
    let ink = Theme::mix(
        theme.canvas(),
        theme.on_fill(),
        theme.tokens.disabled_opacity,
    );
    assert!(ink.is_opaque());
    let shapes = &harness.output().shapes;
    assert!(!outline(shapes, ink).is_empty(), "no tick in {ink:?}");
    // The tick's line ends are circles too, of its width.
    let round = circles_in(&harness, ink);
    let marks = round.iter().filter(|(_, radius)| *radius > 2.0).count();
    assert_eq!(marks, 2, "the dot and the thumb: {round:?}");
}

// RC-BUTTON-1.7: in every look a button that is on stands out from one that is off, and not by
// falling back towards the page.
#[test]
fn a_selected_button_stands_out_in_every_look() {
    for look in all_looks() {
        let harness = harness_in(look, |ui| {
            let _on = ui.add(Button::new("On").selected(true));
            let _off = ui.add(Button::new("Off"));
        });
        let theme = Theme::of_ctx(&harness.ctx);
        let ground = |label: &str| {
            let rect = harness.rect_of(Role::Button, label);
            let (fill, _) = frame_over(&harness.output().shapes, rect).expect("a frame");
            theme.canvas().blend(fill)
        };
        let (on, off) = (ground("On"), ground("Off"));
        if look.0 == Flavor::Shadcn {
            assert!(contrast(on, off) >= 1.15, "{look:?}: {on:?} on {off:?}");
            assert!(
                contrast(on, theme.canvas()) > contrast(off, theme.canvas()),
                "{look:?}: {on:?} lies between {off:?} and the page"
            );
        } else {
            assert_ne!(on, off, "{look:?}");
        }
    }
}

// RC-BUTTON-1.5: the spinner of a pending button has the ink of its variant, dimmed.
#[test]
fn a_pending_spinner_takes_the_ink_of_its_variant() {
    for variant in [Variant::Primary, Variant::Accent, Variant::Destructive] {
        let harness = harness_in(all_looks()[0], move |ui| {
            let _save = ui.add(Button::new("Save").variant(variant).pending(true));
        });
        let theme = Theme::of_ctx(&harness.ctx);
        let ink = if variant == Variant::Destructive {
            theme.disabled(theme.tokens.danger.color())
        } else {
            Theme::mix(
                theme.canvas(),
                theme.on_fill(),
                theme.tokens.disabled_opacity,
            )
        };
        let arc = outline(&harness.output().shapes, ink);
        assert!(!arc.is_empty(), "{variant:?}: no spinner in {ink:?}");
    }
}

// RC-BUTTON-3.1: an icon button of an attached strip is edged like the buttons beside it, though
// it draws no edge alone.
#[test]
fn icon_buttons_of_an_attached_strip_are_edged() {
    for attached in [true, false] {
        let harness = harness_in(all_looks()[0], move |ui| {
            let _ = rusty_components::ButtonGroup::new()
                .attached(attached)
                .button(Button::icon(Glyph::ChevronLeft, "Back"))
                .button(Button::new("Today"))
                .button(Button::icon(Glyph::ChevronRight, "On"))
                .show(ui);
        });
        let theme = Theme::of_ctx(&harness.ctx);
        for label in ["Back", "On"] {
            let rect = harness.rect_of(Role::Button, label);
            let (_, stroke) = frame_over(&harness.output().shapes, rect).expect("a frame");
            let edge = if attached {
                theme.border()
            } else {
                Color32::TRANSPARENT
            };
            assert_eq!(stroke.color, edge, "{label}, attached: {attached}");
        }
    }
}

// RC-SEPARATOR-1.1: 12 px above and below a horizontal rule, 8 px beside a vertical one, or as
// `spacing` says.
#[test]
fn separators_keep_their_space() {
    let mut harness = Harness::new_ui_state(
        |ui, sizes: &mut Vec<egui::Vec2>| {
            *sizes = [
                Separator::horizontal(),
                Separator::horizontal().spacing(3.0),
            ]
            .map(|rule| ui.add(rule).rect.size())
            .to_vec();
            ui.horizontal(|ui| {
                sizes.push(ui.add(Separator::vertical()).rect.size());
                sizes.push(ui.add(Separator::vertical().spacing(3.0)).rect.size());
            });
        },
        Vec::new(),
    );
    harness.run();
    let sizes = harness.state();
    assert_eq!([sizes[0].y, sizes[1].y], [25.0, 7.0]);
    assert_eq!([sizes[2].x, sizes[3].x], [17.0, 7.0]);
}

// RC-BADGE-2.1, RC-TABS-1.2, RC-NAVIGATION-RAIL-2.3, RC-PROPERTY-PANEL-2.1: the counts of other
// widgets are count badges: quiet pills without a border, 18 px each way for one digit.
#[test]
fn widgets_count_in_quiet_pills() {
    let mut harness = Harness::new_ui(|ui| {
        rusty_components::Tabs::new(&mut 0, [(0, "All"), (1, "Mine")])
            .counts(vec![3, 120])
            .show(ui);
        ui.allocate_ui(egui::vec2(240.0, 200.0), |ui| {
            let mut collapsed = false;
            let _ = rusty_components::NavigationRail::new("rail", "Main", &mut collapsed).show(
                ui,
                |rail| {
                    let _ = rail.item(rusty_components::RailItem::new("Inbox").count(4));
                },
            );
        });
        let _ = rusty_components::PropertySection::new("Layout")
            .count(5)
            .show(ui, |_| ());
    });
    harness.run();
    let theme = Theme::of_ctx(&harness.ctx);
    let wash = Theme::mix(theme.canvas(), theme.muted(), 0.12);
    for text in ["3", "99+", "4", "5"] {
        let count = painted_text(&harness, text);
        assert_eq!(count.color, theme.muted(), "{text}");
        let pill = crate::drawing::painted_rects(&harness.output().shapes)
            .into_iter()
            .find(|rect| rect.fill == wash && rect.rect.contains(count.rect.center()));
        let pill = pill.unwrap_or_else(|| panic!("{text} stands on no quiet pill"));
        assert_eq!(pill.stroke.color, Color32::TRANSPARENT, "{text}");
        assert_eq!(pill.rect.height(), 18.0, "{text}");
        if text.len() == 1 {
            assert_eq!(pill.rect.width(), 18.0, "{text}");
        }
    }
}

// RC-TABS-1.3, RC-BANNER-1.2: an icon beside text is 16 px.
#[test]
fn icons_beside_text_are_16_px() {
    let mut harness = Harness::new_ui(|ui| {
        rusty_components::Tabs::new(&mut 0, [(0, "All")])
            .icons(vec![Some(Glyph::Star)])
            .show(ui);
        ui.add_space(20.0);
        let _ = rusty_components::Banner::new("saved")
            .tone(Tone::Success)
            .title("Saved")
            .show(ui);
    });
    harness.run();
    let theme = Theme::of_ctx(&harness.ctx);
    let shapes = &harness.output().shapes;
    // The strip's accent line is the selected tab's too; the star alone is in its text color.
    let star: Vec<_> = outline(shapes, theme.text());
    assert_draws_glyph(&star, Glyph::Star, 16.0, theme.text(), "the tab");
    let check = outline(shapes, theme.tokens.success.color());
    let color = theme.tokens.success.color();
    assert_draws_glyph(&check, Glyph::CheckCircle, 16.0, color, "the banner");
}

/// The borders of the frames `add` draws, without and with an error.
fn borders(add: impl Fn(&mut egui::Ui, bool) + Copy + 'static) -> [Vec<Color32>; 2] {
    [false, true].map(|invalid| {
        let mut harness = Harness::new_ui(move |ui| add(ui, invalid));
        harness.run();
        crate::drawing::painted_rects(&harness.output().shapes)
            .into_iter()
            .filter(|rect| rect.stroke.width > 0.0 && rect.rect.height() > 20.0)
            .map(|rect| rect.stroke.color)
            .collect()
    })
}

// RC-BOOLEAN-FIELD-1.5, RC-INPUT-1.1, RC-INLINE-EDIT-1.6: segments, a dropdown, a plain input
// and an inline editor border themselves in danger while they are invalid, and only then.
#[test]
fn invalid_controls_draw_a_danger_border() {
    use rusty_components::{BooleanField, BooleanVariant, InlineEdit, Input};
    let mut harness = Harness::new_ui(|_| {});
    harness.run();
    let danger = Theme::of_ctx(&harness.ctx).tokens.danger.color();
    let field = |variant: BooleanVariant| {
        borders(move |ui, invalid| {
            let _ = BooleanField::new("Notify", &mut Some(false))
                .variant(variant)
                .validate(move |_| {
                    let issue = invalid.then(|| rusty_components::Issue::error("Choose again."));
                    issue.into_iter().collect()
                })
                .show(ui);
        })
    };
    let input = borders(|ui, invalid| {
        ui.add(
            Input::new(&mut "Pear".to_owned())
                .label("Fruit")
                .invalid(invalid),
        );
    });
    let edit = borders(|ui, invalid| {
        let _ = InlineEdit::new("Title", "Pear")
            .editing(&mut true)
            .error(invalid.then_some("Not saved."))
            .show(ui);
    });
    for (name, [valid, invalid]) in [
        ("segments", field(BooleanVariant::Segmented)),
        ("dropdown", field(BooleanVariant::Dropdown)),
        ("input", input),
        ("inline editor", edit),
    ] {
        assert!(
            !valid.is_empty() && !valid.contains(&danger),
            "{name}: {valid:?}"
        );
        assert!(invalid.contains(&danger), "{name}: {invalid:?}");
    }
}
