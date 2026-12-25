//! What the shell's widgets promise the keyboard, a finger and the application around them: tabs,
//! splits, docks, scroll regions, carousels and rails (`specs/CHOICE.md`, `specs/SPLIT.md`,
//! `specs/SPLIT-TABS.md`, `specs/DOCK-PANEL.md`, `specs/SCROLL-REGION.md`, `specs/CAROUSEL.md`).

use std::collections::{BTreeMap, BTreeSet};

use egui::{Event, Key, Modifiers, Pos2, Rect, Role, Ui, Vec2, pos2, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    BooleanField, Button, Carousel, Choice, ChoiceGroup, Columns, Disclosure, DockPane, DockPanel,
    DockPosition, DockState, DropPosition, EditorStep, FileField, FileFieldItem, FileUpload,
    FileUploadItem, FileUploadMove, Grid, GridSize, ListView, ListViewEntry, ListViewItem,
    LoadMore, NavigationRail, Orientation, PageItem, Pane, PropertyRow, RailItem, RatingField,
    Ratio, RelativeTime, ResizeHandle, ScrollRegion, ScrollbarMode, Skeleton, SnippetContext,
    Spinner, SplitState, SplitTabs, SplitTabsNode, SplitView, Step, StepColumn, StepListEditor,
    Steps, TabMove, Tabs, Textarea, ToastContent, ToastList, ToastOptions, ToastQueue, ToastRegion,
    ToolbarRow, ZoomControl, build_search_snippet, describe_relative_time, fixed_split,
    move_grid_size, overview_segments, pagination_items,
};

use super::support::{Drive as _, primary, wheel_event};

/// A window of `width` by `height` around `draw`.
fn app<S: 'static>(
    width: f32,
    height: f32,
    state: S,
    draw: impl FnMut(&mut Ui, &mut S) + 'static,
) -> Harness<'static, S> {
    let mut harness = Harness::builder()
        .with_size(vec2(width, height))
        .with_max_steps(200)
        .with_step_dt(1.0 / 60.0)
        .build_ui_state(draw, state);
    harness.run_steps(3);
    harness
}

/// The focused widget's name, or its role in angle brackets when it has none.
fn focused<S>(harness: &Harness<'_, S>) -> Option<String> {
    harness
        .query_all_by(|node| node.is_focused() && node.role() != Role::Window)
        .next()
        .map(|node| {
            let node = node.accesskit_node();
            node.label()
                .unwrap_or_else(|| format!("<{:?}>", node.role()))
        })
}

/// What `presses` of Tab (Shift+Tab with `back`) focus in turn.
fn tab_walk<S>(harness: &mut Harness<'_, S>, presses: usize, back: bool) -> Vec<String> {
    (0..presses)
        .map(|_| {
            let modifiers = if back {
                Modifiers::SHIFT
            } else {
                Modifiers::NONE
            };
            harness.press_with(modifiers, Key::Tab).run_steps(3);
            focused(harness).unwrap_or_else(|| "nothing".to_owned())
        })
        .collect()
}

/// Presses at the first point and moves through the others, still holding.
fn hold_along<S>(harness: &mut Harness<'_, S>, points: &[Pos2]) {
    harness.event(Event::PointerMoved(points[0]));
    harness.run_steps(1);
    harness.event(primary(points[0], true));
    harness.run_steps(1);
    for pair in points.windows(2) {
        for step in 1..=8 {
            harness.event(Event::PointerMoved(
                pair[0].lerp(pair[1], step as f32 / 8.0),
            ));
            harness.run_steps(1);
        }
    }
}

/// Lifts a finger: the release and the pointer's leaving reach egui in one frame, as every
/// integration sends them on a touch screen.
fn lift_finger<S>(harness: &mut Harness<'_, S>, at: Pos2) {
    harness
        .input_mut()
        .events
        .extend([primary(at, false), Event::PointerGone]);
    harness.run_steps(3);
}

// RC-TABS-3.1: the close mark is pressed with a pointer only; it is no Tab stop of its own and
// has no node for assistive technology.
#[test]
fn close_marks_are_no_tab_stops() {
    let mut harness = app(600.0, 300.0, 0_usize, |ui, current| {
        ui.add(Button::new("before"));
        Tabs::new(current, [(0, "One"), (1, "Two"), (2, "Three")])
            .closable(true)
            .show(ui);
        ui.add(Button::new("after"));
    });
    assert_eq!(harness.query_all_by_role(Role::Unknown).count(), 0);
    let walk = tab_walk(&mut harness, 6, false);
    assert!(
        walk.iter().all(|name| !name.starts_with('<')),
        "every stop has a name: {walk:?}"
    );
    assert!(walk.contains(&"after".to_owned()), "{walk:?}");
}

// RC-TABS-2.1: a finger drops a tab where it lifts, though the touch ends the pointer in the
// same frame.
#[test]
fn a_finger_drops_a_tab() {
    let mut harness = app(
        600.0,
        120.0,
        (0_usize, None),
        |ui, (current, moved): &mut (usize, Option<TabMove<usize>>)| {
            let out = Tabs::new(current, [(0, "One"), (1, "Two"), (2, "Three")])
                .reorder(true)
                .show(ui);
            if out.moved.is_some() {
                *moved = out.moved;
            }
        },
    );
    let from = harness.rect_of(Role::Tab, "One");
    let onto = harness.rect_of(Role::Tab, "Three");
    let end = pos2(onto.right() - 4.0, onto.center().y);
    hold_along(&mut harness, &[from.center(), end]);
    lift_finger(&mut harness, end);
    assert_eq!(
        harness.state().1,
        Some(TabMove {
            key: 0,
            target: 2,
            position: DropPosition::After,
        })
    );
}

// RC-SPLIT-TABS-2.1: a finger drops a tab on another view too.
#[test]
fn a_finger_drops_a_tab_in_another_view() {
    let layout = SplitTabsNode::split(
        "root",
        Orientation::Horizontal,
        vec![
            SplitTabsNode::group("left", vec!["A", "B"]),
            SplitTabsNode::group("right", vec!["C"]),
        ],
    );
    let mut harness = app(600.0, 300.0, layout, |ui, layout| {
        SplitTabs::new("views", layout).show(
            ui,
            |tab| (*tab).into(),
            |ui, tab| {
                ui.label(format!("panel {tab}"));
            },
        );
    });
    let from = harness.rect_of(Role::Tab, "A");
    let end = harness.rect_of_label("panel C").center() + vec2(100.0, 80.0);
    hold_along(&mut harness, &[from.center(), end]);
    lift_finger(&mut harness, end);
    let view = harness.state().group_of(&"A").map(|group| group.id.clone());
    assert_eq!(view.as_deref(), Some("right"));
}

// RC-STEP-LIST-EDITOR-2.4: a finger drops a step where it lifts.
#[test]
fn a_finger_drops_a_step() {
    let steps: Vec<EditorStep> = ["a", "b", "c"].into_iter().map(EditorStep::new).collect();
    let columns = [StepColumn::new("action", "Action")];
    let mut harness = app(700.0, 600.0, steps, move |ui, steps| {
        StepListEditor::new("steps", &columns).show(ui, steps);
    });
    let from = harness.rect_of_label("Move step 1").center();
    let end = harness.rect_of_label("Move step 3").center();
    hold_along(&mut harness, &[from, end]);
    lift_finger(&mut harness, end);
    let ids: Vec<&str> = harness
        .state()
        .iter()
        .map(|step| step.id.as_str())
        .collect();
    assert_eq!(ids, ["b", "c", "a"]);
}

// RC-FILE-UPLOAD-3.10: a finger drops a listed file where it lifts.
#[test]
fn a_finger_drops_a_file() {
    let files: Vec<FileUploadItem> = ["one", "two", "three"]
        .into_iter()
        .map(|name| FileUploadItem::new(name, name))
        .collect();
    let mut harness = app(
        500.0,
        500.0,
        (files, Vec::new()),
        |ui, (files, moves): &mut (Vec<FileUploadItem>, Vec<FileUploadMove>)| {
            let shown = FileUpload::new("Files")
                .files(files)
                .reorderable(true)
                .show(ui);
            moves.extend(shown.moved);
        },
    );
    let from = harness.rect_of_label("Move one").center();
    let end = harness.rect_of_label("Move three").center();
    hold_along(&mut harness, &[from, end]);
    lift_finger(&mut harness, end);
    let moves = &harness.state().1;
    assert_eq!(moves.len(), 1);
    assert_eq!(moves[0].target_key, "three");
}

// RC-ZOOM-CONTROL-1.12: two zoom controls in one place are two controls; a key on one leaves the
// other alone.
#[test]
fn two_zoom_controls_are_apart() {
    let mut harness = app(600.0, 300.0, (100.0, 100.0), |ui, zoom: &mut (f64, f64)| {
        ZoomControl::new(&mut zoom.0).show(ui);
        ZoomControl::new(&mut zoom.1).show(ui);
    });
    let sliders: Vec<_> = harness.get_all_by_role(Role::Slider).collect();
    assert_eq!(sliders.len(), 2);
    sliders[0].focus();
    drop(sliders);
    harness.run_steps(3);
    harness.press(Key::ArrowRight).run_steps(3);
    assert_eq!(*harness.state(), (125.0, 100.0));
}

// RC-STEPS-2.2: two lists of steps in one place are two lists, both in the Tab order.
#[test]
fn two_step_lists_are_apart() {
    let mut harness = app(600.0, 300.0, (), |ui, ()| {
        for list in ["A", "B"] {
            Steps::new(
                ["one", "two", "three"].map(|name| Step::new(name, format!("{list} {name}"))),
            )
            .current("three")
            .pressable(true)
            .show(ui);
        }
    });
    assert!(harness.query_by_label_contains("A one").is_some());
    let walk = tab_walk(&mut harness, 4, false);
    let starts: Vec<&str> = walk.iter().map(|name| &name[..5]).collect();
    assert_eq!(starts, ["A one", "A two", "B one", "B two"]);
}

