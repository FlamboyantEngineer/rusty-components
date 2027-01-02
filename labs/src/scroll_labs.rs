//! The scrolling and navigation collection labs: scroll regions, outlines, navigation rails and
//! carousels.

use std::{cell::Cell, collections::BTreeSet};

use egui::{Ui, vec2};
use rusty_components::{
    Button, Carousel, CarouselPagination, CurrentReason, Glyph, MountSlides, NavigationRail,
    NumberOptions, NumberStyle, Outline, OutlineHeading, OverviewMarker, RailItem, ScrollAxis,
    ScrollRegion, ScrollbarMode, ScrollbarVisibility, Size, Switch, Theme, scroll_spy,
    series_color,
};
use rusty_components::{
    CurrentMark as TreeCurrentMark, ExpandGlyph, MenuEntry, SearchField, SelectedMark, StatusDot,
    Tone, Tree, TreeDraft, TreeDraftAction, TreeNode, TreeState,
};

use crate::section::{caption, cycled, listed, log, section};

/// What the scroll samples keep between frames.
#[derive(Debug)]
pub struct ScrollState {
    log_lines: usize,
    outline_current: Option<String>,
    outline_jump: Option<f32>,
    heading_tops: Vec<f32>,
    rail_collapsed: bool,
    rail_width: f32,
    rail_current: String,
    small_rail_collapsed: bool,
    slide: usize,
    autoplay_slide: usize,
    looping: bool,
    tree: TreeLabState,
}

impl Default for ScrollState {
    fn default() -> Self {
        Self {
            log_lines: 12,
            outline_current: None,
            outline_jump: None,
            heading_tops: Vec::new(),
            rail_collapsed: false,
            rail_width: 240.0,
            rail_current: "Inbox".to_owned(),
            small_rail_collapsed: true,
            slide: 0,
            autoplay_slide: 0,
            looping: false,
            tree: TreeLabState::default(),
        }
    }
}

const FRUITS: [&str; 12] = [
    "Apple",
    "Apricot",
    "Banana",
    "Blackberry",
    "Cherry",
    "Fig",
    "Grape",
    "Kiwi",
    "Lemon",
    "Mango",
    "Pear",
    "Plum",
];

fn list_rows(ui: &mut Ui, count: usize) {
    let theme = Theme::of(ui);
    for index in 0..count {
        let fruit = *cycled(&FRUITS, index);
        ui.label(egui::RichText::new(format!("{:>2}. {fruit}", index + 1)).color(theme.text()));
    }
}

/// Scroll regions: overlay and native bars, visibility modes, edge fades, overview markers and
/// stick to bottom.
pub fn scroll_region(ui: &mut Ui, state: &mut ScrollState) {
    section(
        ui,
        "Overlay scrollbar with overview",
        "Thin bars drawn over the content, edge fades and marks for matches and changes along the track.",
        |ui| {
            let theme = Theme::of(ui);
            let row_height = 18.0 + ui.spacing().item_spacing.y;
            let marks = [3usize, 14, 15, 27, 33].map(|row| {
                OverviewMarker::new(row as f32 * row_height, row_height, theme.accent())
            });
            let changes = [8usize, 21].map(|row| {
                OverviewMarker::new(
                    row as f32 * row_height,
                    row_height * 2.0,
                    series_color(&theme, 2, None),
                )
            });
            let response = ScrollRegion::new("overlay")
                .scrollbar(ScrollbarMode::Overlay)
                .edge_fades(true)
                .max_height(220.0)
                .overview_layer("matches", marks)
                .overview_layer("changes", changes)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width().min(320.0));
                    list_rows(ui, 40);
                });
            if response.top_reached {
                log(ui, "Reached the top");
            }
            if response.bottom_reached {
                log(ui, "Reached the bottom");
            }
            caption(
                ui,
                &format!(
                    "Edges: {} above, {} below",
                    response.edges.top, response.edges.bottom
                ),
            );
        },
    );
    section(
        ui,
        "Visibility",
        "Overlay bars shown always, while scrolling and 1.5 s after, or while hovered.",
        |ui| {
            ui.horizontal_top(|ui| {
                for (name, visibility) in [
                    ("Always", ScrollbarVisibility::Always),
                    ("Scroll", ScrollbarVisibility::Scroll),
                    ("Hover", ScrollbarVisibility::Hover),
                ] {
                    ui.vertical(|ui| {
                        caption(ui, name);
                        ScrollRegion::new(("visibility", name))
                            .scrollbar(ScrollbarMode::Overlay)
                            .scrollbar_visibility(visibility)
                            .hide_delay(1.5)
                            .max_height(120.0)
                            .max_width(160.0)
                            .show(ui, |ui| list_rows(ui, 16));
                    });
                }
            });
        },
    );
    section(
        ui,
        "Both axes, native bars",
        "A wide table of values scrolled in both directions with egui's own bars.",
        |ui| {
            ScrollRegion::new("both")
                .axis(ScrollAxis::Both)
                .max_height(160.0)
                .max_width(360.0)
                .show(ui, |ui| {
                    egui::Grid::new("both-grid")
                        .spacing(vec2(16.0, 4.0))
                        .show(ui, |ui| {
                            for row in 0..14 {
                                for column in 0..12 {
                                    ui.label(format!("R{}C{}", row + 1, column + 1));
                                }
                                ui.end_row();
                            }
                        });
                });
        },
    );
    section(
        ui,
        "Stick to bottom",
        "A log that keeps its newest line in view while the reader stays at the bottom.",
        |ui| {
            if ui.add(Button::new("Add line").size(Size::Sm)).clicked() {
                state.log_lines += 1;
            }
            ScrollRegion::new("log")
                .scrollbar(ScrollbarMode::Overlay)
                .stick_to_bottom(true)
                .max_height(140.0)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width().min(320.0));
                    for line in 0..state.log_lines {
                        ui.monospace(format!("{:02}:00 step {} done", line % 24, line + 1));
                    }
                });
        },
    );
}

