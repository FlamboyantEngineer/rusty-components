//! Behaviour of the layouts, driven through their accessibility tree as a user would: by role and
//! label, with clicks, keys and drags.

use egui::{Key, Modifiers, Role, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    Columns, DockPane, DockPaneUi, DockPanel, DockPosition, DockState, Grid, Orientation, Pane,
    ResizeHandle, SplitState, SplitView,
};

use super::drawing::fills_in;
use super::support::Drive as _;

/// Asserts two lengths match to a hundredth of a pixel.
fn expect_near(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < 0.01,
        "expected {expected}, got {actual}"
    );
}

// RC-LAYOUT-1.4: a fit grid makes as many columns at least the minimum wide as fit, down to one.
#[test]
fn fit_grid_counts_the_columns_that_fit() {
    let mut harness = Harness::builder()
        .with_size(vec2(500.0, 200.0))
        .build_ui_state(
            |ui, counts: &mut Vec<usize>| {
                counts.clear();
                for min in [160.0, 100.0, 900.0] {
                    Grid::new(Columns::Fit(min))
                        .space(rusty_components::Space::Xxl)
                        .show(ui, |grid| {
                            counts.push(grid.columns());
                        });
                }
            },
            Vec::new(),
        );
    harness.run();
    // The harness's content is 500 px less its 8 px margins: 484 px, with 16 px gaps.
    assert_eq!(harness.state(), &vec![2, 4, 1]);
}

// RC-SPLIT-1.2: arrow keys step a handle 5 % of its extent, Shift 1 %, Home and End jump to the
// bounds.
#[test]
fn resize_handle_steps_with_keys() {
    let mut harness = Harness::new_ui_state(
        |ui, value: &mut f32| {
            let _ = ui.add(
                ResizeHandle::new(value, Orientation::Horizontal)
                    .range(100.0..=300.0)
                    .extent(200.0)
                    .length(40.0)
                    .label("Resize the box"),
            );
        },
        200.0,
    );
    harness.focus(Role::Splitter, "Resize the box").run();
    harness.press(Key::ArrowRight).run();
    expect_near(*harness.state(), 210.0);
    harness.press_with(Modifiers::SHIFT, Key::ArrowLeft).run();
    expect_near(*harness.state(), 208.0);
    harness.press(Key::End).run();
    expect_near(*harness.state(), 300.0);
    harness.press(Key::Home).run();
    expect_near(*harness.state(), 100.0);
}

// RC-SPLIT-1.3: a drag moves the handle by its travel.
#[test]
fn resize_handle_follows_a_drag() {
    let mut harness = Harness::new_ui_state(
        |ui, value: &mut f32| {
            let _ = ui.add(
                ResizeHandle::new(value, Orientation::Horizontal)
                    .range(0.0..=500.0)
                    .length(40.0)
                    .label("Resize the box"),
            );
        },
        200.0,
    );
    let center = harness.rect_of_label("Resize the box").center();
    harness.hover_at(center);
    harness.drag_at(center);
    harness.run();
    harness.hover_at(center + vec2(30.0, 0.0));
    harness.run();
    harness.drop_at(center + vec2(30.0, 0.0));
    harness.run();
    expect_near(*harness.state(), 230.0);
}

fn three_panes(ui: &mut egui::Ui, state: &mut SplitState) {
    *state = SplitView::new("test-three")
        .pane(Pane::percent("nav").default_size(30.0).collapsible(true))
        .pane(Pane::percent("main"))
        .pane(
            Pane::pixel("side")
                .default_size(200.0)
                .min(100.0)
                .max(300.0),
        )
        .show(ui, |ui, pane| {
            ui.label(pane);
        })
        .state;
}

// RC-SPLIT-2.2, 2.3: percent panes share 100 and a separator between them moves both.
#[test]
fn split_view_resizes_percent_panes_with_keys() {
    let mut harness = Harness::builder()
        .with_size(vec2(800.0, 300.0))
        .build_ui_state(three_panes, SplitState::default());
    harness.run();
    assert_eq!(harness.state().size_of("nav"), Some(30.0));
    assert_eq!(harness.state().size_of("main"), Some(70.0));
    harness.focus(Role::Splitter, "Resize nav and main").run();
    harness.press(Key::ArrowRight).run();
    assert_eq!(harness.state().size_of("nav"), Some(35.0));
    assert_eq!(harness.state().size_of("main"), Some(65.0));
    // The other pane's default bounds (10 to 90) hold the separator in.
    harness.press(Key::End).run();
    assert_eq!(harness.state().size_of("nav"), Some(90.0));
    assert_eq!(harness.state().size_of("main"), Some(10.0));
}

// RC-SPLIT-2.4: Enter collapses a collapsible pane beside the separator and opens it again at its
// size before.
#[test]
fn split_view_collapses_and_reopens_with_enter() {
    let mut harness = Harness::builder()
        .with_size(vec2(800.0, 300.0))
        .build_ui_state(three_panes, SplitState::default());
    harness.run();
    harness.focus(Role::Splitter, "Resize nav and main").run();
    harness.press(Key::Enter).run();
    assert!(harness.state().is_collapsed("nav"));
    assert_eq!(harness.state().size_of("nav"), Some(0.0));
    assert_eq!(harness.state().size_of("main"), Some(100.0));
    harness.press(Key::Enter).run();
    assert!(!harness.state().is_collapsed("nav"));
    assert_eq!(harness.state().size_of("nav"), Some(30.0));
}

// RC-SPLIT-2.5: a separator beside a pixel pane changes that pane in pixels, within its bounds;
// moving toward the end shrinks a pane after the separator.
#[test]
fn split_view_resizes_a_pixel_pane() {
    let mut harness = Harness::builder()
        .with_size(vec2(800.0, 300.0))
        .build_ui_state(three_panes, SplitState::default());
    harness.run();
    harness.focus(Role::Splitter, "Resize main and side").run();
    harness.press(Key::ArrowLeft).run();
    let grown = harness.state().size_of("side").unwrap_or_default();
    assert!(grown > 200.0, "the side pane grew: {grown}");
    harness.press(Key::Home).run();
    assert_eq!(harness.state().size_of("side"), Some(100.0));
}

#[derive(Default)]
struct Dock {
    state: Option<DockState>,
    shown: Option<String>,
    overlay: bool,
}

fn dock(id: &str, position: DockPosition) -> DockPanel<'static> {
    DockPanel::new(id, "Details")
        .position(position)
        .pane(DockPane::new("properties", "Properties"))
        .pane(DockPane::new("comments", "Comments").count(12))
        .pane(DockPane::new("history", "History").disabled(true))
}