/// A panel named "Files" with two panes at `position`, between buttons before and after it.
fn docked(position: DockPosition, expanded: bool) -> Harness<'static, ()> {
    app(800.0, 400.0, (), move |ui, ()| {
        ui.add(Button::new("before"));
        let dock = DockPanel::new("dock", "Files")
            .position(position)
            .default_expanded(expanded)
            .pane(DockPane::new("a", "Alpha"))
            .pane(DockPane::new("b", "Beta"))
            .show(ui, |pane| {
                pane.content(|ui| {
                    ui.add(Button::new("inside"));
                });
            });
        dock.main(ui, |ui| {
            ui.add(Button::new("main one"));
            ui.add(Button::new("main two"));
        });
    })
}

// RC-DOCK-PANEL-3.2: a collapsed panel's separator is no Tab stop, so Tab and Shift+Tab pass from
// the rail to the main content and back.
#[test]
fn tab_passes_a_collapsed_dock_panel() {
    for position in DockPosition::ALL {
        let mut harness = docked(position, false);
        let walk = tab_walk(&mut harness, 6, false);
        assert_eq!(
            walk,
            [
                "before",
                "Expand Files",
                "Alpha",
                "Beta",
                "main one",
                "main two"
            ],
            "{position:?}"
        );
        let back = tab_walk(&mut harness, 5, true);
        assert_eq!(
            back,
            ["main one", "Beta", "Alpha", "Expand Files", "before"],
            "{position:?}"
        );
    }
}

struct Log {
    lines: usize,
    offset: f32,
    range: f32,
    /// Asks the region to scroll there on its next frame.
    jump: Option<f32>,
}

/// A region 300 px high over 80 lines, as `region` sets it up.
fn log(region: impl Fn(ScrollRegion) -> ScrollRegion + 'static) -> Harness<'static, Log> {
    app(
        400.0,
        400.0,
        Log {
            lines: 80,
            offset: 0.0,
            range: 0.0,
            jump: None,
        },
        move |ui, log: &mut Log| {
            let mut shown = region(ScrollRegion::new("log").max_height(300.0));
            if let Some(jump) = log.jump.take() {
                shown = shown.scroll_to(vec2(0.0, jump));
            }
            let shown = shown.show(ui, |ui| {
                for line in 0..log.lines {
                    ui.label(format!("line {line}"));
                }
            });
            log.offset = shown.offset.y;
            log.range = shown.content_size.y - shown.viewport.height();
        },
    )
}

// RC-SCROLL-REGION-4.4: at the bottom of a region that sticks there, the overlay bar's keys, its
// track, a drag of its thumb and `scroll_to` still leave the bottom.
#[test]
fn a_region_that_sticks_lets_its_bar_leave_the_bottom() {
    let overlay = |region: ScrollRegion| {
        region
            .stick_to_bottom(true)
            .scrollbar(ScrollbarMode::Overlay)
    };
    let mut harness = log(overlay);
    let bottom = harness.state().range;
    assert!((harness.state().offset - bottom).abs() < 1.0);
    let thumb = harness.get_by_role(Role::ScrollBar);
    let grip = thumb.rect().center();
    thumb.focus();
    harness.run_steps(2);
    for pages in 1..=3_u8 {
        harness.press(Key::PageUp).run_steps(4);
        let expected = bottom - f32::from(pages) * 300.0;
        assert!((harness.state().offset - expected).abs() < 1.0);
    }
    harness.press(Key::End).run_steps(4);
    assert!((harness.state().offset - bottom).abs() < 1.0);
    // Back at the bottom it sticks again.
    harness.state_mut().lines = 90;
    harness.run_steps(4);
    assert!(harness.state().range > bottom + 50.0);
    assert!((harness.state().offset - harness.state().range).abs() < 1.0);
    harness.state_mut().lines = 80;
    harness.run_steps(4);
    // The thumb follows a drag up to the top.
    hold_along(&mut harness, &[grip, grip - vec2(0.0, 290.0)]);
    harness.event(primary(grip - vec2(0.0, 290.0), false));
    harness.run_steps(4);
    assert!(harness.state().offset < 1.0, "{}", harness.state().offset);
}

// RC-SCROLL-REGION-4.4: `scroll_to` leaves the bottom with egui's own bars too.
#[test]
fn scroll_to_leaves_the_bottom_of_a_region_that_sticks() {
    let mut harness = log(|region| region.stick_to_bottom(true));
    harness.state_mut().jump = Some(200.0);
    harness.run_steps(5);
    assert!((harness.state().offset - 200.0).abs() < 1.0);
    harness.state_mut().jump = Some(1e6);
    harness.run_steps(5);
    harness.state_mut().lines = 90;
    harness.run_steps(5);
    assert!((harness.state().offset - harness.state().range).abs() < 1.0);
}

// RC-SCROLL-REGION-1.4: a jump past either end lands at that end and leaves the next jump alone.
#[test]
fn a_jump_past_the_end_leaves_the_next_jump_alone() {
    for first in [1664.0, 2614.0, 1e6, -50.0, f32::INFINITY] {
        let mut harness = log(|region| region);
        harness.state_mut().jump = Some(first);
        harness.run_steps(20);
        let end = if first < 0.0 {
            0.0
        } else {
            harness.state().range
        };
        assert!((harness.state().offset - end).abs() < 1.0, "to {first}");
        harness.state_mut().jump = Some(200.0);
        harness.run_steps(1);
        for _ in 0..70 {
            let offset = harness.state().offset;
            assert!((offset - 200.0).abs() < 1.0, "after {first}: {offset}");
            harness.run_steps(1);
        }
    }
}

// RC-LIST-ROW-3.6: a list that jumped to its last row holds still after the next jump.
#[test]
fn a_long_list_holds_still_after_a_jump() {
    let mut harness = app(400.0, 400.0, None::<&str>, |ui, focus| {
        let rows: Vec<ListViewEntry<'_>> = (0..200)
            .map(|row| ListViewItem::new(format!("r{row}"), format!("row {row}")).into())
            .collect();
        let mut list = ListView::new("rows")
            .virtualized(Some(true))
            .max_height(300.0);
        if let Some(key) = focus.take() {
            list = list.focus_row(key);
        }
        list.show(ui, &rows, &mut BTreeSet::new(), |_, _| {});
    });
    *harness.state_mut() = Some("r199");
    harness.run_steps(30);
    *harness.state_mut() = Some("r100");
    harness.run_steps(3);
    let place = harness.rect_of_label("row 100").center().y;
    harness.run_steps(60);
    let later = harness.rect_of_label("row 100").center().y;
    assert!((place - later).abs() < 1.0, "{place} -> {later}");
}

/// Shows `draw` in a grid cell on a page that scrolls, which gives it no height of its own, and
/// a button after it; returns where that button is.
fn below_a_cell(mut draw: impl FnMut(&mut Ui) + 'static) -> Rect {
    let harness = app(600.0, 400.0, (), move |ui, ()| {
        egui::ScrollArea::vertical().show(ui, |ui| {
            Grid::new(Columns::Count(2)).show(ui, |grid| {
                grid.cell(&mut draw);
            });
            ui.add(Button::new("after"));
        });
    });
    harness.rect_of_label("after")
}

/// The same in the body of an open disclosure.
fn below_a_disclosure(mut draw: impl FnMut(&mut Ui) + 'static) -> Rect {
    let mut harness = app(600.0, 400.0, (), move |ui, ()| {
        egui::ScrollArea::vertical().show(ui, |ui| {
            Disclosure::new("section", "Section")
                .default_expanded(true)
                .show(ui, &mut draw);
            ui.add(Button::new("after"));
        });
    });
    harness.run_steps(40);
    harness.rect_of_label("after")
}

// RC-LAYOUT-1.5: a widget that fills its space takes the window's height where the
// space has none, so what follows it stays on the page.
#[test]
fn filling_widgets_stay_finite_without_a_height() {
    type Draw = fn(&mut Ui);
    let widgets: [(&str, Draw); 8] = [
        ("split", |ui| {
            SplitView::new("s")
                .pane(Pane::percent("a"))
                .pane(Pane::percent("b"))
                .show(ui, |ui, id| {
                    ui.label(id);
                });
        }),
        ("fixed split", |ui| {
            fixed_split(ui, Orientation::Vertical, Ratio::Equal, 4.0, |ui, track| {
                ui.label(track.to_string());
            });
        }),
        ("resize handle", |ui| {
            let mut value = 50.0;
            ui.add(ResizeHandle::new(&mut value, Orientation::Horizontal));
        }),
        ("bottom dock", |ui| {
            DockPanel::new("d", "Dock")
                .position(DockPosition::Bottom)
                .pane(DockPane::new("a", "A"))
                .show(ui, |pane| {
                    pane.content(|ui| {
                        ui.label("x");
                    });
                });
        }),
        ("side dock", |ui| {
            DockPanel::new("d", "Dock")
                .pane(DockPane::new("a", "A"))
                .show(ui, |pane| {
                    pane.content(|ui| {
                        ui.label("x");
                    });
                });
        }),
        ("rail", |ui| {
            let mut collapsed = false;
            NavigationRail::new("rail", "Areas", &mut collapsed).show(ui, |rail| {
                rail.item(RailItem::new("Home"));
            });
        }),
        ("stacked split tabs", |ui| {
            let mut layout = SplitTabsNode::split(
                "root",
                Orientation::Vertical,
                vec![
                    SplitTabsNode::group("a", vec![1, 2]),
                    SplitTabsNode::group("b", vec![3]),
                ],
            );
            SplitTabs::new("t", &mut layout).show(
                ui,
                |tab| tab.to_string().into(),
                |ui, tab| {
                    ui.label(format!("panel {tab}"));
                },
            );
        }),
        ("split tabs", |ui| {
            let mut layout = SplitTabsNode::group("a", vec![1, 2]);
            SplitTabs::new("t", &mut layout).show(
                ui,
                |tab| tab.to_string().into(),
                |ui, tab| {
                    ui.label(format!("panel {tab}"));
                },
            );
        }),
    ];
    for (name, draw) in widgets {
        for after in [below_a_cell(draw), below_a_disclosure(draw)] {
            assert!(
                after.top().is_finite() && after.top() < 600.0,
                "{name}: {after:?}"
            );
        }
    }
}

/// A split shown over panes the application changes, and what it reported last.
struct Split {
    panes: Vec<Pane>,
    state: SplitState,
}

/// A split of `panes` alone in a window `width` wide.
fn split(width: f32, panes: Vec<Pane>) -> Harness<'static, Split> {
    app(
        width,
        200.0,
        Split {
            panes,
            state: SplitState::default(),
        },
        |ui, split: &mut Split| {
            let mut view = SplitView::new("split");
            for pane in &split.panes {
                view = view.pane(pane.clone());
            }
            split.state = view
                .show(ui, |ui, id| {
                    ui.label(id);
                })
                .state;
        },
    )
}

