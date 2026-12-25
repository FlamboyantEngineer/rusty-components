//! Behaviour of scroll regions, outlines, navigation rails and carousels, driven through their
//! accessibility tree.

use std::collections::{BTreeMap, BTreeSet};

use egui::{Color32, Key, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    Carousel, CurrentReason, ListView, ListViewEntry, ListViewItem, NavigationRail, NumberOptions,
    NumberStyle, Outline, OutlineHeading, OverviewMarker, RailItem, ScrollAxis, ScrollRegion,
    ScrollbarMode, ScrollbarVisibility, Tree, TreeNode, TreeState, carousel_step,
    format_outline_number, overview_segments, rail_count_text, scroll_spy,
};

use super::drawing::fills_in;
use super::support::{Drive as _, drawn_at_every_width, primary, wheel_event};

// RC-SCROLL-REGION-4.5: the last heading whose top reached the offset is current, the first
// before any has, and the last at the end.
#[test]
fn scroll_spy_follows_the_tops() {
    let tops = [0.0, 300.0, 600.0, 900.0];
    assert_eq!(scroll_spy(&tops, 0.0, 1000.0, 0.0), Some(0));
    assert_eq!(scroll_spy(&tops, 320.0, 1000.0, 0.0), Some(1));
    assert_eq!(scroll_spy(&tops, 280.0, 1000.0, 40.0), Some(1));
    assert_eq!(scroll_spy(&tops, 1000.0, 1000.0, 0.0), Some(3));
    assert_eq!(scroll_spy(&[], 0.0, 0.0, 0.0), None);
}

// RC-SCROLL-REGION-3.2, RC-SCROLL-REGION-3.3: the lowest priority wins a shared pixel within a
// layer, and layers mix.
#[test]
fn overview_marks_pick_and_mix() {
    let red = Color32::from_rgb(255, 0, 0);
    let blue = Color32::from_rgb(0, 0, 255);
    let mut layers = BTreeMap::new();
    layers.insert(
        "a".to_owned(),
        vec![
            OverviewMarker::new(0.0, 100.0, red).priority(2),
            OverviewMarker::new(0.0, 50.0, blue).priority(1),
        ],
    );
    let segments = overview_segments(&layers, 100.0, 100.0);
    assert_eq!(
        segments.first().map(|(span, color)| (*span, *color)),
        Some(((0.0, 50.0), blue))
    );
    assert_eq!(
        segments.get(1).map(|(span, color)| (*span, *color)),
        Some(((50.0, 100.0), red))
    );
    layers.insert("b".to_owned(), vec![OverviewMarker::new(0.0, 100.0, red)]);
    let mixed = overview_segments(&layers, 100.0, 100.0);
    assert_ne!(mixed[0].1, blue, "a second layer mixes into the first");
}

// RC-SCROLL-REGION-2.1, RC-SCROLL-REGION-2.4: an overflowing overlay region draws a named thumb
// that End scrolls to the bottom, reporting the bottom reached.
#[test]
fn overlay_thumb_scrolls_by_keys() {
    #[derive(Default)]
    struct Seen {
        bottom: bool,
        offset: f32,
    }
    let mut harness = Harness::new_ui_state(
        |ui, seen: &mut Seen| {
            let response = ScrollRegion::new("list")
                .scrollbar(ScrollbarMode::Overlay)
                .max_height(100.0)
                .show(ui, |ui| {
                    for row in 0..30 {
                        ui.label(format!("Row {row}"));
                    }
                });
            seen.bottom |= response.bottom_reached;
            seen.offset = response.offset.y;
        },
        Seen::default(),
    );
    harness.run();
    let thumb = harness.get_by_role_and_label(Role::ScrollBar, "Scroll vertically");
    thumb.focus();
    harness.run();
    harness.press(Key::End).run();
    assert!(harness.state().offset > 100.0);
    assert!(harness.state().bottom);
}

// RC-SCROLL-REGION-1.4: scroll_to moves the region that frame.
#[test]
fn scroll_to_moves_the_region() {
    let mut harness = Harness::new_ui_state(
        |ui, offset: &mut f32| {
            let response = ScrollRegion::new("jump")
                .max_height(100.0)
                .scroll_to(egui::vec2(0.0, 120.0))
                .show(ui, |ui| {
                    for row in 0..30 {
                        ui.label(format!("Row {row}"));
                    }
                });
            *offset = response.offset.y;
        },
        0.0_f32,
    );
    harness.run();
    assert!((harness.state() - 120.0).abs() < 1.0);
}

// RC-OUTLINE-NUMBER-1.1 to RC-OUTLINE-NUMBER-1.3: paths, styles, start and separator.
#[test]
fn outline_numbers_write_each_level() {
    let plain = NumberOptions::default();
    assert_eq!(format_outline_number(&[0, 1, 2], &plain), "1.2.3");
    assert_eq!(format_outline_number(&[], &plain), "");
    let styled = NumberOptions {
        styles: vec![NumberStyle::UpperRoman, NumberStyle::LowerAlpha],
        start: 1,
        separator: "-".to_owned(),
    };
    assert_eq!(format_outline_number(&[3, 26, 0], &styled), "IV-aa-a");
    let zero = NumberOptions {
        start: 0,
        ..NumberOptions::default()
    };
    assert_eq!(format_outline_number(&[0, 4], &zero), "0.4");
    let roman = NumberOptions {
        styles: vec![NumberStyle::LowerRoman],
        ..NumberOptions::default()
    };
    assert_eq!(format_outline_number(&[3998], &roman), "mmmcmxcix");
    assert_eq!(format_outline_number(&[3999], &roman), "4000");
}

fn headings() -> Vec<OutlineHeading> {
    vec![
        OutlineHeading::new("intro", "Introduction", 1),
        OutlineHeading::new("design", "Design", 1),
        OutlineHeading::new("model", "Model", 2),
        OutlineHeading::new("views", "Views", 3),
        OutlineHeading::new("testing", "Testing", 1),
    ]
}

#[derive(Default)]
struct OutlineSeen {
    current: Option<String>,
    followed: Vec<String>,
    reasons: Vec<CurrentReason>,
    tracked: Option<&'static str>,
}

fn outline_harness() -> Harness<'static, OutlineSeen> {
    let headings = headings();
    Harness::new_ui_state(
        move |ui, seen: &mut OutlineSeen| {
            let mut outline = Outline::new("outline", &headings)
                .label("On this page")
                .current(&mut seen.current);
            if let Some(tracked) = seen.tracked {
                outline = outline.tracked(Some(tracked));
            }
            let response = outline.show(ui);
            if let Some(followed) = response.followed {
                seen.followed.push(followed);
            }
            if let Some((_, reason)) = response.current_change {
                seen.reasons.push(reason);
            }
        },
        OutlineSeen::default(),
    )
}