fn outline_headings() -> Vec<OutlineHeading> {
    [
        ("intro", "Introduction", 1),
        ("goals", "Goals", 2),
        ("scope", "Scope", 2),
        ("design", "Design", 1),
        ("model", "Model", 2),
        ("storage", "Storage", 3),
        ("events", "Events", 3),
        ("views", "Views", 2),
        ("layout", "Layout and spacing", 3),
        ("themes", "Themes", 3),
        ("testing", "Testing", 1),
        ("unit", "Unit tests", 2),
        ("browser", "Browser tests", 2),
        ("appendix", "Appendix", 1),
    ]
    .into_iter()
    .map(|(id, label, level)| OutlineHeading::new(id, label, level))
    .collect()
}

/// Outlines: a document followed by scroll tracking, numbering, collapsed levels and the empty
/// and loading states.
pub fn outline(ui: &mut Ui, state: &mut ScrollState) {
    let headings = outline_headings();
    section(
        ui,
        "Following a document",
        "The outline marks the heading being read as the document scrolls; following an entry scrolls its heading to the top.",
        |ui| {
            let doc_id = ui.make_persistent_id(egui::IdSalt::new("outline-doc-scroll"));
            let tracked = if state.heading_tops.is_empty() {
                None
            } else {
                ui.data(|data| data.get_temp::<(f32, f32)>(doc_id))
                    .and_then(|(offset, range)| scroll_spy(&state.heading_tops, offset, range, 0.0))
                    .and_then(|index| headings.get(index))
                    .map(|heading| heading.id.as_str())
            };
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(220.0);
                    let response = Outline::new("doc-outline", &headings)
                        .label("On this page")
                        .current(&mut state.outline_current)
                        .tracked(tracked)
                        .show(ui);
                    if let Some(followed) = &response.followed {
                        let index = headings.iter().position(|h| &h.id == followed);
                        state.outline_jump = index.and_then(|index| state.heading_tops.get(index).copied());
                        log(ui, format!("Followed {followed}"));
                    }
                    if let Some((id, CurrentReason::Scroll)) = &response.current_change {
                        log(ui, format!("Current {id} (scroll)"));
                    }
                });
                ui.vertical(|ui| {
                    let mut region = ScrollRegion::new("outline-doc")
                        .scrollbar(ScrollbarMode::Overlay)
                        .max_height(320.0)
                        .max_width(380.0);
                    if let Some(top) = state.outline_jump.take() {
                        region = region.scroll_to(vec2(0.0, top));
                    }
                    let response = region.show(ui, |ui| {
                        ui.set_width(360.0);
                        let origin = ui.min_rect().min.y;
                        let theme = Theme::of(ui);
                        let mut tops = Vec::new();
                        for heading in &headings {
                            tops.push(ui.cursor().min.y - origin);
                            let size = match heading.level {
                                1 => theme.tokens.font_size_xl,
                                2 => theme.tokens.font_size_lg,
                                _ => theme.tokens.font_size_md,
                            };
                            ui.label(egui::RichText::new(&heading.label).size(size).strong());
                            ui.label(
                                egui::RichText::new(
                                    "A paragraph of sample text that stands in for the section's content, long enough to wrap over a few lines.",
                                )
                                .color(theme.muted()),
                            );
                            ui.add_space(12.0);
                        }
                        tops
                    });
                    state.heading_tops = response.inner;
                    let range = (response.content_size.y - response.viewport.height()).max(0.0);
                    ui.data_mut(|data| {
                        data.insert_temp(doc_id, (response.offset.y, range));
                    });
                });
            });
        },
    );
    section(
        ui,
        "Numbered, collapsed from level 2",
        "Entries carry outline numbers (decimal, then lower-alpha); sections at level 2 start collapsed, and a collapsed section holding the current heading keeps a fill.",
        |ui| {
            ui.vertical(|ui| {
                ui.set_width(260.0);
                let options = NumberOptions {
                    styles: vec![NumberStyle::Decimal, NumberStyle::LowerAlpha],
                    ..NumberOptions::default()
                };
                let response = Outline::new("numbered", &headings)
                    .numbered(options)
                    .collapse_below_level(2)
                    .default_current("events")
                    .show(ui);
                if let Some(expanded) = response.expanded_change {
                    log(ui, format!("Expanded: {}", expanded.join(", ")));
                }
            });
        },
    );
    section(
        ui,
        "Flat, loading and empty",
        "No nesting draws no toggles.",
        |ui| {
            ui.horizontal_top(|ui| {
                let flat: Vec<OutlineHeading> = ["Overview", "Install", "Usage", "License"]
                    .iter()
                    .map(|label| OutlineHeading::new(label.to_lowercase(), *label, 2))
                    .collect();
                ui.vertical(|ui| {
                    ui.set_width(180.0);
                    let _ = Outline::new("flat", &flat)
                        .default_current("usage")
                        .show(ui);
                });
                ui.vertical(|ui| {
                    ui.set_width(180.0);
                    let _ = Outline::new("loading", &[]).loading(true).show(ui);
                });
                ui.vertical(|ui| {
                    ui.set_width(180.0);
                    let _ = Outline::new("empty", &[])
                        .empty_text("No headings")
                        .show(ui);
                });
            });
        },
    );
}