fn show_dock(panel: DockPanel<'_>, ui: &mut egui::Ui, dock: &mut Dock) {
    let mut shown = None;
    let response = panel.show(ui, |pane: DockPaneUi<'_>| {
        shown = Some(pane.id().to_owned());
        pane.content(|ui| {
            ui.label("Pane content");
        });
    });
    dock.state = Some(response.state);
    dock.shown = shown;
    dock.overlay = response.overlay;
}

// RC-DOCK-PANEL-1.2, 2.1: tabs select panes; the selected pane shows.
#[test]
fn dock_panel_tabs_select_panes() {
    let mut harness = Harness::builder()
        .with_size(vec2(900.0, 400.0))
        .build_ui_state(
            |ui, state: &mut Dock| show_dock(dock("test-tabs", DockPosition::End), ui, state),
            Dock::default(),
        );
    harness.run();
    assert_eq!(harness.state().shown.as_deref(), Some("properties"));
    harness.click(Role::Tab, "Comments").run();
    assert_eq!(harness.state().shown.as_deref(), Some("comments"));
    // Arrow keys move between the enabled tabs and select the one they reach.
    harness.focus(Role::Tab, "Comments").run();
    harness.press(Key::ArrowLeft).run();
    assert_eq!(harness.state().shown.as_deref(), Some("properties"));
}

// RC-DOCK-PANEL-2.2, 1.3: the toggle collapses the panel to its launchers; a launcher selects its
// pane and expands it.
#[test]
fn dock_panel_collapses_and_launchers_expand_it() {
    let mut harness = Harness::builder()
        .with_size(vec2(900.0, 400.0))
        .build_ui_state(
            |ui, state: &mut Dock| show_dock(dock("test-collapse", DockPosition::Start), ui, state),
            Dock::default(),
        );
    harness.run();
    harness.click(Role::Button, "Collapse Details").run();
    assert_eq!(
        harness.state().state.as_ref().map(|s| s.expanded),
        Some(false)
    );
    assert!(harness.state().shown.is_none());
    harness.click(Role::Button, "Comments").run();
    let state = harness
        .state()
        .state
        .clone()
        .unwrap_or_else(|| unreachable!());
    assert!(state.expanded);
    assert_eq!(state.selected.as_deref(), Some("comments"));
    assert!(harness.shows_label("Collapse Details"));
}

// RC-DOCK-PANEL-3.1, 3.2: the separator steps 10 px toward the main content and stays in bounds.
#[test]
fn dock_panel_separator_resizes_with_keys() {
    let mut harness = Harness::builder()
        .with_size(vec2(900.0, 400.0))
        .build_ui_state(
            |ui, state: &mut Dock| show_dock(dock("test-size", DockPosition::End), ui, state),
            Dock::default(),
        );
    harness.run();
    harness.focus(Role::Splitter, "Resize Details").run();
    // At the end edge, Left moves toward the main content and grows the panel.
    harness.press(Key::ArrowLeft).run();
    assert_eq!(harness.state().state.as_ref().map(|s| s.size), Some(330.0));
    harness.press(Key::Home).run();
    assert_eq!(harness.state().state.as_ref().map(|s| s.size), Some(200.0));
}

// RC-DOCK-PANEL-3.3: a drag on the collapsed separator expands the panel in the same gesture.
#[test]
fn dock_panel_drag_on_the_rail_expands_it() {
    let mut harness = Harness::builder()
        .with_size(vec2(900.0, 400.0))
        .build_ui_state(
            |ui, state: &mut Dock| {
                show_dock(
                    dock("test-drag", DockPosition::Start).default_expanded(false),
                    ui,
                    state,
                );
            },
            Dock::default(),
        );
    harness.run();
    let handle = harness.rect_of_label("Resize Details").center();
    harness.hover_at(handle);
    harness.drag_at(handle);
    harness.run();
    harness.hover_at(handle + vec2(40.0, 0.0));
    harness.run();
    harness.drop_at(handle + vec2(40.0, 0.0));
    harness.run();
    let state = harness
        .state()
        .state
        .clone()
        .unwrap_or_else(|| unreachable!());
    assert!(state.expanded);
    // The panel resumes its remembered size (320) and the travel moves it from there.
    expect_near(state.size, 360.0);
}

// RC-DOCK-PANEL-4.1: in a narrow frame a launcher opens its pane in a drawer; Escape closes it.
#[test]
fn dock_panel_opens_a_drawer_in_a_narrow_frame() {
    let mut harness = Harness::builder()
        .with_size(vec2(500.0, 400.0))
        .build_ui_state(
            |ui, state: &mut Dock| {
                show_dock(
                    dock("test-drawer", DockPosition::End).overlay_below(600.0),
                    ui,
                    state,
                );
            },
            Dock::default(),
        );
    harness.run();
    assert!(harness.state().overlay);
    assert!(harness.state().shown.is_none());
    harness.click(Role::Button, "Comments").run();
    assert_eq!(harness.state().shown.as_deref(), Some("comments"));
    assert!(harness.shows_label("Close"));
    harness.press(Key::Escape).run();
    assert!(harness.state().shown.is_none());
}

// RC-DOCK-PANEL-4.1: the drawer is the shared drawer, a dialog named by the pane, and its close
// button closes it.
#[test]
fn dock_drawer_is_a_named_dialog_closed_by_its_button() {
    let mut harness = Harness::builder()
        .with_size(vec2(500.0, 400.0))
        .build_ui_state(
            |ui, state: &mut Dock| {
                show_dock(
                    dock("test-drawer-dialog", DockPosition::Start).overlay_below(600.0),
                    ui,
                    state,
                );
            },
            Dock::default(),
        );
    harness.run();
    harness.click(Role::Button, "Comments").run();
    assert!(harness.shows(Role::Dialog, "Comments"));
    harness.click(Role::Button, "Close").run_steps(30);
    assert!(harness.state().shown.is_none());
    assert!(!harness.shows(Role::Dialog, "Comments"));
}

// RC-DOCK-PANEL-3.6: below `collapse_below` the panel stays collapsed and refuses its toggle, but
// keeps its expanded state.
#[test]
fn dock_panel_is_collapsed_by_a_small_frame() {
    let mut harness = Harness::builder()
        .with_size(vec2(500.0, 400.0))
        .build_ui_state(
            |ui, state: &mut Dock| {
                show_dock(
                    dock("test-forced", DockPosition::End).collapse_below(600.0),
                    ui,
                    state,
                );
            },
            Dock::default(),
        );
    harness.run();
    assert!(harness.state().shown.is_none());
    assert_eq!(
        harness.state().state.as_ref().map(|s| s.expanded),
        Some(true)
    );
    harness.click(Role::Button, "Expand Details").run();
    assert!(harness.state().shown.is_none());
}

