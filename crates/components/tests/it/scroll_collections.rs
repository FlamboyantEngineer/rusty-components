//! Behaviour of scroll regions, outlines, navigation rails and carousels, driven through their
//! accessibility tree.

use std::collections::BTreeMap;

use egui::{Color32, Key, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    Carousel, CurrentReason, NavigationRail, NumberOptions, NumberStyle, Outline, OutlineHeading,
    OverviewMarker, RailItem, ScrollAxis, ScrollRegion, ScrollbarMode, ScrollbarVisibility,
    carousel_step, format_outline_number, overview_segments, rail_count_text, scroll_spy,
};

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
    harness.key_press(Key::End);
    harness.run();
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
    harness.get_by_role_and_label(Role::Link, "Model").click();
    harness.run();
    assert_eq!(harness.state().followed, ["model"]);
    assert_eq!(harness.state().current.as_deref(), Some("model"));
    assert_eq!(harness.state().reasons, [CurrentReason::Follow]);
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
    harness.get_by_role_and_label(Role::Link, "Testing").click();
    harness.run();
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
    assert!(
        harness
            .query_by_role_and_label(Role::Link, "Model")
            .is_none()
    );
    assert_eq!(
        harness
            .get_by_role_and_label(Role::Link, "Design")
            .accesskit_node()
            .data()
            .is_expanded(),
        Some(false)
    );
}

// RC-OUTLINE-5.1: one tab stop; Down, End, Left and a typed letter move between entries.
#[test]
fn outline_keys_move_between_entries() {
    let mut harness = outline_harness();
    harness.run();
    harness
        .get_by_role_and_label(Role::Link, "Introduction")
        .focus();
    harness.run();
    harness.key_press(Key::ArrowDown);
    harness.run();
    assert!(
        harness
            .get_by_role_and_label(Role::Link, "Design")
            .is_focused()
    );
    harness.key_press(Key::ArrowLeft);
    harness.run();
    assert!(
        harness
            .query_by_role_and_label(Role::Link, "Model")
            .is_none()
    );
    harness.key_press(Key::ArrowRight);
    harness.run();
    harness.key_press(Key::ArrowRight);
    harness.run();
    assert!(
        harness
            .get_by_role_and_label(Role::Link, "Model")
            .is_focused()
    );
    harness.key_press(Key::ArrowLeft);
    harness.run();
    harness.key_press(Key::ArrowLeft);
    harness.run();
    assert!(
        harness
            .get_by_role_and_label(Role::Link, "Design")
            .is_focused()
    );
    harness.key_press(Key::End);
    harness.run();
    assert!(
        harness
            .get_by_role_and_label(Role::Link, "Testing")
            .is_focused()
    );
    harness
        .get_by_role_and_label(Role::Link, "Testing")
        .type_text("i");
    harness.run();
    assert!(
        harness
            .get_by_role_and_label(Role::Link, "Introduction")
            .is_focused()
    );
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
    harness.get_by_role_and_label(Role::Link, "Sent").click();
    harness.run();
    assert_eq!(harness.state().pressed, ["Sent"]);
    harness.get_by_role_and_label(Role::Link, "Inbox 12");
    assert!(
        harness
            .query_by_role_and_label(Role::Link, "Archive")
            .is_none()
    );
    harness
        .get_by_role_and_label(Role::Button, "Folders")
        .click();
    harness.run();
    harness.get_by_role_and_label(Role::Link, "Archive");
}

// RC-NAVIGATION-RAIL-1.2, RC-NAVIGATION-RAIL-2.6: the toggle collapses the rail, and pressing a
// group of a collapsed rail expands it and opens the group.
#[test]
fn rail_collapses_and_expands_for_groups() {
    let mut harness = rail_harness(false);
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Collapse navigation")
        .click();
    harness.run();
    assert!(harness.state().collapsed);
    harness.get_by_role_and_label(Role::Button, "Expand navigation");
    harness
        .get_by_role_and_label(Role::Button, "Folders")
        .click();
    harness.run();
    assert!(!harness.state().collapsed);
    harness.get_by_role_and_label(Role::Link, "Archive");
}

