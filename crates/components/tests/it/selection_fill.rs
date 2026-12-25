//! Selected and current items show with a fill of their own, never with a frame in the accent,
//! which reads as a stray focus mark.

use std::collections::BTreeSet;

use egui::{Color32, Shape, Stroke, Ui, epaint::ColorMode};
use egui_kittest::Harness;
use rusty_components::{
    Button, Card, Carousel, CommentThread, Date, DiagramCanvas, DiagramNode, DiagramView,
    EmojiPicker, NavigationRail, Outline, OutlineHeading, Pagination, Question, QuestionChoice,
    Questionnaire, RailItem, Reaction, ReactionBar, SelectionMode, Tag, TagGroup, Theme, Timeline,
    TimelineItem, TimelineRow, Tone, Tree, TreeNode, TreeState, Variant,
};

/// The fills and the border colors one pass painted.
pub(super) fn painted(harness: &Harness<'_>) -> (Vec<Color32>, Vec<Color32>) {
    fn walk(shape: &Shape, fills: &mut Vec<Color32>, borders: &mut Vec<Color32>) {
        let mut stroke = |stroke: &Stroke| {
            if stroke.width > 0.0 {
                borders.push(stroke.color);
            }
        };
        if let Shape::Vec(shapes) = shape {
            for shape in shapes {
                walk(shape, fills, borders);
            }
        } else if let Shape::Rect(rect) = shape {
            fills.push(rect.fill);
            stroke(&rect.stroke);
        } else if let Shape::Path(path) = shape {
            fills.push(path.fill);
            if let ColorMode::Solid(color) = path.stroke.color {
                stroke(&Stroke::new(path.stroke.width, color));
            }
        }
    }
    let (mut fills, mut borders) = (Vec::new(), Vec::new());
    for clipped in &harness.output().shapes {
        walk(&clipped.shape, &mut fills, &mut borders);
    }
    (fills, borders)
}

/// Draws one widget with a selected or current item and checks what marks it.
fn expect_filled(name: &str, fill: fn(&Theme) -> Color32, draw: impl FnMut(&mut Ui) + 'static) {
    let mut harness = Harness::new_ui(draw);
    harness.run_steps(4);
    let theme = Theme::of_ctx(&harness.ctx);
    let (fills, borders) = painted(&harness);
    assert!(fills.contains(&fill(&theme)), "{name}: no fill marks it");
    let tint = theme.tokens.tint_border;
    for accent in [
        theme.accent(),
        theme.accent_ink(),
        theme.accent().gamma_multiply(tint),
        Theme::mix(Color32::TRANSPARENT, theme.accent(), tint),
    ] {
        assert!(!borders.contains(&accent), "{name}: an accent frame");
    }
}

fn tinted(theme: &Theme) -> Color32 {
    theme.tint(theme.accent(), theme.tokens.tint)
}

fn chosen() -> BTreeSet<String> {
    BTreeSet::from(["a".to_owned()])
}

// RC-CARD-2.3, RC-TAG-GROUP-1.4, RC-DIAGRAM-CANVAS-4.1, RC-TREE-3.7: selected cards, tags and
// nodes and a tree's current row fill with the accent tint.
#[test]
fn surfaces_take_the_accent_tint() {
    expect_filled("card", tinted, |ui| {
        let _ = Card::new("card")
            .selected(true)
            .show(ui, |ui| ui.label("Body"));
    });
    expect_filled("tag", tinted, |ui| {
        let tags = [
            Tag::new("a", "Alpha"),
            Tag::new("b", "Beta").tone(Tone::Info),
        ];
        let _ = TagGroup::new("Labels")
            .selection_mode(SelectionMode::Multiple)
            .show(ui, &tags, &mut chosen());
    });
    expect_filled("diagram node", tinted, |ui| {
        let mut nodes = vec![DiagramNode::new("a", "Inlet", 0.0, 0.0).size(120.0, 40.0)];
        let _ = DiagramCanvas::new("Plant", &mut nodes, &mut Vec::new())
            .selection(&mut chosen())
            .minimap(false)
            .show(ui);
    });
    expect_filled("tree row", tinted, |ui| {
        let nodes = [TreeNode::new("a", "Apple")];
        let _ = Tree::new("tree", "Produce").current(Some("a")).show(
            ui,
            &nodes,
            &mut TreeState::default(),
            |_, _| {},
        );
    });
}

