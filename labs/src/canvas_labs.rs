//! The canvas labs: the annotation layer, the diagram canvas (and, in a later part, the state
//! machine view). The labs own their data and apply each change, as an owner does.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use egui::{FontId, Rect, Sense, Ui, pos2, vec2};
use rusty_components::{
    Annotation, AnnotationLayer, AnnotationMargin, AnnotationPresentation, AnnotationTargets,
    CardCrowding, CommentAuthor, CommentThread, DiagramCanvas, DiagramEdge, DiagramEdgeRouting,
    DiagramNode, DiagramPaletteItem, DiagramPort, DiagramPortSide, DiagramView, Glyph,
    SegmentedChoice, Size, Theme, ThreadComment, theme::Weight,
};

use crate::section::{caption, section};

/// The canvas labs' state.
#[derive(Debug, Default)]
pub struct CanvasState {
    annotation: AnnotationLab,
    diagram: DiagramLab,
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

/// The diagram canvas lab: a flow being edited, a module graph to read and the sample states.
#[derive(Debug)]
struct DiagramLab {
    nodes: Vec<DiagramNode>,
    edges: Vec<DiagramEdge>,
    kinds: BTreeMap<String, String>,
    editing: bool,
    routing: DiagramEdgeRouting,
    selection: BTreeSet<String>,
    added: usize,
    event: String,
    modules: Vec<DiagramNode>,
    module_edges: Vec<DiagramEdge>,
    module_view: DiagramView,
    samples: Vec<(Vec<DiagramNode>, Vec<DiagramEdge>)>,
    sample_selection: BTreeSet<String>,
}

fn in_out(input: &str, output: &str) -> Vec<DiagramPort> {
    vec![
        DiagramPort::new("in", DiagramPortSide::Left, input),
        DiagramPort::new("out", DiagramPortSide::Right, output),
    ]
}

fn joined(id: &str, source: &str, target: &str) -> DiagramEdge {
    DiagramEdge::new(id, source, target).ports(Some("out"), Some("in"))
}

impl Default for DiagramLab {
    fn default() -> Self {
        let part = |id: &str, label: &str, x: f32, y: f32| DiagramNode::new(id, label, x, y);
        let nodes = vec![
            part("source", "Source tank", 0.0, 120.0).ports(vec![DiagramPort::new(
                "out",
                DiagramPortSide::Right,
                "outlet",
            )]),
            part("pump", "Pump", 240.0, 120.0).ports(in_out("inlet", "outlet")),
            part("filter", "Filter", 480.0, 40.0).ports(in_out("inlet", "outlet")),
            part("bypass", "Bypass valve", 480.0, 200.0).ports(in_out("inlet", "outlet")),
            part("store", "Storage tank", 720.0, 120.0).ports(vec![DiagramPort::new(
                "in",
                DiagramPortSide::Left,
                "inlet",
            )]),
        ];
        let edges = vec![
            joined("feed", "source", "pump").label("feed"),
            joined("clean", "pump", "filter"),
            joined("skip", "pump", "bypass").label("skip"),
            joined("filtered", "filter", "store"),
            joined("unfiltered", "bypass", "store"),
        ];
        let kinds = [
            ("source", "Tank"),
            ("pump", "Pump"),
            ("filter", "Filter"),
            ("bypass", "Valve"),
            ("store", "Tank"),
        ]
        .into_iter()
        .map(|(id, kind)| (id.to_owned(), kind.to_owned()))
        .collect();
        let module = |id: &str, label: &str, x: f32, y: f32| DiagramNode::new(id, label, x, y);
        let modules = vec![
            module("reader", "Reader", 0.0, 80.0).description("Reads the source files."),
            module("parser", "Parser", 220.0, 80.0),
            module("checker", "Checker", 440.0, 0.0),
            module("printer", "Printer", 440.0, 160.0),
            module("report", "Report", 660.0, 80.0),
        ];
        let module_edges = vec![
            DiagramEdge::new("r-p", "reader", "parser").label("tokens"),
            DiagramEdge::new("p-c", "parser", "checker").label("tree"),
            DiagramEdge::new("p-o", "parser", "printer"),
            DiagramEdge::new("c-r", "checker", "report"),
            DiagramEdge::new("o-r", "printer", "report"),
            DiagramEdge::new("c-p", "checker", "parser").label("retry"),
        ];
        let sample_nodes = vec![
            DiagramNode::new("a", "Inlet", 0.0, 0.0)
                .size(120.0, 40.0)
                .ports(vec![DiagramPort::new("out", DiagramPortSide::Right, "out")]),
            DiagramNode::new("b", "Filter", 200.0, 80.0)
                .size(120.0, 40.0)
                .ports(vec![DiagramPort::new("in", DiagramPortSide::Left, "in")]),
            DiagramNode::new("c", "Outlet", 200.0, -60.0).size(120.0, 40.0),
        ];
        let sample_edges = vec![
            joined("ab", "a", "b").label("feed"),
            DiagramEdge::new("ac", "a", "c"),
        ];
        Self {
            nodes,
            edges,
            kinds,
            editing: true,
            routing: DiagramEdgeRouting::Bezier,
            selection: BTreeSet::new(),
            added: 0,
            event: "none".to_owned(),
            modules,
            module_edges,
            module_view: DiagramView::Canvas,
            samples: vec![(sample_nodes, sample_edges); 3],
            sample_selection: BTreeSet::from(["b".to_owned(), "ab".to_owned()]),
        }
    }
}

/// The routing choices, as the reference lab names them.
const ROUTINGS: [(DiagramEdgeRouting, &str); 3] = [
    (DiagramEdgeRouting::Straight, "straight"),
    (DiagramEdgeRouting::Orthogonal, "orthogonal"),
    (DiagramEdgeRouting::Bezier, "bezier"),
];

/// The diagram canvas lab.
pub fn diagram_canvas(ui: &mut Ui, state: &mut CanvasState) {
    let lab = &mut state.diagram;
    section(
        ui,
        "Edit a flow",
        "Drag a node to move it (with the selection), drag from a port to another node or port to connect them, or press a port and then Enter on a node. Shift-drag the background to select with a marquee, drag it to pan, Ctrl or Command with the wheel to zoom. Drag a palette item onto the canvas, or press it, to add a part. Delete removes the selection.",
        |ui| {
            ui.horizontal(|ui| {
                let mut editing = lab.editing;
                ui.add(
                    SegmentedChoice::new(&mut editing, [(false, "Viewing"), (true, "Editing")])
                        .size(Size::Sm),
                );
                lab.editing = editing;
                ui.add(SegmentedChoice::new(&mut lab.routing, ROUTINGS).size(Size::Sm));
            });
            ui.add_space(8.0);
            let kinds = &lab.kinds;
            let theme = Theme::of(ui);
            let response = DiagramCanvas::new("Pipe network", &mut lab.nodes, &mut lab.edges)
                .editing(lab.editing)
                .routing(lab.routing)
                .selection(&mut lab.selection)
                .zoom_reset(true)
                .height(380.0)
                .palette(vec![
                    DiagramPaletteItem::new("Tank", "Tank").icon(Glyph::Plus),
                    DiagramPaletteItem::new("Pump", "Pump").icon(Glyph::Plus),
                    DiagramPaletteItem::new("Valve", "Valve").icon(Glyph::Plus),
                ])
                .node_content(|ui, node, node_state| {
                    let scale = node_state.scale;
                    ui.vertical_centered(|ui| {
                        ui.label(
                            egui::RichText::new(&node.label)
                                .strong()
                                .size(theme.tokens.font_size_sm * scale),
                        );
                        if let Some(kind) = kinds.get(&node.id) {
                            ui.label(
                                egui::RichText::new(kind)
                                    .color(theme.muted())
                                    .size(theme.tokens.font_size_xs * scale),
                            );
                        }
                    });
                })
                .show(ui);
            if response.nodes_changed && response.node_add.is_none() {
                lab.event = String::from("nodes moved or removed");
            } else if response.edges_changed {
                lab.event = String::from("connections removed");
            }
            if let Some(connection) = response.connected {
                let id = format!(
                    "{}-{}-{}",
                    connection.source,
                    connection.target,
                    lab.edges.len()
                );
                let edge = DiagramEdge::new(id, &connection.source, &connection.target).ports(
                    connection.source_port.as_deref(),
                    connection.target_port.as_deref(),
                );
                lab.event = format!("connected {} to {}", connection.source, connection.target);
                lab.edges.push(edge);
            }
            if let Some(request) = response.node_add {
                lab.added += 1;
                let id = format!("{}-{}", request.kind.to_lowercase(), lab.added);
                lab.nodes.push(
                    DiagramNode::new(
                        &id,
                        format!("{} {}", request.kind, lab.added),
                        request.x - 80.0,
                        request.y - 24.0,
                    )
                    .ports(in_out("inlet", "outlet")),
                );
                lab.kinds.insert(id.clone(), request.kind.clone());
                lab.event = format!("added {id}");
            }
            let selected: Vec<&str> = lab.selection.iter().map(String::as_str).collect();
            caption(
                ui,
                &format!(
                    "Selection: {}. Last change: {}.",
                    if selected.is_empty() {
                        "none".to_owned()
                    } else {
                        selected.join(", ")
                    },
                    lab.event
                ),
            );
            if ui.button("Put the parts back").clicked() {
                let fresh = DiagramLab::default();
                lab.nodes = fresh.nodes;
                lab.edges = fresh.edges;
                lab.kinds = fresh.kinds;
                lab.selection.clear();
                lab.event = String::from("none");
            }
        },
    );
    section(
        ui,
        "Read a graph",
        "Outside edit mode the arrow keys move focus to the connected node that way. The outline lists the same graph as text, with links to each node it leads to and comes from.",
        |ui| {
            let _ = DiagramCanvas::new("Modules", &mut lab.modules, &mut lab.module_edges)
                .routing(DiagramEdgeRouting::Orthogonal)
                .view(&mut lab.module_view)
                .height(300.0)
                .show(ui);
        },
    );
    section(
        ui,
        "States",
        "Selected (a node and an edge), the outline, and a diagram without nodes.",
        |ui| {
            let [selected, outline, empty] = &mut lab.samples[..] else {
                return;
            };
            ui.vertical(|ui| {
                for (index, (nodes, edges)) in [selected, outline, empty].into_iter().enumerate() {
                    ui.allocate_ui_with_layout(
                        vec2(460.0, 260.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(460.0);
                            let mut view = if index == 1 {
                                DiagramView::Outline
                            } else {
                                DiagramView::Canvas
                            };
                            let mut none = Vec::new();
                            let mut no_edges = Vec::new();
                            let (nodes, edges) = if index == 2 {
                                (&mut none, &mut no_edges)
                            } else {
                                (nodes, edges)
                            };
                            let mut canvas = DiagramCanvas::new(
                                ["Sample, selected", "Sample, outline", "Sample, empty"][index],
                                nodes,
                                edges,
                            )
                            .minimap(false)
                            .height(200.0)
                            .view(&mut view);
                            if index == 0 {
                                canvas = canvas.selection(&mut lab.sample_selection);
                            }
                            let _ = canvas.show(ui);
                        },
                    );
                    ui.add_space(12.0);
                }
            });
        },
    );
}