// RC-DOCK-PANEL-2.6: a host's commands select and reveal panes.
#[test]
fn dock_panel_follows_commands() {
    let mut harness = Harness::builder()
        .with_size(vec2(900.0, 400.0))
        .build_ui_state(
            |ui, state: &mut Dock| show_dock(dock("test-commands", DockPosition::End), ui, state),
            Dock::default(),
        );
    harness.run();
    let id = DockPanel::id_of("test-commands");
    DockPanel::close(&harness.ctx, id);
    harness.run();
    assert!(harness.state().shown.is_none());
    DockPanel::open_pane(&harness.ctx, id, "comments");
    harness.run();
    assert_eq!(harness.state().shown.as_deref(), Some("comments"));
    // A disabled pane accepts no command.
    DockPanel::select_pane(&harness.ctx, id, "history");
    harness.run();
    assert_eq!(harness.state().shown.as_deref(), Some("comments"));
}

// RC-DOCK-PANEL-1.2: a strip of more tabs than fit scrolls the selected tab into view.
#[test]
fn dock_panel_strip_reveals_the_selected_tab() {
    let mut harness = Harness::builder()
        .with_size(vec2(900.0, 400.0))
        .build_ui_state(
            |ui, state: &mut Dock| {
                let mut panel = DockPanel::new("test-many", "Details").position(DockPosition::End);
                for name in [
                    "Properties",
                    "Comments",
                    "History",
                    "Outline",
                    "Search",
                    "Versions",
                    "Shared",
                    "Notes",
                ] {
                    panel = panel.pane(DockPane::new(name.to_lowercase(), name));
                }
                show_dock(panel, ui, state);
            },
            Dock::default(),
        );
    harness.run();
    let last = harness.rect_of(Role::Tab, "Notes");
    assert!(last.right() > 900.0, "the strip overflows: {last:?}");
    harness.focus(Role::Tab, "Properties").run();
    harness.press(Key::End).run_steps(30);
    assert_eq!(harness.state().shown.as_deref(), Some("notes"));
    let last = harness.rect_of(Role::Tab, "Notes");
    assert!(last.right() <= 900.0, "the selected tab shows: {last:?}");
}

#[derive(Default)]
struct RowRects {
    leading: Vec<egui::Rect>,
    trailing: Option<egui::Rect>,
}

// RC-LAYOUT-2.3: a toolbar row's leading controls that do not fit before the trailing group wrap
// onto more rows, as ui-components' default `overflow="wrap"` does; the trailing group keeps the
// end of the first row.
#[test]
fn toolbar_row_wraps_what_does_not_fit() {
    let mut harness = Harness::builder()
        .with_size(vec2(320.0, 200.0))
        .build_ui_state(
            |ui, rects: &mut RowRects| {
                rects.leading.clear();
                rusty_components::ToolbarRow::new("wrap").show(ui, |row| {
                    row.leading(|ui| {
                        for name in ["Bold", "Italic", "Underline", "Strike", "Code", "Link"] {
                            rects
                                .leading
                                .push(ui.add(rusty_components::Button::new(name)).rect);
                        }
                    });
                    row.trailing(|ui| {
                        rects.trailing = Some(ui.add(rusty_components::Button::new("Done")).rect);
                    });
                });
            },
            RowRects::default(),
        );
    harness.run();
    let rects = harness.state();
    let trailing = rects.trailing.expect("the trailing group draws");
    let first = rects.leading[0];
    assert!(
        rects.leading.iter().any(|rect| rect.min.y > first.max.y),
        "some controls wrap: {:?}",
        rects.leading
    );
    for rect in &rects.leading {
        assert!(
            rect.max.x <= trailing.min.x,
            "{rect:?} runs into {trailing:?}"
        );
    }
    assert!(
        (trailing.center().y - first.center().y).abs() < 1.0,
        "{trailing:?} {:?}",
        rects.leading
    );
    harness.get_by_role_and_label(Role::Button, "Link");
}

fn scrolling_row(ui: &mut egui::Ui, buttons: bool) {
    rusty_components::ToolbarRow::new("scroll")
        .overflow(rusty_components::ToolbarOverflow::Scroll)
        .show_scroll_buttons(buttons)
        .show(ui, |row| {
            row.leading(|ui| {
                for index in 1..=12 {
                    let _ = ui.add(rusty_components::Button::new(format!("Tool {index}")));
                }
            });
            row.trailing(|ui| {
                let _ = ui.add(rusty_components::Button::new("Done"));
            });
        });
}

// RC-LAYOUT-2.4: a scrolling row keeps one line and pages with buttons over the edges that hide
// controls; show_scroll_buttons(false) leaves them out.
#[test]
fn toolbar_row_scrolls_and_pages() {
    let mut harness = Harness::builder()
        .with_size(vec2(360.0, 120.0))
        .build_ui(|ui| scrolling_row(ui, true));
    harness.run();
    assert!(!harness.shows_label("Scroll backward"));
    harness.click(Role::Button, "Scroll forward").run();
    harness.get_by_role_and_label(Role::Button, "Scroll backward");
    harness.get_by_role_and_label(Role::Button, "Done");

    let mut plain = Harness::builder()
        .with_size(vec2(360.0, 120.0))
        .build_ui(|ui| scrolling_row(ui, false));
    plain.run();
    assert!(!plain.shows_label("Scroll forward"));
}

// RC-LAYOUT-2.5: a menu row keeps the tools that fit, highest priority first, and lists the
// others in a "more" menu whose entry reports the chosen tool.
#[test]
fn toolbar_row_moves_tools_into_a_more_menu() {
    let mut harness = Harness::builder()
        .with_size(vec2(320.0, 300.0))
        .build_ui_state(
            |ui, chosen: &mut Option<String>| {
                let items: Vec<rusty_components::ToolbarItem> = (1..=8)
                    .map(|index| {
                        rusty_components::ToolbarItem::new(
                            format!("tool-{index}"),
                            format!("Tool {index}"),
                        )
                        .priority(i32::from(index == 8))
                    })
                    .collect();
                rusty_components::ToolbarRow::new("menu")
                    .overflow(rusty_components::ToolbarOverflow::Menu)
                    .show(ui, |row| {
                        if let Some(id) = row.items(&items, |ui, item| {
                            let _ = ui.add(rusty_components::Button::new(item.label.as_str()));
                        }) {
                            *chosen = Some(id);
                        }
                    });
            },
            None,
        );
    harness.run();
    // The priority tool stays although it comes last.
    harness.get_by_role_and_label(Role::Button, "Tool 8");
    assert!(!harness.shows_label("Tool 7"));
    harness.get_by_label_contains("more items").click();
    harness.run();
    assert_eq!(*harness.state(), None, "opening the menu chooses nothing");
    harness.click(Role::MenuItem, "Tool 7").run();
    assert_eq!(harness.state().as_deref(), Some("tool-7"));
}

