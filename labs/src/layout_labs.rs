//! The layout labs: stacks, clusters and grids; toolbar rows and status bars; split views; dock
//! panels.

use egui::{Rect, RichText, Sense, Stroke, Ui, UiBuilder, vec2};
use rusty_components::{
    AppearanceMode, Badge, BadgeVariant, BarUi, Button, Cluster, Columns, DockPane, DockPaneUi,
    DockPanel, DockPosition, DockUserAppearance, DockUserMenu, Glyph, Grid, Menu, MenuItem,
    Orientation, Pane, Ratio, ResizeHandle, SegmentedChoice, Size, Space, SplitTabs, SplitTabsNode,
    SplitView, Stack, StatusBar, Theme, ToggleButton, Tone, ToolbarItem, ToolbarOverflow,
    ToolbarRow, Variant, fixed_split, theme::Weight,
};

use crate::section::{caption, cycled, log, row, section};

/// What the layout samples keep between frames.
#[derive(Debug)]
pub struct LayoutState {
    space: Space,
    columns: usize,
    bold: bool,
    italic: bool,
    handle: f32,
    share: f32,
    narrow_width: f32,
    appearance: AppearanceMode,
    workspace: SplitTabsNode<&'static str>,
    stacked: SplitTabsNode<&'static str>,
}

impl Default for LayoutState {
    fn default() -> Self {
        Self {
            space: Space::Md,
            columns: 3,
            bold: true,
            italic: false,
            handle: 220.0,
            share: 40.0,
            narrow_width: 520.0,
            appearance: AppearanceMode::System,
            workspace: SplitTabsNode::split(
                "workspace",
                Orientation::Horizontal,
                vec![
                    SplitTabsNode::group("left", vec!["Harbour", "Lighthouse", "Ferry"]),
                    SplitTabsNode::group("right", vec!["Orchard", "Meadow"]),
                ],
            ),
            stacked: SplitTabsNode::split(
                "stacked",
                Orientation::Vertical,
                vec![
                    SplitTabsNode::group("top", vec!["Summary", "Details"]),
                    SplitTabsNode::group("bottom", vec![]),
                ],
            ),
        }
    }
}

/// A fixed-size application frame on the lab stage, outlined, for `content` to fill.
pub(crate) fn app_frame(ui: &mut Ui, height: f32, content: impl FnOnce(&mut Ui)) {
    let theme = Theme::of(ui);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, theme.canvas());
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(rect.shrink(1.0))
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    content(&mut child);
    ui.painter().rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0, theme.border_strong()),
        egui::StrokeKind::Inside,
    );
}

fn muted(ui: &mut Ui, text: &str) {
    let theme = Theme::of(ui);
    ui.label(
        RichText::new(text)
            .font(theme.font(theme.tokens.font_size_md, Weight::Regular))
            .color(theme.muted()),
    );
}

fn heading(ui: &mut Ui, text: &str) {
    let theme = Theme::of(ui);
    ui.label(
        RichText::new(text)
            .font(theme.font(theme.tokens.font_size_md, Weight::Strong))
            .color(theme.text()),
    );
}

/// A sample box with a label, for the layout primitives.
fn tile(ui: &mut Ui, text: &str, height: f32) {
    let theme = Theme::of(ui);
    let width = ui.available_width().min(if ui.layout().is_horizontal() {
        96.0
    } else {
        f32::INFINITY
    });
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let radius = rusty_components::theme::radius(theme.tokens.radius);
    ui.painter().rect(
        rect,
        radius,
        theme.surface(),
        Stroke::new(1.0, theme.border()),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        theme.font(theme.tokens.font_size_sm, Weight::Regular),
        theme.muted(),
    );
}

