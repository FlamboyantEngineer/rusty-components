//! Escape abandons a pointer drag in every widget that reorders or moves things by pointer, and so
//! does disabling the widget meanwhile: the same drag, let go, moves the item, so each test proves
//! all three.

use std::{cell::Cell, collections::BTreeSet, rc::Rc};

use egui::{Event, Key, Modifiers, Pos2, Rect, Ui, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    Board, BoardColumn, DashboardGrid, DashboardItem, Date, DragTrigger, EditorStep, FileUpload,
    FileUploadItem, ListView, ListViewEntry, ListViewItem, Orientation, SplitTabs, SplitTabsNode,
    StepColumn, StepListEditor, Table, TableColumn, TableState, Tabs, Timeline, TimelineItem,
    TimelineRow, TimelineScale,
};

use super::support::{Drive as _, primary};

/// What happens to a drag before the button is let go.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Meanwhile {
    Nothing,
    Escape,
    Disabled,
}

/// How often `show` reports a move (it returns whether it did) when what `ends` finds first is
/// dragged onto what it finds second, with `meanwhile` before letting go.
fn moves(
    meanwhile: Meanwhile,
    mut show: impl FnMut(&mut Ui) -> bool,
    ends: impl Fn(&Harness<'_, usize>) -> (Pos2, Pos2),
) -> usize {
    let enabled = Rc::new(Cell::new(true));
    let shown = Rc::clone(&enabled);
    let mut harness = Harness::builder()
        .with_size(vec2(800.0, 500.0))
        .build_ui_state(
            move |ui, count: &mut usize| {
                let moved = ui.add_enabled_ui(shown.get(), &mut show).inner;
                *count += usize::from(moved);
            },
            0,
        );
    harness.run_steps(2);
    let (from, to) = ends(&harness);
    harness.event(Event::PointerMoved(from));
    harness.run_steps(2);
    harness.event(primary(from, true));
    harness.run_steps(2);
    for step in 1..=5_u8 {
        harness.event(Event::PointerMoved(from.lerp(to, f32::from(step) / 5.0)));
        harness.run_steps(2);
    }
    enabled.set(meanwhile != Meanwhile::Disabled);
    harness.run_steps(2);
    if meanwhile == Meanwhile::Escape {
        harness.press(Key::Escape).run_steps(2);
        // The button is still down: the drag does not come back.
        harness.event(Event::PointerMoved(to + vec2(1.0, 1.0)));
        harness.run_steps(2);
    }
    harness.event(primary(to, false));
    harness.run_steps(2);
    harness.run_steps(2);
    *harness.state()
}

/// Asserts that the drag moves something once, and nothing when Escape ends it or the widget is
/// disabled under it (RC-FOCUS-3.4).
fn assert_escape_abandons(
    show: impl FnMut(&mut Ui) -> bool + Clone,
    ends: impl Fn(&Harness<'_, usize>) -> (Pos2, Pos2),
) {
    let count = |meanwhile| moves(meanwhile, show.clone(), &ends);
    assert_eq!(count(Meanwhile::Nothing), 1, "the drag moves");
    assert_eq!(count(Meanwhile::Escape), 0, "Escape abandons it");
    assert_eq!(count(Meanwhile::Disabled), 0, "disabling abandons it");
}

/// The far corner of `rect`, inside it.
fn far(rect: Rect) -> Pos2 {
    rect.max - vec2(4.0, 4.0)
}

// RC-LIST-ROW-3.5
#[test]
fn escape_abandons_a_list_row_drag() {
    for trigger in [DragTrigger::Row, DragTrigger::Handle] {
        assert_escape_abandons(
            move |ui| {
                let rows: Vec<ListViewEntry> = ["Apples", "Pears", "Plums"]
                    .iter()
                    .map(|name| ListViewItem::new(*name, *name).into())
                    .collect();
                ListView::new("list")
                    .reorder(Some(trigger))
                    .show(ui, &rows, &mut BTreeSet::new(), |_, _| ())
                    .moved
                    .is_some()
            },
            |harness| {
                (
                    harness.rect_of_label("Drag Apples").center(),
                    far(harness.rect_of_label("Plums")),
                )
            },
        );
    }
}

// RC-TABS-2.1
#[test]
fn escape_abandons_a_tab_drag() {
    assert_escape_abandons(
        |ui| {
            let mut current = "Notes";
            let tabs = ["Notes", "Drafts", "Ideas"].map(|name| (name, name));
            Tabs::new(&mut current, tabs)
                .reorder(true)
                .show(ui)
                .moved
                .is_some()
        },
        |harness| {
            (
                harness.rect_of_label("Notes").center(),
                far(harness.rect_of_label("Ideas")),
            )
        },
    );
}

// RC-SPLIT-TABS-2.1
#[test]
fn escape_abandons_a_split_tab_drag() {
    let layout = SplitTabsNode::split(
        "root",
        Orientation::Horizontal,
        vec![
            SplitTabsNode::group("left", vec!["Notes", "Drafts"]),
            SplitTabsNode::group("right", vec!["Later"]),
        ],
    );
    assert_escape_abandons(
        move |ui| {
            let mut layout = layout.clone();
            SplitTabs::new("split", &mut layout)
                .label("Views")
                .show(ui, |tab| (*tab).into(), |_, _| ())
                .moved
                .is_some()
        },
        |harness| {
            (
                harness.rect_of_label("Drafts").center(),
                far(harness.rect_of_label("Later")),
            )
        },
    );
}

// RC-STEP-LIST-EDITOR-2.4
#[test]
fn escape_abandons_a_step_drag() {
    let mut steps: Vec<EditorStep> = ["a", "b", "c"].into_iter().map(EditorStep::new).collect();
    assert_escape_abandons(
        move |ui| {
            let before = steps.clone();
            let columns = [StepColumn::new("action", "Action")];
            StepListEditor::new("steps", &columns).show(ui, &mut steps);
            steps != before
        },
        |harness| {
            (
                harness.rect_of_label("Move step 1").center(),
                harness.rect_of_label("Move step 3").center(),
            )
        },
    );
}

// RC-FILE-UPLOAD-3.10
#[test]
fn escape_abandons_a_file_drag() {
    let files: Vec<FileUploadItem> = ["one.pdf", "two.pdf", "three.pdf"]
        .iter()
        .map(|name| FileUploadItem::new(*name, *name).size(10))
        .collect();
    assert_escape_abandons(
        move |ui| {
            FileUpload::new("Upload files")
                .files(&files)
                .reorderable(true)
                .show(ui)
                .moved
                .is_some()
        },
        |harness| {
            (
                harness.rect_of_label("Move one.pdf").center(),
                harness.rect_of_label("Move three.pdf").center(),
            )
        },
    );
}

// RC-TIMELINE-2.1
#[test]
fn escape_abandons_a_timeline_drag() {
    let day = |text: &str| Date::parse(text).expect("a date");
    let rows = [TimelineRow::new("row", "Row")];
    let items = [TimelineItem::bar(
        "a",
        "row",
        "Draft",
        day("2026-03-02"),
        day("2026-03-06"),
    )];
    // The bar by its middle, then by its end handle.
    for grab in [0.0, 1.0] {
        let (rows, items) = (rows.clone(), items.clone());
        assert_escape_abandons(
            move |ui| {
                Timeline::new("Plan", &rows, &items)
                    .scale(TimelineScale::Day)
                    .editable(true)
                    .show(ui)
                    .change
                    .is_some()
            },
            |harness| {
                let bar = harness.rect_of_label("Draft");
                let from = bar.center() + vec2(grab * (bar.width() / 2.0 - 2.0), 0.0);
                (from, from + vec2(96.0, 0.0))
            },
        );
    }
}

// RC-DASHBOARD-GRID-2.2, 2.3
#[test]
fn escape_abandons_a_tile_drag() {
    for handle in ["Move a", "Resize a"] {
        assert_escape_abandons(
            |ui| {
                let mut layout = vec![DashboardItem::new("a", 0, 0, 1, 1)];
                DashboardGrid::new("Overview", &mut layout)
                    .columns(4)
                    .editing(true)
                    .show(ui, |_, _| ())
                    .changed
            },
            |harness| {
                let from = harness.rect_of_label(handle).center();
                (from, from + vec2(210.0, 0.0))
            },
        );
    }
}

fn columns<'a>() -> Vec<TableColumn<'a, String>> {
    ["Name", "Code", "Note"]
        .map(|header| {
            TableColumn::new(header, header, move |row: &String| {
                format!("{row} {header}").into()
            })
            .reorderable(true)
        })
        .into()
}

// RC-TABLE-5.1
#[test]
fn escape_abandons_a_table_row_drag() {
    assert_escape_abandons(
        |ui| {
            let rows = ["a", "b", "c"].map(str::to_owned);
            Table::new("table", &rows, &columns(), String::clone)
                .reorder(Some(DragTrigger::Row))
                .show(ui, &mut TableState::default())
                .row_move
                .is_some()
        },
        |harness| {
            (
                harness.rect_of_label("a Code").center(),
                far(harness.rect_of_label("c Code")),
            )
        },
    );
}

// RC-TABLE-8.4
#[test]
fn escape_abandons_a_table_column_drag() {
    let mut state = TableState::default();
    assert_escape_abandons(
        move |ui| {
            let rows = ["a", "b"].map(str::to_owned);
            let before = state.layout.order.clone();
            Table::new("table", &rows, &columns(), String::clone).show(ui, &mut state);
            state.layout.order != before
        },
        |harness| {
            (
                harness.rect_of_label("Name").center(),
                far(harness.rect_of_label("Note")),
            )
        },
    );
}

#[cfg(feature = "canvas")]
mod diagram {
    use egui::pos2;
    use rusty_components::{
        DiagramCanvas, DiagramCanvasResponse, DiagramNode, DiagramPaletteItem, DiagramPort,
        DiagramPortSide, DiagramViewport,
    };

    use super::*;

    /// A canvas of two joined nodes, `reports` reading what a pass did.
    fn canvas(
        reports: impl Fn(&DiagramCanvasResponse) -> bool + Clone,
    ) -> impl FnMut(&mut Ui) -> bool + Clone {
        let port = |side| DiagramPort::new("p", side, "Port");
        let mut nodes = vec![
            DiagramNode::new("a", "Inlet", 0.0, 0.0).ports(vec![port(DiagramPortSide::Right)]),
            DiagramNode::new("b", "Outlet", 250.0, 0.0).ports(vec![port(DiagramPortSide::Left)]),
        ];
        let mut viewport = DiagramViewport {
            x: 100.0,
            y: 120.0,
            zoom: 100.0,
        };
        move |ui| {
            let shown = DiagramCanvas::new("Plant", &mut nodes, &mut Vec::new())
                .editing(true)
                .viewport(&mut viewport)
                .minimap(false)
                .palette(vec![DiagramPaletteItem::new("tank", "Tank")])
                .show(ui);
            reports(&shown)
        }
    }

    fn node(harness: &Harness<'_, usize>, label: &str) -> Rect {
        let node = harness.get_by_role_and_label(egui::Role::Group, label);
        node.rect()
    }

    // RC-DIAGRAM-CANVAS-4.3, RC-FOCUS-3.2
    #[test]
    fn escape_abandons_a_node_drag() {
        for focused in [false, true] {
            assert_escape_abandons(canvas(|shown| shown.nodes_changed), |harness| {
                if focused {
                    // A node that reads Escape itself, drawn before the dragged one.
                    harness
                        .get_by_role_and_label(egui::Role::Group, "Inlet")
                        .focus();
                }
                let from = node(harness, "Outlet").center();
                (from, from + vec2(60.0, 40.0))
            });
        }
    }

    // RC-DIAGRAM-CANVAS-5.1, RC-FOCUS-3.2
    #[test]
    fn escape_abandons_a_connection_drag() {
        assert_escape_abandons(canvas(|shown| shown.connected.is_some()), |harness| {
            let port = harness
                .get_all_by_role(egui::Role::Button)
                .find(|node| {
                    let label = node.accesskit_node().label().unwrap_or_default();
                    label.starts_with("Inlet")
                })
                .expect("a port of the inlet");
            (port.rect().center(), node(harness, "Outlet").center())
        });
    }

    // RC-DIAGRAM-CANVAS-5.3, RC-FOCUS-3.2
    #[test]
    fn escape_abandons_a_palette_drag() {
        assert_escape_abandons(canvas(|shown| shown.node_add.is_some()), |harness| {
            (harness.rect_of_label("Tank").center(), pos2(400.0, 350.0))
        });
    }

    // RC-DIAGRAM-CANVAS-4.2, RC-FOCUS-3.2
    #[test]
    fn escape_abandons_a_marquee() {
        assert_escape_abandons(canvas(|shown| shown.selection_changed), |harness| {
            harness.event(Event::ModifiersChanged(Modifiers::SHIFT));
            let inlet = node(harness, "Inlet");
            (inlet.min - vec2(30.0, 30.0), inlet.center())
        });
    }
}

// RC-CHART-14.2, RC-FOCUS-3.2
#[cfg(feature = "charts")]
#[test]
fn escape_abandons_an_interval_dragged_on_a_chart() {
    use rusty_components::{LinkedChannel, LinkedLineChart};
    let mut before = None;
    assert_escape_abandons(
        move |ui| {
            let values = (0..=100).map(|x| (f64::from(x), f64::from(x % 7)));
            let range = LinkedLineChart::new("c", "Capture")
                .channel(LinkedChannel::new("a", "Alpha", values))
                .show(ui)
                .view
                .visible_range;
            let last = before.replace(range);
            last.is_some_and(|last| last != range)
        },
        |harness| {
            harness.event(Event::ModifiersChanged(Modifiers::SHIFT));
            let plot = harness.get_by_role(egui::Role::Pane).rect();
            (
                plot.lerp_inside(vec2(0.2, 0.5)),
                plot.lerp_inside(vec2(0.8, 0.5)),
            )
        },
    );
}

// RC-CAROUSEL-2.3, RC-FOCUS-3.2
#[test]
fn escape_abandons_a_swipe() {
    use rusty_components::Carousel;
    let mut index = 0;
    assert_escape_abandons(
        move |ui| {
            let before = index;
            let _ = Carousel::new("carousel", "Pictures", 3)
                .index(&mut index)
                .swiping(true)
                .show(ui, |ui, index| {
                    ui.label(format!("Slide {index}"));
                    ui.allocate_space(vec2(100.0, 100.0));
                });
            index != before
        },
        |harness| {
            let from = harness.rect_of_label("Slide 0").left_top() + vec2(300.0, 60.0);
            (from, from - vec2(200.0, 0.0))
        },
    );
}

/// A board of two columns whose card "Pears" stands in the first; `gone` takes it away and
/// `locked` turns the moves off once a drag is under way.
fn board(gone: bool, locked: bool) -> impl FnMut(&mut Ui) -> bool + Clone {
    let mut frames = 0;
    move |ui| {
        frames += 1;
        // The drag of [`moves`] is under way by then.
        let late = frames > 14;
        let columns = [
            BoardColumn::new("todo", "To do"),
            BoardColumn::new("done", "Done"),
        ];
        let cards: &[&str] = if gone && late {
            &["Plums"]
        } else {
            &["Pears", "Plums"]
        };
        Board::new(
            "Fruit",
            &columns,
            cards,
            |card: &&str| (*card).to_owned(),
            |_: &&str| "todo".to_owned(),
        )
        .reorder(!(locked && late))
        .show(ui, |ui, card, _| {
            ui.label(*card);
        })
        .moved
        .is_some()
    }
}

/// From the card to the empty column.
fn to_done(harness: &Harness<'_, usize>) -> (Pos2, Pos2) {
    // The column's title; its list of cards has the same name.
    let titles = harness.query_all_by_label("Done").next();
    let done = titles.map_or(Pos2::ZERO, |title| title.rect().center());
    let pears = harness.get_by_role_and_label(egui::Role::Row, "Pears");
    (pears.rect().center(), done + vec2(0.0, 60.0))
}

// RC-BOARD-2.2, RC-FOCUS-3.4
#[test]
fn escape_abandons_a_card_drag() {
    assert_escape_abandons(board(false, false), to_done);
}

// RC-FOCUS-3.4
#[test]
fn a_card_that_left_or_was_locked_is_not_moved() {
    for (gone, locked) in [(true, false), (false, true)] {
        assert_eq!(moves(Meanwhile::Nothing, board(gone, locked), to_done), 0);
    }
}