// RC-LAYOUT-1.3: a cluster centres every child on its tallest child, not on egui's control height,
// so a short child sits as high as `align-items: center` puts it.
#[test]
fn cluster_centres_children_on_the_tallest() {
    let mut harness = Harness::builder()
        .with_size(vec2(300.0, 120.0))
        .build_ui_state(
            |ui, rects: &mut Vec<egui::Rect>| {
                rects.clear();
                // The parent's spacing, recorded as a zero-height rect after the children.
                let gap = ui.spacing().item_spacing.y;
                let _ = rusty_components::Cluster::new().show(ui, |ui| {
                    for height in [10.0, 40.0, 16.0] {
                        rects.push(
                            ui.allocate_exact_size(vec2(20.0, height), egui::Sense::hover())
                                .0,
                        );
                    }
                });
                let _ = rusty_components::Cluster::new().show(ui, |ui| {
                    rects.push(
                        ui.allocate_exact_size(vec2(20.0, 12.0), egui::Sense::hover())
                            .0,
                    );
                });
                rects.push(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(0.0, gap)));
            },
            Vec::new(),
        );
    harness.run();
    let rects = harness.state().clone();
    expect_near(rects[0].center().y, rects[1].center().y);
    expect_near(rects[2].center().y, rects[1].center().y);
    // A row of short children is as tall as they are: the next row starts right under it.
    expect_near(rects[3].top(), rects[1].bottom() + rects[4].height());
}

/// How many frames reported each change of a dock panel.
#[derive(Default)]
struct DockChanges {
    shown: Option<String>,
    selection: u32,
    expanded: u32,
    size: u32,
    size_end: u32,
}

// RC-DOCK-PANEL-2.4, RC-DOCK-PANEL-3.4: in the strip the arrow keys pass a disabled tab and End
// reaches the last enabled one, selecting it; the response reports each selection, expansion and
// size change, and the end of a key step on the separator.
#[test]
fn dock_panel_keys_and_reported_changes() {
    let mut harness = Harness::builder()
        .with_size(vec2(900.0, 400.0))
        .build_ui_state(
            |ui, seen: &mut DockChanges| {
                let mut shown = None;
                let response = DockPanel::new("test-changes", "Details")
                    .pane(DockPane::new("properties", "Properties"))
                    .pane(DockPane::new("history", "History").disabled(true))
                    .pane(DockPane::new("comments", "Comments"))
                    .show(ui, |pane: DockPaneUi<'_>| {
                        shown = Some(pane.id().to_owned());
                        pane.content(|ui| {
                            ui.label("Pane content");
                        });
                    });
                seen.shown = shown;
                seen.selection += u32::from(response.selection_changed);
                seen.expanded += u32::from(response.expanded_changed);
                seen.size += u32::from(response.size_changed);
                seen.size_end += u32::from(response.size_changed_end);
            },
            DockChanges::default(),
        );
    harness.run();
    harness.focus(Role::Tab, "Properties").run();
    harness.press(Key::ArrowRight).run();
    assert_eq!(harness.state().shown.as_deref(), Some("comments"));
    harness.press(Key::Home).run();
    assert_eq!(harness.state().shown.as_deref(), Some("properties"));
    harness.press(Key::End).run();
    assert_eq!(harness.state().shown.as_deref(), Some("comments"));
    assert_eq!(harness.state().selection, 3);
    harness.focus(Role::Splitter, "Resize Details").run();
    harness.press(Key::ArrowLeft).run();
    harness.run();
    assert_eq!((harness.state().size, harness.state().size_end), (1, 1));
    assert_eq!(harness.state().expanded, 0);
}

// RC-LAYOUT-1.1: the spacing scale, smallest first, in pixels.
#[test]
fn the_spacing_scale() {
    let px: Vec<f32> = rusty_components::Space::ALL
        .iter()
        .map(|space| space.px())
        .collect();
    assert_eq!(px, [0.0, 1.0, 2.0, 4.0, 6.0, 8.0, 10.0, 12.0, 16.0, 24.0]);
    let names: Vec<&str> = rusty_components::Space::ALL
        .iter()
        .map(|space| space.name())
        .collect();
    assert_eq!(
        names,
        [
            "none", "3xs", "2xs", "xs", "sm", "md", "lg", "xl", "2xl", "3xl"
        ]
    );
}

// RC-LAYOUT-1.2: a stack lays its children `space` apart (2xl by default), stretched to its
// width.
#[test]
fn a_stack_spaces_and_stretches_its_children() {
    let mut harness = Harness::new_ui(|ui| {
        ui.set_width(300.0);
        rusty_components::Stack::new().show(ui, |ui| {
            ui.add(rusty_components::Button::new("First"));
            ui.add(rusty_components::Button::new("Second"));
        });
        rusty_components::Stack::new()
            .space(rusty_components::Space::Xs)
            .show(ui, |ui| {
                ui.add(rusty_components::Button::new("Third"));
                ui.add(rusty_components::Button::new("Fourth"));
            });
    });
    harness.run();
    let rect = |label: &str| harness.rect_of(Role::Button, label);
    expect_near(rect("Second").top() - rect("First").bottom(), 16.0);
    expect_near(rect("Fourth").top() - rect("Third").bottom(), 4.0);
    expect_near(rect("First").width(), 300.0);
}

// RC-SPLIT-1.1: a handle is a separator named by its label that reports its value; it is 6, 8,
// 10 or 14 px thick by size, with a 2 by 24, 2 by 32, 2 by 40 or 4 by 56 grip in the strong
// border color that turns to the accent while hovered.
#[test]
fn resize_handle_sizes_and_grip() {
    use rusty_components::Size;
    for (size, thickness, grip) in [
        (Size::Xs, 6.0, vec2(2.0, 24.0)),
        (Size::Sm, 8.0, vec2(2.0, 32.0)),
        (Size::Md, 10.0, vec2(2.0, 40.0)),
        (Size::Lg, 14.0, vec2(4.0, 56.0)),
    ] {
        let mut harness = Harness::new_ui_state(
            move |ui, value: &mut f32| {
                let _ = ui.add(
                    ResizeHandle::new(value, Orientation::Horizontal)
                        .size(size)
                        .length(100.0)
                        .label("Resize the list"),
                );
            },
            40.0,
        );
        harness.run();
        let handle = harness.get_by_role_and_label(Role::Splitter, "Resize the list");
        let rect = handle.rect();
        assert_eq!(handle.accesskit_node().numeric_value(), Some(40.0));
        assert!(
            (rect.width() - thickness).abs() < 0.01 && (rect.height() - 100.0).abs() < 0.01,
            "{size:?}: {rect:?}"
        );
        let theme = rusty_components::Theme::of_ctx(&harness.ctx);
        let strong = theme.tokens.border_strong.color();
        let at_rest = fills_in(&harness, strong);
        assert!(
            at_rest
                .iter()
                .any(|found| (found.size() - grip).length() < 0.01
                    && (found.center() - rect.center()).length() < 0.01),
            "{size:?}: grips {at_rest:?}"
        );
        harness.hover_at(rect.center());
        harness.run();
        let hovered = fills_in(&harness, theme.accent());
        assert!(
            hovered
                .iter()
                .any(|found| (found.size() - grip).length() < 0.01),
            "{size:?}: no accent grip while hovered"
        );
    }
}