// RC-NAVIGATION-RAIL-1.5: Down and End move between the rail's links and group buttons.
#[test]
fn rail_arrow_keys() {
    let mut harness = rail_harness(false);
    harness.run();
    harness
        .get_by_role_and_label(Role::Link, "Inbox 12")
        .focus();
    harness.run();
    harness.key_press(Key::ArrowDown);
    harness.run();
    assert!(
        harness
            .get_by_role_and_label(Role::Link, "Sent")
            .is_focused()
    );
    harness.key_press(Key::End);
    harness.run();
    assert!(
        harness
            .get_by_role_and_label(Role::Button, "Folders")
            .is_focused()
    );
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
    assert!(
        harness
            .query_by_role_and_label(Role::Group, "2 of 4")
            .is_none()
    );
    assert!(
        harness
            .get_by_role_and_label(Role::Button, "Previous slide")
            .accesskit_node()
            .is_disabled()
    );
    harness
        .get_by_role_and_label(Role::Button, "Next slide")
        .click();
    harness.run();
    assert_eq!(*harness.state(), 1);
    harness.get_by_role_and_label(Role::Group, "2 of 4");
    harness
        .get_by_role_and_label(Role::Button, "Slide 4")
        .click();
    harness.run();
    assert_eq!(*harness.state(), 3);
    assert!(
        harness
            .get_by_role_and_label(Role::Button, "Next slide")
            .accesskit_node()
            .is_disabled()
    );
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
        .get_by_role_and_label(Role::Button, "Stop automatic slide show")
        .click();
    harness.run_steps(2);
    harness.get_by_role_and_label(Role::Button, "Start automatic slide show");
}

// RC-CAROUSEL-1.4: a carousel in a side panel dragged closed draws at every width down to none.
#[test]
fn carousel_draws_at_any_width() {
    for per_page in [1, 3] {
        let mut harness = Harness::new_ui_state(
            move |ui, width: &mut u8| {
                let size = egui::vec2(f32::from(*width), 300.0);
                let area = egui::Rect::from_min_size(egui::pos2(8.0, 8.0), size);
                ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
                    let _ = Carousel::new("narrow", "Narrow", 3)
                        .slides_per_page(per_page)
                        .show(ui, |ui, _| {
                            ui.label("Slide");
                        });
                });
            },
            60_u8,
        );
        for width in (0..60).rev() {
            *harness.state_mut() = width;
            harness.run_steps(2);
        }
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
    assert!(
        down.query_by_role_and_label(Role::ScrollBar, "Scroll horizontally")
            .is_none()
    );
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
    harness
        .get_by_role_and_label(Role::ScrollBar, "Scroll vertically")
        .focus();
    harness.run();
    let at = |harness: &Harness<'_, Region>| harness.state().offset.y;
    harness.key_press(Key::ArrowDown);
    harness.run_steps(2);
    assert!((at(&harness) - 40.0).abs() < 0.5, "{}", at(&harness));
    assert_eq!(harness.state().edges.top, 40);
    harness.key_press(Key::PageDown);
    harness.run_steps(2);
    assert!((at(&harness) - 140.0).abs() < 0.5, "{}", at(&harness));
    assert_eq!(harness.state().edges.top, 64);
    harness.key_press(Key::ArrowUp);
    harness.run_steps(2);
    assert!((at(&harness) - 100.0).abs() < 0.5, "{}", at(&harness));
    harness.key_press(Key::End);
    harness.run_steps(2);
    assert_eq!(harness.state().edges.bottom, 0);
    harness.key_press(Key::Home);
    harness.run_steps(2);
    assert!(at(&harness).abs() < 0.5);
    harness.key_press(Key::Home);
    harness.run_steps(2);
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
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -40.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: egui::Modifiers::NONE,
    });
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
    let thumb = harness
        .get_by_role_and_label(Role::ScrollBar, "Scroll vertically")
        .rect();
    let viewport = harness.state().viewport.unwrap_or(egui::Rect::NOTHING);
    let below = egui::pos2(thumb.center().x, viewport.bottom() - 4.0);
    assert!(below.y > thumb.bottom(), "{thumb:?}");
    harness.event(egui::Event::PointerMoved(below));
    // The pointer rests first, so the release flings nothing.
    harness.run_steps(10);
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos: below,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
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
    assert!(harness.query_by_label("No headings yet").is_none());
    *harness.state_mut() = (false, true);
    harness.run_steps(2);
    harness.get_by_label("No headings yet");
    *harness.state_mut() = (false, false);
    harness.run_steps(2);
    assert!(harness.query_by_label("No headings yet").is_none());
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
    assert!(harness.query_by_label("Views").is_none());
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