// RC-BUTTON-1.7, RC-PAGINATION-1.2, RC-NAVIGATION-RAIL-2.2, RC-OUTLINE-2.1,
// RC-REACTION-BAR-1.3, RC-EMOJI-PICKER-2.4, RC-DIAGRAM-CANVAS-6.4: the
// other marked items take the selected fill alone.
#[test]
fn marked_items_take_the_selected_fill() {
    let selected = |theme: &Theme| theme.selected();
    expect_filled("button", selected, |ui| {
        for variant in [Variant::Secondary, Variant::Outline, Variant::Chip] {
            ui.add(Button::new("Bold").variant(variant).selected(true));
        }
    });
    expect_filled("page", selected, |ui| {
        let _ = Pagination::new(&mut 2, 5).show(ui);
    });
    expect_filled("rail item", selected, |ui| {
        let _ = NavigationRail::new("rail", "Main", &mut false).show(ui, |rail| {
            let _ = rail.item(RailItem::new("Inbox").current(true));
        });
    });
    expect_filled("heading", selected, |ui| {
        let headings = [OutlineHeading::new("intro", "Introduction", 1)];
        let _ = Outline::new("outline", &headings)
            .default_current("intro")
            .show(ui);
    });
    expect_filled("reaction", selected, |ui| {
        let _ = ReactionBar::new(&[Reaction::new("👍").count(2).reacted(true)]).show(ui);
    });
    expect_filled("skin tone", selected, |ui| {
        let _ = EmojiPicker::new("emoji").show(ui);
    });
    expect_filled("outline entry", selected, |ui| {
        let mut nodes = vec![DiagramNode::new("a", "Inlet", 0.0, 0.0)];
        let _ = DiagramCanvas::new("Plant", &mut nodes, &mut Vec::new())
            .selection(&mut chosen())
            .view(&mut DiagramView::Outline)
            .show(ui);
    });
}

// RC-TIMELINE-2.4: a selected bar or milestone deepens its own tone.
#[test]
fn timeline_items_deepen_their_tone() {
    fn draw(ui: &mut Ui, item: TimelineItem) {
        let rows = [TimelineRow::new("row", "Row")];
        let _ = Timeline::new("Plan", &rows, &[item])
            .selection(SelectionMode::Single, &mut chosen())
            .show(ui);
    }
    let day = |text| Date::parse(text).expect("a date");
    let (first, last) = (day("2026-03-02"), day("2026-03-06"));
    let tone = Tone::Success;
    expect_filled(
        "bar",
        |theme| theme.tint(Tone::Success.fill(theme), theme.tokens.tint_strong),
        move |ui| {
            draw(
                ui,
                TimelineItem::bar("a", "row", "Notes", first, last).tone(tone),
            );
        },
    );
    expect_filled(
        "milestone",
        |theme| theme.tint(Tone::Success.fill(theme), theme.tokens.tint_solid),
        move |ui| {
            draw(
                ui,
                TimelineItem::milestone("a", "row", "Done", first).tone(tone),
            );
        },
    );
}

// RC-TIMELINE-1.5, RC-TIMELINE-2.4: the done part of a selected bar deepens with it, so progress
// still reads, and its label takes the ink that reads there.
#[test]
fn a_selected_bar_still_shows_its_progress() {
    let day = |text| Date::parse(text).expect("a date");
    let (first, last) = (day("2026-03-02"), day("2026-03-06"));
    for tone in [Tone::Info, Tone::Warning] {
        for selected in [false, true] {
            let mut harness = Harness::new_ui(move |ui| {
                let rows = [TimelineRow::new("row", "Row")];
                let bar = TimelineItem::bar("a", "row", "Notes", first, last)
                    .tone(tone)
                    .progress(0.5);
                let mut chosen = if selected { chosen() } else { BTreeSet::new() };
                let _ = Timeline::new("Plan", &rows, &[bar])
                    .selection(SelectionMode::Single, &mut chosen)
                    .show(ui);
            });
            harness.run_steps(4);
            let theme = Theme::of_ctx(&harness.ctx);
            let tokens = theme.tokens;
            let (ground, done) = if selected {
                (tokens.tint_strong, tokens.tint_solid)
            } else {
                (tokens.tint_subtle, tokens.tint_strong)
            };
            let (fills, _) = painted(&harness);
            for amount in [ground, done] {
                let fill = theme.tint(tone.fill(&theme), amount);
                assert!(fills.contains(&fill), "{tone:?} {selected}: {amount}");
            }
            // Dark's white text would not read on the deep gold.
            let turned = harness.output().shapes.iter().any(|clipped| {
                matches!(&clipped.shape, egui::Shape::Text(text)
                    if text.override_text_color == Some(theme.canvas()))
            });
            assert_eq!(turned, selected && tone == Tone::Warning, "{tone:?}");
        }
    }
}