/// Asserts that the sizes are `expected`, each within half a unit.
#[track_caller]
fn expect_sizes(harness: &Harness<'_, Split>, case: &str, expected: &[f32]) {
    let sizes = &harness.state().state.sizes;
    let near = sizes.len() == expected.len()
        && sizes.iter().zip(expected).all(|(a, b)| (a - b).abs() < 0.5);
    assert!(near, "{case}: {sizes:?}, not {expected:?}");
}

// RC-SPLIT-2.6: panes that change while a separator is dragged end the drag, back at the sizes
// before it, wherever the change is.
#[test]
fn a_split_whose_panes_change_mid_drag_ends_the_drag() {
    type Change = fn(&mut Vec<Pane>);
    let changes: [(&str, Change, &[f32]); 5] = [
        (
            "added after",
            |panes| panes.push(Pane::pixel("c").default_size(80.0)),
            &[30.0, 70.0, 80.0],
        ),
        (
            "added before",
            |panes| panes.insert(0, Pane::pixel("c").default_size(80.0)),
            &[80.0, 30.0, 70.0],
        ),
        (
            "two added",
            |panes| {
                panes.push(Pane::pixel("c").default_size(80.0));
                panes.push(Pane::pixel("d").default_size(60.0));
            },
            &[30.0, 70.0, 80.0, 60.0],
        ),
        ("removed", |panes| drop(panes.pop()), &[100.0]),
        ("reordered", |panes| panes.reverse(), &[70.0, 30.0]),
    ];
    for (name, change, expected) in changes {
        let mut harness = split(
            600.0,
            vec![Pane::percent("a").default_size(30.0), Pane::percent("b")],
        );
        let grip = harness.get_by_role(Role::Splitter).rect().center();
        hold_along(&mut harness, &[grip, grip + vec2(60.0, 0.0)]);
        assert!(harness.state().state.sizes[0] > 35.0, "{name}");
        change(&mut harness.state_mut().panes);
        harness.run_steps(1);
        expect_sizes(&harness, name, expected);
        harness.event(Event::PointerMoved(grip + vec2(120.0, 0.0)));
        harness.run_steps(2);
        expect_sizes(&harness, name, expected);
        harness.event(primary(grip + vec2(120.0, 0.0), false));
        harness.run_steps(2);
        expect_sizes(&harness, name, expected);
    }
}

// RC-SPLIT-2.5: a pixel pane stays under the pointer while its separator is dragged far, on
// either side of the separator, and holds still while the pointer does.
#[test]
fn a_pixel_pane_follows_a_long_drag() {
    let fixed = || Pane::pixel("side").default_size(100.0);
    for (panes, sign) in [
        (vec![fixed(), Pane::percent("main")], 1.0),
        (vec![Pane::percent("main"), fixed()], -1.0),
    ] {
        let mut harness = split(420.0, panes);
        let grip = harness.get_by_role(Role::Splitter).rect().center();
        hold_along(&mut harness, &[grip, grip + vec2(200.0 * sign, 0.0)]);
        for _ in 0..6 {
            harness.run_steps(1);
            let size = harness.state().state.size_of("side").unwrap_or_default();
            assert!((size - 300.0).abs() < 1.0, "{size}");
        }
    }
}

// RC-SPLIT-2.7: the kept sizes are fitted to the panes shown: a new percent pane gets room, and
// a pane whose bounds changed goes inside them.
#[test]
fn kept_sizes_fit_the_panes_shown() {
    let mut harness = split(600.0, vec![Pane::percent("a"), Pane::percent("b")]);
    expect_sizes(&harness, "two panes", &[50.0, 50.0]);
    harness.state_mut().panes.push(Pane::percent("c"));
    harness.run_steps(2);
    // The new pane takes its smallest size from its neighbour.
    expect_sizes(&harness, "a third", &[50.0, 40.0, 10.0]);
    harness.state_mut().panes[0] = Pane::percent("a").max(30.0);
    harness.run_steps(2);
    expect_sizes(&harness, "a lower maximum", &[30.0, 40.0, 30.0]);
    harness.state_mut().panes[2] = Pane::percent("c").min(50.0);
    harness.run_steps(2);
    expect_sizes(&harness, "a higher minimum", &[30.0, 20.0, 50.0]);
    let mut harness = split(
        600.0,
        vec![Pane::pixel("a").default_size(300.0), Pane::percent("b")],
    );
    harness.state_mut().panes[0] = Pane::pixel("a").max(120.0);
    harness.run_steps(2);
    expect_sizes(&harness, "a pixel maximum", &[120.0, 100.0]);
}

// RC-SPLIT-2.7: a pixel pane wider than the split is drawn within it, its separator in reach, and
// takes its size again once there is room.
#[test]
fn a_pixel_pane_wider_than_the_split_stays_inside() {
    let mut harness = split(
        300.0,
        vec![
            Pane::pixel("side").default_size(500.0),
            Pane::percent("main"),
        ],
    );
    let grip = harness.get_by_role(Role::Splitter).rect();
    assert!(grip.right() <= 300.0, "{grip:?}");
    harness.set_size(vec2(900.0, 200.0));
    harness.run_steps(3);
    let grip = harness.get_by_role(Role::Splitter).rect();
    assert!((grip.left() - 509.0).abs() < 2.0, "{grip:?}");
    harness.set_size(vec2(300.0, 200.0));
    harness.run_steps(3);
    // A drag goes on from where the separator is drawn.
    let grip = harness.get_by_role(Role::Splitter).rect().center();
    hold_along(&mut harness, &[grip, grip - vec2(50.0, 0.0)]);
    harness.run_steps(1);
    let moved = harness.get_by_role(Role::Splitter).rect().center();
    assert!(
        (moved.x - (grip.x - 50.0)).abs() < 1.5,
        "{grip:?} -> {moved:?}"
    );
}

// RC-SPLIT-2.8, RC-DOCK-PANEL-3.7: kept state that a damaged file could hold does not stop the
// widget: what makes no sense takes the default.
#[test]
fn damaged_kept_state_takes_the_defaults() {
    let kept = |sizes: &[f32], flags: &[bool], reopen: &[f32]| SplitState {
        ids: vec!["a".to_owned(), "b".to_owned()],
        sizes: sizes.to_vec(),
        collapsed: flags.to_vec(),
        reopen: reopen.to_vec(),
    };
    let nan = f32::NAN;
    for (damaged, expected) in [
        (kept(&[50.0, 50.0], &[], &[]), [50.0, 50.0]),
        (kept(&[50.0, 50.0], &[false], &[50.0]), [50.0, 50.0]),
        (
            kept(&[nan, nan], &[false, false], &[nan, nan]),
            [30.0, 70.0],
        ),
        (
            kept(&[f32::INFINITY, -20.0], &[false, false], &[50.0, 50.0]),
            [30.0, 70.0],
        ),
        (
            kept(&[70.0, 70.0], &[false, false], &[50.0, 50.0]),
            [70.0, 30.0],
        ),
    ] {
        let mut stored = Some(damaged.clone());
        let mut harness = app(600.0, 200.0, SplitState::default(), move |ui, state| {
            let view = SplitView::new("split")
                .pane(Pane::percent("a").default_size(30.0))
                .pane(Pane::percent("b"));
            if let Some(stored) = stored.take() {
                ui.data_mut(|data| data.insert_temp(view.id(), stored));
            }
            *state = view
                .show(ui, |ui, id| {
                    ui.label(id);
                })
                .state;
        });
        harness.run_steps(2);
        assert_eq!(harness.state().sizes, expected, "{damaged:?}");
    }
    for size in [nan, f32::INFINITY, -40.0] {
        let mut stored = Some(DockState {
            selected: None,
            expanded: true,
            size,
            drawer_open: false,
        });
        let harness = app(800.0, 300.0, 0.0, move |ui, width: &mut f32| {
            if let Some(stored) = stored.take() {
                ui.data_mut(|data| data.insert_temp(DockPanel::id_of("dock"), stored));
            }
            *width = DockPanel::new("dock", "Files")
                .pane(DockPane::new("a", "Alpha"))
                .show(ui, |_| {})
                .rect
                .width();
        });
        assert!((harness.state() - 320.0).abs() < 1.0, "{size}");
    }
}

