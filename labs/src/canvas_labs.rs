//! The canvas labs: the annotation layer (and, in later parts, the diagram canvas and the state
//! machine view). The labs own their data and apply each change, as an owner does.

use std::collections::BTreeSet;
use std::ops::Range;

use egui::{FontId, Rect, Sense, Ui, pos2, vec2};
use rusty_components::{
    Annotation, AnnotationLayer, AnnotationMargin, AnnotationPresentation, AnnotationTargets,
    CardCrowding, CommentAuthor, CommentThread, Glyph, SegmentedChoice, Size, Theme, ThreadComment,
    theme::Weight,
};

use crate::section::{caption, section};

/// The canvas labs' state.
#[derive(Debug, Default)]
pub struct CanvasState {
    annotation: AnnotationLab,
}

/// The annotation layer lab's review.
#[derive(Debug)]
struct AnnotationLab {
    current: Option<String>,
    icons_current: Option<String>,
    crowded_current: Option<String>,
    scroll_current: Option<String>,
    open: BTreeSet<String>,
    crowding: CardCrowding,
    notes: Vec<(String, String, String)>,
}

impl Default for AnnotationLab {
    fn default() -> Self {
        let note =
            |id: &str, who: &str, text: &str| (id.to_owned(), who.to_owned(), text.to_owned());
        Self {
            current: Some("rest".to_owned()),
            icons_current: None,
            crowded_current: Some("crowd-4".to_owned()),
            scroll_current: None,
            open: BTreeSet::from(["oven".to_owned()]),
            crowding: CardCrowding::Push,
            notes: vec![
                note("flour", "Ana Lima", "Weigh the flour: cups vary too much."),
                note(
                    "oven",
                    "Dev Patel",
                    "Which shelf? The top one browns faster.",
                ),
                note(
                    "rest",
                    "Mei Chen",
                    "Twenty minutes is plenty; an hour dries the crust.",
                ),
                note(
                    "knead",
                    "Sam Ortiz",
                    "Ten minutes by hand, or six in a mixer.",
                ),
                note(
                    "gone",
                    "Ana Lima",
                    "This sentence was removed in the last edit.",
                ),
            ],
        }
    }
}

const RECIPE: [&str; 3] = [
    "Mix the flour, water and salt into a shaggy dough, then knead it for ten minutes until it \
     springs back when pressed.",
    "Shape the loaf, set it seam side down in a floured basket and let it rise until doubled. \
     Heat the oven with a tray of water on the lowest shelf.",
    "Bake for 25 minutes, then rest the loaf on a rack before slicing so the crumb sets.",
];

/// Where each annotated phrase is: its paragraph and the phrase.
const PHRASES: [(&str, usize, &str); 4] = [
    ("flour", 0, "the flour, water and salt"),
    ("knead", 0, "ten minutes"),
    ("oven", 1, "Heat the oven"),
    ("rest", 2, "rest the loaf on a rack"),
];

fn chars_of(text: &str, phrase: &str) -> Range<usize> {
    let start = text
        .find(phrase)
        .map_or(0, |byte| text[..byte].chars().count());
    start..start + phrase.chars().count()
}

/// The recipe's paragraphs, reporting each annotated phrase as a target.
fn recipe(ui: &mut Ui, targets: &mut AnnotationTargets) {
    let theme = Theme::of(ui);
    let font = theme.font(theme.tokens.font_size, Weight::Regular);
    for (index, text) in RECIPE.iter().enumerate() {
        paragraph(ui, targets, text, font.clone(), |phrase| {
            PHRASES
                .iter()
                .filter(|(_, at, _)| *at == index)
                .find(|(_, _, words)| *words == phrase)
                .map(|(id, _, _)| *id)
        });
        ui.add_space(12.0);
    }
}

/// One wrapped paragraph whose annotated phrases are reported to `targets`.
fn paragraph<'p>(
    ui: &mut Ui,
    targets: &mut AnnotationTargets,
    text: &str,
    font: FontId,
    target_of: impl Fn(&str) -> Option<&'p str>,
) {
    let color = ui.visuals().text_color();
    let galley = ui
        .painter()
        .layout(text.to_owned(), font, color, ui.available_width());
    let (rect, _) = ui.allocate_exact_size(galley.size(), Sense::hover());
    for (_, _, phrase) in PHRASES {
        if text.contains(phrase)
            && let Some(target) = target_of(phrase)
        {
            targets.mark_text(ui, target, rect.min, &galley, chars_of(text, phrase));
        }
    }
    ui.painter().galley(rect.min, galley, color);
}

/// The review's annotations: the four phrases and one whose text is gone.
fn review_annotations() -> Vec<Annotation> {
    let mut annotations: Vec<Annotation> = PHRASES
        .iter()
        .map(|(id, _, _)| Annotation::target(*id, *id))
        .collect();
    annotations.push(Annotation::unanchored("gone"));
    annotations
}

