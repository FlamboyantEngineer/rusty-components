//! Behaviour of the layouts, driven through their accessibility tree as a user would: by role and
//! label, with clicks, keys and drags.

use egui::{Key, Modifiers, Role, vec2};
use egui_kittest::{Harness, kittest::Queryable as _};
use rusty_components::{
    Columns, DockPane, DockPaneUi, DockPanel, DockPosition, DockState, Grid, Orientation, Pane,
    ResizeHandle, SplitState, SplitView,
};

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
    harness
        .get_by_role_and_label(Role::Splitter, "Resize the box")
        .focus();
    harness.run();
    harness.key_press(Key::ArrowRight);
    harness.run();
    expect_near(*harness.state(), 210.0);
    harness.key_press_modifiers(Modifiers::SHIFT, Key::ArrowLeft);
    harness.run();
    expect_near(*harness.state(), 208.0);
    harness.key_press(Key::End);
    harness.run();
    expect_near(*harness.state(), 300.0);
    harness.key_press(Key::Home);
    harness.run();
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
    let center = harness.get_by_label("Resize the box").rect().center();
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
    harness
        .get_by_role_and_label(Role::Splitter, "Resize nav and main")
        .focus();
    harness.run();
    harness.key_press(Key::ArrowRight);
    harness.run();
    assert_eq!(harness.state().size_of("nav"), Some(35.0));
    assert_eq!(harness.state().size_of("main"), Some(65.0));
    // The other pane's default bounds (10 to 90) hold the separator in.
    harness.key_press(Key::End);
    harness.run();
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
    harness
        .get_by_role_and_label(Role::Splitter, "Resize nav and main")
        .focus();
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    assert!(harness.state().is_collapsed("nav"));
    assert_eq!(harness.state().size_of("nav"), Some(0.0));
    assert_eq!(harness.state().size_of("main"), Some(100.0));
    harness.key_press(Key::Enter);
    harness.run();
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
    harness
        .get_by_role_and_label(Role::Splitter, "Resize main and side")
        .focus();
    harness.run();
    harness.key_press(Key::ArrowLeft);
    harness.run();
    let grown = harness.state().size_of("side").unwrap_or_default();
    assert!(grown > 200.0, "the side pane grew: {grown}");
    harness.key_press(Key::Home);
    harness.run();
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
    harness.get_by_role_and_label(Role::Tab, "Comments").click();
    harness.run();
    assert_eq!(harness.state().shown.as_deref(), Some("comments"));
    // Arrow keys move between the enabled tabs and select the one they reach.
    harness.get_by_role_and_label(Role::Tab, "Comments").focus();
    harness.run();
    harness.key_press(Key::ArrowLeft);
    harness.run();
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
    harness
        .get_by_role_and_label(Role::Button, "Collapse Details")
        .click();
    harness.run();
    assert_eq!(
        harness.state().state.as_ref().map(|s| s.expanded),
        Some(false)
    );
    assert!(harness.state().shown.is_none());
    harness
        .get_by_role_and_label(Role::Button, "Comments")
        .click();
    harness.run();
    let state = harness
        .state()
        .state
        .clone()
        .unwrap_or_else(|| unreachable!());
    assert!(state.expanded);
    assert_eq!(state.selected.as_deref(), Some("comments"));
    assert!(harness.query_by_label("Collapse Details").is_some());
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
    harness
        .get_by_role_and_label(Role::Splitter, "Resize Details")
        .focus();
    harness.run();
    // At the end edge, Left moves toward the main content and grows the panel.
    harness.key_press(Key::ArrowLeft);
    harness.run();
    assert_eq!(harness.state().state.as_ref().map(|s| s.size), Some(330.0));
    harness.key_press(Key::Home);
    harness.run();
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
    let handle = harness.get_by_label("Resize Details").rect().center();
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
    harness
        .get_by_role_and_label(Role::Button, "Comments")
        .click();
    harness.run();
    assert_eq!(harness.state().shown.as_deref(), Some("comments"));
    assert!(harness.query_by_label("Close").is_some());
    harness.key_press(Key::Escape);
    harness.run();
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
    harness
        .get_by_role_and_label(Role::Button, "Comments")
        .click();
    harness.run();
    assert!(
        harness
            .query_by_role_and_label(Role::Dialog, "Comments")
            .is_some()
    );
    harness.get_by_role_and_label(Role::Button, "Close").click();
    harness.run_steps(30);
    assert!(harness.state().shown.is_none());
    assert!(
        harness
            .query_by_role_and_label(Role::Dialog, "Comments")
            .is_none()
    );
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
    harness
        .get_by_role_and_label(Role::Button, "Expand Details")
        .click();
    harness.run();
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
    let last = harness.get_by_role_and_label(Role::Tab, "Notes").rect();
    assert!(last.right() > 900.0, "the strip overflows: {last:?}");
    harness
        .get_by_role_and_label(Role::Tab, "Properties")
        .focus();
    harness.run();
    harness.key_press(Key::End);
    harness.run_steps(30);
    assert_eq!(harness.state().shown.as_deref(), Some("notes"));
    let last = harness.get_by_role_and_label(Role::Tab, "Notes").rect();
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
    assert!(harness.query_by_label("Scroll backward").is_none());
    harness
        .get_by_role_and_label(Role::Button, "Scroll forward")
        .click();
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Scroll backward");
    harness.get_by_role_and_label(Role::Button, "Done");

    let mut plain = Harness::builder()
        .with_size(vec2(360.0, 120.0))
        .build_ui(|ui| scrolling_row(ui, false));
    plain.run();
    assert!(plain.query_by_label("Scroll forward").is_none());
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
    assert!(harness.query_by_label("Tool 7").is_none());
    harness.get_by_label_contains("more items").click();
    harness.run();
    harness
        .get_by_role_and_label(Role::MenuItem, "Tool 7")
        .click();
    harness.run();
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
    harness
        .get_by_role_and_label(Role::Tab, "Properties")
        .focus();
    harness.run();
    harness.key_press(Key::ArrowRight);
    harness.run();
    assert_eq!(harness.state().shown.as_deref(), Some("comments"));
    harness.key_press(Key::Home);
    harness.run();
    assert_eq!(harness.state().shown.as_deref(), Some("properties"));
    harness.key_press(Key::End);
    harness.run();
    assert_eq!(harness.state().shown.as_deref(), Some("comments"));
    assert_eq!(harness.state().selection, 3);
    harness
        .get_by_role_and_label(Role::Splitter, "Resize Details")
        .focus();
    harness.run();
    harness.key_press(Key::ArrowLeft);
    harness.run();
    harness.run();
    assert_eq!((harness.state().size, harness.state().size_end), (1, 1));
    assert_eq!(harness.state().expanded, 0);
}