/// Stacks, clusters and grids.
pub fn layout(ui: &mut Ui, state: &mut LayoutState) {
    section(
        ui,
        "Spacing scale",
        "Stacks and clusters take one step of the scale for their gap.",
        |ui| {
            let mut index = Space::ALL
                .iter()
                .position(|s| *s == state.space)
                .unwrap_or(5);
            let names: Vec<(usize, &str)> = Space::ALL
                .iter()
                .enumerate()
                .map(|(i, s)| (i, s.name()))
                .collect();
            let _ = ui.add(SegmentedChoice::new(&mut index, names).size(Size::Sm));
            state.space = Space::ALL.get(index).copied().unwrap_or(state.space);
            ui.add_space(12.0);
            ui.columns_const(|[left, right]| {
                caption(left, &format!("Stack, space {}", state.space.name()));
                Stack::new().space(state.space).show(left, |ui| {
                    for text in ["First", "Second", "Third"] {
                        tile(ui, text, 32.0);
                    }
                });
                caption(right, &format!("Cluster, space {}", state.space.name()));
                Cluster::new().space(state.space).show(right, |ui| {
                    for text in ["One", "Two", "Three", "Four", "Five", "Six"] {
                        tile(ui, text, 32.0);
                    }
                });
            });
        },
    );
    section(
        ui,
        "Cluster",
        "A wrapping row of controls, centred on the row.",
        |ui| {
            Cluster::new().show(ui, |ui| {
                for (text, tone) in [
                    ("Draft", Tone::Neutral),
                    ("In review", Tone::Info),
                    ("Approved", Tone::Success),
                    ("Blocked", Tone::Danger),
                    ("Needs data", Tone::Warning),
                ] {
                    let _ = ui.add(Badge::new(text).tone(tone));
                }
                let _ = ui.add(
                    Button::new("Add label")
                        .variant(Variant::Ghost)
                        .size(Size::Sm),
                );
            });
        },
    );
    section(
        ui,
        "Grid",
        "Equal columns; a cell may span several. Fit makes as many columns at least 160 px wide as fit.",
        |ui| {
            row(ui, |ui| {
                for columns in [2, 3, 4, 6] {
                    if ui
                        .add(
                            Button::new(format!("{columns} columns"))
                                .variant(Variant::Secondary)
                                .size(Size::Sm)
                                .selected(state.columns == columns),
                        )
                        .clicked()
                    {
                        state.columns = columns;
                    }
                }
            });
            ui.add_space(8.0);
            Grid::new(Columns::Count(state.columns))
                .space(Space::Md)
                .show(ui, |grid| {
                    grid.cell_span(grid.columns(), |ui| tile(ui, "Header, full width", 36.0));
                    grid.cell_span(2, |ui| tile(ui, "Span 2", 56.0));
                    for index in 1..=7 {
                        grid.cell(|ui| tile(ui, &format!("Cell {index}"), 56.0));
                    }
                });
            ui.add_space(12.0);
            caption(ui, "Fit, at least 160 px");
            Grid::new(Columns::Fit(160.0))
                .space(Space::Md)
                .show(ui, |grid| {
                    for name in [
                        "Revenue", "Orders", "Visitors", "Refunds", "Returns", "Reviews",
                    ] {
                        grid.cell(|ui| tile(ui, name, 64.0));
                    }
                });
        },
    );
}

/// Tools the overflow samples lay out.
/// Ghost buttons named `tools` in the leading group and a Done button after them.
fn tools_and_done(row: &mut BarUi<'_>, tools: &[&str]) {
    row.leading(|ui| {
        for name in tools {
            let _ = ui.add(Button::new(*name).variant(Variant::Ghost).size(Size::Sm));
        }
    });
    row.trailing(|ui| {
        let _ = ui.add(Button::new("Done").variant(Variant::Primary).size(Size::Sm));
    });
}

const TOOLS: [&str; 9] = [
    "Heading",
    "Bold",
    "Italic",
    "Underline",
    "Strike",
    "Code",
    "Quote",
    "List",
    "Link",
];

