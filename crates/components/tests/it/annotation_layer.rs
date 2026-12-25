//! Behaviour of the annotation layer and its margin, driven through the accessibility tree by
//! role and label, with keys and pointer presses as a user would. The harness state owns the
//! current annotation, as an owner does.

use std::collections::BTreeSet;

use egui::{Event, Key, Pos2, Rect, Role, pos2, vec2};
use egui_kittest::{Harness, kittest::Queryable as _};
use rusty_components::{
    Annotation, AnnotationLayer, AnnotationMargin, AnnotationPresentation, CardCrowding, CardInput,
    CardPlacement, stack_annotation_cards,
};

use super::support::{Drive as _, press_at};

const TEXT: &str = "Alpha beta gamma delta epsilon zeta eta theta.";

struct Review {
    annotations: Vec<Annotation>,
    current: Option<String>,
    presentation: AnnotationPresentation,
    open: BTreeSet<String>,
    clears: bool,
    /// The anchors' top edges, by annotation, as the layer reported them.
    tops: Vec<(String, Option<f32>)>,
    marks: usize,
    /// The layer is not on the page.
    away: bool,
}

fn review() -> Review {
    Review {
        annotations: vec![
            Annotation::target("b", "gamma"),
            Annotation::rects(
                "a",
                [Rect::from_min_size(pos2(0.0, 100.0), vec2(30.0, 14.0))],
            ),
            Annotation::target("c", "theta"),
            Annotation::unanchored("lost"),
        ],
        current: None,
        presentation: AnnotationPresentation::Cards,
        open: BTreeSet::new(),
        clears: false,
        tops: Vec::new(),
        marks: 0,
        away: false,
    }
}

fn layer(review: Review) -> Harness<'static, Review> {
    Harness::builder()
        .with_size(egui::vec2(700.0, 500.0))
        .build_ui_state(
            |ui, review: &mut Review| {
                if review.away {
                    return;
                }
                let margin = AnnotationMargin::new()
                    .presentation(review.presentation)
                    .open(&mut review.open)
                    .clears_current_on_blur(review.clears);
                let response = AnnotationLayer::new("review", &review.annotations)
                    .current(&mut review.current)
                    .show_with_margin(
                        ui,
                        margin,
                        |ui, targets| {
                            let galley = ui.painter().layout(
                                TEXT.to_owned(),
                                egui::FontId::proportional(14.0),
                                ui.visuals().text_color(),
                                120.0,
                            );
                            let (rect, _) =
                                ui.allocate_exact_size(galley.size(), egui::Sense::hover());
                            for word in ["gamma", "theta"] {
                                let start = TEXT.find(word).unwrap_or(0);
                                targets.mark_text(
                                    ui,
                                    word,
                                    rect.min,
                                    &galley,
                                    start..start + word.len(),
                                );
                            }
                            ui.painter()
                                .galley(rect.min, galley, ui.visuals().text_color());
                            ui.add_space(200.0);
                        },
                        |ui, annotation, state| {
                            ui.label(format!(
                                "Note {}{}",
                                annotation.id,
                                if state.orphaned { " (orphaned)" } else { "" }
                            ));
                            let _reply = ui.button(format!("Reply {}", annotation.id));
                        },
                    );
                review.tops = response
                    .anchors
                    .iter()
                    .map(|anchor| (anchor.annotation.id.clone(), anchor.top))
                    .collect();
                review.marks = response
                    .anchors
                    .iter()
                    .map(|anchor| anchor.rects.len())
                    .sum();
            },
            review,
        )
}

fn click_at(harness: &mut Harness<'_, Review>, at: Pos2) {
    harness.event(Event::PointerMoved(at));
    harness.run();
    press_at(harness, at, true);
    press_at(harness, at, false);
}

fn input(id: &str, top: f32, height: f32) -> CardInput {
    CardInput {
        id: id.to_owned(),
        anchor_top: Some(top),
        height,
    }
}

fn placed(id: &str, top: f32) -> CardPlacement {
    CardPlacement {
        id: id.to_owned(),
        top,
        orphaned: false,
    }
}

