//! The scrolling and navigation collection labs: scroll regions, outlines, navigation rails and
//! carousels.

use egui::{Ui, vec2};
use rusty_components::{
    Button, Carousel, CarouselPagination, CurrentReason, Glyph, MountSlides, NavigationRail,
    NumberOptions, NumberStyle, Outline, OutlineHeading, OverviewMarker, RailItem, ScrollAxis,
    ScrollRegion, ScrollbarMode, ScrollbarVisibility, Size, Switch, Theme, scroll_spy,
    series_color,
};

use crate::section::{caption, section};

/// What the scroll samples keep between frames.
#[derive(Debug)]
pub struct ScrollState {
    events: Vec<String>,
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
}

impl Default for ScrollState {
    fn default() -> Self {
        Self {
            events: Vec::new(),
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
        }
    }
}

impl ScrollState {
    /// The events the samples reported, newest last.
    pub fn events(&self) -> &[String] {
        &self.events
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
        let fruit = FRUITS[index % FRUITS.len()];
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
                state.events.push("Reached the top".to_owned());
            }
            if response.bottom_reached {
                state.events.push("Reached the bottom".to_owned());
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
        "Overlay bars shown always, while scrolling, or while hovered.",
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
                    .map(|index| headings[index].id.as_str())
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
                        state.events.push(format!("Followed {followed}"));
                    }
                    if let Some((id, CurrentReason::Scroll)) = &response.current_change {
                        state.events.push(format!("Current {id} (scroll)"));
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
                    state
                        .events
                        .push(format!("Expanded: {}", expanded.join(", ")));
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
                        state.events.push(format!("Opened {pressed}"));
                        state.rail_current = pressed;
                    }
                    if response.collapsed_changed {
                        state
                            .events
                            .push(format!("Collapsed: {}", state.rail_collapsed));
                    }
                    if let Some((group, open)) = response.group_toggled {
                        state.events.push(format!("{group} open: {open}"));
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
                egui::RichText::new(SLIDES[index].0)
                    .strong()
                    .color(theme.text()),
            );
            ui.label(egui::RichText::new(SLIDES[index].1).color(theme.muted()));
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
                state.events.push(format!("Showing slide {}", index + 1));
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