/// Toolbar rows and status bars.
pub fn toolbar_row(ui: &mut Ui, state: &mut LayoutState) {
    section(
        ui,
        "Plain row",
        "Groups at the start, separators between them, and a trailing group at the end.",
        |ui| {
            ToolbarRow::new("plain").show(ui, |row| {
                row.leading(|ui| {
                    let _ =
                        ui.add(Button::icon(Glyph::ArrowUturnLeft, "Undo").variant(Variant::Ghost));
                    let _ = ui
                        .add(Button::icon(Glyph::ArrowUturnRight, "Redo").variant(Variant::Ghost));
                });
                row.separator();
                row.leading(|ui| {
                    let _ = ui.add(ToggleButton::icon(&mut state.bold, Glyph::Bold, "Bold"));
                    let _ = ui.add(ToggleButton::icon(
                        &mut state.italic,
                        Glyph::Italic,
                        "Italic",
                    ));
                });
                row.separator();
                row.leading(|ui| {
                    let _ = ui.add(Button::icon(Glyph::Link, "Link").variant(Variant::Ghost));
                    let _ = ui.add(Button::icon(Glyph::Photo, "Image").variant(Variant::Ghost));
                });
                row.trailing(|ui| {
                    let _ = ui.add(Button::new("Share").variant(Variant::Secondary));
                    if ui
                        .add(Button::new("Publish").variant(Variant::Primary))
                        .clicked()
                    {
                        log(ui, "Publish pressed");
                    }
                });
            });
        },
    );
    section(
        ui,
        "Surface row",
        "The surface variant draws the row on the surface color with a border.",
        |ui| {
            ToolbarRow::new("surface").surface(true).show(ui, |row| {
                row.leading(|ui| {
                    let _ = ui.add(
                        Button::new("Filter")
                            .start_glyph(Glyph::Funnel)
                            .variant(Variant::Ghost)
                            .size(Size::Sm),
                    );
                    let _ = ui.add(
                        Button::new("Sort")
                            .start_glyph(Glyph::ArrowsUpDown)
                            .variant(Variant::Ghost)
                            .size(Size::Sm),
                    );
                });
                row.trailing(|ui| {
                    let _ = ui.add(Badge::new("128 rows").size(Size::Sm));
                    let _ = ui.add(
                        Button::icon(Glyph::ArrowPath, "Refresh")
                            .variant(Variant::Ghost)
                            .size(Size::Sm),
                    );
                });
            });
        },
    );
    section(
        ui,
        "Wrapping row",
        "In a narrow space, the controls that do not fit before the trailing group wrap onto more rows, as ui-components' default overflow does.",
        |ui| {
            ui.allocate_ui(egui::vec2(300.0_f32.min(ui.available_width()), 0.0), |ui| {
                ToolbarRow::new("wrapping").surface(true).show(ui, |row| {
                    tools_and_done(
                        row,
                        &["Heading", "Bold", "Italic", "Underline", "Link", "Quote"],
                    );
                });
            });
        },
    );
    section(
        ui,
        "Scrolling row",
        "overflow(Scroll) keeps one row that scrolls sideways; paging buttons sit over the edges that hide tools.",
        |ui| {
            ui.allocate_ui(egui::vec2(360.0_f32.min(ui.available_width()), 0.0), |ui| {
                ToolbarRow::new("scrolling")
                    .surface(true)
                    .overflow(ToolbarOverflow::Scroll)
                    .show(ui, |row| tools_and_done(row, &TOOLS));
            });
        },
    );
    section(
        ui,
        "More menu",
        "overflow(Menu) keeps the tools that fit, highest priority first (Link here), and lists the rest in a more menu.",
        |ui| {
            ui.allocate_ui(egui::vec2(360.0_f32.min(ui.available_width()), 0.0), |ui| {
                let items: Vec<ToolbarItem> = TOOLS
                    .iter()
                    .map(|name| {
                        ToolbarItem::new(name.to_lowercase(), *name)
                            .priority(i32::from(*name == "Link"))
                    })
                    .collect();
                let chosen = ToolbarRow::new("more-menu")
                    .surface(true)
                    .overflow(ToolbarOverflow::Menu)
                    .show(ui, |row| {
                        row.items(&items, |ui, item| {
                            if ui
                                .add(
                                    Button::new(item.label.as_str())
                                        .variant(Variant::Ghost)
                                        .size(Size::Sm),
                                )
                                .clicked()
                            {
                                log(ui, format!("{} pressed", item.label));
                            }
                        })
                    });
                if let Some(id) = chosen {
                    log(ui, format!("{id} chosen from the menu"));
                }
            });
        },
    );
    section(
        ui,
        "Status bar",
        "A strip of status items along the bottom of a view, in muted small text.",
        |ui| {
            StatusBar::new("status").show(ui, |bar| {
                bar.leading(|ui| {
                    ui.label("Ln 42, Col 7");
                });
                bar.separator();
                bar.leading(|ui| {
                    ui.label("Spaces: 4");
                });
                bar.separator();
                bar.leading(|ui| {
                    ui.label("UTF-8");
                });
                bar.trailing(|ui| {
                    let _ = ui.add(Badge::new("Saved").tone(Tone::Success).size(Size::Sm));
                    ui.label("3 collaborators");
                });
            });
        },
    );
}

fn pane_text(ui: &mut Ui, title: &str, lines: &[&str]) {
    heading(ui, title);
    ui.add_space(4.0);
    for line in lines {
        muted(ui, line);
    }
}