#[test]
fn rc_annotation_layer_2_2_stacks_cards_in_anchor_order_keeping_the_current_level() {
    let cards = [
        input("c", 120.0, 40.0),
        input("a", 0.0, 50.0),
        input("b", 20.0, 30.0),
        input("d", 300.0, 20.0),
    ];
    let none = stack_annotation_cards(&cards, None, 10.0, CardCrowding::Push);
    assert_eq!(
        none,
        vec![
            placed("a", 0.0),
            placed("b", 60.0),
            placed("c", 120.0),
            placed("d", 300.0)
        ]
    );
    let crowded = [
        input("x", 100.0, 40.0),
        input("y", 110.0, 40.0),
        input("z", 120.0, 40.0),
    ];
    assert_eq!(
        stack_annotation_cards(&crowded, Some("z"), 8.0, CardCrowding::Push),
        vec![placed("x", 24.0), placed("y", 72.0), placed("z", 120.0)]
    );
    assert_eq!(
        stack_annotation_cards(&crowded, Some("y"), 8.0, CardCrowding::Push),
        vec![placed("x", 62.0), placed("y", 110.0), placed("z", 158.0)]
    );
    let lost = stack_annotation_cards(
        &[
            CardInput {
                id: "gone".to_owned(),
                anchor_top: None,
                height: 30.0,
            },
            input("a", 40.0, 20.0),
        ],
        Some("gone"),
        8.0,
        CardCrowding::Push,
    );
    assert_eq!(
        lost[1],
        CardPlacement {
            id: "gone".to_owned(),
            top: 68.0,
            orphaned: true,
        }
    );
}

#[test]
fn rc_annotation_layer_2_8_overflow_and_overlap_keep_the_current_card_level() {
    let cards = [
        input("c", 120.0, 40.0),
        input("a", 0.0, 50.0),
        input("b", 20.0, 30.0),
        input("d", 300.0, 20.0),
    ];
    assert_eq!(
        stack_annotation_cards(&cards, Some("b"), 10.0, CardCrowding::Overflow),
        vec![
            placed("a", -40.0),
            placed("b", 20.0),
            placed("c", 120.0),
            placed("d", 300.0)
        ]
    );
    let crowded = [
        input("w", 10.0, 100.0),
        input("x", 10.0, 100.0),
        input("y", 10.0, 100.0),
        input("z", 98.0, 100.0),
        input("after", 120.0, 40.0),
    ];
    let tops: Vec<f32> = stack_annotation_cards(&crowded, Some("z"), 8.0, CardCrowding::Overlap)
        .iter()
        .map(|placement| placement.top)
        .collect();
    assert_eq!(tops, vec![0.0, 10.0, 10.0, 98.0, 206.0]);
}

#[test]
fn rc_annotation_layer_1_2_anchors_by_rects_and_reported_targets() {
    let mut harness = layer(review());
    harness.run();
    let review = harness.state();
    let top = |id: &str| {
        review
            .tops
            .iter()
            .find(|(key, _)| key == id)
            .and_then(|(_, top)| *top)
    };
    assert_eq!(top("a"), Some(100.0));
    assert_eq!(top("b"), Some(0.0));
    assert!(top("c") > top("b"), "theta wraps below gamma");
    assert_eq!(top("lost"), None);
    // One mark for the owner's rect, one per line of each target word.
    assert_eq!(review.marks, 3);
}

#[test]
fn rc_annotation_layer_2_1_lists_a_card_per_annotation_in_anchor_order() {
    let mut harness = layer(review());
    harness.run();
    let list = harness.get_by_role_and_label(Role::List, "Annotations");
    assert_eq!(
        list.query_all_by_role(Role::ListItem).count(),
        4,
        "one card per annotation"
    );
    let order: Vec<f32> = ["Reply b", "Reply c", "Reply a", "Reply lost"]
        .iter()
        .map(|label| harness.rect_of_label(label).top())
        .collect();
    assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{order:?}");
}

#[test]
fn rc_annotation_layer_1_3_pressing_a_mark_makes_its_annotation_current() {
    let mut harness = layer(review());
    harness.run();
    // The owner's rect "a" lies 100 points down the content, which starts at the panel margin.
    click_at(&mut harness, pos2(8.0 + 15.0, 8.0 + 107.0));
    assert_eq!(harness.state().current.as_deref(), Some("a"));
    // Pressing text outside every mark keeps it.
    click_at(&mut harness, pos2(100.0, 180.0));
    assert_eq!(harness.state().current.as_deref(), Some("a"));
}