fn rail_body(rail: &mut rusty_components::RailUi<'_>, current: &str) {
    rail.section(None, |rail| {
        for (label, icon, count) in [
            ("Inbox", Glyph::Envelope, 12),
            ("Starred", Glyph::Star, 0),
            ("Calendar", Glyph::Calendar, 3),
            ("Notifications", Glyph::Bell, 128),
        ] {
            let _ = rail.item(
                RailItem::new(label)
                    .icon(icon)
                    .count(count)
                    .current(current == label),
            );
        }
    });
    rail.section(Some("Projects"), |rail| {
        let _ = rail.group("Folders", Some(Glyph::Folder), |rail| {
            for label in ["Drafts", "Archive", "Shared"] {
                let _ = rail.item(RailItem::new(label).current(current == label));
            }
        });
        let _ = rail.item(
            RailItem::new("Team")
                .icon(Glyph::Users)
                .current(current == "Team"),
        );
        let _ = rail.item(RailItem::new("Reading list").current(current == "Reading list"));
    });
}

/// Navigation rails: expanded and resizable with a header and footer, and collapsed to icons.
pub fn navigation_rail(ui: &mut Ui, state: &mut ScrollState) {
    section(
        ui,
        "Expanded, resizable",
        "Sections, counts capped at 99+, a group that opens, a footer, and a handle on the end edge.",
        |ui| {
            let theme = Theme::of(ui);
            let (rect, _) = ui.allocate_exact_size(
                vec2(ui.available_width().min(640.0), 420.0),
                egui::Sense::hover(),
            );
            ui.painter().rect_stroke(
                rect,
                0.0,
                egui::Stroke::new(1.0, theme.border()),
                egui::StrokeKind::Outside,
            );
            ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                ui.horizontal_top(|ui| {
                    let current = state.rail_current.clone();
                    let response = NavigationRail::new("rail", "Main", &mut state.rail_collapsed)
                        .resizable(&mut state.rail_width)
                        .header(|ui| {
                            ui.label(egui::RichText::new("Workspace").strong());
                        })
                        .footer(|ui, collapsed| {
                            if collapsed {
                                ui.add(
                                    Button::icon(Glyph::QuestionMarkCircle, "Help").size(Size::Sm),
                                );
                            } else {
                                ui.add(
                                    Button::new("Help")
                                        .start_glyph(Glyph::QuestionMarkCircle)
                                        .size(Size::Sm),
                                );
                            }
                        })
                        .show(ui, |rail| rail_body(rail, &current));
                    if let Some(pressed) = response.pressed {
                        log(ui, format!("Opened {pressed}"));
                        state.rail_current = pressed;
                    }
                    if response.collapsed_changed {
                        log(ui, format!("Collapsed: {}", state.rail_collapsed));
                    }
                    if let Some((group, open)) = response.group_toggled {
                        log(ui, format!("{group} open: {open}"));
                    }
                    ui.vertical(|ui| {
                        ui.add_space(16.0);
                        ui.label(format!("Page: {}", state.rail_current));
                    });
                });
            });
        },
    );
    section(
        ui,
        "Collapsed",
        "Icons with tooltips, counts over the icon, monograms for items without one.",
        |ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(240.0, 380.0), egui::Sense::hover());
            ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                let current = state.rail_current.clone();
                let response =
                    NavigationRail::new("rail-small", "Compact", &mut state.small_rail_collapsed)
                        .show(ui, |rail| rail_body(rail, &current));
                if let Some(pressed) = response.pressed {
                    state.rail_current = pressed;
                }
            });
        },
    );
}

