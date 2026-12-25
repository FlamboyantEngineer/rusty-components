//! What the six widgets that follow their own shadcn stylesheets draw in the shadcn look
//! (RC-THEME-1.3), checked against `labs/shadcn/*.css` of ui-components.

use std::collections::BTreeSet;

use egui::{Color32, Rect, Role};
use egui_kittest::Harness;
use rusty_components::{
    Badge, BadgeVariant, Banner, BooleanField, BooleanVariant, Button, Glyph, Issue,
    SegmentedChoice, SelectionMode, Size, Switch, Tabs, Tag, TagGroup, ToggleButton, Tone, Variant,
};
use rusty_theme::{Flavor, Theme, Weight};

use super::{
    drawing::{circles_in, frame_over, painted_rects, painted_text, points_in, rings_in},
    support::Drive as _,
    widget_drawing::contrast,
};

/// `show` in the shadcn look, light and dark, with the look's theme.
fn shadcn(show: impl Fn(&mut egui::Ui) + Copy + 'static) -> [(Harness<'static>, Theme); 2] {
    [egui::Theme::Light, egui::Theme::Dark].map(|mode| {
        let mut harness = Harness::new_ui(show);
        rusty_theme::install(&harness.ctx, Flavor::Shadcn);
        harness.ctx.set_theme(mode);
        harness.run();
        let theme = Theme::of_ctx(&harness.ctx);
        assert_eq!(theme.dark, mode == egui::Theme::Dark, "the look");
        (harness, theme)
    })
}

const CLEAR: Color32 = Color32::TRANSPARENT;

/// The fill, border and ink of the button "Save", at `down` px under its rect.
fn button_look(harness: &Harness<'_>, down: f32) -> (Color32, Color32, Color32) {
    let rect = harness.rect_of(Role::Button, "Save");
    let rect = rect.translate(egui::vec2(0.0, down));
    let (fill, stroke) = frame_over(&harness.output().shapes, rect).expect("a frame");
    (fill, stroke.color, painted_text(harness, "Save").color)
}

/// Each variant's fill, border and ink at rest, and its fill under the pointer.
fn button_looks(theme: &Theme) -> Vec<(Variant, (Color32, Color32, Color32), Color32)> {
    let tokens = theme.tokens;
    let (text, muted) = (theme.text(), theme.surface());
    let input = tokens.field_border.color();
    let danger = |share| tokens.danger_fill.color().gamma_multiply(share);
    let (outline, outline_hover, red, red_hover, ghost_hover) = if theme.dark {
        (
            (input.gamma_multiply(0.3), input, text),
            input.gamma_multiply(0.5),
            danger(0.2),
            danger(0.3),
            muted.gamma_multiply(0.5),
        )
    } else {
        (
            (theme.canvas(), theme.border(), text),
            muted,
            danger(0.1),
            danger(0.2),
            muted,
        )
    };
    let accent = theme.accent();
    vec![
        (
            Variant::Secondary,
            (muted, CLEAR, text),
            Theme::mix(muted, text, 0.05),
        ),
        (
            Variant::Primary,
            (accent, CLEAR, theme.on_fill()),
            accent.gamma_multiply(0.8),
        ),
        (Variant::Outline, outline, outline_hover),
        (Variant::Tertiary, outline, outline_hover),
        (
            Variant::Destructive,
            (red, CLEAR, tokens.danger.color()),
            red_hover,
        ),
        (Variant::Ghost, (CLEAR, CLEAR, text), ghost_hover),
        (Variant::Chip, (theme.canvas(), theme.border(), text), muted),
        (Variant::Link, (CLEAR, CLEAR, accent), CLEAR),
    ]
}

// RC-BUTTON-1.12: the fill, edge and ink of each variant at rest and hovered; a press moves the
// button a pixel down.
#[test]
fn buttons_follow_their_stylesheet() {
    for variant in Variant::ALL {
        for (mut harness, theme) in shadcn(move |ui| {
            let _ = ui.add(Button::new("Save").variant(variant));
        }) {
            let looks = button_looks(&theme);
            let Some((_, rest, hover)) = looks.iter().find(|look| look.0 == variant) else {
                assert_eq!(variant, Variant::Accent);
                continue;
            };
            let what = format!("{variant:?}, dark {}", theme.dark);
            assert_eq!(button_look(&harness, 0.0), *rest, "{what}");
            let center = harness.rect_of(Role::Button, "Save").center();
            harness.hover_at(center);
            harness.run();
            assert_eq!(button_look(&harness, 0.0).0, *hover, "{what}, hovered");
            harness.drag_at(center);
            harness.run();
            assert_eq!(button_look(&harness, 1.0).0, *hover, "{what}, pressed");
        }
    }
}