// RC-OUTLINE-1.1, RC-OUTLINE-2.1, RC-OUTLINE-3.1: a named navigation of links; following one
// reports it and makes it current.
#[test]
fn outline_follows_entries() {
    let mut harness = outline_harness();
    harness.run();
    harness.get_by_role_and_label(Role::Navigation, "On this page");
    harness.click(Role::Link, "Model").run();
    assert_eq!(harness.state().followed, ["model"]);
    assert_eq!(harness.state().current.as_deref(), Some("model"));
    assert_eq!(harness.state().reasons, [CurrentReason::Follow]);
    // RC-OUTLINE-5.1: the arrows go on from the entry that was pressed.
    assert!(harness.has_focus(Role::Link, "Model"));
}

// RC-OUTLINE-2.2: a tracked heading becomes current for scroll, and a followed entry holds until
// the reader scrolls.
#[test]
fn outline_tracks_scroll_and_holds_after_follow() {
    let mut harness = outline_harness();
    harness.state_mut().tracked = Some("intro");
    harness.run();
    harness.state_mut().tracked = Some("design");
    harness.run();
    assert_eq!(harness.state().current.as_deref(), Some("design"));
    assert_eq!(
        harness.state().reasons,
        [CurrentReason::Scroll],
        "the baseline is not reported"
    );
    harness.click(Role::Link, "Testing").run();
    harness.state_mut().tracked = Some("model");
    harness.run();
    assert_eq!(
        harness.state().current.as_deref(),
        Some("testing"),
        "tracking is held after a follow"
    );
}

// RC-OUTLINE-4.1: section toggles hide their entries.
#[test]
fn outline_sections_collapse() {
    let mut harness = outline_harness();
    harness.run();
    let toggle = harness.get_by_role_and_label(Role::Button, "Sections in Design");
    assert_eq!(toggle.accesskit_node().data().is_expanded(), Some(true));
    toggle.click();
    harness.run();
    assert!(!harness.shows(Role::Link, "Model"));
    assert_eq!(harness.is_expanded(Role::Link, "Design"), Some(false));
}

// RC-OUTLINE-5.1: one tab stop; Down, End, Left and a typed letter move between entries.
#[test]
fn outline_keys_move_between_entries() {
    let mut harness = outline_harness();
    harness.run();
    harness.focus(Role::Link, "Introduction").run();
    harness.press(Key::ArrowDown).run();
    assert!(harness.has_focus(Role::Link, "Design"));
    harness.press(Key::ArrowLeft).run();
    assert!(!harness.shows(Role::Link, "Model"));
    harness.press(Key::ArrowRight).run();
    harness.press(Key::ArrowRight).run();
    assert!(harness.has_focus(Role::Link, "Model"));
    harness.press(Key::ArrowLeft).run();
    harness.press(Key::ArrowLeft).run();
    assert!(harness.has_focus(Role::Link, "Design"));
    harness.press(Key::End).run();
    assert!(harness.has_focus(Role::Link, "Testing"));
    harness.type_in(Role::Link, "Testing", "i").run();
    assert!(harness.has_focus(Role::Link, "Introduction"));
}

// RC-NAVIGATION-RAIL-2.3: counts cap at 99+ and nothing shows for zero and below.
#[test]
fn rail_counts_cap() {
    assert_eq!(rail_count_text(0), None);
    assert_eq!(rail_count_text(-3), None);
    assert_eq!(rail_count_text(7).as_deref(), Some("7"));
    assert_eq!(rail_count_text(100).as_deref(), Some("99+"));
}

#[derive(Default)]
struct RailSeen {
    collapsed: bool,
    pressed: Vec<String>,
}

fn rail_harness(collapsed: bool) -> Harness<'static, RailSeen> {
    Harness::new_ui_state(
        |ui, seen: &mut RailSeen| {
            let response =
                NavigationRail::new("rail", "Main", &mut seen.collapsed).show(ui, |rail| {
                    rail.section(Some("Mail"), |rail| {
                        let _ = rail.item(RailItem::new("Inbox").count(12).current(true));
                        let _ = rail.item(RailItem::new("Sent"));
                    });
                    let _ = rail.group("Folders", None, |rail| {
                        let _ = rail.item(RailItem::new("Archive"));
                    });
                });
            if let Some(pressed) = response.pressed {
                seen.pressed.push(pressed);
            }
        },
        RailSeen {
            collapsed,
            pressed: Vec::new(),
        },
    )
}

// RC-NAVIGATION-RAIL-1.1, RC-NAVIGATION-RAIL-2.2, RC-NAVIGATION-RAIL-2.5: a named navigation of
// links with counts in their names; groups open to show their links.
#[test]
fn rail_links_and_groups() {
    let mut harness = rail_harness(false);
    harness.run();
    harness.get_by_role_and_label(Role::Navigation, "Main");
    harness.click(Role::Link, "Sent").run();
    assert_eq!(harness.state().pressed, ["Sent"]);
    harness.get_by_role_and_label(Role::Link, "Inbox 12");
    assert!(!harness.shows(Role::Link, "Archive"));
    harness.click(Role::Button, "Folders").run();
    harness.get_by_role_and_label(Role::Link, "Archive");
}

// RC-NAVIGATION-RAIL-1.2, RC-NAVIGATION-RAIL-2.6: the toggle collapses the rail, and pressing a
// group of a collapsed rail expands it and opens the group.
#[test]
fn rail_collapses_and_expands_for_groups() {
    let mut harness = rail_harness(false);
    harness.run();
    harness.click(Role::Button, "Collapse navigation").run();
    assert!(harness.state().collapsed);
    harness.get_by_role_and_label(Role::Button, "Expand navigation");
    harness.click(Role::Button, "Folders").run();
    assert!(!harness.state().collapsed);
    harness.get_by_role_and_label(Role::Link, "Archive");
}

// RC-NAVIGATION-RAIL-1.5: Down and End move between the rail's links and group buttons.
#[test]
fn rail_arrow_keys() {
    let mut harness = rail_harness(false);
    harness.run();
    harness.focus(Role::Link, "Inbox 12").run();
    harness.press(Key::ArrowDown).run();
    assert!(harness.has_focus(Role::Link, "Sent"));
    harness.press(Key::End).run();
    assert!(harness.has_focus(Role::Button, "Folders"));
}

// RC-CAROUSEL-1.2, RC-CAROUSEL-1.5: steps stop at the ends or wrap, and the last page starts at
// count - per page.
#[test]
fn carousel_steps() {
    assert_eq!(carousel_step(0, true, 1, 5, 1, false), 1);
    assert_eq!(carousel_step(4, true, 1, 5, 1, false), 4);
    assert_eq!(carousel_step(4, true, 1, 5, 1, true), 0);
    assert_eq!(carousel_step(0, false, 1, 5, 1, true), 4);
    assert_eq!(carousel_step(2, true, 2, 5, 2, false), 3);
    assert_eq!(carousel_step(0, false, 2, 5, 2, true), 3);
}