/// Split views and the resize handle on its own.
pub fn split_view(ui: &mut Ui, state: &mut LayoutState) {
    section(
        ui,
        "Resizable split",
        "Drag a bar or focus it and use the arrow keys (Shift for small steps, Home and End for the bounds). Enter collapses the navigation pane; dragging it below half its minimum does too. The inspector keeps 240 px as the split resizes.",
        |ui| {
            app_frame(ui, 320.0, |ui| {
                let response = SplitView::new("lab-three")
                    .pane(
                        Pane::percent("navigation")
                            .default_size(24.0)
                            .min(15.0)
                            .max(40.0)
                            .collapsible(true),
                    )
                    .pane(Pane::percent("document"))
                    .pane(
                        Pane::pixel("inspector")
                            .default_size(240.0)
                            .min(160.0)
                            .max(400.0),
                    )
                    .show(ui, |ui, pane| {
                        egui::Frame::NONE
                            .inner_margin(12)
                            .show(ui, |ui| match pane {
                                "navigation" => pane_text(
                                    ui,
                                    "Navigation",
                                    &["Overview", "Chapters", "Figures", "References"],
                                ),
                                "document" => pane_text(
                                    ui,
                                    "Document",
                                    &[
                                        "The main pane takes the space the others leave.",
                                        "Percent panes share what the pixel pane leaves.",
                                    ],
                                ),
                                _ => pane_text(
                                    ui,
                                    "Inspector",
                                    &["Width 240 px by default", "Between 160 and 400 px"],
                                ),
                            });
                    });
                if response.changed_end {
                    let sizes: Vec<String> = response
                        .state
                        .ids
                        .iter()
                        .zip(&response.state.sizes)
                        .map(|(id, size)| format!("{id} {size:.0}"))
                        .collect();
                    log(ui, format!("Sizes: {}", sizes.join(", ")));
                }
            });
        },
    );
    section(
        ui,
        "Stacked",
        "A vertical split: an editor over its output.",
        |ui| {
            app_frame(ui, 260.0, |ui| {
                let _ = SplitView::new("lab-stacked")
                    .orientation(Orientation::Vertical)
                    .pane(Pane::percent("editor").default_size(65.0))
                    .pane(Pane::percent("output").collapsible(true))
                    .handle_size(Size::Sm)
                    .show(ui, |ui, pane| {
                        egui::Frame::NONE.inner_margin(12).show(ui, |ui| {
                            if pane == "editor" {
                                pane_text(
                                    ui,
                                    "Editor",
                                    &["fn main() {", "    println!(\"hello\");", "}"],
                                );
                            } else {
                                pane_text(ui, "Output", &["hello"]);
                            }
                        });
                    });
            });
        },
    );
    section(
        ui,
        "Fixed ratios",
        "Without separators: equal halves, a main track with a sidebar, and a main track with a rail.",
        |ui| {
            for ratio in Ratio::ALL {
                caption(ui, ratio.name());
                app_frame(ui, 96.0, |ui| {
                    fixed_split(ui, Orientation::Horizontal, ratio, 0.0, |ui, track| {
                        egui::Frame::NONE.inner_margin(8).show(ui, |ui| {
                            muted(ui, if track == 0 { "Main" } else { "Side" });
                        });
                    });
                });
                ui.add_space(8.0);
            }
        },
    );
    section(
        ui,
        "Resize handle on its own",
        "The separator for a host that keeps its own size: here a box between 120 and 420 px.",
        |ui| {
            let theme = Theme::of(ui);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let (rect, _) = ui.allocate_exact_size(vec2(state.handle, 96.0), Sense::hover());
                ui.painter().rect(
                    rect,
                    0.0,
                    theme.surface(),
                    Stroke::new(1.0, theme.border()),
                    egui::StrokeKind::Inside,
                );
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    format!("{:.0} px", state.handle),
                    theme.font(theme.tokens.font_size_sm, Weight::Regular),
                    theme.muted(),
                );
                let response = ui.add(
                    ResizeHandle::new(&mut state.handle, Orientation::Horizontal)
                        .range(120.0..=420.0)
                        .extent(300.0)
                        .length(96.0)
                        .label("Resize the box"),
                );
                if response.drag_stopped() {
                    log(ui, format!("Box width {:.0}", state.handle));
                }
            });
        },
    );
    section(
        ui,
        "Resize handle in another unit",
        "The box after the handle is a share of a 400 px row, kept in percent: a drag to the left grows it, 0.25 % a pixel.",
        |ui| share_handle(ui, state),
    );
}