fn picture(ui: &mut Ui, index: usize, compact: bool) {
    let theme = Theme::of(ui);
    let width = ui.available_width();
    let height = if compact {
        ui.available_height().min(36.0)
    } else {
        width * 9.0 / 16.0
    };
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), egui::Sense::hover());
    let painter = ui.painter();
    let color = series_color(&theme, index, None);
    painter.rect_filled(rect, 0.0, Theme::mix(theme.canvas(), color, 0.25));
    let sun = rect.left_top() + vec2(rect.width() * 0.75, rect.height() * 0.3);
    painter.circle_filled(
        sun,
        rect.height() * 0.12,
        Theme::mix(theme.canvas(), color, 0.7),
    );
    let hills = [
        rect.left_bottom(),
        rect.left_top() + vec2(rect.width() * 0.3, rect.height() * 0.45),
        rect.left_top() + vec2(rect.width() * 0.55, rect.height() * 0.75),
        rect.left_top() + vec2(rect.width() * 0.8, rect.height() * 0.5),
        rect.right_bottom(),
    ];
    painter.add(egui::Shape::convex_polygon(
        hills.to_vec(),
        color,
        egui::Stroke::NONE,
    ));
}

const SLIDES: [(&str, &str); 5] = [
    ("Morning", "Light over the first hill."),
    ("Noon", "The valley at midday."),
    ("Dusk", "Long shadows across the ridge."),
    ("Rain", "Clouds rolling in from the west."),
    ("Night", "A clear sky over the plain."),
];

fn slide(ui: &mut Ui, index: usize) {
    picture(ui, index, false);
    let theme = Theme::of(ui);
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.add_space(12.0); // figcaption padding: 8px 12px
        ui.vertical(|ui| {
            ui.label(
                egui::RichText::new(cycled(&SLIDES, index).0)
                    .strong()
                    .color(theme.text()),
            );
            ui.label(egui::RichText::new(cycled(&SLIDES, index).1).color(theme.muted()));
        });
    });
    ui.add_space(8.0);
}

/// Carousels: dots, thumbnails, several slides a page, rotation and swiping.
pub fn carousel(ui: &mut Ui, state: &mut ScrollState) {
    section(
        ui,
        "Dots",
        "Previous and next, dots, the arrow keys with focus inside, and a swipe across the pictures.",
        |ui| {
            ui.add(Switch::new(&mut state.looping, "Loop"));
            let response = Carousel::new("dots", "Landscapes", SLIDES.len())
                .index(&mut state.slide)
                .looping(state.looping)
                .swiping(true)
                .show(ui, slide);
            if let Some(index) = response.changed {
                log(ui, format!("Showing slide {}", index + 1));
            }
        },
    );
    section(
        ui,
        "Thumbnails, mounted when visited",
        "Pickers drawn from each slide's picture.",
        |ui| {
            let _ = Carousel::new("thumbs", "Landscapes with thumbnails", SLIDES.len())
                .thumbnails(|ui, index| picture(ui, index, true))
                .mount_slides(MountSlides::Visited)
                .show(ui, slide);
        },
    );
    section(
        ui,
        "Two slides a page",
        "Each page shows two slides side by side and a move advances two.",
        |ui| {
            let _ = Carousel::new("pages", "Landscapes, two a page", SLIDES.len())
                .slides_per_page(2)
                .show(ui, slide);
        },
    );
    section(
        ui,
        "Rotating",
        "Shows the next slide every three seconds; hovering or focusing it pauses, the button stops it.",
        |ui| {
            let response = Carousel::new("rotating", "Rotating landscapes", SLIDES.len())
                .index(&mut state.autoplay_slide)
                .autoplay(true)
                .interval(3.0)
                .pagination(CarouselPagination::Dots)
                .show(ui, slide);
            caption(
                ui,
                if response.rotating {
                    "Rotating"
                } else {
                    "Paused or stopped"
                },
            );
        },
    );
}