// RC-CAROUSEL-1.1 to RC-CAROUSEL-1.3: a named carousel shows one named slide; previous is
// disabled on the first; next and the slide pickers move.
#[test]
fn carousel_moves_between_slides() {
    let mut harness = Harness::new_ui_state(
        |ui, index: &mut usize| {
            let _ = Carousel::new("pictures", "Pictures", 4)
                .index(index)
                .show(ui, |ui, slide| {
                    ui.label(format!("Picture {}", slide + 1));
                });
        },
        0_usize,
    );
    harness.run();
    harness.get_by_role_and_label(Role::Region, "Pictures");
    harness.get_by_role_and_label(Role::Group, "1 of 4");
    assert!(!harness.shows(Role::Group, "2 of 4"));
    assert!(harness.is_disabled(Role::Button, "Previous slide"));
    harness.click(Role::Button, "Next slide").run();
    assert_eq!(*harness.state(), 1);
    harness.get_by_role_and_label(Role::Group, "2 of 4");
    harness.click(Role::Button, "Slide 4").run();
    assert_eq!(*harness.state(), 3);
    assert!(harness.is_disabled(Role::Button, "Next slide"));
}

// RC-CAROUSEL-1.4, RC-CAROUSEL-1.5: two slides a page show together; one slide draws no
// controls.
#[test]
fn carousel_pages_and_single_slide() {
    let mut harness = Harness::new_ui(|ui| {
        let _ = Carousel::new("pairs", "Pairs", 4)
            .slides_per_page(2)
            .show(ui, |ui, slide| {
                ui.label(format!("Item {}", slide + 1));
            });
        let _ = Carousel::new("single", "Single", 1).show(ui, |ui, _| {
            ui.label("Alone");
        });
    });
    harness.run();
    harness.get_by_role_and_label(Role::Group, "1 of 4");
    harness.get_by_role_and_label(Role::Group, "2 of 4");
    assert_eq!(
        harness
            .query_all_by_role_and_label(Role::Button, "Next slide")
            .count(),
        1
    );
}

// RC-CAROUSEL-3.1, RC-CAROUSEL-3.3, RC-CAROUSEL-3.4: rotation shows the next slide each interval, and the button
// stops it.
#[test]
fn carousel_rotates_until_stopped() {
    let mut harness = Harness::new_ui_state(
        |ui, index: &mut usize| {
            let _ = Carousel::new("rotating", "Rotating", 3)
                .index(index)
                .autoplay(true)
                .interval(0.05)
                .show(ui, |ui, slide| {
                    ui.label(format!("Picture {}", slide + 1));
                });
        },
        0_usize,
    );
    // The harness asks for reduced motion, with which rotation starts stopped (RC-CAROUSEL-3.4).
    harness.run_steps(12);
    assert_eq!(*harness.state(), 0);
    harness.get_by_role_and_label(Role::Button, "Start automatic slide show");
    harness
        .ctx
        .all_styles_mut(|style| style.animation_time = 0.1);
    let moved = (0..10).any(|_| {
        harness.step();
        *harness.state() > 0
    });
    assert!(moved, "rotation moved on");
    harness
        .click(Role::Button, "Stop automatic slide show")
        .run_steps(2);
    harness.get_by_role_and_label(Role::Button, "Start automatic slide show");
}

// RC-CAROUSEL-1.4: a carousel in a side panel dragged closed draws at every width down to none.
#[test]
fn carousel_draws_at_any_width() {
    for per_page in [1, 3] {
        let harness = drawn_at_every_width(move |ui| {
            let _ = Carousel::new("narrow", "Narrow", 3)
                .slides_per_page(per_page)
                .show(ui, |ui, _| {
                    ui.label("Slide");
                });
        });
        harness.get_by_role_and_label(Role::Region, "Narrow");
    }
}

// RC-CAROUSEL-3.1: an interval of any length is one the reader never sees end.
#[test]
fn carousel_waits_any_interval() {
    let mut harness = Harness::new_ui_state(
        |ui, index: &mut usize| {
            let _ = Carousel::new("patient", "Patient", 3)
                .index(index)
                .autoplay(true)
                .interval(f64::MAX)
                .show(ui, |ui, _| {
                    ui.label("Slide");
                });
        },
        0_usize,
    );
    // The harness asks for reduced motion, with which rotation starts stopped.
    harness
        .ctx
        .all_styles_mut(|style| style.animation_time = 0.1);
    harness.run_steps(4);
    assert_eq!(*harness.state(), 0);
    harness.get_by_role_and_label(Role::Button, "Stop automatic slide show");
}

/// What a region reported last frame, and the reports of an edge reached.
#[derive(Default)]
struct Region {
    axis: ScrollAxis,
    visibility: ScrollbarVisibility,
    offset: egui::Vec2,
    viewport: Option<egui::Rect>,
    content: egui::Vec2,
    overflow: [bool; 2],
    edges: rusty_components::EdgeDistances,
    top_reached: u32,
    bottom_reached: u32,
}

/// An overlay region 100 by 200 px over a grid of 30 rows of wide labels.
fn region(axis: ScrollAxis, visibility: ScrollbarVisibility) -> Harness<'static, Region> {
    Harness::builder()
        .with_size(egui::vec2(400.0, 300.0))
        .with_step_dt(0.1)
        .build_ui_state(
            |ui, seen: &mut Region| {
                let response = ScrollRegion::new("rows")
                    .axis(seen.axis)
                    .scrollbar(ScrollbarMode::Overlay)
                    .scrollbar_visibility(seen.visibility)
                    .max_height(100.0)
                    .max_width(200.0)
                    .show(ui, |ui| {
                        for row in 0..30 {
                            ui.add(
                                egui::Label::new(format!("Row {row} {}", "wide ".repeat(20)))
                                    .extend()
                                    .selectable(false),
                            );
                        }
                    });
                seen.offset = response.offset;
                seen.viewport = Some(response.viewport);
                seen.content = response.content_size;
                seen.overflow = response.overflow;
                seen.edges = response.edges;
                seen.top_reached += u32::from(response.top_reached);
                seen.bottom_reached += u32::from(response.bottom_reached);
            },
            Region {
                axis,
                visibility,
                ..Region::default()
            },
        )
}