// RC-BUTTON-1.12: the padding, less beside an icon, the gap and the icon of each size, and a link
// in a box of medium type.
#[test]
fn buttons_take_the_sizes_of_their_stylesheet() {
    // Size, padding, padding beside the icon, gap, icon.
    let sizes = [
        (Size::Xs, 8.0, 6.0, 4.0, 12.0),
        (Size::Sm, 10.0, 6.0, 4.0, 14.0),
        (Size::Md, 10.0, 8.0, 6.0, 16.0),
        (Size::Lg, 10.0, 8.0, 6.0, 16.0),
    ];
    for (size, padding, beside, gap, icon) in sizes {
        let [(harness, theme), _] = shadcn(move |ui| {
            let save = Button::new("Save").start_glyph(Glyph::Check);
            let _ = ui.add(save.size(size));
            let _ = ui.add(Button::new("Open").variant(Variant::Link).size(size));
        });
        let rect = harness.rect_of(Role::Button, "Save");
        let label = painted_text(&harness, "Save").rect;
        assert!(
            (label.left() - rect.left() - beside - icon - gap).abs() < 0.6,
            "{size:?}: {label:?} in {rect:?}"
        );
        assert!(
            (rect.right() - label.right() - padding).abs() < 0.6,
            "{size:?}: {label:?} in {rect:?}"
        );
        let link = harness.rect_of(Role::Button, "Open");
        let words = painted_text(&harness, "Open");
        assert_eq!(link.height(), size.control_height(theme.tokens), "{size:?}");
        assert!((words.rect.left() - link.left() - padding).abs() < 0.6);
        let medium = theme.control_font(size, Weight::Medium);
        assert_eq!(words.format.font_id, medium, "{size:?}");
    }
}

// RC-BUTTON-1.7: a toggle that is on takes the surface, with the input border on an outline one.
#[test]
fn toggles_that_are_on_take_the_surface() {
    for (variant, edged) in [(Variant::Ghost, false), (Variant::Outline, true)] {
        for (harness, theme) in shadcn(move |ui| {
            let mut on = true;
            let _ = ui.add(ToggleButton::new(&mut on, "Save").button(|save| save.variant(variant)));
        }) {
            let input = theme.tokens.field_border.color();
            let edge = if edged { input } else { CLEAR };
            let expected = (theme.surface(), edge, theme.text());
            assert_eq!(button_look(&harness, 0.0), expected, "{variant:?}");
        }
    }
}

// RC-BADGE-1.2: badges have no edge but the outline ones, toned ones read in their tone, and a
// middle badge is 20 px tall in the xs type.
#[test]
fn badges_follow_their_stylesheet() {
    for tone in [Tone::Neutral, Tone::Success, Tone::Danger] {
        for variant in BadgeVariant::ALL {
            for (harness, theme) in shadcn(move |ui| {
                ui.add(Badge::new("Ready").tone(tone).variant(variant));
            }) {
                let rect = harness.rect_of(Role::Label, "Ready");
                let (fill, stroke) = frame_over(&harness.output().shapes, rect).expect("a pill");
                let label = painted_text(&harness, "Ready");
                let neutral = tone == Tone::Neutral;
                let (ink, tone_fill) = (tone.color(&theme), tone.fill(&theme));
                let share = if theme.dark && tone == Tone::Danger {
                    0.2
                } else {
                    0.1
                };
                let expected = match variant {
                    BadgeVariant::Subtle if neutral => (theme.surface(), CLEAR, theme.text()),
                    BadgeVariant::Subtle => (tone_fill.gamma_multiply(share), CLEAR, ink),
                    BadgeVariant::Solid if neutral => (theme.accent(), CLEAR, theme.on_fill()),
                    BadgeVariant::Solid => (tone_fill, CLEAR, tone.on_fill(&theme)),
                    BadgeVariant::Outline => (CLEAR, theme.border(), theme.text()),
                    BadgeVariant::Ghost if neutral => (CLEAR, CLEAR, theme.text()),
                    BadgeVariant::Ghost => (CLEAR, CLEAR, ink),
                };
                let what = format!("{variant:?} {tone:?}, dark {}", theme.dark);
                assert_eq!((fill, stroke.color, label.color), expected, "{what}");
                assert_eq!(rect.height(), 20.0, "{what}");
                let size = label.format.font_id.size;
                assert_eq!(size, theme.tokens.font_size_xs, "{what}");
            }
        }
    }
}