/// What the tree samples keep between frames.
#[derive(Debug)]
pub struct TreeLabState {
    files: Vec<TreeNode>,
    files_state: TreeState,
    draft: Option<TreeDraft>,
    layers: Vec<TreeNode>,
    layers_state: TreeState,
    /// The layers hidden, locked and picked.
    hidden: BTreeSet<String>,
    locked: BTreeSet<String>,
    layer: Option<String>,
    current: Option<String>,
    query: String,
    checks: TreeState,
    lazy: Vec<TreeNode>,
    lazy_state: TreeState,
    loading_until: Vec<(String, f64)>,
    failed_once: bool,
    failed: Option<String>,
    marks: TreeState,
    big: Vec<TreeNode>,
    big_state: TreeState,
}

fn file_nodes() -> Vec<TreeNode> {
    vec![
        TreeNode::new("src", "src")
            .icon(Glyph::Folder)
            .children(vec![
                TreeNode::new("src/main", "main.rs")
                    .icon(Glyph::Document)
                    .meta("2 KB")
                    .status(Some(StatusDot::new(Tone::Warning, "Unsaved changes"))),
                TreeNode::new("src/lib", "lib.rs")
                    .icon(Glyph::Document)
                    .meta("14 KB")
                    .new_mark(true),
                TreeNode::new("src/widgets", "widgets")
                    .icon(Glyph::Folder)
                    .children(vec![
                        TreeNode::new("src/widgets/button", "button.rs").icon(Glyph::Document),
                        TreeNode::new("src/widgets/menu", "menu.rs").icon(Glyph::Document),
                        TreeNode::new("src/widgets/tree", "tree.rs").icon(Glyph::Document),
                    ]),
            ]),
        TreeNode::new("docs", "docs")
            .icon(Glyph::Folder)
            .children(vec![
                TreeNode::new(
                    "docs/long",
                    "Notes on the two cold frames behind the shed and what grew in them, second version.md",
                ).icon(Glyph::Document),
                TreeNode::new("docs/guide", "Getting started")
                    .icon(Glyph::BookOpen)
                    .meta("installation-and-configuration-guide.md"),
                TreeNode::new("docs/cafe", "Café notes.md")
                    .icon(Glyph::BookOpen)
                    .dimmed(true),
            ]),
        TreeNode::new("readme", "README.md")
            .icon(Glyph::Document)
            .meta("4 KB"),
        TreeNode::new("license", "LICENSE")
            .icon(Glyph::Document)
            .disabled(true),
    ]
}

fn layer_nodes() -> Vec<TreeNode> {
    let trees = (1..=400).map(|n| TreeNode::new(format!("tree-{n}"), format!("Tree {n}")));
    vec![
        TreeNode::new("house", "House").children(vec![
            TreeNode::new("roof", "Roof"),
            TreeNode::new("door", "Door"),
            TreeNode::new("windows", "Windows"),
        ]),
        TreeNode::new("forest", "Forest").children(trees.collect()),
        TreeNode::new("ground", "Ground"),
    ]
}

/// Adds the file named in the draft; the reason when there is one of that name.
fn add_file(nodes: &mut Vec<TreeNode>, parent: Option<&str>, name: &str) -> Result<String, String> {
    let id = parent.map_or_else(|| name.to_owned(), |parent| format!("{parent}/{name}"));
    let mut folder = None;
    let mut stack: Vec<&mut TreeNode> = Vec::new();
    match parent {
        None => folder = Some(nodes),
        Some(_) => stack.extend(nodes.iter_mut()),
    }
    while let Some(node) = stack.pop() {
        if Some(node.id.as_str()) == parent {
            folder = Some(&mut node.children);
            break;
        }
        stack.extend(node.children.iter_mut());
    }
    let Some(folder) = folder else {
        return Err("The folder is gone.".to_owned());
    };
    if folder.iter().any(|node| node.label == name) {
        return Err(format!(
            "There is a file named {name} here already. Choose another name."
        ));
    }
    folder.push(TreeNode::new(id.clone(), name).icon(Glyph::Document));
    Ok(id)
}