/// Each pane's id and the clip rect its `Ui` had.
type Panes = Vec<(String, egui::Rect)>;

// RC-SPLIT-2.1: a split lays its panes out inside a 1 px border with a handle between each pair,
// and calls the caller once per pane with a `Ui` clipped to that pane.
#[test]
fn split_view_calls_each_pane_once_clipped_to_it() {
    let mut harness = Harness::builder()
        .with_size(vec2(800.0, 300.0))
        .build_ui_state(
            |ui, panes: &mut Panes| {
                panes.clear();
                let _ = SplitView::new("three")
                    .pane(Pane::percent("nav").default_size(30.0))
                    .pane(Pane::percent("main"))
                    .pane(Pane::pixel("side").default_size(200.0))
                    .show(ui, |ui, pane| {
                        panes.push((pane.to_owned(), ui.clip_rect()));
                        ui.label(pane);
                    });
            },
            Panes::new(),
        );
    harness.run();
    let panes = harness.state().clone();
    let ids: Vec<&str> = panes.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(ids, ["nav", "main", "side"]);
    let handles = harness
        .query_all_by(|node| node.role() == Role::Splitter)
        .count();
    assert_eq!(handles, 2);
    // Side by side without overlapping, the panes leave room for the two handles between them.
    for pair in panes.windows(2) {
        if let [(_, before), (_, after)] = pair {
            assert!(
                before.right() < after.left(),
                "{before:?} overlaps {after:?}"
            );
        }
    }
    let side = panes.last().map(|(_, rect)| rect.width());
    assert!(
        side.is_some_and(|width| (width - 200.0).abs() < 1.5),
        "{side:?}"
    );
    // The border is the split's own 1 px line round all of it.
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let outer = harness.output().shapes.iter().any(|clipped| {
        if let egui::Shape::Rect(rect) = &clipped.shape {
            (rect.stroke.width - 1.0).abs() < f32::EPSILON
                && rect.stroke.color == theme.border()
                && rect.rect.width() > 700.0
        } else {
            false
        }
    });
    assert!(outer, "no 1 px border round the split");
}

/// The clip rect of each of `fixed_split`'s two tracks in an 800 by 400 window.
fn tracks(orientation: Orientation, ratio: rusty_components::Ratio) -> Vec<egui::Rect> {
    let mut harness = Harness::builder()
        .with_size(vec2(800.0, 400.0))
        .build_ui_state(
            move |ui, tracks: &mut Vec<egui::Rect>| {
                tracks.clear();
                rusty_components::fixed_split(ui, orientation, ratio, 0.0, |ui, _| {
                    tracks.push(ui.clip_rect());
                });
            },
            Vec::new(),
        );
    harness.run();
    assert!(
        harness
            .query_by(|node| node.role() == Role::Splitter)
            .is_none(),
        "a fixed split has no separator"
    );
    harness.state().clone()
}

// RC-SPLIT-3.1: a fixed split lays two tracks at a fixed ratio: equal halves, a 120 to 200 px
// sidebar (48 to 64 stacked) or a 96 px rail (48 stacked) beside a flexible main track.
#[test]
fn fixed_split_ratios() {
    use rusty_components::Ratio;
    let second = |orientation, ratio| {
        let found = tracks(orientation, ratio);
        let size = |rect: &egui::Rect| match orientation {
            Orientation::Horizontal => rect.width(),
            Orientation::Vertical => rect.height(),
        };
        assert_eq!(found.len(), 2, "{ratio:?}");
        let first = found.first().map(size).unwrap_or_default();
        let second = found.get(1).map(size).unwrap_or_default();
        (first, second)
    };
    // The window's content is 784 by 384 px inside its 8 px margins.
    let (first, rest) = second(Orientation::Horizontal, Ratio::Equal);
    expect_near(first, rest);
    expect_near(second(Orientation::Horizontal, Ratio::MainSidebar).1, 200.0);
    expect_near(second(Orientation::Horizontal, Ratio::MainRail).1, 96.0);
    expect_near(second(Orientation::Vertical, Ratio::MainSidebar).1, 64.0);
    expect_near(second(Orientation::Vertical, Ratio::MainRail).1, 48.0);
}

/// Where a dock at `position` and its main content went, in a 900 by 400 window.
#[derive(Default)]
struct Placed {
    panel: Option<egui::Rect>,
    main: Option<egui::Rect>,
    frame: Option<egui::Rect>,
}

fn placed(position: DockPosition) -> Harness<'static, Placed> {
    let mut harness = Harness::builder()
        .with_size(vec2(900.0, 400.0))
        .build_ui_state(
            move |ui, placed: &mut Placed| {
                placed.frame = Some(ui.available_rect_before_wrap());
                let response = dock("test-placed", position).show(ui, |pane| {
                    pane.content(|ui| {
                        ui.label("Pane content");
                    });
                });
                placed.panel = Some(response.rect);
                placed.main = Some(response.main(ui, |ui| ui.max_rect()));
            },
            Placed::default(),
        );
    harness.run();
    harness
}