#[test]
fn rc_annotation_layer_2_4_cards_are_one_tab_stop_moved_by_arrows_that_make_current() {
    let mut harness = layer(review());
    harness.run();
    harness.press(Key::Tab).run();
    let focused = |harness: &Harness<'_, Review>| {
        harness
            .get_all_by_role(Role::ListItem)
            .position(|node| node.is_focused())
    };
    assert_eq!(focused(&harness), Some(0));
    assert_eq!(harness.state().current.as_deref(), Some("b"));
    harness.press(Key::ArrowDown).run();
    assert_eq!(focused(&harness), Some(1));
    assert_eq!(harness.state().current.as_deref(), Some("c"));
    harness.press(Key::End).run();
    assert_eq!(focused(&harness), Some(3));
    assert_eq!(harness.state().current.as_deref(), Some("lost"));
    harness.press(Key::Home).run();
    assert_eq!(focused(&harness), Some(0));
    // Tab leaves the card for its own controls, not for the next card.
    harness.press(Key::Tab).run();
    assert!(harness.get_by_label("Reply b").is_focused());
}

#[test]
fn rc_annotation_layer_2_11_a_press_on_a_card_control_makes_it_current_on_release() {
    let mut harness = layer(review());
    harness.run();
    let reply = harness.rect_of_label("Reply c").center();
    harness.event(Event::PointerMoved(reply));
    harness.run();
    press_at(&mut harness, reply, true);
    harness.run();
    assert_eq!(harness.state().current, None, "not while the press is held");
    press_at(&mut harness, reply, false);
    harness.run();
    assert_eq!(harness.state().current.as_deref(), Some("c"));
}

#[test]
fn rc_annotation_layer_2_9_focus_leaving_the_margin_clears_the_current_annotation() {
    let mut state = review();
    state.clears = true;
    let mut harness = layer(state);
    harness.run();
    harness.press(Key::Tab).run();
    assert_eq!(harness.state().current.as_deref(), Some("b"));
    harness.press(Key::Escape).run();
    harness.run();
    assert_eq!(harness.state().current, None);
}

#[test]
fn rc_annotation_layer_2_5_markers_toggle_cards_and_escape_closes_back_to_the_marker() {
    let mut state = review();
    state.presentation = AnnotationPresentation::Icons;
    let mut harness = layer(state);
    harness.run();
    assert!(!harness.shows_label("Reply b"));
    harness.click_label("Annotation 1 of 4").run();
    harness.run();
    assert!(harness.state().open.contains("b"));
    assert!(harness.shows_label("Reply b"));
    harness.focus_label("Reply b").run();
    harness.press(Key::Escape).run();
    assert!(!harness.state().open.contains("b"));
    assert!(harness.get_by_label("Annotation 1 of 4").is_focused());
    assert_eq!(harness.state().current.as_deref(), Some("b"));
}

#[test]
fn rc_annotation_layer_1_5_an_anchor_clipped_out_of_view_draws_no_mark_but_keeps_its_card() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(700.0, 300.0))
        .build_ui_state(
            |ui, review: &mut Review| {
                let response = AnnotationLayer::new("clipped", &review.annotations)
                    .current(&mut review.current)
                    .show_with_margin(
                        ui,
                        AnnotationMargin::new(),
                        |ui, targets| {
                            egui::ScrollArea::vertical()
                                .max_height(60.0)
                                .show(ui, |ui| {
                                    ui.add_space(200.0);
                                    let response = ui.label("hidden words");
                                    targets.mark(ui, "hidden", response.rect);
                                });
                        },
                        |ui, annotation, state| {
                            let _reply = ui.button(format!(
                                "Note {}{}",
                                annotation.id,
                                if state.orphaned { " (orphaned)" } else { "" }
                            ));
                        },
                    );
                review.marks = response
                    .anchors
                    .iter()
                    .map(|anchor| anchor.rects.len())
                    .sum();
            },
            Review {
                annotations: vec![Annotation::target("h", "hidden")],
                ..review()
            },
        );
    harness.run();
    assert_eq!(harness.state().marks, 0);
    assert!(harness.shows_label("Note h"));
}