/// A row whose second box takes a share of it, in percent, resized from its start.
fn share_handle(ui: &mut Ui, state: &mut LayoutState) {
    let theme = Theme::of(ui);
    let row = 400.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.allocate_space(vec2(row * (1.0 - state.share / 100.0), 64.0));
        ui.add(
            ResizeHandle::new(&mut state.share, Orientation::Horizontal)
                .range(20.0..=80.0)
                .units_per_pixel(100.0 / row)
                .reversed(true)
                .length(64.0)
                .label("Resize the share"),
        );
        let (rect, _) =
            ui.allocate_exact_size(vec2(row * state.share / 100.0, 64.0), Sense::hover());
        ui.painter().rect_filled(rect, 0.0, theme.surface());
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            format!("{:.0} %", state.share),
            theme.font(theme.tokens.font_size_sm, Weight::Regular),
            theme.muted(),
        );
    });
}

fn files_pane(pane: DockPaneUi<'_>) {
    pane.content(|ui| {
        for name in [
            "README.md",
            "src/",
            "  lib.rs",
            "  layout.rs",
            "  dock.rs",
            "tests/",
            "Cargo.toml",
        ] {
            muted(ui, name);
        }
    });
}

fn details_pane(mut pane: DockPaneUi<'_>) {
    let id = pane.id().to_owned();
    match id.as_str() {
        "properties" => {
            pane.actions(|ui| {
                let _ = ui.add(
                    Button::icon(Glyph::PencilSquare, "Edit")
                        .variant(Variant::Ghost)
                        .size(Size::Sm),
                );
                let _ = ui.add(
                    Button::icon(Glyph::ArrowPath, "Refresh")
                        .variant(Variant::Ghost)
                        .size(Size::Sm),
                );
            });
            pane.content(|ui| {
                for (key, value) in [
                    ("Title", "Quarterly report"),
                    ("Owner", "Maria Santos"),
                    ("Status", "In review"),
                    ("Updated", "2 hours ago"),
                ] {
                    ui.horizontal(|ui| {
                        heading(ui, key);
                        muted(ui, value);
                    });
                }
            });
        }
        "comments" => {
            pane.footer(|ui| {
                if ui
                    .add(
                        Button::new("Add comment")
                            .variant(Variant::Secondary)
                            .size(Size::Sm)
                            .full_width(true),
                    )
                    .clicked()
                {
                    log(ui, "Add comment pressed");
                }
            });
            pane.content(|ui| {
                for index in 1..=12 {
                    heading(
                        ui,
                        cycled::<&str, _>(
                            &["Kenji Watanabe", "Amara Okafor", "Maria Santos"],
                            index,
                        ),
                    );
                    muted(
                        ui,
                        &format!("Comment {index}: the numbers in this section need a source."),
                    );
                    ui.add_space(6.0);
                }
            });
        }
        _ => pane.content(|ui| {
            for change in [
                "Edited the summary",
                "Added a chart",
                "Renamed the file",
                "Created",
            ] {
                muted(ui, change);
            }
        }),
    }
}

fn report(ui: &Ui, name: &str, response: &rusty_components::DockResponse) {
    if response.selection_changed {
        log(
            ui,
            format!(
                "{name}: selected {}",
                response.state.selected.as_deref().unwrap_or("none")
            ),
        );
    }
    if response.expanded_changed {
        let open = if response.overlay {
            response.state.drawer_open
        } else {
            response.state.expanded
        };
        log(
            ui,
            format!("{name}: {}", if open { "opened" } else { "closed" }),
        );
    }
    if response.size_changed_end {
        log(ui, format!("{name}: size {:.0}", response.state.size));
    }
}

fn details_panel(id: impl std::hash::Hash + std::fmt::Debug) -> DockPanel<'static> {
    DockPanel::new(id, "Details")
        .pane(DockPane::new("properties", "Properties").glyph(Glyph::AdjustmentsHorizontal))
        .pane(
            DockPane::new("comments", "Comments")
                .glyph(Glyph::ChatBubbleLeft)
                .count(12)
                .count_tone(Tone::Warning),
        )
        .pane(DockPane::new("history", "History").glyph(Glyph::History))
}

/// The signed-in person's menu: two sections, the second titled by the appearance row.
fn person_menu(menu: &mut Menu<'_>, mode: &mut AppearanceMode) {
    menu.section("Maria Santos");
    let rows = [
        ("Location not verified", Glyph::MapPin, None),
        ("Notifications", Glyph::Bell, Some("3")),
        ("Administration", Glyph::Wrench, None),
        ("Documentation", Glyph::BookOpen, None),
        ("File a Bug Report", Glyph::BugAnt, None),
    ];
    for (label, glyph, badge) in rows {
        let mut item = MenuItem::new(label).glyph(glyph);
        if let Some(count) = badge {
            // `<Badge count max={9} size="sm" tone="info" variant="solid">` at the row's end.
            item = item.trailing_badge(
                Badge::new(count)
                    .size(Size::Sm)
                    .tone(Tone::Info)
                    .variant(BadgeVariant::Solid),
            );
        }
        if menu.add(item).clicked() {
            log(menu.ui(), format!("User menu: {label}"));
        }
    }
    if menu.ui().add(DockUserAppearance::new(mode)).changed() {
        log(menu.ui(), format!("Appearance: {}", mode.name()));
    }
    for (label, glyph) in [
        ("Settings", Glyph::Cog6Tooth),
        ("Logout", Glyph::ArrowRightStartOnRectangle),
    ] {
        if menu.add(MenuItem::new(label).glyph(glyph)).clicked() {
            log(menu.ui(), format!("User menu: {label}"));
        }
    }
}