// RC-SPLIT-1.3, RC-DOCK-PANEL-3.2: a separator dragged out of the window keeps the
// size it had there, also when the button goes up outside.
#[test]
fn a_separator_keeps_its_size_when_the_pointer_leaves() {
    let leave = |harness: &mut Harness<'_, f32>| {
        let grip = harness.get_by_role(Role::Splitter).rect().center();
        let end = grip + vec2(60.0, 0.0);
        hold_along(harness, &[grip, end]);
        let dragged = *harness.state();
        harness.event(Event::PointerGone);
        harness.run_steps(3);
        assert!((*harness.state() - dragged).abs() < 1.0, "still held");
        harness.event(primary(end, false));
        harness.run_steps(3);
        assert!((*harness.state() - dragged).abs() < 1.0, "let go");
        dragged
    };
    let mut split = app(618.0, 200.0, 0.0, |ui, first: &mut f32| {
        *first = SplitView::new("split")
            .pane(Pane::percent("a"))
            .pane(Pane::percent("b"))
            .show(ui, |ui, id| {
                ui.label(id);
            })
            .state
            .sizes[0];
    });
    assert!(leave(&mut split) > 58.0);
    let mut handle = app(618.0, 200.0, 20.0, |ui, value: &mut f32| {
        ui.add(ResizeHandle::new(value, Orientation::Horizontal));
    });
    assert!(leave(&mut handle) > 75.0);
    let mut dock = app(800.0, 200.0, 0.0, |ui, size: &mut f32| {
        *size = DockPanel::new("dock", "Files")
            .position(DockPosition::Start)
            .pane(DockPane::new("a", "Alpha"))
            .show(ui, |_| {})
            .state
            .size;
    });
    assert!(leave(&mut dock) > 375.0);
}

// RC-SPLIT-2.4: Home on the separator beside a collapsible pane collapses it and End opens it;
// assistive technology is told the collapsed size as the smallest value.
#[test]
fn home_collapses_a_collapsible_pane() {
    let mut harness = split(
        600.0,
        vec![
            Pane::percent("side")
                .default_size(30.0)
                .min(20.0)
                .collapsible(true)
                .collapsed_size(4.0),
            Pane::percent("main").min(25.0),
        ],
    );
    let range = |harness: &Harness<'_, Split>| {
        let grip = harness.get_by_role(Role::Splitter);
        let node = grip.accesskit_node();
        (node.min_numeric_value(), node.max_numeric_value())
    };
    assert_eq!(range(&harness), (Some(4.0), Some(75.0)));
    harness.get_by_role(Role::Splitter).focus();
    harness.run_steps(2);
    harness.press(Key::Home).run_steps(2);
    expect_sizes(&harness, "Home", &[4.0, 96.0]);
    assert!(harness.state().state.is_collapsed("side"));
    harness.press(Key::End).run_steps(2);
    expect_sizes(&harness, "End", &[75.0, 25.0]);
    assert!(!harness.state().state.is_collapsed("side"));
}

// RC-SPLIT-2.4: End collapses a collapsible pane after the separator, and Home a pixel pane.
#[test]
fn the_ends_collapse_the_pane_they_shut() {
    let mut harness = split(
        600.0,
        vec![
            Pane::percent("main"),
            Pane::percent("side").min(20.0).collapsible(true),
        ],
    );
    harness.get_by_role(Role::Splitter).focus();
    harness.run_steps(2);
    harness.press(Key::End).run_steps(2);
    expect_sizes(&harness, "End", &[100.0, 0.0]);
    let mut harness = split(
        600.0,
        vec![
            Pane::pixel("side")
                .default_size(200.0)
                .min(100.0)
                .collapsible(true)
                .collapsed_size(32.0),
            Pane::percent("main"),
        ],
    );
    harness.get_by_role(Role::Splitter).focus();
    harness.run_steps(2);
    harness.press(Key::Home).run_steps(2);
    expect_sizes(&harness, "Home", &[32.0, 100.0]);
}

// RC-SPLIT-2.4: collapse and expand commands given in one frame all apply, in order.
#[test]
fn two_collapse_commands_both_apply() {
    let pane = |id: &str| Pane::percent(id).collapsible(true);
    let mut harness = split(600.0, vec![pane("a"), Pane::percent("b"), pane("c")]);
    let id = SplitView::new("split").id();
    SplitView::collapse(&harness.ctx, id, "a");
    SplitView::collapse(&harness.ctx, id, "c");
    harness.run_steps(2);
    assert_eq!(harness.state().state.collapsed, [true, false, true]);
    SplitView::expand(&harness.ctx, id, "c");
    SplitView::collapse(&harness.ctx, id, "c");
    SplitView::expand(&harness.ctx, id, "a");
    harness.run_steps(2);
    assert_eq!(harness.state().state.collapsed, [false, false, true]);
}

// RC-SPLIT-TABS-1.1: the splitter between two views keeps the focus while the keys move it.
#[test]
fn a_splitter_between_views_keeps_focus() {
    let layout = SplitTabsNode::split(
        "root",
        Orientation::Horizontal,
        vec![
            SplitTabsNode::group("left", vec!["A"]),
            SplitTabsNode::group("right", vec!["B"]),
        ],
    );
    let shares = |harness: &Harness<'_, SplitTabsNode<&'static str>>| match harness.state() {
        SplitTabsNode::Split(split) => split.shares(),
        SplitTabsNode::Group(_) => Vec::new(),
    };
    let mut harness = app(600.0, 300.0, layout, |ui, layout| {
        SplitTabs::new("views", layout).show(
            ui,
            |tab| (*tab).into(),
            |ui, tab| {
                ui.label(format!("panel {tab}"));
            },
        );
    });
    harness.get_by_role(Role::Splitter).focus();
    harness.run_steps(3);
    for share in [55.0, 60.0, 65.0] {
        harness.press(Key::ArrowRight).run_steps(3);
        assert_eq!(shares(&harness), [share, 100.0 - share]);
        assert!(harness.get_by_role(Role::Splitter).is_focused());
    }
    // A drag goes on from there, and shares the application sets show at once.
    let grip = harness.get_by_role(Role::Splitter).rect().center();
    hold_along(&mut harness, &[grip, grip - vec2(120.0, 0.0)]);
    harness.run_steps(1);
    let held = harness.get_by_role(Role::Splitter).rect().center();
    assert!(
        (held.x - (grip.x - 120.0)).abs() < 1.5,
        "{grip:?} -> {held:?}"
    );
    harness.event(primary(grip - vec2(120.0, 0.0), false));
    harness.run_steps(3);
    let first = shares(&harness)[0];
    assert!((first - 44.5).abs() < 1.0, "{first}");
    harness.state_mut().resize("root", vec![25.0, 75.0]);
    harness.run_steps(3);
    let set = harness.get_by_role(Role::Splitter).rect().center();
    assert!((set.x - 150.0).abs() < 8.0, "{set:?}");
}

/// Focuses the button `name`, presses Enter, and returns what has focus once all settled.
fn focus_after_enter<S>(harness: &mut Harness<'_, S>, name: &str) -> Option<String> {
    harness.focus(Role::Button, name).run_steps(2);
    harness.press(Key::Enter).run_steps(20);
    focused(harness)
}

// RC-DOCK-PANEL-2.5: the toggle keeps focus through both states, a launcher gives it to its
// pane's tab, and a collapse from outside takes it to the launcher.
#[test]
fn a_dock_hands_the_focus_on() {
    let mut harness = docked(DockPosition::Start, true);
    let after = focus_after_enter(&mut harness, "Collapse Files");
    assert_eq!(after.as_deref(), Some("Expand Files"));
    let after = focus_after_enter(&mut harness, "Expand Files");
    assert_eq!(after.as_deref(), Some("Collapse Files"));
    focus_after_enter(&mut harness, "Collapse Files");
    let after = focus_after_enter(&mut harness, "Beta");
    assert_eq!(after.as_deref(), Some("Beta"));
    harness.get_by_role_and_label(Role::Tab, "Beta");
    harness.focus(Role::Button, "inside").run_steps(2);
    DockPanel::close(&harness.ctx, DockPanel::id_of("dock"));
    harness.run_steps(4);
    assert_eq!(focused(&harness).as_deref(), Some("Beta"));
    harness.get_by_role_and_label(Role::Button, "Expand Files");
}

// RC-FOCUS-1.5: a restore button goes with the change it undoes, and its field takes the focus.
#[test]
fn restore_buttons_hand_their_focus_to_the_field() {
    let mut harness = app(500.0, 300.0, Some(true), |ui, value| {
        BooleanField::new("Alerts", value)
            .committed(Some(false))
            .show_restore_button(true)
            .show(ui);
    });
    let after = focus_after_enter(&mut harness, "Restore Alerts");
    assert_eq!(after.as_deref(), Some("Alerts"));

    let mut harness = app(500.0, 300.0, Some(4.0), |ui, value| {
        RatingField::new("Score", value)
            .committed(Some(2.0))
            .show_restore_button(true)
            .show(ui);
    });
    let after = focus_after_enter(&mut harness, "Restore Score");
    assert_eq!(after.as_deref(), Some("2 out of 5"));

    let mut harness = app(500.0, 300.0, Some(2), |ui, value| {
        ChoiceGroup::new("Plan", value)
            .choices([Choice::new(1, "One"), Choice::new(2, "Two")])
            .committed(Some(1))
            .show_restore_button(true)
            .show(ui);
    });
    let after = focus_after_enter(&mut harness, "Restore Plan");
    assert_eq!(after.as_deref(), Some("One"));

    #[cfg(feature = "canvas")]
    {
        use rusty_components::{SignaturePad, SignatureValue};
        let signed = Some(SignatureValue::Typed("Ada Lane".to_owned()));
        let mut harness = app(500.0, 500.0, signed, |ui, value| {
            SignaturePad::new("Sign", value)
                .committed(None)
                .show_restore_button(true)
                .show(ui);
        });
        let after = focus_after_enter(&mut harness, "Restore Sign");
        assert_eq!(after.as_deref(), Some("Sign"));
    }

    let mut harness = app(500.0, 400.0, Vec::new(), |ui, value| {
        FileField::new("Files", value)
            .committed(vec![FileFieldItem::new("a", "plan.txt")])
            .show_restore_button(true)
            .show(ui);
    });
    let after = focus_after_enter(&mut harness, "Restore plan.txt");
    assert_eq!(after.as_deref(), Some("Files Add a file"));

    let mut harness = app(500.0, 300.0, true, |ui, overridden: &mut bool| {
        let row = PropertyRow::new("Width")
            .overridden(*overridden)
            .resettable(true)
            .show(ui, |ui| ui.add(Button::new("12 px")));
        if row.reset {
            *overridden = false;
        }
    });
    let after = focus_after_enter(&mut harness, "Reset to inherited value");
    assert_eq!(after.as_deref(), Some("12 px"));
}