// RC-DOCK-PANEL-1.1: the panel sits against the start, end or bottom edge on the surface, and the
// main content lays out in the rest of the space.
#[test]
fn dock_panel_takes_its_edge_and_leaves_the_rest() {
    for position in [DockPosition::Start, DockPosition::End, DockPosition::Bottom] {
        let harness = placed(position);
        let state = harness.state();
        let (frame, panel, main) = (
            state.frame.unwrap_or(egui::Rect::NOTHING),
            state.panel.unwrap_or(egui::Rect::NOTHING),
            state.main.unwrap_or(egui::Rect::NOTHING),
        );
        let near = |a: f32, b: f32| (a - b).abs() < 0.5;
        let against = match position {
            DockPosition::Start => {
                near(panel.left(), frame.left()) && near(main.right(), frame.right())
            }
            DockPosition::End => {
                near(panel.right(), frame.right()) && near(main.left(), frame.left())
            }
            DockPosition::Bottom => {
                near(panel.bottom(), frame.bottom()) && near(main.top(), frame.top())
            }
        };
        assert!(
            against,
            "{position:?}: panel {panel:?}, main {main:?} in {frame:?}"
        );
        assert!(
            !panel.shrink(0.5).intersects(main),
            "{position:?}: the main content overlaps the panel"
        );
        let surface = rusty_components::Theme::of_ctx(&harness.ctx).surface();
        let drawn = harness.output().shapes.iter().any(|clipped| {
            if let egui::Shape::Rect(rect) = &clipped.shape {
                rect.fill == surface && rect.rect == panel
            } else {
                false
            }
        });
        assert!(drawn, "{position:?}: the panel is not on the surface");
    }
}

/// The rects a pane's actions, footer and content had, and the panel's.
#[derive(Default)]
struct PaneParts {
    panel: Option<egui::Rect>,
    actions: Option<egui::Rect>,
    footer: Option<egui::Rect>,
    content: Option<egui::Rect>,
}

// RC-DOCK-PANEL-1.4: a pane draws its actions at its top, padded 4 by 8 px over a line, its footer
// at its bottom, padded 8 px under a line, and its content between them, padded 8 px.
#[test]
fn dock_pane_lays_out_actions_footer_and_content() {
    let mut harness = Harness::builder()
        .with_size(vec2(900.0, 400.0))
        .build_ui_state(
            |ui, parts: &mut PaneParts| {
                let response = dock("test-parts", DockPosition::End).show(ui, |mut pane| {
                    pane.actions(|ui| {
                        parts.actions = Some(ui.max_rect());
                        ui.add(rusty_components::Button::new("Refresh"));
                    });
                    pane.footer(|ui| {
                        parts.footer = Some(ui.max_rect());
                        ui.label("Footer note");
                    });
                    pane.content(|ui| {
                        parts.content = Some(ui.max_rect());
                        ui.label("Pane content");
                    });
                });
                parts.panel = Some(response.rect);
            },
            PaneParts::default(),
        );
    harness.run();
    let parts = harness.state();
    let actions = parts.actions.unwrap_or(egui::Rect::NOTHING);
    let footer = parts.footer.unwrap_or(egui::Rect::NOTHING);
    let content = parts.content.unwrap_or(egui::Rect::NOTHING);
    let panel = parts.panel.unwrap_or(egui::Rect::NOTHING);
    assert!(
        (actions.left() - panel.left() - 8.0).abs() < 1.5,
        "actions {actions:?} in {panel:?}"
    );
    assert!(
        actions.bottom() < content.top(),
        "the actions are not above the content"
    );
    assert!(
        footer.top() > content.top() && (panel.bottom() - footer.bottom() - 8.0).abs() < 0.5,
        "footer {footer:?} in {panel:?}"
    );
    assert!(
        (content.left() - panel.left() - 8.0).abs() < 1.5,
        "content {content:?} in {panel:?}"
    );
    let border = rusty_components::Theme::of_ctx(&harness.ctx).border();
    let lines: Vec<f32> = harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::LineSegment { points, stroke }
                if stroke.color == border && (points[0].y - points[1].y).abs() < 0.01 =>
            {
                Some(points[0].y)
            }
            egui::Shape::Noop
            | egui::Shape::Vec(_)
            | egui::Shape::Circle(_)
            | egui::Shape::Ellipse(_)
            | egui::Shape::LineSegment { .. }
            | egui::Shape::Path(_)
            | egui::Shape::Band(_)
            | egui::Shape::Rect(_)
            | egui::Shape::Text(_)
            | egui::Shape::Mesh(_)
            | egui::Shape::QuadraticBezier(_)
            | egui::Shape::CubicBezier(_)
            | egui::Shape::Callback(_)
            | egui::Shape::Clear(_) => None,
        })
        .collect();
    assert!(
        lines
            .iter()
            .any(|y| *y > actions.bottom() && *y < content.top() + 1.0),
        "no line under the actions: {lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|y| *y < footer.top() && *y > content.top()),
        "no line over the footer: {lines:?}"
    );
}

/// The filled rectangles painted in `color`, also inside a frame's group.
fn filled_in(
    shapes: &[egui::epaint::ClippedShape],
    color: egui::Color32,
) -> Vec<egui::epaint::RectShape> {
    fn walk(shape: &egui::Shape, color: egui::Color32, found: &mut Vec<egui::epaint::RectShape>) {
        if let egui::Shape::Vec(shapes) = shape {
            for shape in shapes {
                walk(shape, color, found);
            }
        } else if let egui::Shape::Rect(rect) = shape
            && rect.fill == color
        {
            found.push(rect.clone());
        }
    }
    let mut found = Vec::new();
    for clipped in shapes {
        walk(&clipped.shape, color, &mut found);
    }
    found
}

fn toolbar_harness(surface: bool) -> Harness<'static, RowRects> {
    let mut harness = Harness::builder()
        .with_size(vec2(600.0, 120.0))
        .build_ui_state(
            move |ui, rects: &mut RowRects| {
                rects.leading.clear();
                rusty_components::ToolbarRow::new("tools")
                    .surface(surface)
                    .show(ui, |row| {
                        row.leading(|ui| {
                            for name in ["Bold", "Italic"] {
                                rects
                                    .leading
                                    .push(ui.add(rusty_components::Button::new(name)).rect);
                            }
                        });
                        row.separator();
                        row.leading(|ui| {
                            rects
                                .leading
                                .push(ui.add(rusty_components::Button::new("Link")).rect);
                        });
                        row.trailing(|ui| {
                            rects.trailing =
                                Some(ui.add(rusty_components::Button::new("Done")).rect);
                        });
                    });
            },
            RowRects::default(),
        );
    harness.run();
    harness.run();
    harness
}