// RC-SCROLL-REGION-1.1, RC-SCROLL-REGION-1.3, RC-SCROLL-REGION-2.2: the axis decides what scrolls;
// the response reports the bounded viewport, the content and the overflow; each thumb is a named
// scroll bar with its orientation and range.
#[test]
fn the_axis_decides_what_scrolls_and_the_thumbs_say_so() {
    let mut both = region(ScrollAxis::Both, ScrollbarVisibility::Auto);
    both.run_steps(2);
    let seen = both.state();
    let viewport = seen.viewport.unwrap_or(egui::Rect::NOTHING);
    assert!((viewport.height() - 100.0).abs() < 0.5, "{viewport:?}");
    assert!(viewport.width() <= 200.5, "{viewport:?}");
    assert!(
        seen.content.y > 400.0 && seen.content.x > 200.0,
        "{:?}",
        seen.content
    );
    assert_eq!(seen.overflow, [true, true]);
    let vertical = both.get_by_role_and_label(Role::ScrollBar, "Scroll vertically");
    assert_eq!(
        vertical.accesskit_node().orientation(),
        Some(egui::accesskit::Orientation::Vertical)
    );
    assert_eq!(vertical.accesskit_node().min_numeric_value(), Some(0.0));
    let range = f64::from((seen.content.y - viewport.height()).round());
    assert_eq!(vertical.accesskit_node().max_numeric_value(), Some(range));
    let horizontal = both.get_by_role_and_label(Role::ScrollBar, "Scroll horizontally");
    assert_eq!(
        horizontal.accesskit_node().orientation(),
        Some(egui::accesskit::Orientation::Horizontal)
    );
    let mut down = region(ScrollAxis::Y, ScrollbarVisibility::Auto);
    down.run_steps(2);
    assert!(!down.shows(Role::ScrollBar, "Scroll horizontally"));
    let mut fixed = region(ScrollAxis::None, ScrollbarVisibility::Auto);
    fixed.run_steps(2);
    assert_eq!(fixed.query_all_by_role(Role::ScrollBar).count(), 0);
}

// RC-SCROLL-REGION-2.3, RC-SCROLL-REGION-4.1, RC-SCROLL-REGION-4.3: a focused thumb steps 40 px
// per arrow, a viewport per page and to the ends with Home and End; the edges report how far the
// content reaches past them, capped at 64, and each end reached reports once.
#[test]
fn a_thumb_steps_by_keys_and_the_edges_follow() {
    let mut harness = region(ScrollAxis::Y, ScrollbarVisibility::Auto);
    harness.run_steps(2);
    assert_eq!(harness.state().edges.top, 0);
    assert_eq!(harness.state().edges.bottom, 64);
    harness.focus(Role::ScrollBar, "Scroll vertically").run();
    let at = |harness: &Harness<'_, Region>| harness.state().offset.y;
    harness.press(Key::ArrowDown).run_steps(2);
    assert!((at(&harness) - 40.0).abs() < 0.5, "{}", at(&harness));
    assert_eq!(harness.state().edges.top, 40);
    harness.press(Key::PageDown).run_steps(2);
    assert!((at(&harness) - 140.0).abs() < 0.5, "{}", at(&harness));
    assert_eq!(harness.state().edges.top, 64);
    harness.press(Key::ArrowUp).run_steps(2);
    assert!((at(&harness) - 100.0).abs() < 0.5, "{}", at(&harness));
    harness.press(Key::End).run_steps(2);
    assert_eq!(harness.state().edges.bottom, 0);
    harness.press(Key::Home).run_steps(2);
    assert!(at(&harness).abs() < 0.5);
    harness.press(Key::Home).run_steps(2);
    assert_eq!(
        (harness.state().top_reached, harness.state().bottom_reached),
        (1, 1),
        "each end reached reports once"
    );
}

// RC-SCROLL-REGION-2.8: `Scroll` shows the thumbs from a scroll until the hide delay passes.
#[test]
fn scroll_visibility_shows_the_thumbs_while_scrolling() {
    let mut harness = region(ScrollAxis::Y, ScrollbarVisibility::Scroll);
    harness.run_steps(2);
    assert_eq!(harness.query_all_by_role(Role::ScrollBar).count(), 0);
    harness.event(egui::Event::PointerMoved(egui::pos2(50.0, 50.0)));
    harness.event(wheel_event(egui::vec2(0.0, -40.0)));
    harness.run_steps(2);
    harness.get_by_role_and_label(Role::ScrollBar, "Scroll vertically");
    harness.run_steps(10);
    assert_eq!(harness.query_all_by_role(Role::ScrollBar).count(), 0);
    let mut always = region(ScrollAxis::Y, ScrollbarVisibility::Always);
    always.run_steps(2);
    always.get_by_role_and_label(Role::ScrollBar, "Scroll vertically");
}

// RC-SCROLL-REGION-2.9: a press on the track below the thumb pages down.
#[test]
fn a_press_on_the_track_pages_toward_it() {
    let mut harness = region(ScrollAxis::Y, ScrollbarVisibility::Auto);
    harness.run_steps(2);
    let thumb = harness.rect_of(Role::ScrollBar, "Scroll vertically");
    let viewport = harness.state().viewport.unwrap_or(egui::Rect::NOTHING);
    let below = egui::pos2(thumb.center().x, viewport.bottom() - 4.0);
    assert!(below.y > thumb.bottom(), "{thumb:?}");
    harness.event(egui::Event::PointerMoved(below));
    // The pointer rests first, so the release flings nothing.
    harness.run_steps(10);
    for pressed in [true, false] {
        harness.event(primary(below, pressed));
        harness.run();
    }
    harness.run_steps(2);
    assert!(
        (harness.state().offset.y - 100.0).abs() < 0.5,
        "{}",
        harness.state().offset.y
    );
}

// RC-OUTLINE-1.2, RC-OUTLINE-1.3: a heading nests under the nearest lower level before it, a
// skipped level one step deeper; numbered entries start with their number.
#[test]
fn outline_nests_and_numbers_its_entries() {
    let headings = vec![
        OutlineHeading::new("intro", "Introduction", 2),
        OutlineHeading::new("deep", "Deep", 4),
        OutlineHeading::new("next", "Next", 2),
    ];
    let mut harness = Harness::new_ui(move |ui| {
        let _ = Outline::new("numbered", &headings)
            .numbered(NumberOptions::default())
            .show(ui);
    });
    harness.run();
    let x = |label: &str| {
        harness
            .query_all_by_role(Role::Link)
            .find(|link| {
                link.accesskit_node()
                    .label()
                    .is_some_and(|name| name.ends_with(label))
            })
            .map_or(f32::NAN, |link| link.rect().left())
    };
    assert!(
        x("Deep") > x("Introduction"),
        "a skipped level nests under the heading before it"
    );
    assert!(
        (x("Next") - x("Introduction")).abs() < 0.5,
        "both are top entries"
    );
    let painted = |text: &str| {
        harness.output().shapes.iter().any(|clipped| {
            matches!(&clipped.shape, egui::Shape::Text(shape) if shape.galley.text() == text)
        })
    };
    assert!(painted("1") && painted("1.1") && painted("2"));
}

// RC-OUTLINE-1.4: a loading outline is busy; with no headings it shows its loading state, its
// empty text, or nothing.
#[test]
fn outline_loading_and_empty() {
    let mut harness = Harness::new_ui_state(
        |ui, (loading, empty): &mut (bool, bool)| {
            let mut outline = Outline::new("empty", &[]).loading(*loading);
            if *empty {
                outline = outline.empty_text("No headings yet");
            }
            let _ = outline.show(ui);
        },
        (true, true),
    );
    harness.run_steps(2);
    assert!(
        harness
            .query_all(egui_kittest::kittest::By::new().predicate(marked_busy))
            .next()
            .is_some()
    );
    assert!(!harness.shows_label("No headings yet"));
    *harness.state_mut() = (false, true);
    harness.run_steps(2);
    harness.get_by_label("No headings yet");
    *harness.state_mut() = (false, false);
    harness.run_steps(2);
    assert!(!harness.shows_label("No headings yet"));
}