// RC-FILE-UPLOAD-3.4: removing the last file moves focus to the command.
#[test]
fn removing_the_last_file_focuses_the_command() {
    let files = vec![FileUploadItem::new("a", "plan.txt")];
    let mut harness = app(500.0, 300.0, files, |ui, files| {
        let out = FileUpload::new("upload")
            .files(files)
            .removable(true)
            .show(ui);
        if let Some(removed) = out.removed {
            files.retain(|file| file.id != removed);
        }
    });
    let after = focus_after_enter(&mut harness, "Remove plan.txt");
    assert_eq!(after.as_deref(), Some("upload"));
}

// RC-LOAD-MORE-1.4: the button keeps focus while the page it asked for loads.
#[test]
fn load_more_keeps_focus_while_it_loads() {
    let mut harness = app(500.0, 300.0, (false, false), |ui, (pending, disables)| {
        let out = LoadMore::new("more")
            .pending(*pending)
            .enabled(!(*pending && *disables))
            .show(ui);
        *pending |= out.load;
    });
    let after = focus_after_enter(&mut harness, "Load more");
    assert_eq!(after.as_deref(), Some("Load more"));
    *harness.state_mut() = (false, true);
    harness.run_steps(2);
    let after = focus_after_enter(&mut harness, "Load more");
    assert_eq!(
        after.as_deref(),
        Some("Load more"),
        "disabled while pending"
    );
}

// RC-CAROUSEL-1.2: a press that reaches the last slide keeps its focus.
#[test]
fn next_keeps_focus_on_the_last_slide() {
    let mut harness = app(500.0, 300.0, (), |ui, ()| {
        Carousel::new("slides", "Slides", 2).show(ui, |ui, slide| {
            ui.label(format!("slide {slide}"));
        });
    });
    let after = focus_after_enter(&mut harness, "Next slide");
    assert_eq!(after.as_deref(), Some("Next slide"));
    assert!(harness.is_disabled(Role::Button, "Next slide"));
}

// RC-COMMENT-THREAD-1.3: Resolve keeps focus as it turns into Reopen, and Retry gives it to a
// control near it.
#[cfg(feature = "conversation")]
#[test]
fn a_comment_thread_keeps_the_focus() {
    use rusty_components::{
        ActivityKind, CommentAuthor, CommentThread, ReplyOptions, ThreadActivity, ThreadComment,
    };
    let state = (false, true);
    let mut harness = app(600.0, 500.0, state, |ui, (resolved, failed)| {
        let author = CommentAuthor::new("Ana Lopez");
        let comments = [ThreadComment::new("1", author, "Yes.").time("2025-12-15T10:00:00Z")];
        let row = ThreadActivity::new("post", ActivityKind::Error, "Could not post");
        let activity: Vec<_> = failed
            .then(|| row.actions(false, true))
            .into_iter()
            .collect();
        let out = CommentThread::new("thread", &comments)
            .resolvable(true)
            .resolved(*resolved)
            .activity(&activity)
            .now(1_765_800_000.0)
            .reply(ReplyOptions::default())
            .show(ui);
        *resolved = out.resolve.unwrap_or(*resolved);
        *failed &= out.retry_activity.is_none();
    });
    let after = focus_after_enter(&mut harness, "Retry");
    assert_eq!(after.as_deref(), Some("Reply"));
    let after = focus_after_enter(&mut harness, "Resolve");
    assert_eq!(after.as_deref(), Some("Reopen"));
}

// RC-CHAT-TOOL-CALL-4.5: the pressed button of an approval stays focused once it is resolved.
#[cfg(feature = "conversation")]
#[test]
fn an_approval_keeps_its_buttons_focus() {
    use rusty_components::{
        ApprovalDecision, ChatToolCall, ToolApproval, ToolCallData, ToolCallStatus,
    };
    for name in ["Approve", "Always allow"] {
        let mut call = ToolCallData::new("c1", "send_mail");
        call.status = ToolCallStatus::ApprovalRequested;
        call.approval = Some(ToolApproval::default());
        let mut harness = app(600.0, 400.0, call, |ui, call| {
            let out = ChatToolCall::new(call)
                .approvable(true)
                .deniable(true)
                .always_allowable(true)
                .show(ui);
            if (out.approved || out.always_allowed)
                && let Some(approval) = &mut call.approval
            {
                approval.decision = Some(ApprovalDecision::Approved);
            }
        });
        let after = focus_after_enter(&mut harness, name);
        assert_eq!(after.as_deref(), Some(name));
    }
}

/// How far a page scrolls, and by how much a wide thing in it, when a finger goes from the middle
/// of `draw`'s content by `by`.
fn page_after_swipe(by: Vec2, mut draw: impl FnMut(&mut Ui) + 'static) -> f32 {
    let mut harness = app(500.0, 400.0, (Rect::NOTHING, 0.0), move |ui, seen| {
        let page = egui::ScrollArea::vertical().show(ui, |ui| {
            let before = ui.cursor().min;
            draw(ui);
            seen.0 = Rect::from_min_max(before, pos2(ui.max_rect().max.x, ui.cursor().min.y));
            for line in 0..60 {
                ui.label(format!("line {line}"));
            }
        });
        seen.1 = page.state.clamped_offset().y;
    });
    let area = harness.state().0;
    let start = pos2(200.0, area.min.y + (area.height() / 2.0).min(150.0));
    let touch = |phase, pos| Event::Touch {
        device_id: egui::TouchDeviceId(1),
        id: egui::TouchId(1),
        phase,
        pos,
        force: None,
    };
    let mut send = |events: Vec<Event>| {
        harness.input_mut().events.extend(events);
        harness.run_steps(1);
    };
    // An earlier touch tells egui that the screen is one.
    let away = pos2(490.0, 390.0);
    send(vec![touch(egui::TouchPhase::Start, away)]);
    send(vec![touch(egui::TouchPhase::End, away)]);
    send(vec![
        touch(egui::TouchPhase::Start, start),
        Event::PointerMoved(start),
        primary(start, true),
    ]);
    for step in 1..=20 {
        let at = start + by * (step as f32 / 20.0);
        send(vec![
            touch(egui::TouchPhase::Move, at),
            Event::PointerMoved(at),
        ]);
    }
    harness.run_steps(2);
    harness.state().1
}

#[cfg(feature = "code")]
fn wide_code() -> String {
    "let total = first + second + third + fourth + fifth + sixth + seventh + eighth + ninth;\n"
        .repeat(8)
}

// RC-SCROLL-REGION-5.1: a finger that goes up from content which pans only sideways, or has
// nothing to pan, scrolls the page.
#[test]
fn a_finger_scrolls_the_page_from_content_that_pans() {
    let up = vec2(0.0, -100.0);
    let scrolled = [
        #[cfg(feature = "code")]
        (
            "code block",
            page_after_swipe(up, |ui| {
                rusty_components::CodeBlock::new(&wide_code()).show(ui);
            }),
        ),
        #[cfg(feature = "charts")]
        (
            "chart",
            page_after_swipe(up, |ui| {
                use rusty_components::{LinkedChannel, LinkedLineChart};
                let samples: Vec<(f64, f64)> =
                    (0..10).map(|i| (f64::from(i), f64::from(i % 3))).collect();
                LinkedLineChart::new("capture", "Capture")
                    .channel(LinkedChannel::new("v", "Voltage", samples))
                    .show(ui);
            }),
        ),
        #[cfg(feature = "canvas")]
        (
            "image",
            page_after_swipe(up, |ui| {
                let size = vec2(400.0, 200.0);
                rusty_components::ImageHotspots::new("test://none", "A card", size, &[]).show(ui);
            }),
        ),
        #[cfg(feature = "code")]
        ("code editor", {
            let mut text = wide_code().lines().take(2).collect::<Vec<_>>().join("\n");
            page_after_swipe(up, move |ui| {
                rusty_components::CodeEditor::new(&mut text)
                    .label("Source")
                    .wrap(rusty_components::CodeWrap::Off)
                    .show(ui);
            })
        }),
        (
            "carousel",
            page_after_swipe(up, |ui| {
                Carousel::new("slides", "Slides", 3)
                    .swiping(true)
                    .show(ui, |ui, slide| {
                        ui.label(format!("slide {slide}\nsecond line\nthird line"));
                    });
            }),
        ),
    ];
    for (name, moved) in scrolled {
        assert!((moved - 100.0).abs() <= 1.0, "{name} scrolled {moved}");
    }
}

// RC-SCROLL-REGION-5.1: a finger that goes across code scrolls the code, not the page.
#[cfg(feature = "code")]
#[test]
fn a_finger_across_code_leaves_the_page() {
    let across = page_after_swipe(vec2(-100.0, -20.0), |ui| {
        rusty_components::CodeBlock::new(&wide_code()).show(ui);
    });
    assert!(across.abs() < 0.01, "a swipe across scrolls the code");
}