/// Six annotations 60 apart in a layer that scrolls in an area 200 tall, with a button under it.
fn scrolled(presentation: AnnotationPresentation) -> Harness<'static, Review> {
    Harness::builder()
        .with_size(vec2(700.0, 500.0))
        .build_ui_state(
            |ui, review: &mut Review| {
                egui::ScrollArea::vertical()
                    .max_height(200.0)
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        AnnotationLayer::new("scrolled", &review.annotations)
                            .current(&mut review.current)
                            .show_with_margin(
                                ui,
                                AnnotationMargin::new().presentation(review.presentation),
                                |ui, _| ui.allocate_space(vec2(300.0, 600.0)),
                                |ui, annotation, _| {
                                    ui.label(format!("Note {}", annotation.id));
                                },
                            );
                    });
                let _ = ui.add_sized(vec2(650.0, 200.0), egui::Button::new("Send"));
            },
            Review {
                annotations: (0..6)
                    .map(|index| {
                        let top = 60.0 * index as f32;
                        Annotation::rects(
                            format!("a{index}"),
                            [Rect::from_min_size(pos2(0.0, top), vec2(200.0, 20.0))],
                        )
                    })
                    .collect(),
                presentation,
                ..review()
            },
        )
}

#[test]
fn rc_annotation_layer_1_5_a_press_under_the_scroll_area_reaches_no_mark_scrolled_out_of_it() {
    let mut harness = scrolled(AnnotationPresentation::Cards);
    harness.run();
    // The mark of "a4" would be here if the area were taller.
    click_at(&mut harness, pos2(60.0, 8.0 + 250.0));
    assert_eq!(harness.state().current, None);
    click_at(&mut harness, pos2(60.0, 8.0 + 130.0));
    assert_eq!(harness.state().current.as_deref(), Some("a2"));
}

#[test]
fn rc_annotation_layer_2_11_a_press_under_the_scroll_area_reaches_no_card_scrolled_out_of_it() {
    let mut harness = scrolled(AnnotationPresentation::Cards);
    harness.run();
    let shown = harness.rect_of_label("Note a2").center();
    // Every place on the button, some of them over cards of the taller content.
    for y in (212..400).step_by(6) {
        click_at(&mut harness, pos2(shown.x, y as f32));
        assert_eq!(harness.state().current, None, "at {y}");
    }
    click_at(&mut harness, shown);
    assert_eq!(harness.state().current.as_deref(), Some("a2"));
}

#[test]
fn rc_annotation_layer_2_4_arrow_keys_scroll_to_the_entry_they_focus() {
    for presentation in [AnnotationPresentation::Cards, AnnotationPresentation::Icons] {
        let mut harness = scrolled(presentation);
        harness.run();
        harness.press(Key::Tab).run();
        let entry = |index: usize| match presentation {
            AnnotationPresentation::Cards => format!("Note a{index}"),
            AnnotationPresentation::Icons => format!("Annotation {} of 6", index + 1),
        };
        for index in [1, 2, 3, 4, 5, 0] {
            harness
                .press(if index == 0 {
                    Key::Home
                } else {
                    Key::ArrowDown
                })
                .run();
            assert_eq!(harness.state().current, Some(format!("a{index}")));
            let rect = harness.rect_of_label(&entry(index));
            assert!(
                rect.top() >= 7.0 && rect.bottom() <= 209.0,
                "{presentation:?} {index} at {rect:?}"
            );
        }
    }
}

/// The node's place is on the screen, so a reader's highlight and a press of it land on it.
#[track_caller]
fn on_screen(rect: Rect) {
    assert!(rect.is_finite() && rect.is_positive(), "{rect:?}");
}

// RC-FOCUS-2.2.
#[test]
fn rc_annotation_layer_2_1_a_focused_card_says_which_it_is_and_where() {
    let mut harness = layer(review());
    harness.run();
    harness.press(Key::Tab).run();
    let card = harness.get_by_role_and_label(Role::ListItem, "Annotation 1 of 4");
    assert!(card.is_focused());
    on_screen(card.rect());
    for index in 2..=4 {
        let name = format!("Annotation {index} of 4");
        on_screen(harness.rect_of(Role::ListItem, &name));
    }
}