fn marked_busy(node: &egui_kittest::kittest::AccessKitNode<'_>) -> bool {
    node.is_busy()
}

// RC-OUTLINE-4.2: `collapse_below_level` starts those sections collapsed, and a toggle reports
// every expanded entry.
#[test]
fn outline_collapses_below_a_level_and_reports_toggles() {
    let headings = headings();
    let mut harness = Harness::new_ui_state(
        move |ui, expanded: &mut Vec<Vec<String>>| {
            let response = Outline::new("collapsed", &headings)
                .collapse_below_level(2)
                .show(ui);
            expanded.extend(response.expanded_change);
        },
        Vec::new(),
    );
    harness.run();
    let toggle = harness.get_by_role_and_label(Role::Button, "Sections in Model");
    assert_eq!(toggle.accesskit_node().data().is_expanded(), Some(false));
    assert!(!harness.shows_label("Views"));
    toggle.click();
    harness.run();
    harness.get_by_role_and_label(Role::Link, "Views");
    assert_eq!(
        harness
            .state()
            .last()
            .map(|ids| ids.contains(&"model".to_owned())),
        Some(true)
    );
}

/// A rail whose expanded width the reader can drag, starting at `width`.
fn resizable_rail(width: f32) -> Harness<'static, (bool, f32)> {
    Harness::new_ui_state(
        |ui, (collapsed, width): &mut (bool, f32)| {
            let _ = NavigationRail::new("rail", "Main", collapsed)
                .resizable(width)
                .show(ui, |rail| {
                    let _ = rail.item(RailItem::new("Inbox"));
                });
        },
        (false, width),
    )
}

// RC-NAVIGATION-RAIL-1.3: a resizable rail ends in a handle named "Resize navigation" that keeps
// its width between 180 and 400.
#[test]
fn rail_resize_handle_bounds_the_width() {
    let mut harness = resizable_rail(100.0);
    harness.run();
    assert!(
        (harness.state().1 - 180.0).abs() < 0.01,
        "{}",
        harness.state().1
    );
    harness.focus_label("Resize navigation").run();
    harness.press(Key::End).run();
    assert!(
        (harness.state().1 - 400.0).abs() < 0.01,
        "{}",
        harness.state().1
    );
    harness.press(Key::Home).run();
    assert!(
        (harness.state().1 - 180.0).abs() < 0.01,
        "{}",
        harness.state().1
    );
}

/// The text the frame painted.
fn painted_words<S>(harness: &Harness<'_, S>) -> Vec<String> {
    harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| {
            if let egui::Shape::Text(text) = &clipped.shape {
                Some(text.galley.text().to_owned())
            } else {
                None
            }
        })
        .collect()
}

// RC-NAVIGATION-RAIL-2.1: a section's title is drawn in capitals while expanded and hidden while
// collapsed; its links stand 2 px apart.
#[test]
fn rail_section_titles() {
    let mut harness = rail_harness(false);
    harness.run();
    assert!(painted_words(&harness).iter().any(|word| word == "MAIL"));
    let inbox = harness.rect_of(Role::Link, "Inbox 12");
    let sent = harness.rect_of(Role::Link, "Sent");
    assert!(
        (sent.top() - inbox.bottom() - 2.0).abs() < 0.5,
        "{inbox:?} {sent:?}"
    );
    let mut harness = rail_harness(true);
    harness.run();
    assert!(!painted_words(&harness).iter().any(|word| word == "MAIL"));
}

// RC-NAVIGATION-RAIL-2.4: collapsed, a link draws no label, an item without an icon shows its
// initials, and hovering it shows its label in a tooltip.
#[test]
fn rail_collapsed_links_show_initials_and_tooltips() {
    let mut harness = rail_harness(true);
    harness.run();
    let words = painted_words(&harness);
    assert!(!words.iter().any(|word| word == "Sent"), "{words:?}");
    assert!(words.iter().any(|word| word == "SE"), "{words:?}");
    harness.get_by_role_and_label(Role::Link, "Sent").hover();
    harness.run();
    assert!(painted_words(&harness).iter().any(|word| word == "Sent"));
}

// RC-NAVIGATION-RAIL-3.1: the current link is the current page, and the group buttons and the
// toggle report whether they are expanded.
#[test]
fn rail_reports_current_and_expanded() {
    let mut harness = rail_harness(false);
    harness.run();
    let current = |label: &str| {
        harness
            .get_by_role_and_label(Role::Link, label)
            .accesskit_node()
            .data()
            .aria_current()
    };
    assert_eq!(
        current("Inbox 12"),
        Some(egui::accesskit::AriaCurrent::Page)
    );
    assert_eq!(current("Sent"), None);
    let expanded =
        |harness: &Harness<'_, RailSeen>, label: &str| harness.is_expanded(Role::Button, label);
    assert_eq!(expanded(&harness, "Folders"), Some(false));
    assert_eq!(expanded(&harness, "Collapse navigation"), Some(true));
    harness.click(Role::Button, "Folders").run();
    assert_eq!(expanded(&harness, "Folders"), Some(true));
}

/// What a 200 by 100 px region over 30 rows draws: its viewport, and the width its content had.
#[derive(Default)]
struct Drawn {
    viewport: Option<egui::Rect>,
    content_width: f32,
}

fn rows_region(mode: ScrollbarMode, overview: bool, fades: bool) -> Harness<'static, Drawn> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(400.0, 300.0))
        .build_ui_state(
            move |ui, drawn: &mut Drawn| {
                let mut region = ScrollRegion::new("rows")
                    .scrollbar(mode)
                    .edge_fades(fades)
                    .max_height(100.0)
                    .max_width(200.0);
                if overview {
                    region = region.overview_layer(
                        "marks",
                        [OverviewMarker::new(
                            0.0,
                            200.0,
                            Color32::from_rgb(200, 40, 40),
                        )],
                    );
                }
                let response = region.show(ui, |ui| {
                    drawn.content_width = ui.available_width();
                    for row in 0..30 {
                        ui.add(egui::Label::new(format!("Row {row}")).selectable(false));
                    }
                });
                drawn.viewport = Some(response.viewport);
            },
            Drawn::default(),
        );
    harness.run();
    harness
}