// RC-LAYOUT-2.1: a toolbar row lines controls up centred, `md` apart, with a 1 px separator at
// least 16 px tall between groups and the trailing group against the end; `surface(true)` draws it
// on the surface with a border, the radius and 4 px by 8 px padding.
#[test]
fn toolbar_rows_space_separate_and_frame_their_groups() {
    let harness = toolbar_harness(false);
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let rects = harness.state();
    let [bold, italic, link] = rects.leading[..] else {
        panic!("three leading controls: {:?}", rects.leading);
    };
    let md = rusty_components::Space::Md.px();
    expect_near(italic.left() - bold.right(), md);
    let rules: Vec<egui::Rect> = filled_in(&harness.output().shapes, theme.border())
        .into_iter()
        .map(|rect| rect.rect)
        .filter(|rect| (rect.width() - 1.0).abs() < 0.01)
        .collect();
    let [rule] = rules[..] else {
        panic!("one separator: {rules:?}");
    };
    assert!(rule.height() >= 16.0, "{rule:?}");
    expect_near(rule.left() - italic.right(), md);
    expect_near(link.left() - rule.right(), md);
    let trailing = rects.trailing.expect("the trailing group draws");
    expect_near(trailing.right(), harness.ctx.content_rect().right() - 8.0);
    for rect in [bold, italic, link, trailing] {
        assert!(
            (rect.center().y - bold.center().y).abs() < 0.5,
            "{rect:?} centred with {:?} {trailing:?} {rule:?}",
            rects.leading
        );
    }

    let framed = toolbar_harness(true);
    let surface = filled_in(&framed.output().shapes, theme.surface());
    let bold = framed.state().leading[0];
    let frame = surface
        .iter()
        .find(|frame| frame.rect.contains_rect(bold))
        .expect("a surface frame holds the row");
    assert_eq!(frame.stroke, egui::Stroke::new(1.0, theme.border()));
    assert_eq!(frame.corner_radius.nw, theme.tokens.radius.round() as u8);
    // CSS pads inside the 1 px border.
    expect_near(bold.left() - frame.rect.left(), 1.0 + 8.0);
    expect_near(bold.top() - frame.rect.top(), 1.0 + 4.0);
}

// RC-LAYOUT-2.2: a status bar is always on the surface, `xs` apart, in muted small text.
#[test]
fn status_bars_are_muted_small_text_on_the_surface() {
    let mut harness = Harness::builder()
        .with_size(vec2(600.0, 80.0))
        .build_ui(|ui| {
            rusty_components::StatusBar::new("status").show(ui, |bar| {
                bar.leading(|ui| {
                    ui.label("Ready");
                    ui.label("12 items");
                });
                bar.trailing(|ui| drop(ui.label("Saved")));
            });
        });
    harness.run();
    harness.run();
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let ready = crate::drawing::painted_text(&harness, "Ready");
    let items = crate::drawing::painted_text(&harness, "12 items");
    assert_eq!(ready.color, theme.muted());
    assert_eq!(
        ready.format.font_id,
        theme.font(theme.tokens.font_size_sm, rusty_theme::Weight::Regular)
    );
    expect_near(
        items.rect.left() - ready.rect.right(),
        rusty_components::Space::Xs.px(),
    );
    let surface = filled_in(&harness.output().shapes, theme.surface());
    assert!(
        surface
            .iter()
            .any(|frame| frame.rect.contains_rect(ready.rect)
                && frame.stroke == egui::Stroke::new(1.0, theme.border())),
        "on the surface with a border"
    );
}

// RC-DOCK-PANEL-3.5: the drawer of a narrow frame is not saved with the panel's state: a restart
// starts without it over the window.
#[cfg(all(feature = "persistence", feature = "code"))]
#[test]
fn a_saved_dock_panel_starts_without_its_drawer() {
    let state = DockState {
        selected: Some("a".to_owned()),
        expanded: true,
        size: 300.0,
        drawer_open: true,
    };
    let saved = serde_json::to_string(&state).expect("the state is written");
    // One an earlier version wrote names the drawer.
    let earlier = r#"{"selected":"a","expanded":true,"size":300.0,"drawer_open":true}"#;
    let shut = DockState {
        drawer_open: false,
        ..state
    };
    for text in [saved.as_str(), earlier] {
        let read: DockState = serde_json::from_str(text).expect("the state is read");
        assert_eq!(read, shut, "{text}");
    }
}

// RC-SPLIT-1.2, RC-SPLIT-1.3: a handle before the pane it sizes grows it toward the start, and a drag
// changes the value by its travel in the host's own unit.
#[test]
fn a_reversed_handle_sizes_the_pane_after_it_in_percent() {
    let mut harness = Harness::new_ui_state(
        |ui, share: &mut f32| {
            ui.add_space(100.0);
            let _ = ui.add(
                ResizeHandle::new(share, Orientation::Horizontal)
                    .range(10.0..=90.0)
                    .units_per_pixel(0.25)
                    .reversed(true)
                    .length(40.0)
                    .label("Resize the share"),
            );
        },
        40.0,
    );
    let handle = harness.get_by_label("Resize the share");
    let center = handle.rect().center();
    handle.focus();
    harness.run();
    harness.press(Key::ArrowLeft).run();
    expect_near(*harness.state(), 45.0);
    harness.hover_at(center);
    harness.drag_at(center);
    harness.run();
    harness.hover_at(center + vec2(20.0, 0.0));
    harness.run();
    harness.drop_at(center + vec2(20.0, 0.0));
    harness.run();
    expect_near(*harness.state(), 40.0);
}

// RC-DOCK-PANEL-3.3: with `resizable_while_collapsed(false)` a drag on the collapsed separator leaves
// the panel as it is.
#[test]
fn a_collapsed_panel_that_does_not_resize_ignores_a_drag() {
    let mut harness = Harness::builder()
        .with_size(vec2(900.0, 400.0))
        .build_ui_state(
            |ui, state: &mut Dock| {
                show_dock(
                    dock("test-still", DockPosition::Start)
                        .default_expanded(false)
                        .resizable_while_collapsed(false),
                    ui,
                    state,
                );
            },
            Dock::default(),
        );
    harness.run();
    let handle = harness.rect_of_label("Resize Details").center();
    harness.hover_at(handle);
    harness.drag_at(handle);
    harness.run();
    harness.hover_at(handle + vec2(40.0, 0.0));
    harness.run();
    harness.drop_at(handle + vec2(40.0, 0.0));
    harness.run();
    let expanded = harness.state().state.as_ref().map(|state| state.expanded);
    assert_eq!(expanded, Some(false));
}

/// A toolbar of six tools, the first of the lowest priority.
fn tools_row(ui: &mut egui::Ui, overflow: rusty_components::ToolbarOverflow, count: usize) {
    let items: Vec<rusty_components::ToolbarItem> = (1..=count)
        .map(|index| {
            rusty_components::ToolbarItem::new(format!("tool-{index}"), format!("Tool {index}"))
                .priority(i32::from(index > 1))
        })
        .collect();
    rusty_components::ToolbarRow::new("tools")
        .overflow(overflow)
        .show(ui, |row| {
            let _ = row.leading(|ui| ui.add(rusty_components::Button::new("Before")));
            let _ = row.items(&items, |ui, item| {
                let _ = ui.add(rusty_components::Button::new(item.label.as_str()));
            });
        });
}