// RC-CAROUSEL-2.3: a drag mostly down the slides, or from a control in one, turns no page.
#[test]
fn only_a_drag_across_the_slides_swipes() {
    let slides = || {
        app(500.0, 400.0, 2_usize, |ui, index| {
            Carousel::new("slides", "Slides", 5)
                .index(index)
                .swiping(true)
                .show(ui, |ui, slide| {
                    ui.set_min_height(300.0);
                    ui.add(Button::new(format!("Open {slide}")));
                });
        })
    };
    let middle = pos2(200.0, 250.0);
    for (from_button, by, expected) in [
        (false, vec2(-55.0, -200.0), 2),
        (false, vec2(-70.0, 10.0), 3),
        (true, vec2(-70.0, 0.0), 2),
    ] {
        let mut harness = slides();
        let start = if from_button {
            harness.rect_of_label("Open 2").center()
        } else {
            middle
        };
        hold_along(&mut harness, &[start, start + by]);
        harness.event(primary(start + by, false));
        harness.run_steps(3);
        assert_eq!(*harness.state(), expected, "{from_button} {by:?}");
    }
}

// RC-SCROLL-REGION-2.4: after an overshoot past either end the thumb is under the pointer again.
#[test]
fn a_scroll_thumb_stays_with_the_pointer() {
    for beyond in [500.0, -500.0] {
        let mut harness = app(300.0, 300.0, 0.0, |ui, at| {
            let out = ScrollRegion::new("log")
                .scrollbar(ScrollbarMode::Overlay)
                .max_height(200.0)
                .show(ui, |ui| {
                    for line in 0..60 {
                        ui.label(format!("line {line}"));
                    }
                });
            *at = out.offset.y;
        });
        let thumb = |harness: &Harness<'_, f32>| {
            let name = "Scroll vertically";
            harness.rect_of(Role::ScrollBar, name)
        };
        let before = thumb(&harness);
        let grab = before.center();
        let down = |by| grab + vec2(0.0, by);
        hold_along(&mut harness, &[grab, down(beyond), down(60.0)]);
        harness.run_steps(3);
        let moved = thumb(&harness).top() - before.top();
        assert!((moved - 60.0).abs() < 1.5, "{beyond}: moved {moved}");
    }
}

// RC-DOCK-PANEL-3.1: a panel that the window holds below its kept size is dragged from the size
// it is drawn at.
#[test]
fn a_dock_drags_from_the_size_it_shows() {
    let mut harness = app(500.0, 600.0, Rect::NOTHING, |ui, rect| {
        *rect = DockPanel::new("dock", "Files")
            .position(DockPosition::Bottom)
            .size_range(100.0..=900.0)
            .default_size(800.0)
            .pane(DockPane::new("a", "Alpha"))
            .show(ui, |_| ())
            .rect;
    });
    let before = *harness.state();
    let grab = before.center_top();
    hold_along(&mut harness, &[grab, grab + vec2(0.0, 50.0)]);
    harness.run_steps(2);
    let moved = harness.state().top() - before.top();
    assert!((moved - 50.0).abs() < 1.0, "moved {moved}");
}

/// The delay until the next frame `harness` asks for, once it rests.
fn next_frame<S>(harness: &mut Harness<'_, S>) -> f64 {
    harness.run_steps(90);
    let delay = harness.output().viewport_output[&egui::ViewportId::ROOT].repaint_delay;
    delay.as_secs_f64()
}

// RC-CAROUSEL-3.1, RC-SCROLL-REGION-4.2, RC-TOAST-1.2: an application at rest is woken only when
// something is due.
#[test]
fn resting_widgets_ask_for_no_frames() {
    let slides = |ui: &mut Ui, shown: &mut usize| {
        Carousel::new("slides", "Slides", 3)
            .index(shown)
            .autoplay(true)
            .interval(60.0)
            .show(ui, |ui, slide| {
                ui.label(format!("slide {slide}"));
            });
    };
    let mut harness = app(400.0, 300.0, 0, slides);
    // The harness asks for reduced motion, with which rotation starts stopped.
    harness
        .ctx
        .all_styles_mut(|style| style.animation_time = 0.1);
    let next = next_frame(&mut harness);
    assert!((55.0..60.0).contains(&next), "carousel {next}");
    let start = harness.rect_of_label("Next slide").center();
    harness.hover_at(start);
    let next = next_frame(&mut harness);
    assert!(next > 1e6, "paused carousel {next}");

    let mut harness = app(300.0, 300.0, (), |ui, ()| {
        ScrollRegion::new("log")
            .max_height(200.0)
            .show(ui, |ui| ui.label("line\n".repeat(60)));
    });
    harness.hover_at(pos2(50.0, 50.0));
    let next = next_frame(&mut harness);
    assert!(next > 1e6, "scroll region {next}");

    for (timeout, least, most) in [(0, 1e6, f64::INFINITY), (30_000, 20.0, 30.0)] {
        let queue = ToastQueue::new();
        queue.add(
            ToastContent::new("Saved"),
            ToastOptions::default().timeout(timeout),
        );
        let mut harness = app(500.0, 300.0, queue, |ui, queue| {
            let _ = ToastRegion::new(queue).show(ui.ctx());
        });
        let next = next_frame(&mut harness);
        assert!(least <= next && next <= most, "toast {timeout}: {next}");
        let queue = ToastQueue::new();
        queue.add(
            ToastContent::new("Saved"),
            ToastOptions::default().timeout(timeout),
        );
        let mut harness = app(500.0, 300.0, queue, |ui, queue| {
            let _ = ToastList::new(queue).show(ui);
        });
        let next = next_frame(&mut harness);
        assert!(
            least <= next && next <= most,
            "listed toast {timeout}: {next}"
        );
    }
}

// RC-CAROUSEL-3.1, 3.2: rotation still turns every page on time, and after a pause gives the
// slide a whole interval.
#[test]
fn rotation_turns_pages_when_they_are_due() {
    let mut harness = app(400.0, 300.0, 0, |ui, shown| {
        Carousel::new("slides", "Slides", 3)
            .index(shown)
            .autoplay(true)
            .interval(1.0)
            .show(ui, |ui, slide| {
                ui.label(format!("slide {slide}"));
            });
    });
    // The harness asks for reduced motion, with which rotation starts stopped.
    harness
        .ctx
        .all_styles_mut(|style| style.animation_time = 0.1);
    harness.run_steps(70);
    assert_eq!(*harness.state(), 1);
    let delay = harness.output().viewport_output[&egui::ViewportId::ROOT]
        .repaint_delay
        .as_secs_f64();
    assert!(delay < 1.0, "the next page is awaited: {delay}");
    harness.run_steps(40);
    harness.hover_at(harness.rect_of_label("Next slide").center());
    harness.run_steps(120);
    assert_eq!(*harness.state(), 1, "paused");
    harness.event(Event::PointerGone);
    harness.run_steps(40);
    assert_eq!(*harness.state(), 1, "a whole interval after the pause");
    harness.run_steps(30);
    assert_eq!(*harness.state(), 2);
}

// RC-LAYOUT-1.6: sizes that are no numbers, or negative, fall back to a widget's defaults.
#[test]
fn sizes_that_are_no_numbers_fall_back() {
    for bad in [f32::NAN, -5.0, f32::NEG_INFINITY] {
        let mut harness = app(800.0, 600.0, (7.0, bad), move |ui, (value, width)| {
            ui.add(
                ResizeHandle::new(value, Orientation::Horizontal)
                    .range(f32::NAN..=f32::NAN)
                    .label("Handle"),
            );
            ui.add(Spinner::new().size(bad));
            ui.add(Skeleton::new().size(Vec2::splat(bad)));
            ui.add(RelativeTime::new("2026-12-14", 1_765_800_000.0).font_size(bad));
            ui.add(
                Textarea::new(&mut "text".to_owned())
                    .label("Notes")
                    .width(bad),
            );
            ScrollRegion::new("log")
                .max_height(bad)
                .show(ui, |ui| ui.label("line"));
            fixed_split(ui, Orientation::Horizontal, Ratio::Equal, bad, |ui, _| {
                ui.allocate_space(vec2(5.0, 5.0));
            });
            NavigationRail::new("rail", "Places", &mut false)
                .resizable(width)
                .width_range(bad..=bad)
                .show(ui, |_| ());
        });
        harness.focus_label("Handle").run_steps(2);
        harness.press(Key::ArrowRight).run_steps(2);
        assert!(
            (harness.state().0 - 12.0).abs() < 0.01,
            "{bad}: the range of a handle by default"
        );

        let mut harness = app(800.0, 600.0, Rect::NOTHING, move |ui, rect| {
            *rect = DockPanel::new("dock", "Files")
                .size_range(bad..=bad)
                .default_size(bad)
                .pane(DockPane::new("a", "Alpha"))
                .show(ui, |_| ())
                .rect;
        });
        assert!(
            (harness.state().width() - 320.0).abs() < 0.01,
            "{bad}: dock"
        );
        harness.run_steps(1);

        let _ = app(800.0, 600.0, (), move |ui, ()| {
            let pane = |id: &str| {
                Pane::percent(id)
                    .default_size(bad)
                    .min(bad)
                    .max(bad)
                    .collapsed_size(bad)
            };
            SplitView::new("s")
                .pane(pane("a"))
                .pane(pane("b"))
                .show(ui, |ui, id| {
                    ui.label(id);
                });
        });
    }
}