/// A start panel `height` tall with the person's menu at its foot, expanded or as a rail.
fn user_menu_frame(ui: &mut Ui, state: &mut LayoutState, id: &str, expanded: bool, height: f32) {
    app_frame(ui, height, |ui| {
        let mut mode = state.appearance;
        let response = DockPanel::new(id, "Navigation")
            .position(DockPosition::Start)
            .default_size(260.0)
            .default_expanded(expanded)
            .resizable_while_collapsed(false)
            .pane(DockPane::new("projects", "Projects").glyph(Glyph::Folder))
            .pane(DockPane::new("search", "Search").glyph(Glyph::MagnifyingGlass))
            .user_menu(
                DockUserMenu::new("Maria Santos", |menu| {
                    person_menu(menu, &mut mode);
                })
                .menu_label("Maria's account")
                .description("Engineer")
                .badge("--"),
            )
            .show(ui, |pane| {
                pane.content(|ui| muted(ui, "Projects and searches."));
            });
        response.main(ui, |ui| {
            egui::Frame::NONE.inner_margin(12).show(ui, |ui| {
                heading(ui, "Main content");
                muted(ui, &format!("Appearance: {}", mode.name()));
            });
        });
        state.appearance = mode;
    });
}

/// Dock panels at each edge, collapsed rails, the drawer of a narrow frame and the commands.
pub fn dock_panel(ui: &mut Ui, state: &mut LayoutState) {
    section(
        ui,
        "User menu",
        "The signed-in person at the panel's foot: the avatar, name and role open their menu by growing the foot upward inside the panel, rising out of it while fading in. The Theme row picks an appearance without closing the menu.",
        |ui| user_menu_frame(ui, state, "lab-user-menu", true, 460.0),
    );
    section(
        ui,
        "User menu in a short panel",
        "The menu stays inside the panel and scrolls when the panel is shorter than it.",
        |ui| user_menu_frame(ui, state, "lab-user-menu-short", true, 260.0),
    );
    section(
        ui,
        "User menu in the collapsed rail",
        "Collapsed, the foot holds the avatar alone, named in a tooltip; opening the menu expands the panel. Its separator does not drag while it is collapsed.",
        |ui| user_menu_frame(ui, state, "lab-user-menu-rail", false, 460.0),
    );
    section(
        ui,
        "Application frame",
        "Panels at the start, end and bottom around the main content. Drag a separator to resize, or drag a collapsed one to open it; the chevron collapses a panel to its rail of launchers. The main content stops where a separator starts, and the output panel's Terminal pane is flush: its ground reaches the pane's edges.",
        |ui| {
            app_frame(ui, 520.0, |ui| {
                ToolbarRow::new("dock-frame")
                    .space(Space::Xs)
                    .show(ui, |row| {
                        row.leading(|ui| {
                            ui.add_space(4.0);
                            heading(ui, "Quarterly report");
                        });
                        row.trailing(|ui| {
                            let _ =
                                ui.add(Button::new("Share").variant(Variant::Ghost).size(Size::Sm));
                            let _ = ui.add(
                                Button::new("Publish")
                                    .variant(Variant::Primary)
                                    .size(Size::Sm),
                            );
                            ui.add_space(4.0);
                        });
                    });
                let frame = ui.available_rect_before_wrap();
                let status =
                    Rect::from_min_max(egui::pos2(frame.min.x, frame.max.y - 30.0), frame.max);
                let body = Rect::from_min_max(frame.min, egui::pos2(frame.max.x, status.min.y));
                let theme = Theme::of(ui);
                ui.painter().hline(
                    frame.x_range(),
                    frame.min.y + 0.5,
                    Stroke::new(1.0, theme.border()),
                );
                let mut body_ui =
                    ui.new_child(UiBuilder::new().max_rect(body.shrink2(vec2(0.0, 1.0))));
                let explorer = DockPanel::new("lab-explorer", "Explorer")
                    .position(DockPosition::Start)
                    .default_size(220.0)
                    .size_range(160.0..=360.0)
                    .min_main_size(320.0)
                    .pane(DockPane::new("files", "Files").glyph(Glyph::Folder))
                    .pane(DockPane::new("search", "Search").glyph(Glyph::MagnifyingGlass))
                    .show(&mut body_ui, |pane| {
                        if pane.id() == "files" {
                            files_pane(pane);
                        } else {
                            pane.content(|ui| muted(ui, "Search the project's files."));
                        }
                    });
                report(ui, "Explorer", &explorer);
                explorer.main(&mut body_ui, |ui| {
                    let details = details_panel("lab-details")
                        .default_size(280.0)
                        .min_main_size(240.0)
                        .show(ui, details_pane);
                    report(ui, "Details", &details);
                    details.main(ui, |ui| {
                        let output = DockPanel::new("lab-output", "Output")
                            .position(DockPosition::Bottom)
                            .default_size(140.0)
                            .size_range(80.0..=260.0)
                            .min_main_size(80.0)
                            .default_expanded(false)
                            .pane(DockPane::new("problems", "Problems").glyph(Glyph::ExclamationCircle).count(3))
                            .pane(DockPane::new("terminal", "Terminal").glyph(Glyph::CommandLine))
                            .show(ui, |pane| {
                                if pane.id() == "terminal" {
                                    // Flush content: the terminal's ground reaches the pane's edges.
                                    pane.content_flush(|ui| {
                                        let theme = Theme::of(ui);
                                        ui.painter().rect_filled(ui.max_rect(), 0.0, theme.canvas());
                                        egui::Frame::NONE.inner_margin(4).show(ui, |ui| {
                                            muted(ui, "$ cargo test");
                                            muted(ui, "test result: ok. 12 passed");
                                        });
                                    });
                                } else {
                                    pane.content(|ui| {
                                        for line in ["warning: unused variable `width`", "warning: field is never read", "error: expected `;`"] {
                                            muted(ui, line);
                                        }
                                    });
                                }
                            });
                        report(ui, "Output", &output);
                        output.main(ui, |ui| {
                            egui::Frame::NONE.inner_margin(16).show(ui, |ui| {
                                heading(ui, "Main content");
                                muted(ui, "The panels around it take only their own size; the main content gets the rest.");
                                muted(ui, "Collapse the output panel, or drag its rail upward to open it.");
                            });
                        });
                    });
                });
                let mut status_ui = ui.new_child(UiBuilder::new().max_rect(status));
                StatusBar::new("dock-status").show(&mut status_ui, |bar| {
                    bar.leading(|ui| {
                        ui.label("Ready");
                    });
                    bar.trailing(|ui| {
                        ui.label("Ln 12, Col 4");
                    });
                });
            });
        },
    );
    section(
        ui,
        "Collapsed rails",
        "Collapsed, each panel is a 40 px rail of launchers: upright beside a side edge, a bar at the bottom. A launcher opens its pane.",
        |ui| {
            ui.columns(3, |columns| {
                for (column, position) in columns.iter_mut().zip(DockPosition::ALL) {
                    caption(column, position.name());
                    app_frame(column, 240.0, |ui| {
                        let response = details_panel(("lab-rail", position.name()))
                            .position(position)
                            .size_range(120.0..=200.0)
                            .default_size(160.0)
                            .default_expanded(false)
                            .show(ui, details_pane);
                        report(ui, position.name(), &response);
                        response.main(ui, |ui| {
                            egui::Frame::NONE
                                .inner_margin(8)
                                .show(ui, |ui| muted(ui, "Main"));
                        });
                    });
                }
            });
        },
    );
    section(
        ui,
        "Narrow frame",
        "Below 600 px the panel keeps only its rail, and a launcher opens its pane in a drawer over the frame. Escape or a press outside closes it.",
        |ui| {
            row(ui, |ui| {
                for width in [520.0, 760.0] {
                    if ui
                        .add(
                            Button::new(format!("Frame {width:.0} px"))
                                .variant(Variant::Secondary)
                                .size(Size::Sm)
                                .selected((state.narrow_width - width).abs() < 1.0),
                        )
                        .clicked()
                    {
                        state.narrow_width = width;
                    }
                }
            });
            ui.add_space(8.0);
            let width = state.narrow_width.min(ui.available_width());
            ui.allocate_ui(vec2(width, 300.0), |ui| {
                ui.set_width(width);
                app_frame(ui, 300.0, |ui| {
                    let response = details_panel("lab-narrow")
                        .overlay_below(600.0)
                        .show(ui, details_pane);
                    report(ui, "Narrow", &response);
                    response.main(ui, |ui| {
                        egui::Frame::NONE.inner_margin(12).show(ui, |ui| {
                            heading(
                                ui,
                                if response.overlay {
                                    "Drawer mode"
                                } else {
                                    "Docked"
                                },
                            );
                            muted(ui, "Pick a launcher on the rail.");
                        });
                    });
                });
            });
        },
    );
    section(
        ui,
        "Commands",
        "A host opens, selects, closes and toggles a panel from outside it.",
        |ui| {
            let id = DockPanel::id_of("lab-commands");
            row(ui, |ui| {
                if ui
                    .add(
                        Button::new("Open comments")
                            .variant(Variant::Secondary)
                            .size(Size::Sm),
                    )
                    .clicked()
                {
                    DockPanel::open_pane(ui.ctx(), id, "comments");
                }
                if ui
                    .add(
                        Button::new("Select history")
                            .variant(Variant::Secondary)
                            .size(Size::Sm),
                    )
                    .clicked()
                {
                    DockPanel::select_pane(ui.ctx(), id, "history");
                }
                if ui
                    .add(
                        Button::new("Close")
                            .variant(Variant::Secondary)
                            .size(Size::Sm),
                    )
                    .clicked()
                {
                    DockPanel::close(ui.ctx(), id);
                }
                if ui
                    .add(
                        Button::new("Toggle")
                            .variant(Variant::Secondary)
                            .size(Size::Sm),
                    )
                    .clicked()
                {
                    DockPanel::toggle(ui.ctx(), id);
                }
            });
            ui.add_space(8.0);
            app_frame(ui, 260.0, |ui| {
                let response = details_panel("lab-commands")
                    .default_size(260.0)
                    .collapse_below(420.0)
                    .show(ui, details_pane);
                report(ui, "Commands", &response);
                response.main(ui, |ui| {
                    egui::Frame::NONE.inner_margin(12).show(ui, |ui| {
                        muted(ui, "Use the buttons above.");
                        let _ = ui.add(
                            Badge::new(if response.state.expanded {
                                "expanded"
                            } else {
                                "collapsed"
                            })
                            .variant(BadgeVariant::Outline)
                            .size(Size::Sm),
                        );
                    });
                });
            });
        },
    );
}