// RC-LAYOUT-2.5: a tool that still shows keeps the focus when an earlier one goes to the more menu.
#[test]
fn a_tool_keeps_focus_while_the_toolbar_narrows() {
    let mut harness = Harness::builder()
        .with_size(vec2(650.0, 200.0))
        .build_ui(|ui| tools_row(ui, rusty_components::ToolbarOverflow::Menu, 6));
    harness.run();
    harness.focus(Role::Button, "Tool 2").run();
    assert!(harness.has_focus(Role::Button, "Tool 2"));
    for width in [330.0, 650.0] {
        harness.set_size(vec2(width, 200.0));
        harness.run();
        assert_eq!(harness.shows(Role::Button, "Tool 1"), width > 600.0);
        assert!(harness.has_focus(Role::Button, "Tool 2"), "{width} wide");
    }
}

// RC-LAYOUT-2.5, RC-OVERFLOW-LIST-1.1: the tools of a menu row stand on its middle line with the
// controls beside them, and the row is as tall as one that scrolls.
#[test]
fn a_more_menu_leaves_the_toolbar_its_height() {
    use rusty_components::ToolbarOverflow;
    let heights = [ToolbarOverflow::Menu, ToolbarOverflow::Scroll].map(|overflow| {
        let mut harness = Harness::builder()
            .with_size(vec2(360.0, 200.0))
            .build_ui_state(
                move |ui, height: &mut f32| {
                    *height = ui
                        .scope(|ui| tools_row(ui, overflow, 6))
                        .response
                        .rect
                        .height();
                },
                0.0,
            );
        harness.run();
        let middle = |label: &str| harness.rect_of(Role::Button, label).center().y;
        assert!(
            (middle("Before") - middle("Tool 2")).abs() < 1.0,
            "{overflow:?}: {} and {}",
            middle("Before"),
            middle("Tool 2")
        );
        *harness.state()
    });
    let [menu, scroll] = heights;
    assert!((menu - scroll).abs() < 1.0, "{menu} and {scroll}");
}

// RC-OVERFLOW-LIST-1.1: an overflow list in a row of a host's own is centred in it, taller items
// than a control too.
#[test]
fn an_overflow_list_is_centred_in_a_row() {
    for tall in [20.0, 44.0] {
        let mut harness = Harness::builder()
            .with_size(vec2(400.0, 200.0))
            .build_ui(move |ui| {
                ui.horizontal(|ui| {
                    let _ = ui.add(rusty_components::Button::new("Before"));
                    let _ = rusty_components::OverflowList::new("list").show(
                        ui,
                        &["One", "Two"],
                        |item| *item,
                        |ui, item, _| {
                            let size = vec2(50.0, tall);
                            let _ = ui.add_sized(size, egui::Button::new(*item));
                        },
                        |_, _| {},
                    );
                });
            });
        harness.run();
        let middle = |label: &str| harness.rect_of(Role::Button, label).center().y;
        assert!((middle("One") - middle("Two")).abs() < 1.0, "{tall} tall");
        if tall < 28.0 {
            assert!((middle("One") - middle("Before")).abs() < 1.0);
        }
    }
}

// RC-DOCK-PANEL-2.4: along the launchers the arrow keys, Home and End move the focus past a
// disabled one and activate none; Enter opens the pane of the one they reached.
#[test]
fn the_keys_move_along_the_launchers() {
    let mut harness = Harness::builder()
        .with_size(vec2(900.0, 400.0))
        .build_ui_state(
            |ui, state: &mut Option<DockState>| {
                let shown = DockPanel::new("test-launchers", "Details")
                    .position(DockPosition::End)
                    .pane(DockPane::new("properties", "Properties"))
                    .pane(DockPane::new("history", "History").disabled(true))
                    .pane(DockPane::new("comments", "Comments"))
                    .pane(DockPane::new("links", "Links"))
                    .show(ui, |pane: DockPaneUi<'_>| {
                        pane.content(|ui| {
                            ui.label("Pane content");
                        });
                    });
                *state = Some(shown.state);
            },
            None,
        );
    harness.run();
    harness.click(Role::Button, "Collapse Details").run();
    harness.focus(Role::Button, "Properties").run();
    for (key, reached) in [
        (Key::ArrowDown, "Comments"),
        (Key::End, "Links"),
        (Key::ArrowUp, "Comments"),
        (Key::Home, "Properties"),
        (Key::ArrowDown, "Comments"),
    ] {
        harness.press(key).run();
        assert!(harness.has_focus(Role::Button, reached), "{key:?}");
    }
    let state = harness.state().clone().expect("the panel's state");
    assert!(!state.expanded, "the keys open nothing");
    assert_eq!(state.selected.as_deref(), Some("properties"));
    harness.press(Key::Enter).run();
    let state = harness.state().clone().expect("the panel's state");
    assert!(state.expanded);
    assert_eq!(state.selected.as_deref(), Some("comments"));
}

// RC-SPLIT-1.1: the grip takes the accent color, and the handle the inset ring, while the keyboard
// has it focused, and the accent while it is dragged.
#[test]
fn a_focused_or_dragged_handle_shows_it() {
    let mut harness = Harness::new_ui_state(
        |ui, value: &mut f32| {
            let _ = ui.add(
                ResizeHandle::new(value, Orientation::Horizontal)
                    .length(100.0)
                    .label("Resize the list"),
            );
        },
        40.0,
    );
    harness.run();
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let handle = harness.rect_of(Role::Splitter, "Resize the list");
    let grips = |harness: &Harness<'_, f32>| {
        let mut grips = fills_in(harness, theme.accent());
        grips.retain(|grip| (grip.size() - vec2(2.0, 40.0)).length() < 0.01);
        grips.len()
    };
    let rings = |harness: &Harness<'_, f32>| {
        let mut rings = super::drawing::rings_in(&harness.output().shapes, theme.focus());
        rings.retain(|(ring, _)| handle.expand(0.5).contains_rect(*ring));
        rings.len()
    };
    assert_eq!((grips(&harness), rings(&harness)), (0, 0));
    harness.press(Key::Tab).run();
    assert!(harness.has_focus(Role::Splitter, "Resize the list"));
    assert_eq!((grips(&harness), rings(&harness)), (1, 1));

    // Dragged with the pointer away from the handle, which moves nothing here.
    harness.hover_at(handle.center());
    harness.drag_at(handle.center());
    harness.run();
    harness.hover_at(handle.center() + vec2(60.0, 0.0));
    harness.run();
    assert_eq!(grips(&harness), 1, "while dragged");
    harness.drop_at(handle.center() + vec2(60.0, 0.0));
    harness.run();
}