/// What a test sets for the plain layer: space before the text, the content's height, the
/// margin's look, an offset for card "b" and the cards left open.
struct Plain {
    before: f32,
    content: f32,
    icons: bool,
    offset_b: Option<f32>,
    open: BTreeSet<String>,
    /// The layer's own rectangle and the anchors' tops, as last drawn.
    layer: Rect,
    tops: Vec<(String, Option<f32>)>,
    /// The width the content column gets beside the margin.
    content_width: f32,
}

impl Default for Plain {
    fn default() -> Self {
        Self {
            before: 0.0,
            content: 0.0,
            icons: false,
            offset_b: None,
            open: BTreeSet::new(),
            layer: Rect::NOTHING,
            tops: Vec::new(),
            content_width: 0.0,
        }
    }
}

fn plain(plain: Plain) -> Harness<'static, Plain> {
    let annotations = vec![
        Annotation::target("b", "gamma"),
        Annotation::target("c", "theta"),
        Annotation::unanchored("lost"),
    ];
    Harness::builder()
        .with_size(egui::vec2(800.0, 900.0))
        .build_ui_state(
            move |ui, plain: &mut Plain| {
                let offset_b = plain.offset_b;
                let presentation = if plain.icons {
                    AnnotationPresentation::Icons
                } else {
                    AnnotationPresentation::Cards
                };
                let (before, content) = (plain.before, plain.content);
                let mut content_width = 0.0;
                let margin = AnnotationMargin::new()
                    .presentation(presentation)
                    .open(&mut plain.open)
                    .inline_offset(
                        move |annotation| {
                            if annotation.id == "b" { offset_b } else { None }
                        },
                    );
                let scope = ui.scope(|ui| {
                    AnnotationLayer::new("plain", &annotations).show_with_margin(
                        ui,
                        margin,
                        |ui, targets| {
                            content_width = ui.available_width();
                            ui.add_space(before);
                            let galley = ui.painter().layout(
                                TEXT.to_owned(),
                                egui::FontId::proportional(14.0),
                                ui.visuals().text_color(),
                                120.0,
                            );
                            let (rect, _) =
                                ui.allocate_exact_size(galley.size(), egui::Sense::hover());
                            for word in ["gamma", "theta"] {
                                let start = TEXT.find(word).unwrap_or(0);
                                targets.mark_text(
                                    ui,
                                    word,
                                    rect.min,
                                    &galley,
                                    start..start + word.len(),
                                );
                            }
                            ui.painter()
                                .galley(rect.min, galley, ui.visuals().text_color());
                            ui.add_space(content);
                        },
                        |ui, annotation, _| {
                            ui.label(format!("Note {}", annotation.id));
                            let _reply = ui.button(format!("Reply {}", annotation.id));
                        },
                    )
                });
                plain.layer = scope.response.rect;
                plain.content_width = content_width;
                plain.tops = scope
                    .inner
                    .anchors
                    .iter()
                    .map(|anchor| (anchor.annotation.id.clone(), anchor.top))
                    .collect();
            },
            plain,
        )
}

#[test]
fn rc_annotation_layer_1_4_marks_follow_content_that_moves_with_no_call() {
    let mut harness = plain(Plain {
        content: 40.0,
        ..Plain::default()
    });
    harness.run();
    let top = |harness: &Harness<'_, Plain>, id: &str| {
        harness
            .state()
            .tops
            .iter()
            .find(|(key, _)| key == id)
            .and_then(|(_, top)| *top)
    };
    let (gamma, theta) = (top(&harness, "b"), top(&harness, "c"));
    let card = harness.rect_of_label("Reply b").top();
    harness.state_mut().before = 60.0;
    harness.run();
    assert_eq!(
        top(&harness, "b")
            .zip(gamma)
            .map(|(now, was)| (now - was - 60.0).abs() < 0.01),
        Some(true)
    );
    assert_eq!(
        top(&harness, "c")
            .zip(theta)
            .map(|(now, was)| (now - was - 60.0).abs() < 0.01),
        Some(true)
    );
    assert!(
        harness.rect_of_label("Reply b").top() > card + 50.0,
        "the card follows its moved anchor"
    );
}