/// The note a split tabs sample shows for `tab`.
fn tab_note(tab: &str) -> &'static [&'static str] {
    match tab {
        "Harbour" => &["Boats rest along the quay.", "The tide turns at noon."],
        "Lighthouse" => &["The lamp turns every ten seconds."],
        "Ferry" => &["Crossings every half hour."],
        "Orchard" => &["Apples, pears and plums in rows."],
        "Meadow" => &["Tall grass and wild flowers."],
        "Summary" => &["Three sections, one figure."],
        _ => &["Drag a tab onto a view's edge to split it."],
    }
}

/// Split tabs: views side by side or stacked, tabs dragged between them.
pub fn split_tabs(ui: &mut Ui, state: &mut LayoutState) {
    section(
        ui,
        "Side by side",
        "Drag a tab to the other view, onto a tab to place it beside, or onto a view's edge to split it; a view's last tab leaving closes the view. Each tab's menu splits right or down and moves it between views. Tabs close by their mark.",
        |ui| {
            app_frame(ui, 300.0, |ui| {
                let response = SplitTabs::new("lab-workspace", &mut state.workspace)
                    .label("Notes")
                    .closable(true)
                    .show(
                        ui,
                        |tab| (*tab).into(),
                        |ui, tab| pane_text(ui, tab, tab_note(tab)),
                    );
                if let Some(moved) = response.moved {
                    log(ui, format!("Moved {}", moved.key));
                }
                for tab in response.removed {
                    log(ui, format!("Closed {tab}"));
                }
            });
        },
    );
    section(
        ui,
        "Stacked, with an empty view",
        "A view without tabs shows its empty state and still takes drops.",
        |ui| {
            app_frame(ui, 300.0, |ui| {
                let _ = SplitTabs::new("lab-stacked-tabs", &mut state.stacked)
                    .label("Sections")
                    .size(Size::Sm)
                    .empty("Drop a tab here")
                    .show(
                        ui,
                        |tab| (*tab).into(),
                        |ui, tab| pane_text(ui, tab, tab_note(tab)),
                    );
            });
        },
    );
}