// RC-BANNER-1.7: one raised card for every tone, its glyph beside the first line, a medium title
// and a muted description; only danger colors its words.
#[test]
fn banners_follow_their_stylesheet() {
    for tone in [Tone::Info, Tone::Warning, Tone::Danger] {
        for (harness, theme) in shadcn(move |ui| {
            let banner = Banner::new("banner").tone(tone).title("Saved");
            let _ = banner.description("Two files changed").show(ui);
        }) {
            let what = format!("{tone:?}, dark {}", theme.dark);
            let cards = painted_rects(&harness.output().shapes);
            let edged = |card: &&egui::epaint::RectShape| card.stroke.color == theme.border();
            let card = cards.iter().find(edged).expect("a hairline");
            assert_eq!(card.fill, theme.raised(), "{what}");
            let danger = theme.tokens.danger.color();
            let (ink, muted) = if tone == Tone::Danger {
                (danger, Theme::mix(theme.raised(), danger, 0.9))
            } else {
                (theme.text(), theme.muted())
            };
            let title = painted_text(&harness, "Saved");
            let description = painted_text(&harness, "Two files changed");
            assert_eq!((title.color, description.color), (ink, muted), "{what}");
            let medium = theme.font(theme.tokens.font_size_md, Weight::Medium);
            assert_eq!(title.format.font_id, medium, "{what}");
            let mark = points_in(&harness.output().shapes, ink);
            let glyph = mark.iter().fold(Rect::NOTHING, |glyph, point| {
                glyph.union(Rect::from_pos(*point))
            });
            assert!(
                (glyph.center().y - title.rect.center().y).abs() < 1.5,
                "{what}: {glyph:?} beside {:?}",
                title.rect
            );
        }
    }
}

// RC-TABS-1.12: the list is a pill as wide as its tabs, the selected one a raised chip without an
// accent bar; the others are the text color at 60%.
#[test]
fn tabs_follow_their_stylesheet() {
    for size in [Size::Sm, Size::Md, Size::Lg] {
        for (harness, theme) in shadcn(move |ui| {
            let mut current = 0;
            let tabs = Tabs::new(&mut current, [(0, "Code"), (1, "Issues")]).label("Views");
            let _ = tabs.size(size).show(ui);
        }) {
            let what = format!("{size:?}, dark {}", theme.dark);
            let shapes = &harness.output().shapes;
            let list = harness.rect_of(Role::TabList, "Views");
            let (code, issues) = (
                harness.rect_of(Role::Tab, "Code"),
                harness.rect_of(Role::Tab, "Issues"),
            );
            let control = size.control_height(theme.tokens);
            assert_eq!(list.height(), control, "{what}");
            assert_eq!(code.height(), control - 7.0, "{what}");
            assert!((code.left() - list.left() - 3.0).abs() < 0.1, "{what}");
            assert!((list.right() - issues.right() - 3.0).abs() < 1.1, "{what}");
            let pill = frame_over(shapes, list).map(|(fill, _)| fill);
            assert_eq!(pill, Some(theme.surface()), "{what}");
            let input = theme.tokens.field_border.color();
            let chip = if theme.dark {
                (input.gamma_multiply(0.3), input)
            } else {
                (theme.canvas(), CLEAR)
            };
            let drawn = painted_rects(shapes);
            let chips: Vec<_> = drawn
                .iter()
                .filter(|rect| rect.blur_width <= 0.0 && same_place(rect.rect, code))
                .map(|rect| (rect.fill, rect.stroke.color))
                .collect();
            assert_eq!(chips, [chip], "{what}");
            assert!(!drawn.iter().any(|rect| same_place(rect.rect, issues)));
            assert!(
                !drawn.iter().any(|rect| rect.fill == theme.accent()),
                "{what}"
            );
            let (on, off) = (
                painted_text(&harness, "Code"),
                painted_text(&harness, "Issues"),
            );
            assert_eq!(on.color, theme.text(), "{what}");
            assert_eq!(off.color, theme.text().gamma_multiply(0.6), "{what}");
            assert_eq!(on.format.font_id, off.format.font_id, "{what}");
        }
    }
}