#[test]
fn rc_annotation_layer_2_3_the_layer_is_as_tall_as_its_content_or_margin() {
    let mut short = plain(Plain {
        content: 0.0,
        ..Plain::default()
    });
    short.run();
    let list = short
        .get_all_by_role(Role::ListItem)
        .map(|card| card.rect())
        .reduce(Rect::union)
        .unwrap_or(Rect::NOTHING);
    let layer = short.state().layer;
    assert!(
        layer.bottom() >= list.bottom() - 0.5,
        "the margin {list:?} overflows the layer {layer:?}"
    );
    let final_card = short.rect_of_label("Reply lost");
    assert!(
        list.contains_rect(final_card),
        "the margin holds every card"
    );

    let mut tall = plain(Plain {
        content: 700.0,
        ..Plain::default()
    });
    tall.run();
    let layer = tall.state().layer;
    assert!(layer.height() >= 700.0, "{layer:?}");
}

#[test]
fn rc_annotation_layer_2_6_the_icon_margin_is_28_wide_until_a_card_opens() {
    let mut harness = plain(Plain {
        icons: true,
        content: 40.0,
        ..Plain::default()
    });
    harness.run();
    let closed = harness.state().content_width;
    let markers: Vec<f32> = harness
        .get_all_by_role(Role::ListItem)
        .map(|marker| marker.rect().width())
        .collect();
    assert!(markers.iter().all(|width| *width <= 28.5), "{markers:?}");
    harness.click_label("Annotation 1 of 3").run();
    harness.run();
    let open = harness.state().content_width;
    assert!(
        (closed - open - (260.0 - 28.0)).abs() < 0.5,
        "the margin grows from 28 to 260: the content went from {closed} to {open}"
    );
    let card = harness.rect_of_label("Reply b");
    assert!(card.width() <= 260.0);
}

#[test]
fn rc_annotation_layer_2_7_an_inline_offset_moves_a_card_across_not_down() {
    let place = |offset_b: Option<f32>| {
        let mut harness = plain(Plain {
            content: 40.0,
            offset_b,
            ..Plain::default()
        });
        harness.run();
        let b = harness.rect_of_label("Reply b");
        let c = harness.rect_of_label("Reply c");
        (b, c)
    };
    let (b, c) = place(None);
    let (pushed, same_c) = place(Some(20.0));
    assert!(
        (pushed.left() - b.left() - 20.0).abs() < 0.5,
        "{pushed:?} vs {b:?}"
    );
    assert!((pushed.top() - b.top()).abs() < 0.5, "the stacking stays");
    assert_eq!(same_c, c, "other cards stay where the margin puts them");
    let (before, _) = place(Some(-12.0));
    assert!((b.left() - before.left() - 12.0).abs() < 0.5);
}

#[test]
fn rc_annotation_layer_3_1_marks_add_no_nodes_and_cards_hold_their_controls() {
    let mut harness = layer(review());
    harness.run();
    assert!(harness.query_by_label_contains("gamma").is_none());
    assert!(harness.query_by_label_contains("theta").is_none());
    let list = harness.get_by_role_and_label(Role::List, "Annotations");
    assert_eq!(list.query_all_by_role(Role::ListItem).count(), 4);
    for (index, id) in ["b", "c", "a", "lost"].iter().enumerate() {
        let card = harness.rect_of(Role::ListItem, &format!("Annotation {} of 4", index + 1));
        let reply = harness.rect_of_label(&format!("Reply {id}"));
        assert!(
            card.contains_rect(reply),
            "Reply {id} sits outside its card"
        );
    }
}