fn check_nodes() -> Vec<TreeNode> {
    vec![
        TreeNode::new("fruit", "Fruit").children(vec![
            TreeNode::new("apple", "Apple"),
            TreeNode::new("pear", "Pear"),
            TreeNode::new("plum", "Plum").disabled(true),
        ]),
        TreeNode::new("vegetables", "Vegetables").children(vec![
            TreeNode::new("leaves", "Leaves").children(vec![
                TreeNode::new("kale", "Kale"),
                TreeNode::new("chard", "Chard"),
            ]),
            TreeNode::new("roots", "Roots").children(vec![
                TreeNode::new("beet", "Beet"),
                TreeNode::new("carrot", "Carrot"),
            ]),
        ]),
    ]
}

fn mark_nodes() -> Vec<TreeNode> {
    vec![
        TreeNode::new("inbox", "Inbox").section("mail", "Mail"),
        TreeNode::new("sent", "Sent").section("mail", "Mail"),
        TreeNode::new("projects", "Projects")
            .section("work", "Work")
            .children(vec![
                TreeNode::new("alpha", "Alpha"),
                TreeNode::new("beta", "Beta").new_mark(true),
            ]),
        TreeNode::new("archive", "Archive").section("work", "Work"),
    ]
}

fn big_nodes() -> Vec<TreeNode> {
    (0..30)
        .map(|group| {
            TreeNode::new(format!("g{group}"), format!("Group {}", group + 1))
                .icon(Glyph::Folder)
                .children(
                    (0..10)
                        .map(|item| {
                            TreeNode::new(
                                format!("g{group}-{item}"),
                                format!("Item {}.{}", group + 1, item + 1),
                            )
                        })
                        .collect(),
                )
        })
        .collect()
}

impl Default for TreeLabState {
    fn default() -> Self {
        let mut files_state = TreeState::default();
        files_state.expanded.insert("src".to_owned());
        files_state.expanded.insert("src/widgets".to_owned());
        let mut checks = TreeState::default();
        checks
            .expanded
            .extend(["fruit", "vegetables", "leaves"].map(str::to_owned));
        checks.selected.insert("kale".to_owned());
        let mut marks = TreeState::default();
        marks.expanded.insert("projects".to_owned());
        marks.selected.insert("alpha".to_owned());
        let mut big_state = TreeState::default();
        big_state
            .expanded
            .extend((0..30).map(|group| format!("g{group}")));
        Self {
            files: file_nodes(),
            files_state,
            draft: None,
            layers: layer_nodes(),
            layers_state: TreeState {
                expanded: BTreeSet::from(["house".to_owned()]),
                ..TreeState::default()
            },
            hidden: BTreeSet::from(["door".to_owned()]),
            locked: BTreeSet::from(["ground".to_owned()]),
            layer: Some("roof".to_owned()),
            current: Some("src/lib".to_owned()),
            query: String::new(),
            checks,
            lazy: vec![
                TreeNode::new("remote", "Remote folder")
                    .icon(Glyph::Folder)
                    .has_children(true),
                TreeNode::new("flaky", "Flaky folder (fails once)")
                    .icon(Glyph::Folder)
                    .has_children(true),
            ],
            lazy_state: TreeState::default(),
            loading_until: Vec::new(),
            failed_once: false,
            failed: None,
            marks,
            big: big_nodes(),
            big_state,
        }
    }
}

fn rename_node(nodes: &mut [TreeNode], id: &str, name: &str) {
    let mut stack: Vec<&mut TreeNode> = nodes.iter_mut().collect();
    while let Some(node) = stack.pop() {
        if node.id == id {
            name.clone_into(&mut node.label);
            return;
        }
        stack.extend(node.children.iter_mut());
    }
}

/// The expanded rows, for the lab's event log.
fn expanded_list(state: &TreeState) -> String {
    listed(&state.expanded, "none")
}

/// The row a new file is named in.
fn new_file() -> TreeDraft {
    TreeDraft::new("File name")
        .placeholder("notes.md")
        .icon(Glyph::Document)
        .buttons("Create file", "Cancel new file")
}