/// Whether two rects are the same to half a pixel.
fn same_place(a: Rect, b: Rect) -> bool {
    (a.min - b.min).length() < 0.5 && (a.max - b.max).length() < 0.5
}

// RC-SEGMENTED-1.9: segments as tall as the control in medium type, without a frame or lines
// between them.
#[test]
fn segments_follow_their_stylesheet() {
    let sizes = [
        (Size::Xs, 6.0),
        (Size::Sm, 8.0),
        (Size::Md, 8.0),
        (Size::Lg, 8.0),
    ];
    for (size, padding) in sizes {
        for (harness, theme) in shadcn(move |ui| {
            ui.horizontal(|ui| {
                let mut current = 0;
                let choice = SegmentedChoice::new(&mut current, [(0, "All"), (1, "Any")]);
                ui.add(choice.label("Match").size(size).equal(false));
            });
        }) {
            let what = format!("{size:?}, dark {}", theme.dark);
            let shapes = &harness.output().shapes;
            let group = harness.rect_of(Role::RadioGroup, "Match");
            let all = harness.rect_of(Role::RadioButton, "All");
            let any = harness.rect_of(Role::RadioButton, "Any");
            assert_eq!(all.height(), size.control_height(theme.tokens), "{what}");
            assert!(same_place(all.union(any), group), "{what}: {group:?}");
            let drawn = painted_rects(shapes);
            assert!(!drawn.iter().any(|rect| rect.stroke.color == theme.border()));
            let thumbs: Vec<_> = drawn
                .iter()
                .filter(|rect| same_place(rect.rect, all))
                .collect();
            assert_eq!(thumbs.len(), 1, "{what}: {drawn:?}");
            assert_eq!(thumbs[0].fill, theme.selected(), "{what}");
            let lines = shapes
                .iter()
                .filter(|clipped| matches!(clipped.shape, egui::Shape::LineSegment { .. }));
            assert_eq!(lines.count(), 0, "{what}");
            let label = painted_text(&harness, "All");
            assert!(
                (label.rect.left() - all.left() - padding).abs() < 0.6,
                "{what}"
            );
            let medium = theme.control_font(size, Weight::Medium);
            assert_eq!(label.format.font_id, medium, "{what}");
        }
    }
}

// RC-SWITCH-1.4: the track and thumb of each size, without an edge, in the input color while off.
#[test]
fn switches_follow_their_stylesheet() {
    let sizes = [
        (Size::Xs, (24.0, 14.0), 12.0),
        (Size::Sm, (28.0, 16.0), 14.0),
        (Size::Md, (32.0, 18.4), 16.0),
        (Size::Lg, (36.0, 20.0), 18.0),
    ];
    for (size, (width, height), thumb) in sizes {
        for on in [false, true] {
            for (harness, theme) in shadcn(move |ui| {
                let mut on = on;
                ui.add(Switch::new(&mut on, "Alerts").size(size));
            }) {
                let what = format!("{size:?} {on}, dark {}", theme.dark);
                let input = theme.tokens.field_border.color();
                let (fill, ink) = match (on, theme.dark) {
                    (true, false) => (theme.accent(), theme.canvas()),
                    (true, true) => (theme.accent(), theme.on_fill()),
                    (false, false) => (input, theme.canvas()),
                    (false, true) => (input.gamma_multiply(0.8), theme.text()),
                };
                let drawn = painted_rects(&harness.output().shapes);
                let track = drawn
                    .iter()
                    .find(|rect| rect.fill == fill)
                    .expect("a track");
                let side = track.rect.size() - egui::vec2(width, height);
                assert!(side.length() < 0.1, "{what}: {:?}", track.rect);
                assert_eq!(track.stroke.color, CLEAR, "{what}");
                let circles = circles_in(&harness, ink);
                let [(center, radius)] = circles.as_slice() else {
                    panic!("{what}: one thumb: {circles:?}");
                };
                assert_eq!(*radius, thumb / 2.0, "{what}");
                assert_eq!(center.x > track.rect.center().x, on, "{what}");
                let label = painted_text(&harness, "Alerts");
                let medium = theme.control_font(size, Weight::Medium);
                assert_eq!(label.format.font_id, medium, "{what}");
            }
        }
    }
}