// RC-SCROLL-REGION-1.2: `Native` leaves the bars to egui; `Overlay` draws its own thin bars, named
// scroll bars, over the content, which keeps the viewport's whole width.
#[test]
fn overlay_bars_take_no_room() {
    // The overlay's own vertical bar: an 8 px track 2 px in from the viewport's end.
    let thin_bars = |harness: &Harness<'_, Drawn>| {
        let viewport = harness.state().viewport.unwrap_or(egui::Rect::NOTHING);
        harness
            .query_all_by_role(Role::ScrollBar)
            .filter(|node| {
                node.accesskit_node().bounding_box().is_some_and(|rect| {
                    (rect.width() - 8.0).abs() < 0.01
                        && (f64::from(viewport.right()) - 2.0 - rect.x1).abs() < 0.01
                })
            })
            .count()
    };
    assert_eq!(
        thin_bars(&rows_region(ScrollbarMode::Native, false, false)),
        0
    );
    let overlay = rows_region(ScrollbarMode::Overlay, false, false);
    assert_eq!(thin_bars(&overlay), 1);
    let content = overlay.state().content_width;
    let view = overlay.state().viewport.map_or(0.0, |rect| rect.width());
    assert!((content - view).abs() < 0.5, "{content} in {view}");
}

// RC-SCROLL-REGION-3.1: overview markers draw beside the vertical bar at half opacity, 6 px wide
// against the edge with native bars and 8 px wide, inset 2 px, with overlay bars.
#[test]
fn overview_strip_sits_beside_the_bar() {
    let color = Color32::from_rgb(200, 40, 40).gamma_multiply(0.5);
    for (mode, width, inset) in [
        (ScrollbarMode::Native, 6.0, 0.0),
        (ScrollbarMode::Overlay, 8.0, 2.0),
    ] {
        let harness = rows_region(mode, true, false);
        let viewport = harness.state().viewport.unwrap_or(egui::Rect::NOTHING);
        let strip = fills_in(&harness, color);
        assert!(
            strip
                .first()
                .is_some_and(|rect| (rect.width() - width).abs() < 0.01
                    && (viewport.right() - inset - rect.right()).abs() < 0.01
                    && (rect.top() - viewport.top()).abs() < 0.01),
            "{mode:?}: {strip:?} in {viewport:?}"
        );
    }
}

/// The edge fades of the last pass, meshes shaded in a tint of the text color: each one's depth,
/// and whether it is at the top.
fn fades(harness: &Harness<'_, Drawn>) -> Vec<(bool, f32)> {
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let shade = rusty_components::Theme::mix(Color32::TRANSPARENT, theme.text(), theme.tokens.tint);
    let viewport = harness.state().viewport.unwrap_or(egui::Rect::NOTHING);
    harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| {
            if let egui::Shape::Mesh(mesh) = &clipped.shape
                && mesh.vertices.iter().any(|vertex| vertex.color == shade)
            {
                let bounds = mesh.calc_bounds();
                Some((
                    (bounds.top() - viewport.top()).abs() < 0.01,
                    bounds.height(),
                ))
            } else {
                None
            }
        })
        .collect()
}

// RC-SCROLL-REGION-4.6: edge fades, in a tint of the text color, shade only the edges the content
// reaches past, 8 px deep at most.
#[test]
fn edge_fades_shade_the_edges_with_more_content() {
    let mut harness = rows_region(ScrollbarMode::Overlay, false, true);
    // At the top only the bottom edge has more content.
    assert_eq!(fades(&harness), [(false, 8.0)]);
    let region = harness.state().viewport.unwrap_or(egui::Rect::NOTHING);
    harness.hover_at(region.center());
    harness.event(wheel_event(egui::vec2(0.0, -60.0)));
    harness.run();
    let both = fades(&harness);
    assert!(
        both.contains(&(true, 8.0)) && both.contains(&(false, 8.0)),
        "{both:?}"
    );

    let plain = rows_region(ScrollbarMode::Overlay, false, false);
    assert_eq!(fades(&plain), Vec::<(bool, f32)>::new());
}

/// A four-slide carousel whose slides each hold a button, recording the slides it drew.
fn mounted(
    mount: rusty_components::MountSlides,
) -> Harness<'static, (usize, std::collections::BTreeSet<usize>)> {
    let mut harness = Harness::new_ui_state(
        move |ui, (index, drawn): &mut (usize, std::collections::BTreeSet<usize>)| {
            let _ = Carousel::new("pictures", "Pictures", 4)
                .index(index)
                .mount_slides(mount)
                .show(ui, |ui, slide| {
                    drawn.insert(slide);
                    let _open = ui.button(format!("Open {}", slide + 1));
                });
        },
        (0_usize, std::collections::BTreeSet::new()),
    );
    harness.run();
    harness
}

// RC-CAROUSEL-1.6: visited slides are drawn only once shown; by default every slide is.
#[test]
fn visited_slides_mount_once_shown() {
    let all = mounted(rusty_components::MountSlides::All);
    assert_eq!(
        all.state().1,
        std::collections::BTreeSet::from([0, 1, 2, 3])
    );
    let mut visited = mounted(rusty_components::MountSlides::Visited);
    assert_eq!(visited.state().1, std::collections::BTreeSet::from([0]));
    visited.click(Role::Button, "Next slide").run();
    assert_eq!(visited.state().1, std::collections::BTreeSet::from([0, 1]));
}

// RC-CAROUSEL-2.1, RC-CAROUSEL-2.2: with focus inside, the arrows turn the page, and focus in
// the slides moves to the newly shown slide.
#[test]
fn arrows_inside_turn_the_page_and_carry_focus() {
    let mut harness = mounted(rusty_components::MountSlides::All);
    harness.focus(Role::Button, "Open 1").run();
    harness.press(Key::ArrowRight).run();
    assert_eq!(harness.state().0, 1);
    assert!(
        harness.has_focus(Role::Group, "2 of 4"),
        "focus stays with the shown slide"
    );
    harness.press(Key::ArrowLeft).run();
    assert_eq!(harness.state().0, 0);
    // Outside the carousel the arrows turn nothing.
    let mut outside = Harness::new_ui_state(
        |ui, index: &mut usize| {
            let _elsewhere = ui.button("Elsewhere");
            let _ = Carousel::new("pictures", "Pictures", 4)
                .index(index)
                .show(ui, |ui, slide| {
                    ui.label(format!("Picture {}", slide + 1));
                });
        },
        0_usize,
    );
    outside.run();
    outside.focus(Role::Button, "Elsewhere").run();
    outside.press(Key::ArrowRight).run();
    assert_eq!(*outside.state(), 0);
}

// RC-OUTLINE-1.1, RC-OUTLINE-5.1: with nobody listening, the entries out of view that Tab does not
// stop at only take their room.
#[test]
fn an_outline_draws_the_entries_in_view() {
    let headings: Vec<OutlineHeading> = (0..200)
        .map(|n| {
            OutlineHeading::new(
                format!("h{n}"),
                format!("Part {n}"),
                1 + u8::from(n % 50 > 0),
            )
        })
        .collect();
    let drawn = |heard: bool| {
        let ctx = egui::Context::default();
        if heard {
            ctx.enable_accesskit();
        }
        let mut height = 0.0;
        for _ in 0..4 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(300.0, 200.0),
                )),
                ..egui::RawInput::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                let area = egui::ScrollArea::vertical().show(ui, |ui| {
                    let _ = Outline::new("outline", &headings).show(ui);
                });
                height = area.content_size.y;
            });
            out.textures_delta.clear();
        }
        let widgets = ctx.viewport(|viewport| {
            let layers = viewport.prev_pass.widgets.layers();
            layers.map(|(_, widgets)| widgets.len()).sum::<usize>()
        });
        (height, widgets)
    };
    let (height, few) = drawn(false);
    let (full_height, all) = drawn(true);
    assert!(
        (height - full_height).abs() < 0.5,
        "{height} for {full_height}"
    );
    assert!(height > 200.0 * 20.0, "{height}");
    assert!(all > 400, "a reader meets every entry: {all}");
    assert!(few < all / 4, "{few} of {all} widgets");
}