// RC-COMMENT-THREAD-1.8, RC-QUESTIONNAIRE-1.3: a selected thread lifts onto the raised surface
// with a shadow, and a chosen answer takes a light accent fill.
#[test]
fn threads_lift_and_answers_tint() {
    let thread = |ui: &mut Ui| {
        let _ = CommentThread::new("thread", &[]).selected(true).show(ui);
    };
    expect_filled("thread", Theme::raised, thread);
    let mut harness = Harness::new_ui(thread);
    harness.run();
    let shadow = rusty_theme::shadow(&Theme::of_ctx(&harness.ctx)).color;
    let (fills, _) = painted(&harness);
    assert!(fills.contains(&shadow), "the selected thread has no shadow");
    let accent = Theme::of_ctx(&harness.ctx).accent();
    assert!(fills.contains(&accent), "no bar marks the selected thread");
    let mut harness = Harness::new_ui(|ui| {
        let sizes = [QuestionChoice::new("small", "Small")];
        let questions = [Question::choices("size", "Team size", sizes, true)];
        let mut answers = [("size".to_owned(), vec!["small".to_owned()])].into();
        let _ = Questionnaire::new("survey", &questions, &mut answers).show(ui);
    });
    harness.run();
    // Its check is bordered in the accent, as every check is; the answer around it is not.
    let theme = Theme::of_ctx(&harness.ctx);
    let tint = Theme::mix(theme.canvas(), theme.accent(), theme.tokens.tint_subtle);
    let answer = harness.output().shapes.iter().find_map(|clipped| {
        if let Shape::Rect(rect) = &clipped.shape {
            (rect.fill == tint).then_some(rect.stroke.color)
        } else {
            None
        }
    });
    assert_eq!(answer, Some(theme.border()));
}

// RC-CAROUSEL-1.3: the current picture shows at full opacity, without a frame of its own.
#[test]
fn the_current_thumbnail_keeps_its_border() {
    expect_filled(
        "thumbnail",
        |_| Color32::GOLD,
        |ui| {
            let _ = Carousel::new("carousel", "Pictures", 3)
                .thumbnails(|ui, _| {
                    let rect = ui.max_rect();
                    ui.painter().rect_filled(rect, 0.0, Color32::GOLD);
                })
                .show(ui, |ui, _| {
                    ui.label("Slide");
                });
        },
    );
}

// RC-TIMELINE-2.4: the done part of a bar has the bar's corners only where it ends the bar.
#[test]
fn a_done_part_ends_in_a_straight_edge() {
    for (progress, square) in [(0.5, true), (1.0, false)] {
        let mut harness = Harness::new_ui(move |ui| {
            let rows = [TimelineRow::new("row", "Row")];
            let first = Date::parse("2026-03-02").expect("a date");
            let bar = TimelineItem::bar("a", "row", "Notes", first, first.add_days(4))
                .tone(Tone::Info)
                .progress(progress);
            let _ = Timeline::new("Plan", &rows, &[bar]).show(ui);
        });
        harness.run_steps(4);
        let theme = Theme::of_ctx(&harness.ctx);
        let done = theme.tint(Tone::Info.fill(&theme), theme.tokens.tint_strong);
        let corner = harness.output().shapes.iter().find_map(|clipped| {
            if let Shape::Rect(rect) = &clipped.shape
                && rect.fill == done
            {
                Some(rect.corner_radius)
            } else {
                None
            }
        });
        let corner = corner.expect("the done part is painted");
        assert!(corner.nw > 0);
        assert_eq!(corner.ne == 0, square, "{progress}");
    }
}