/// A card: a comment thread of one comment, selected while current.
fn note_card(ui: &mut Ui, lab: &AnnotationLab, annotation: &Annotation, current: bool) {
    let Some((id, who, text)) = lab.notes.iter().find(|(id, _, _)| *id == annotation.id) else {
        return;
    };
    let comments = [
        ThreadComment::new(format!("{id}-1"), CommentAuthor::new(who), text)
            .time("2025-12-15T09:00:00Z"),
    ];
    let width = ui.available_width();
    let _ = CommentThread::new(("annotation-note", id), &comments)
        .selected(current)
        .now(1_765_800_000_000.0)
        .width(width)
        .show(ui);
}

/// The annotation layer lab.
pub fn annotation_layer(ui: &mut Ui, state: &mut CanvasState) {
    let lab = &mut state.annotation;
    section(
        ui,
        "Anchors and cards",
        "Phrases of the text anchor comment cards in the margin. Press a mark or a card to make it current; Tab reaches the cards in one stop, the arrows, Home and End move between them. The last card's text is gone, so it is orphaned.",
        |ui| {
            let annotations = review_annotations();
            let mut current = lab.current.clone();
            let _ = AnnotationLayer::new("lab-annotations", &annotations)
                .current(&mut current)
                .show_with_margin(
                    ui,
                    AnnotationMargin::new(),
                    recipe,
                    |ui, annotation, state| {
                        note_card(ui, lab, annotation, state.current);
                    },
                );
            lab.current = current;
            caption(
                ui,
                &format!("Current: {}", lab.current.as_deref().unwrap_or("none")),
            );
        },
    );
    section(
        ui,
        "Icons",
        "A marker per annotation opens its card below it; several can be open. Escape in an open card closes it and focuses its marker.",
        |ui| {
            let annotations = review_annotations();
            let mut current = lab.icons_current.clone();
            let margin = AnnotationMargin::new()
                .presentation(AnnotationPresentation::Icons)
                .open(&mut lab.open)
                .marker(|annotation, _| (annotation.id == "oven").then_some(Glyph::ChatBubble));
            let notes = &lab.notes;
            let _ = AnnotationLayer::new("lab-annotation-icons", &annotations)
                .current(&mut current)
                .show_with_margin(ui, margin, recipe, |ui, annotation, state| {
                    let probe = AnnotationLab {
                        notes: notes.clone(),
                        ..AnnotationLab::default()
                    };
                    note_card(ui, &probe, annotation, state.current);
                });
            lab.icons_current = current;
        },
    );
    section(
        ui,
        "Crowded cards",
        "Five notes anchored near the top. The current card stays level with its anchor when the cards before it fit; choose what they do when they do not.",
        |ui| {
            ui.add(
                SegmentedChoice::new(
                    &mut lab.crowding,
                    [
                        (CardCrowding::Push, "Push"),
                        (CardCrowding::Overflow, "Overflow"),
                        (CardCrowding::Overlap, "Overlap"),
                    ],
                )
                .size(Size::Sm),
            );
            ui.add_space(8.0);
            let annotations: Vec<Annotation> = (0..5)
                .map(|index| {
                    Annotation::rects(
                        format!("crowd-{index}"),
                        [Rect::from_min_size(
                            pos2(0.0, 8.0 + index as f32 * 14.0),
                            vec2(160.0, 12.0),
                        )],
                    )
                })
                .collect();
            let mut current = lab.crowded_current.clone();
            let _ = AnnotationLayer::new("lab-annotation-crowded", &annotations)
                .current(&mut current)
                .show_with_margin(
                    ui,
                    AnnotationMargin::new().crowding(lab.crowding),
                    |ui, _| {
                        ui.add_space(320.0);
                    },
                    |ui, annotation, state| {
                        let theme = Theme::of(ui);
                        egui::Frame::new()
                            .fill(if state.current {
                                theme.selected()
                            } else {
                                theme.surface()
                            })
                            .stroke(egui::Stroke::new(1.0, theme.border()))
                            .corner_radius(rusty_components::theme::radius(theme.tokens.radius))
                            .inner_margin(egui::Margin::same(10))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(format!(
                                    "Note {}",
                                    annotation.id.trim_start_matches("crowd-")
                                ));
                                ui.label("A note with two lines\nof text in it.");
                            });
                    },
                );
            lab.crowded_current = current;
        },
    );
    section(
        ui,
        "Scrolling content",
        "The text scrolls inside the layer: marks follow it, a phrase scrolled out of view draws no mark and keeps its card level with where it is.",
        |ui| {
            let annotations = review_annotations();
            let mut current = lab.scroll_current.clone();
            let _ = AnnotationLayer::new("lab-annotation-scroll", &annotations)
                .current(&mut current)
                .show_with_margin(
                    ui,
                    AnnotationMargin::new(),
                    |ui, targets| {
                        egui::ScrollArea::vertical()
                            .id_salt("lab-annotation-scroll-area")
                            .max_height(120.0)
                            .show(ui, |ui| recipe(ui, targets));
                    },
                    |ui, annotation, state| note_card(ui, lab, annotation, state.current),
                );
            lab.scroll_current = current;
        },
    );
    section(
        ui,
        "Empty margin",
        "Without annotations the layer has no margin column.",
        |ui| {
            let _ = AnnotationLayer::new("lab-annotation-empty", &[]).show_with_margin(
                ui,
                AnnotationMargin::new(),
                |ui, _| {
                    ui.label(RECIPE[2]);
                },
                |_, _, _| {},
            );
        },
    );
}