/// How high `show` draws after `space` px of a page 700 px high that scrolls, and in a box of
/// `height` there.
fn height_on_a_page(space: f32, height: Option<f32>, show: fn(&mut egui::Ui)) -> f32 {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(900.0, 700.0))
        .build_ui_state(
            move |ui, drawn: &mut f32| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.add_space(space);
                    let shown = egui::Frame::new().inner_margin(8.0).show(ui, |ui| {
                        if let Some(height) = height {
                            ui.allocate_ui(egui::vec2(400.0, height), show);
                        } else {
                            show(ui);
                        }
                    });
                    *drawn = shown.response.rect.height();
                });
            },
            0.0,
        );
    harness.run_steps(4);
    *harness.state()
}

fn page_rows() -> Vec<String> {
    (0..10).map(|row| format!("Row {row}")).collect()
}

fn check_height_on_a_page(what: &str, show: fn(&mut egui::Ui)) {
    let top = height_on_a_page(0.0, None, show);
    assert!(top > 200.0, "{what}: ten rows are {top} px high");
    for space in [500.0, 1200.0] {
        let drawn = height_on_a_page(space, None, show);
        assert_eq!(drawn, top, "{what} after {space} px");
    }
    let boxed = height_on_a_page(1200.0, Some(150.0), show);
    assert!(boxed <= 170.0, "{what} in a box 150 px high: {boxed}");
}

// RC-LIST-ROW-3.6, RC-TREE-4.5: a list and a tree on a page that scrolls take their own height
// wherever they start; a box with a height of its own still bounds them.
#[test]
fn a_list_and_a_tree_keep_their_height_down_a_page() {
    check_height_on_a_page("list", |ui| {
        let entries: Vec<ListViewEntry> = page_rows()
            .into_iter()
            .map(|name| ListViewItem::new(name.clone(), name).into())
            .collect();
        ListView::new("list").show(ui, &entries, &mut BTreeSet::new(), |_, _| {});
    });
    check_height_on_a_page("tree", |ui| {
        let nodes: Vec<TreeNode> = page_rows()
            .into_iter()
            .map(|name| TreeNode::new(name.clone(), name))
            .collect();
        Tree::new("tree", "Rows").show(ui, &nodes, &mut TreeState::default(), |_, _| {});
    });
}

// RC-LIST-ROW-3.6: past what shows of the page a list scrolls inside.
#[test]
fn a_long_list_down_a_page_takes_what_shows() {
    let drawn = height_on_a_page(1200.0, None, |ui| {
        let entries: Vec<ListViewEntry> = (0..400)
            .map(|row| ListViewItem::new(format!("{row}"), format!("Row {row}")).into())
            .collect();
        ListView::new("list").show(ui, &entries, &mut BTreeSet::new(), |_, _| {});
    });
    assert!((600.0..=716.0).contains(&drawn), "{drawn}");
}

// RC-TABLE-7.2, RC-RELATION-MATRIX-1.1: so do a table and a matrix.
#[cfg(feature = "data-views")]
#[test]
fn a_table_and_a_matrix_keep_their_height_down_a_page() {
    use rusty_components::{MatrixItem, RelationMatrix, Table, TableColumn, TableState};

    check_height_on_a_page("table", |ui| {
        let columns = [TableColumn::new("name", "Name", |row: &String| {
            row.as_str().into()
        })];
        Table::new("Rows", &page_rows(), &columns, Clone::clone)
            .show(ui, &mut TableState::default());
    });
    check_height_on_a_page("matrix", |ui| {
        let rows: Vec<MatrixItem> = page_rows()
            .into_iter()
            .map(|name| MatrixItem::new(name.clone(), name))
            .collect();
        RelationMatrix::new("Coverage", &rows, &rows, &[]).show(ui);
    });
}

// RC-SCROLL-REGION-4.3, RC-SCROLL-REGION-4.4: a region that follows added content down was never
// away from its end, so it reports no end reached; a reader who scrolls back to it does.
#[test]
fn content_added_at_the_end_is_no_end_reached() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(400.0, 300.0))
        .build_ui_state(
            |ui, (rows, reached, offset): &mut (usize, u32, f32)| {
                let response = ScrollRegion::new("log")
                    .stick_to_bottom(true)
                    .max_height(100.0)
                    .show(ui, |ui| {
                        for row in 0..*rows {
                            ui.label(format!("Row {row}"));
                        }
                    });
                *reached += u32::from(response.bottom_reached);
                *offset = response.offset.y;
            },
            (5, 0, 0.0),
        );
    harness.run_steps(3);
    let mut offset = harness.state().2;
    for rows in [20, 30, 31, 60] {
        harness.state_mut().0 = rows;
        harness.run_steps(4);
        assert!(harness.state().2 > offset, "{rows} rows are followed");
        offset = harness.state().2;
        assert_eq!(harness.state().1, 0, "{rows} rows");
    }
    let middle = harness.get_by_label("Row 59").rect().center();
    harness.event(egui::Event::PointerMoved(middle));
    harness.event(wheel_event(egui::vec2(0.0, 60.0)));
    harness.run_steps(20);
    assert!(harness.state().2 < offset);
    harness.event(wheel_event(egui::vec2(0.0, -90.0)));
    harness.run_steps(20);
    assert_eq!(harness.state().1, 1);
}

// RC-CAROUSEL-1.1: the tallest slide sets the height, whichever shows.
#[test]
fn the_tallest_slide_sets_a_carousels_height() {
    let mut harness = Harness::new_ui_state(
        |ui, index: &mut usize| {
            let _ = Carousel::new("heights", "Pictures", 2)
                .index(index)
                .show(ui, |ui, slide| {
                    ui.allocate_space(egui::vec2(80.0, if slide == 0 { 40.0 } else { 160.0 }));
                });
            ui.label("Below");
        },
        0_usize,
    );
    harness.run();
    let low = harness.rect_of_label("Below").top();
    assert!(low >= 160.0, "{low}");
    harness.click(Role::Button, "Next slide").run();
    assert_eq!(harness.rect_of_label("Below").top(), low);
}

// RC-OUTLINE-5.1: typed letters find an entry whatever its accents, its first letter's too.
#[test]
fn typing_in_an_outline_ignores_accents() {
    let headings = ["Alps", "Évora", "Trip"].map(|name| OutlineHeading::new(name, name, 1));
    let mut harness = Harness::new_ui(move |ui| {
        let _ = Outline::new("places", &headings).show(ui);
    });
    harness.run();
    harness.focus(Role::Link, "Alps").run();
    harness.type_in(Role::Link, "Alps", "e").run();
    assert!(harness.has_focus(Role::Link, "Évora"));
}