// RC-SPLIT-TABS-1.1, RC-SCROLL-REGION-3.2, RC-LAYOUT-1.4: the functions a host calls itself take
// any argument.
#[test]
fn helpers_take_edge_arguments() {
    let mut empty = SplitTabsNode::<i32>::split("s", Orientation::Horizontal, Vec::new());
    assert!(!empty.remove_tabs(&[1]));

    let none = GridSize::new(0, 0);
    let huge = GridSize::new(usize::MAX, usize::MAX);
    let one = Some(GridSize::new(1, 1));
    assert_eq!(move_grid_size(none, Key::ArrowDown, false, none), one);
    assert_eq!(
        move_grid_size(huge, Key::ArrowDown, false, huge),
        Some(huge)
    );

    let layers = BTreeMap::from([("a".to_owned(), vec![])]);
    for (content, height) in [(10.0, f32::INFINITY), (10.0, 1e12), (f32::NAN, 10.0)] {
        assert_eq!(overview_segments(&layers, content, height), []);
    }

    let all = SnippetContext {
        before: usize::MAX,
        after: usize::MAX,
    };
    let snippet = build_search_snippet("hello world", 6..11, all);
    assert!(!snippet.start_omitted && !snippet.end_omitted);

    let pages = pagination_items(usize::MAX, usize::MAX);
    assert_eq!(pages.last(), Some(&PageItem::Page(usize::MAX)));
    let _ = describe_relative_time("2026-12-14T10:00:00Z", 1e300, i64::MAX, 7);

    let harness = app(300.0, 200.0, (), |ui, ()| {
        Grid::new(Columns::Count(usize::MAX)).show(ui, |grid| {
            grid.cell(|ui| ui.label("one"));
            grid.cell_span(usize::MAX, |ui| ui.label("two"));
        });
    });
    harness.get_by_label("two");
}

/// Closable tabs that reorder, and what they last reported.
#[derive(Default)]
struct Strip {
    tabs: Vec<&'static str>,
    current: &'static str,
    removed: Vec<&'static str>,
    moved: Option<TabMove<&'static str>>,
}

fn strip() -> Harness<'static, Strip> {
    let state = Strip {
        tabs: vec!["Alpha", "Beta", "Gamma", "Delta"],
        current: "Alpha",
        ..Strip::default()
    };
    app(600.0, 200.0, state, |ui, state| {
        ui.add(Button::new("before"));
        let tabs: Vec<_> = state.tabs.iter().map(|tab| (*tab, *tab)).collect();
        let out = Tabs::new(&mut state.current, tabs)
            .closable(true)
            .reorder(true)
            .show(ui);
        if let Some(removal) = out.removal {
            state.removed = removal.keys;
        }
        if out.moved.is_some() {
            state.moved = out.moved;
        }
        ui.add(Button::new("after"));
    })
}

// RC-TABS-1.9: a tab that comes before the focused one leaves the focus where it was, so Delete
// closes the tab the reader was on.
#[test]
fn a_new_tab_leaves_the_focus_on_its_tab() {
    let mut harness = strip();
    harness.focus(Role::Tab, "Beta").run_steps(2);
    harness.state_mut().tabs.insert(0, "New");
    harness.run_steps(3);
    assert_eq!(focused(&harness).as_deref(), Some("Beta"));
    harness.press(Key::Delete).run_steps(2);
    assert_eq!(harness.state().removed, ["Beta"]);
}

// RC-TABS-1.9, RC-TABS-2.1: a tab that comes before the dragged one leaves the drag with its tab.
#[test]
fn a_new_tab_leaves_the_drag_with_its_tab() {
    let mut harness = strip();
    let from = harness.rect_of(Role::Tab, "Beta").center();
    harness.drag_at(from);
    harness.run_steps(2);
    harness.hover_at(from + vec2(10.0, 0.0));
    harness.run_steps(2);
    harness.state_mut().tabs.insert(0, "New");
    harness.run_steps(2);
    let to = harness.rect_of(Role::Tab, "Delta");
    let to = to.right_center() - vec2(4.0, 0.0);
    harness.hover_at(to);
    harness.run_steps(2);
    harness.drop_at(to);
    harness.run_steps(2);
    let moved = harness
        .state()
        .moved
        .as_ref()
        .expect("the drop moves a tab");
    assert_eq!((moved.key, moved.target), ("Beta", "Delta"));
}

// RC-TABS-1.10: Tab enters a strip on its selected tab and leaves it with the next press, either
// way; the arrows walk the tabs.
#[test]
fn a_strip_of_tabs_is_one_tab_stop() {
    let mut harness = strip();
    harness.state_mut().current = "Gamma";
    harness.run_steps(2);
    assert_eq!(
        tab_walk(&mut harness, 3, false),
        ["before", "Gamma", "after"]
    );
    assert_eq!(tab_walk(&mut harness, 1, true), ["Gamma"]);
    harness.press(Key::ArrowRight).run_steps(2);
    assert_eq!(focused(&harness).as_deref(), Some("Delta"));
    assert_eq!(harness.state().current, "Delta");
}

// RC-SPLIT-TABS-2.6: a panel scrolled under one tab leaves the next tab's at its top, and is
// where it was when its tab is selected again, also from another place in the strip.
#[test]
fn each_split_tab_keeps_its_own_scroll() {
    let layout = SplitTabsNode::group("view", vec!["Alpha", "Beta"]);
    let mut harness = app(400.0, 300.0, layout, |ui, layout| {
        let _ = SplitTabs::new("own-scroll", layout).show(
            ui,
            |tab| (*tab).into(),
            |ui, tab| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for line in 0..100 {
                        ui.label(format!("{tab} {line}"));
                    }
                });
            },
        );
    });
    let top = |harness: &Harness<'_, SplitTabsNode<&'static str>>, label: &str| {
        harness.rect_of_label(label).min.y
    };
    let start = top(&harness, "Alpha 0");
    harness.hover_at(pos2(30.0, 200.0));
    harness.run_steps(2);
    harness.event(wheel_event(vec2(0.0, -300.0)));
    harness.run_steps(40);
    let scrolled = top(&harness, "Alpha 0");
    assert!(scrolled < start - 200.0, "{scrolled}");
    let select = |harness: &mut Harness<'_, SplitTabsNode<&'static str>>, tab: &str| {
        harness.click(Role::Tab, tab).run_steps(4);
    };
    select(&mut harness, "Beta");
    assert!((top(&harness, "Beta 0") - start).abs() < 1.0);
    *harness.state_mut() = SplitTabsNode::group("view", vec!["Beta", "Alpha"]);
    harness.run_steps(2);
    select(&mut harness, "Alpha");
    assert!((top(&harness, "Alpha 0") - scrolled).abs() < 1.0);
}