// RC-SWITCH-1.4, RC-SEGMENTED-1.9: an invalid switch and an invalid group have a 3 px ring of 20%
// danger, the switch inside it an edge of danger.
#[test]
fn invalid_choices_have_a_ring() {
    for variant in [BooleanVariant::Switch, BooleanVariant::Segmented] {
        for (harness, theme) in shadcn(move |ui| {
            let _ = BooleanField::new("Alerts", &mut Some(false))
                .variant(variant)
                .validate(|_| vec![Issue::error("Turn it on")])
                .show(ui);
        }) {
            let ring = theme.tokens.danger_fill.color().gamma_multiply(0.2);
            let rings = rings_in(&harness.output().shapes, ring);
            assert_eq!(rings.len(), 1, "{variant:?}: {rings:?}");
            assert_eq!(rings[0].1, 3.0, "{variant:?}");
            let edges = rings_in(&harness.output().shapes, theme.tokens.danger.color());
            let has_edge = edges.iter().any(|(rect, _)| *rect == rings[0].0);
            assert_eq!(has_edge, variant == BooleanVariant::Switch, "{edges:?}");
        }
    }
}

// RC-TAG-GROUP-1.4: a selected tag stands out from the others in every shadcn look.
#[test]
fn a_selected_tag_stands_out() {
    for (harness, theme) in shadcn(|ui| {
        let tags = [Tag::new("a", "Alpha"), Tag::new("b", "Beta")];
        let _ = TagGroup::new("Labels")
            .selection_mode(SelectionMode::Multiple)
            .show(ui, &tags, &mut BTreeSet::from(["a".to_owned()]));
    }) {
        let fill = |name: &str| {
            let rect = harness.rect_of(Role::Row, name);
            let drawn = painted_rects(&harness.output().shapes);
            let tag = drawn.iter().find(|drawn| same_place(drawn.rect, rect));
            tag.map(|tag| tag.fill).expect("a tag")
        };
        let (on, off) = (fill("Alpha"), fill("Beta"));
        assert_eq!(off, theme.surface());
        let least = if theme.dark { 1.7 } else { 1.25 };
        let seen = contrast(on, off);
        assert!(
            seen >= least,
            "dark {}: {on:?} on {off:?}: {seen}",
            theme.dark
        );
    }
}

// RC-SEGMENTED-1.9: on the page, a surface and a raised card, the chosen segment stands out from
// the ground more than the other one does.
#[test]
fn the_chosen_segment_stands_out_on_any_ground() {
    for ground in [Theme::canvas, Theme::surface, Theme::raised] {
        for (harness, theme) in shadcn(move |ui| {
            let fill = ground(&Theme::of(ui));
            egui::Frame::new().fill(fill).show(ui, |ui| {
                ui.add(SegmentedChoice::new(&mut 0, [(0, "All"), (1, "Any")]));
            });
        }) {
            let ground = ground(&theme);
            // What lies under the middle of a segment's upper edge, over the ground.
            let shown = |name: &str| {
                let at =
                    harness.rect_of(Role::RadioButton, name).center_top() + egui::vec2(0.0, 3.0);
                painted_rects(&harness.output().shapes)
                    .iter()
                    .filter(|drawn| drawn.rect.contains(at))
                    .fold(ground, |under, drawn| under.blend(drawn.fill))
            };
            let (chosen, other) = (shown("All"), shown("Any"));
            let what = format!("dark {}: {chosen:?}, {other:?} on {ground:?}", theme.dark);
            assert!(
                contrast(chosen, ground) > contrast(other, ground) + 0.1,
                "{what}"
            );
            if theme.dark {
                assert!(chosen.r() > other.r() && other.r() > ground.r(), "{what}");
            }
        }
    }
}