// RC-OUTLINE-2.2: a key pressed outside the outline, as one that scrolls the page, ends the hold of
// a followed entry; one that moves along the outline does not.
#[test]
fn a_key_outside_the_outline_ends_the_hold() {
    let mut harness = outline_harness();
    harness.state_mut().tracked = Some("intro");
    harness.run();
    harness.click(Role::Link, "Testing").run();
    harness.press(Key::ArrowUp).run();
    harness.state_mut().tracked = Some("design");
    harness.run();
    assert_eq!(harness.state().current.as_deref(), Some("testing"));
    harness.ctx.memory_mut(|memory| {
        if let Some(focused) = memory.focused() {
            memory.surrender_focus(focused);
        }
    });
    harness.run();
    harness.press(Key::PageDown).run();
    harness.state_mut().tracked = Some("model");
    harness.run();
    assert_eq!(harness.state().current.as_deref(), Some("model"));
}

// RC-OUTLINE-1.1: entries follow each other without a gap, each a line of 13 px text in 3 px of
// padding.
#[test]
fn outline_entries_stand_a_line_apart() {
    let mut harness = outline_harness();
    harness.run();
    let tops: Vec<f32> = ["Introduction", "Design", "Model", "Views", "Testing"]
        .iter()
        .map(|label| {
            super::drawing::painted_text(&harness, label)
                .rect
                .center()
                .y
        })
        .collect();
    for pair in tops.windows(2) {
        assert!((pair[1] - pair[0] - 24.0).abs() < 1.0, "{tops:?}");
    }
}

/// A four-slide carousel with a button on each slide, beside a text field. The host keeps its
/// own `index` when `holds`.
fn swiped(holds: bool) -> Harness<'static, (usize, Option<usize>, String)> {
    let mut harness = Harness::new_ui_state(
        move |ui, (index, changed, text): &mut (usize, Option<usize>, String)| {
            let mut shown = *index;
            let out = Carousel::new("pictures", "Pictures", 4)
                .index(&mut shown)
                .swiping(true)
                .show(ui, |ui, slide| {
                    ui.set_min_height(120.0);
                    let _open = ui.button(format!("Open {}", slide + 1));
                });
            *changed = out.changed.or(*changed);
            if !holds {
                *index = shown;
            }
            let name = ui.label("Note");
            ui.text_edit_singleline(text).labelled_by(name.id);
        },
        (0, None, String::new()),
    );
    harness.run();
    harness
}

// RC-CAROUSEL-2.2: a swipe takes the focus of the slide it leaves to the slide it shows.
#[test]
fn a_swipe_carries_the_focus() {
    let mut harness = swiped(false);
    harness.focus(Role::Button, "Open 1").run();
    let from = harness.rect_of(Role::Group, "1 of 4").right_bottom() - egui::vec2(12.0, 12.0);
    super::support::drag(&mut harness, from, from - egui::vec2(200.0, 0.0), 10);
    assert_eq!(harness.state().0, 1);
    assert!(harness.has_focus(Role::Group, "2 of 4"));
}

// RC-CAROUSEL-2.2: a page turn the host refuses owes no focus later.
#[test]
fn a_refused_page_turn_takes_no_focus_later() {
    let mut harness = swiped(true);
    harness.focus(Role::Button, "Open 1").run();
    harness.press(Key::ArrowRight).run();
    assert_eq!(harness.state().1, Some(1), "the turn is reported");
    assert!(harness.shows(Role::Group, "1 of 4"), "and refused");
    harness.get_by_role(Role::TextInput).focus();
    harness.run();
    harness.state_mut().0 = 1;
    harness.run();
    assert!(harness.shows(Role::Group, "2 of 4"));
    assert!(harness.get_by_role(Role::TextInput).is_focused());
}

// RC-CAROUSEL-1.1, RC-CAROUSEL-1.3, RC-CAROUSEL-3.1: a slide's content stands in the slide, the slide in the
// polite live region, so a move is announced; the current picker is current, not pressed.
#[test]
fn a_slide_stands_in_the_live_viewport() {
    let mut harness = swiped(false);
    for slide in 1..=2 {
        let mut chain = Vec::new();
        let (open, dot) = (format!("Open {slide}"), format!("Slide {slide}"));
        let mut node = Some(
            harness
                .get_by_role_and_label(Role::Button, &open)
                .accesskit_node(),
        );
        while let Some(at) = node {
            if at.role() == Role::Group {
                chain.push((at.label(), at.live()));
            }
            node = at.parent();
        }
        let polite = egui::accesskit::Live::Polite;
        assert_eq!(chain.len(), 2, "{chain:?}");
        assert_eq!(chain[0].0, Some(format!("{slide} of 4")));
        assert_eq!(chain[1], (None, polite));
        let picker = harness.get_by_role_and_label(Role::Button, &dot);
        assert_eq!(picker.accesskit_node().toggled(), None);
        harness.click(Role::Button, "Next slide").run();
    }
}

// RC-OUTLINE-4.2: a toggle is forgotten with its heading: one that comes back starts as
// `collapse_below_level` says.
#[test]
fn an_outline_forgets_the_toggle_of_a_heading_that_left() {
    let mut harness = Harness::new_ui_state(
        |ui, there: &mut bool| {
            let mut headings = headings();
            headings.retain(|heading| *there || heading.id != "model" && heading.id != "views");
            let _ = Outline::new("forgetful", &headings)
                .collapse_below_level(2)
                .show(ui);
        },
        true,
    );
    harness.run();
    harness.click(Role::Button, "Sections in Model").run();
    assert!(harness.shows_label("Views"));
    *harness.state_mut() = false;
    harness.run();
    assert!(!harness.shows_label("Model"));
    *harness.state_mut() = true;
    harness.run();
    assert_eq!(
        harness.is_expanded(Role::Button, "Sections in Model"),
        Some(false)
    );
    assert!(!harness.shows_label("Views"));
}

// RC-OUTLINE-1.2, RC-OUTLINE-1.3: each level stands 14 px further in, its number muted before it.
#[test]
fn an_outline_steps_14_px_a_level_with_muted_numbers() {
    let mut harness = Harness::new_ui(|ui| {
        let _ = Outline::new("steps", &headings())
            .numbered(NumberOptions::default())
            .show(ui);
    });
    harness.run();
    let muted = rusty_theme::Theme::of_ctx(&harness.ctx).muted();
    let numbers =
        ["2", "2.1", "2.1.1"].map(|number| crate::drawing::painted_text(&harness, number));
    for pair in numbers.windows(2) {
        let step = pair[1].rect.left() - pair[0].rect.left();
        assert!((step - 14.0).abs() < 0.5, "{step}");
    }
    for number in &numbers {
        assert_eq!(number.color, muted, "{}", number.text);
    }
}