/// Layers with an eye and a lock before their names.
fn layers(ui: &mut Ui, state: &mut TreeLabState) {
    section(
        ui,
        "Controls before the name",
        "The eye hides a layer and greys its name, the lock keeps a top layer in place; names of one level line up. The forest holds four hundred trees, of which only those in view are drawn. Right-click a row for a menu with a check.",
        |ui| {
            ui.vertical(|ui| {
                ui.set_width(ui.available_width().min(320.0));
                let asked = Cell::new(None);
                let ask = |set: &'static str, id: &str| asked.set(Some((set, id.to_owned())));
                let (hidden, locked) = (&state.hidden, &state.locked);
                for node in &mut state.layers {
                    node.dimmed = hidden.contains(&node.id);
                    for child in &mut node.children {
                        child.dimmed = node.dimmed || hidden.contains(&child.id);
                    }
                }
                let response = Tree::new("layers", "Layers")
                    .actions(true)
                    .current(state.layer.as_deref())
                    .max_height(240.0)
                    .leading_controls(|ui, node| {
                        let shown = !hidden.contains(&node.id);
                        let glyph = if shown { Glyph::Eye } else { Glyph::EyeSlash };
                        let small = |glyph, label: String| {
                            Button::icon(glyph, label)
                                .variant(rusty_components::Variant::Ghost)
                                .size(Size::Xs)
                        };
                        let eye = small(glyph, format!("Show {}", node.label)).selected(shown);
                        if ui.add(eye).clicked() {
                            ask("hidden", &node.id);
                        }
                        if ["house", "forest", "ground"].contains(&node.id.as_str()) {
                            let on = locked.contains(&node.id);
                            let lock = small(Glyph::LockClosed, format!("Lock {}", node.label));
                            if ui.add(lock.selected(on)).clicked() {
                                ask("locked", &node.id);
                            }
                        }
                    })
                    .item_menu_with(|menu, node| {
                        let mut shown = !hidden.contains(&node.id);
                        if menu.checkbox(&mut shown, "Show").clicked() {
                            ask("hidden", &node.id);
                        }
                    })
                    .show(ui, &state.layers, &mut state.layers_state, |_, _| {});
                if let Some(layer) = response.action {
                    state.layer = Some(layer);
                }
                if let Some((set, id)) = asked.into_inner() {
                    log(ui, format!("Toggled {set}: {id}"));
                    let set = if set == "hidden" {
                        &mut state.hidden
                    } else {
                        &mut state.locked
                    };
                    if !set.remove(&id) {
                        set.insert(id);
                    }
                    ui.ctx().request_repaint();
                }
            });
        },
    );
}