/// Two cards anchored 2 px apart, so one stands below the other, each with a menu; steps of
/// `dt` seconds with motion on.
fn stacked(dt: f32) -> Harness<'static, Review> {
    let harness = Harness::builder()
        .with_size(egui::vec2(700.0, 500.0))
        .with_step_dt(dt)
        .build_ui_state(
            |ui, review: &mut Review| {
                let margin = AnnotationMargin::new().open(&mut review.open);
                let _ = AnnotationLayer::new("stacked", &review.annotations)
                    .current(&mut review.current)
                    .show_with_margin(
                        ui,
                        margin,
                        |ui, _| {
                            ui.add_space(400.0);
                        },
                        |ui, annotation, _| {
                            ui.label(format!("Note {}", annotation.id));
                            let _ = ui.menu_button(format!("Menu {}", annotation.id), |ui| {
                                drop(ui.button("Resolve"));
                            });
                        },
                    );
            },
            Review {
                annotations: vec![
                    Annotation::rects(
                        "x",
                        [Rect::from_min_size(pos2(0.0, 50.0), vec2(30.0, 14.0))],
                    ),
                    Annotation::rects(
                        "y",
                        [Rect::from_min_size(pos2(0.0, 52.0), vec2(30.0, 14.0))],
                    ),
                ],
                ..review()
            },
        );
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    harness
        .ctx
        .all_styles_mut(|style| style.animation_time = theme.tokens.duration_fast);
    harness
}

// RC-ANNOTATION-LAYER-2.10: a press that opens a card's menu does not make the card current, so
// the menu opens without the card moving.
#[test]
fn rc_annotation_layer_2_10_a_cards_menu_opens_without_making_it_current() {
    let mut harness = stacked(0.25);
    harness.run();
    let before = harness.rect_of_label("Note y");
    let menu = harness.rect_of_label("Menu y").center();
    click_at(&mut harness, menu);
    harness.run();
    assert!(harness.shows_label("Resolve"), "the menu opened");
    assert_eq!(harness.state().current, None, "the card is not current");
    assert_eq!(harness.rect_of_label("Note y"), before, "the card stays");
}

// RC-ANNOTATION-LAYER-2.12: a card whose place changes glides there over the fast duration.
#[test]
fn rc_annotation_layer_2_12_a_pushed_card_glides_to_its_place() {
    let dt = 0.02;
    let mut harness = stacked(dt);
    harness.run();
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let start = harness.rect_of_label("Note x").top();
    harness.state_mut().current = Some("y".to_owned());
    let mut tops = Vec::new();
    let frames = (theme.tokens.duration_fast / dt).ceil() as usize + 3;
    for _ in 0..frames {
        harness.step();
        tops.push(harness.rect_of_label("Note x").top());
    }
    let end = tops.last().copied().unwrap_or(start);
    assert!(
        end < start - 10.0,
        "the current card's neighbour moves up: {start} {tops:?}"
    );
    let between = tops
        .iter()
        .filter(|top| **top < start - 0.5 && **top > end + 0.5)
        .count();
    assert!(
        between >= 3,
        "it glides through the frames between: {tops:?}"
    );
    for pair in tops.windows(2) {
        if let [a, b] = pair {
            assert!(b <= a, "one way: {tops:?}");
        }
    }
    let settled = tops
        .iter()
        .position(|top| (top - end).abs() < 0.01)
        .unwrap_or(frames);
    assert!(
        settled as f32 * dt <= theme.tokens.duration_fast + 2.0 * dt,
        "over the fast duration: {settled} {tops:?}"
    );
}

// RC-ANNOTATION-LAYER-2.12, RC-MOTION-1.1: the cards of a margin that appears stand in their
// places from the first frame; only a card its neighbours push later glides.
#[test]
fn rc_annotation_layer_2_12_cards_appear_in_their_places() {
    let mut harness = layer(Review {
        away: true,
        ..review()
    });
    harness.run_steps(6);
    harness.state_mut().away = false;
    super::first_frame::assert_stands_from_here("cards", &mut harness);
}

// RC-ANNOTATION-LAYER-2.5: the marker of an orphaned annotation is a ring of even dashes.
#[test]
fn an_orphaned_marker_is_edged_in_even_dashes() {
    let mut harness = layer(Review {
        annotations: vec![Annotation::target("gone", "nowhere on the page")],
        presentation: AnnotationPresentation::Icons,
        ..review()
    });
    harness.run();
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let marker = harness.rect_of(Role::Button, "Annotation 1 of 1");
    let dashes = crate::widgets::lines_in(&harness, theme.border());
    // 3 px on 3 px round a ring 27 px across.
    assert_eq!(dashes.len(), 14);
    for at in dashes.iter().flatten() {
        let off = at.distance(marker.center()) - 13.5;
        assert!(off.abs() < 0.1, "{off} px off the ring");
    }
}