// RC-DOCK-PANEL-2.1: a chosen pane that is missing or disabled for a while shows again when it
// is back; the pane shown meanwhile is not a choice.
#[test]
fn a_dock_remembers_the_chosen_pane() {
    struct Late {
        /// The panes there are, and whether each is disabled.
        panes: Vec<(&'static str, bool)>,
        shown: Option<String>,
        changes: usize,
    }
    let state = Late {
        panes: vec![("a", false), ("b", false)],
        shown: None,
        changes: 0,
    };
    let mut harness = app(800.0, 300.0, state, |ui, state| {
        let mut dock = DockPanel::new("late", "Files");
        for (id, disabled) in &state.panes {
            dock = dock.pane(DockPane::new(*id, *id).disabled(*disabled));
        }
        let out = dock.show(ui, |_| {});
        state.changes += usize::from(out.selection_changed);
        state.shown = out.state.selected;
    });
    DockPanel::select_pane(&harness.ctx, DockPanel::id_of("late"), "b");
    harness.run_steps(2);
    assert_eq!(harness.state().shown.as_deref(), Some("b"));
    assert_eq!(harness.state().changes, 1);
    let both = [("a", false), ("b", false)];
    for (panes, shown) in [
        (vec![], None),
        (vec![("a", false)], Some("a")),
        (both.to_vec(), Some("b")),
        (vec![("a", false), ("b", true)], Some("a")),
        (both.to_vec(), Some("b")),
    ] {
        harness.state_mut().panes.clone_from(&panes);
        harness.run_steps(2);
        assert_eq!(harness.state().shown.as_deref(), shown, "{panes:?}");
    }
    assert_eq!(harness.state().changes, 1);
    // A command for the pane that stands in makes it the choice.
    harness.state_mut().panes = vec![("a", false)];
    harness.run_steps(2);
    DockPanel::select_pane(&harness.ctx, DockPanel::id_of("late"), "a");
    harness.run_steps(2);
    harness.state_mut().panes = both.to_vec();
    harness.run_steps(2);
    assert_eq!(harness.state().shown.as_deref(), Some("a"));
}

// RC-LAYOUT-2.6: a row of controls is a toolbar with a name for assistive technology, which holds
// its controls.
#[test]
fn a_toolbar_row_is_a_named_toolbar() {
    let harness = app(400.0, 100.0, (), |ui, ()| {
        ToolbarRow::new("tools").label("Editing").show(ui, |row| {
            row.leading(|ui| ui.add(Button::new("Undo")));
            row.trailing(|ui| ui.add(Button::new("Share")));
        });
    });
    let toolbar = harness.get_by_role_and_label(Role::Toolbar, "Editing");
    for name in ["Undo", "Share"] {
        assert!(toolbar.query_by_label(name).is_some(), "{name}");
    }
}

// RC-LAYOUT-2.7: two rows with one salt keep their own measures under `push_id`: the leading
// controls of a row with a short trailing group are not wrapped for the other's long one.
#[test]
fn toolbar_rows_with_one_salt_are_apart_under_push_id() {
    let harness = app(400.0, 200.0, (), |ui, ()| {
        for (index, trailing) in ["A trailing group that is really quite long", "x"]
            .into_iter()
            .enumerate()
        {
            ui.push_id(index, |ui| {
                ToolbarRow::new("tools").show(ui, |row| {
                    row.leading(|ui| {
                        for tool in 0..3 {
                            ui.add(Button::new(format!("Tool {index}{tool}")));
                        }
                    });
                    row.trailing(|ui| ui.label(trailing));
                });
            });
        }
    });
    let top = |name: &str| harness.rect_of_label(name).min.y;
    assert!(
        top("Tool 02") > top("Tool 00"),
        "the long group wraps its row"
    );
    assert!((top("Tool 12") - top("Tool 10")).abs() < 0.5);
}

// RC-LAYOUT-1.6: the text controls, a link and a timeline keep their size when given one that is no
// length; a link's type is never 0.
#[cfg(feature = "code")]
#[test]
fn text_controls_keep_their_size_without_a_length() {
    use rusty_components::{
        InlineTextField, InputGroup, Link, NumberField, SearchField, TextField,
    };

    let sizes = |given: Option<f32>| {
        let harness = app(
            900.0,
            1400.0,
            Vec::new(),
            move |ui, rects: &mut Vec<Rect>| {
                rects.clear();
                let sized = |size: f32| given.unwrap_or(size);
                let mut rows = |rect: Rect| rects.push(rect);
                let link = Link::new("Guide");
                rows(
                    ui.add(match given {
                        Some(size) => link.font_size(size),
                        None => link,
                    })
                    .rect,
                );
                let mut number = Some(5.into());
                let mut texts = [(); 5].map(|()| "text".to_owned());
                let [field, search, group, code, inline] = &mut texts;
                let number = NumberField::new("Number", &mut number);
                let field = TextField::new("Field", field);
                let search = SearchField::new("Search", search);
                let group = InputGroup::input(group).label("Group");
                let code = rusty_components::CodeEditor::new(code).label("Code");
                let inline = InlineTextField::new("Inline", inline);
                if given.is_some() {
                    let width = sized(0.0);
                    rows(number.width(width).show(ui).response.rect);
                    rows(field.width(width).show(ui).response.rect);
                    rows(search.width(width).show(ui).response.rect);
                    rows(ui.add(group.width(width)).rect);
                    rows(code.width(width).show(ui).response.rect);
                    rows(inline.width(width).show(ui).response.rect);
                } else {
                    rows(number.show(ui).response.rect);
                    rows(field.show(ui).response.rect);
                    rows(search.show(ui).response.rect);
                    rows(ui.add(group).rect);
                    rows(code.show(ui).response.rect);
                    rows(inline.show(ui).response.rect);
                }
            },
        );
        harness.state().clone()
    };
    let default = sizes(None);
    assert_eq!(default.len(), 7);
    for bad in [f32::NAN, -5.0, f32::NEG_INFINITY] {
        assert_eq!(sizes(Some(bad)), default, "{bad}");
    }
    let _ = app(400.0, 200.0, (), |ui, ()| {
        for size in [0.0, f32::INFINITY] {
            let link = ui.add(Link::new("Guide").font_size(size));
            assert!(link.rect.is_finite() && link.rect.height() > 1.0);
        }
    });
}

// RC-CAROUSEL-2.1: a text field or a slider on a slide keeps the arrow keys; a button leaves them
// to the carousel.
#[test]
fn controls_that_use_the_arrows_keep_them_on_a_slide() {
    let slides = || {
        app(
            500.0,
            300.0,
            (0_usize, "word".to_owned(), 5.0_f32),
            |ui, (index, text, level)| {
                Carousel::new("slides", "Slides", 3)
                    .index(index)
                    .show(ui, |ui, slide| {
                        ui.push_id(slide, |ui| {
                            let name = ui.label("Note").id;
                            ui.text_edit_singleline(text).labelled_by(name);
                            ui.add(egui::Slider::new(level, 0.0..=10.0).text("Level"));
                            ui.add(Button::new("Open"));
                        });
                    });
            },
        )
    };
    for (role, page) in [(Role::TextInput, 0), (Role::Slider, 0), (Role::Button, 1)] {
        let mut harness = slides();
        let control = harness
            .query_all_by_role(role)
            .find(|node| {
                let label = node.accesskit_node().label().unwrap_or_default();
                role != Role::Button || label == "Open"
            })
            .expect("a control on the slide");
        control.focus();
        harness.run_steps(3);
        harness.press(Key::ArrowRight).run_steps(3);
        assert_eq!(harness.state().0, page, "{role:?}");
        if role == Role::Slider {
            assert!(harness.state().2 > 5.0, "the slider steps");
        }
    }
}

// RC-SPLIT-1.3: a separator dragged when its split is disabled keeps the size it had reached and
// reports no end of the drag.
#[test]
fn a_separator_in_a_split_disabled_under_it_reports_no_end() {
    let mut harness = app(
        618.0,
        200.0,
        (true, 0.0_f32, 0_usize),
        |ui, (enabled, first, ends)| {
            ui.add_enabled_ui(*enabled, |ui| {
                let response = SplitView::new("split")
                    .pane(Pane::percent("a"))
                    .pane(Pane::percent("b"))
                    .show(ui, |ui, id| {
                        ui.label(id);
                    });
                *first = response.state.sizes[0];
                *ends += usize::from(response.changed_end);
            });
        },
    );
    let grip = harness.get_by_role(Role::Splitter).rect().center();
    let end = grip + vec2(60.0, 0.0);
    hold_along(&mut harness, &[grip, end]);
    let reached = harness.state().1;
    assert!(reached > 58.0);
    harness.state_mut().0 = false;
    harness.run_steps(2);
    harness.event(primary(end, false));
    harness.run_steps(2);
    assert!((harness.state().1 - reached).abs() < 0.5);
    assert_eq!(harness.state().2, 0);
}

// RC-SCROLL-REGION-4.4: a jump in a region's first frame, such as a restored position, holds in a
// region that sticks to its end, and one past the end of the frame before lands where it asks.
#[test]
fn a_jump_in_the_first_frame_holds_in_a_region_that_sticks() {
    let mut harness = app(
        400.0,
        400.0,
        Log {
            lines: 80,
            offset: 0.0,
            range: 0.0,
            jump: Some(50.0),
        },
        |ui, log: &mut Log| {
            let mut region = ScrollRegion::new("log")
                .max_height(300.0)
                .stick_to_bottom(true);
            if let Some(jump) = log.jump {
                region = region.scroll_to(vec2(0.0, jump));
            }
            let shown = region.show(ui, |ui| {
                for line in 0..log.lines {
                    ui.label(format!("line {line}"));
                }
            });
            // A first frame may be laid out twice: the jump is the whole frame's.
            if !ui.ctx().will_discard() {
                log.jump = None;
            }
            log.offset = shown.offset.y;
            log.range = shown.content_size.y - shown.viewport.height();
        },
    );
    harness.run_steps(4);
    assert!((harness.state().offset - 50.0).abs() < 1.0);

    let end = harness.state().range;
    harness.state_mut().lines = 200;
    harness.state_mut().jump = Some(end + 100.0);
    harness.run_steps(4);
    let offset = harness.state().offset;
    assert!((offset - end - 100.0).abs() < 1.0, "{offset} for {end}");

    harness.state_mut().jump = Some(f32::INFINITY);
    harness.run_steps(4);
    harness.state_mut().lines = 220;
    harness.run_steps(4);
    assert!((harness.state().offset - harness.state().range).abs() < 1.0);
}

// RC-LAYOUT-1.6: the rest of the controls with a width keep their own when given one that is no
// length.
#[cfg(feature = "conversation")]
#[test]
fn controls_keep_their_width_without_a_length() {
    use rusty_components::{
        CommentComposer, CommentThread, MessageComposer, Segment, SegmentedBar, Select,
    };

    /// Draws one control as wide as asked, or as it is by itself.
    type Draw = fn(&mut Ui, Option<f32>);
    macro_rules! sized {
        ($given:ident, $control:expr) => {
            match $given {
                Some(width) => $control.width(width),
                None => $control,
            }
        };
    }
    let controls: [(&str, Draw); 6] = [
        ("Select", |ui, given| {
            let mut one = 1;
            ui.add(sized!(given, Select::new(&mut one, [(1, "One")])));
        }),
        ("FileUpload", |ui, given| {
            let _ = sized!(given, FileUpload::new("Files")).show(ui);
        }),
        ("MessageComposer", |ui, given| {
            let _ = sized!(given, MessageComposer::new("message")).show(ui);
        }),
        ("CommentComposer", |ui, given| {
            let _ = sized!(given, CommentComposer::new("comment")).show(ui);
        }),
        ("CommentThread", |ui, given| {
            let _ = sized!(given, CommentThread::new("thread", &[])).show(ui);
        }),
        ("SegmentedBar", |ui, given| {
            let bar = SegmentedBar::new([Segment::new("Passed", 3.0)]);
            ui.add(sized!(given, bar));
        }),
    ];
    for (name, draw) in controls {
        let rect = |given: Option<f32>| {
            let harness = app(500.0, 600.0, Rect::NOTHING, move |ui, rect: &mut Rect| {
                *rect = ui.scope(|ui| draw(ui, given)).response.rect;
            });
            *harness.state()
        };
        for bad in [f32::NAN, -50.0] {
            assert_eq!(rect(Some(bad)), rect(None), "{name}: {bad}");
        }
    }
}

// RC-SPLIT-2.2, RC-SPLIT-2.4: Enter and a command leave the last open percent pane open, and the
// shut one opens again.
#[test]
fn the_last_open_pane_does_not_collapse() {
    let pane = |id: &str| Pane::percent(id).collapsible(true);
    let mut harness = split(600.0, vec![pane("a"), pane("b")]);
    harness.get_by_role(Role::Splitter).focus();
    harness.run_steps(2);
    harness.press(Key::End).run_steps(2);
    assert_eq!(harness.state().state.collapsed, [false, true]);
    harness.press(Key::Enter).run_steps(2);
    expect_sizes(&harness, "Enter", &[100.0, 0.0]);
    assert_eq!(harness.state().state.collapsed, [false, true]);
    let id = SplitView::new("split").id();
    SplitView::collapse(&harness.ctx, id, "a");
    harness.run_steps(2);
    assert_eq!(harness.state().state.collapsed, [false, true]);
    SplitView::expand(&harness.ctx, id, "b");
    harness.run_steps(2);
    expect_sizes(&harness, "expand", &[50.0, 50.0]);
}