/// Trees: files with actions, renaming and a filter; checkbox selection with propagation;
/// children loaded on demand; marks and sections; a large virtualized tree.
pub fn tree(ui: &mut Ui, scroll: &mut ScrollState) {
    let state = &mut scroll.tree;
    section(
        ui,
        "Files",
        "Icons, metadata, a new mark, a current row, row actions and menus that end with Expand all and Collapse all, F2 to rename, and a filter that keeps ancestors open (try \"cafe\"). New file, in a folder's menu or over the tree, adds a row to name; README.md is refused at the top. A dot marks unsaved changes.",
        |ui| {
            let _ = SearchField::new("Filter", &mut state.query)
                .width(240.0)
                .show(ui);
            if ui.add(Button::new("New file").size(Size::Sm)).clicked() {
                state.draft = Some(new_file());
            }
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.set_width(ui.available_width().min(420.0));
                let response = Tree::new("files", "Files")
                    .actions(true)
                    .current(state.current.as_deref())
                    .renamable(true)
                    .draft(state.draft.as_mut())
                    .filter(&state.query)
                    .empty_text("No matching files")
                    .item_menu_entries(|node| {
                        if node.children.is_empty() {
                            vec![
                                MenuEntry::item("open", "Open")
                                    .glyph(Glyph::Document)
                                    .into(),
                                MenuEntry::item("rename", "Rename")
                                    .glyph(Glyph::PencilSquare)
                                    .into(),
                            ]
                        } else {
                            vec![MenuEntry::item("new", "New file").glyph(Glyph::Plus).into()]
                        }
                    })
                    .show(ui, &state.files, &mut state.files_state, |ui, node| {
                        if node.children.is_empty() && !node.disabled {
                            let _ = ui.add(
                                Button::icon(
                                    Glyph::EllipsisHorizontal,
                                    format!("More for {}", node.label),
                                )
                                .variant(rusty_components::Variant::Ghost)
                                .size(Size::Xs),
                            );
                        }
                    });
                if let Some(action) = response.action {
                    log(ui, format!("Opened {action}"));
                    state.current = Some(action);
                }
                if let Some(row) = response.double_clicked {
                    log(ui, format!("Double-clicked {row}"));
                }
                if let Some((id, name)) = response.renamed {
                    log(ui, format!("Renamed {id} to {name}"));
                    rename_node(&mut state.files, &id, &name);
                }
                if let Some((id, entry)) = response.menu_action {
                    log(ui, format!("Menu {entry} on {id}"));
                    if entry == "new" {
                        state.draft = Some(new_file().parent(id));
                    }
                }
                match (response.draft, &mut state.draft) {
                    (Some(TreeDraftAction::Create(name)), Some(draft)) => {
                        match add_file(&mut state.files, draft.parent.as_deref(), &name) {
                            Ok(id) => {
                                log(ui, format!("Created {id}"));
                                state.draft = None;
                            }
                            Err(why) => draft.error = Some(why),
                        }
                    }
                    (Some(TreeDraftAction::Cancel), draft) => *draft = None,
                    (Some(TreeDraftAction::Create(_)) | None, _) => {}
                }
                if response.expanded_changed {
                    log(
                        ui,
                        format!("Expanded: {}", expanded_list(&state.files_state)),
                    );
                }
            });
        },
    );
    layers(ui, state);
    section(
        ui,
        "Checkbox selection with propagation",
        "Selecting a branch selects its enabled children; a branch with some selected shows mixed. Plum is disabled.",
        |ui| {
            ui.vertical(|ui| {
                ui.set_width(ui.available_width().min(320.0));
                let response = Tree::new("checks", "Produce")
                    .selection_mode(rusty_components::SelectionMode::Multiple)
                    .checkbox_selection(true)
                    .selection_propagation(true)
                    .show(ui, &check_nodes(), &mut state.checks, |_, _| {});
                if response.selection_changed {
                    log(
                        ui,
                        format!("Selected: {}", listed(&state.checks.selected, "")),
                    );
                }
            });
        },
    );
    section(
        ui,
        "Children loaded on demand",
        "Expanding asks for the children; a loading row shows until they arrive, and a failure offers Retry.",
        |ui| {
            let now = ui.input(|input| input.time);
            let mut arrived = Vec::new();
            state.loading_until.retain(|(id, until)| {
                if now >= *until {
                    arrived.push(id.clone());
                    false
                } else {
                    true
                }
            });
            for id in arrived {
                if id == "flaky" && !state.failed_once {
                    state.failed_once = true;
                    state.failed = Some(id);
                    continue;
                }
                if let Some(node) = state.lazy.iter_mut().find(|node| node.id == id) {
                    node.children = (1..=3)
                        .map(|n| {
                            TreeNode::new(format!("{id}-{n}"), format!("Loaded file {n}"))
                                .icon(Glyph::Document)
                        })
                        .collect();
                }
            }
            if !state.loading_until.is_empty() {
                ui.ctx().request_repaint();
            }
            ui.vertical(|ui| {
                ui.set_width(ui.available_width().min(360.0));
                let mut tree = Tree::new("lazy", "Remote files")
                    .pending(state.loading_until.iter().map(|(id, _)| id.clone()));
                if let Some(failed) = &state.failed {
                    tree = tree.load_error(failed.clone(), "The folder could not be read.");
                }
                let response = tree.show(ui, &state.lazy, &mut state.lazy_state, |_, _| {});
                for (id, reason) in response.load {
                    log(ui, format!("Load {id} ({reason:?})"));
                    state.failed = None;
                    state.loading_until.push((id, now + 1.2));
                }
            });
        },
    );
    section(
        ui,
        "Marks, plus and minus, sections",
        "Dots for the current and selected rows, plus and minus glyphs, a medium size and category headings.",
        |ui| {
            ui.vertical(|ui| {
                ui.set_width(ui.available_width().min(320.0));
                let _ = Tree::new("marks", "Folders")
                    .selection_mode(rusty_components::SelectionMode::Single)
                    .selection_behavior(rusty_components::SelectionBehavior::Replace)
                    .current(Some("inbox"))
                    .marks(TreeCurrentMark::Dot, SelectedMark::Caret)
                    .expand_glyph(ExpandGlyph::PlusMinus)
                    .size(Size::Md)
                    .show(ui, &mark_nodes(), &mut state.marks, |_, _| {});
            });
        },
    );
    section(
        ui,
        "Large and virtualized",
        "Three hundred rows in a bounded height draw only the rows in view.",
        |ui| {
            ui.vertical(|ui| {
                ui.set_width(ui.available_width().min(320.0));
                let _ = Tree::new("big", "Groups")
                    .selection_mode(rusty_components::SelectionMode::Multiple)
                    .selection_behavior(rusty_components::SelectionBehavior::Replace)
                    .max_height(240.0)
                    .show(ui, &state.big, &mut state.big_state, |_, _| {});
            });
        },
    );
    section(ui, "Loading and empty", "", |ui| {
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(200.0);
                let _ = Tree::new("loading", "Loading").loading(true).show(
                    ui,
                    &[],
                    &mut TreeState::default(),
                    |_, _| {},
                );
            });
            ui.vertical(|ui| {
                ui.set_width(200.0);
                let _ = Tree::new("empty", "Empty").empty_text("No folders").show(
                    ui,
                    &[],
                    &mut TreeState::default(),
                    |_, _| {},
                );
            });
        });
    });
    crate::option_labs::tree(ui);
}
