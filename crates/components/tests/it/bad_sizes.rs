//! Sizes, zooms and positions no widget can draw (not a number, infinite, zero or negative) leave
//! the default in place: the widget draws what it draws without them.

use std::collections::BTreeSet;

use egui::Ui;
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{Tree, TreeNode, TreeState};

use super::support::TestImages;

const BAD: [f32; 4] = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -20.0];

/// Every named node `show` draws, and where.
fn drawn(show: impl FnMut(&mut Ui)) -> Vec<(String, String)> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(600.0, 500.0))
        .build_ui(show);
    for _ in 0..4 {
        harness.step();
    }
    harness
        .query_all_by(|_| true)
        .filter_map(|node| {
            let node = node.accesskit_node();
            let name = node.label().or_else(|| node.value())?;
            let place = node.bounding_box()?;
            Some((name, format!("{place:?}")))
        })
        .collect()
}

/// Asserts that every bad value draws the same as `None`, the default.
fn assert_default(name: &str, bad: &[f32], mut show: impl FnMut(&mut Ui, Option<f32>)) {
    let expected = drawn(|ui| show(ui, None));
    assert!(!expected.is_empty(), "{name} draws something");
    for value in bad {
        assert_eq!(
            drawn(|ui| show(ui, Some(*value))),
            expected,
            "{name} at {value}"
        );
    }
}

#[test]
fn a_tree_indents_by_a_length() {
    // RC-TREE-1.1
    let nodes = [TreeNode::new("fruit", "Fruit").children(vec![TreeNode::new("apple", "Apple")])];
    assert_default("indent", &BAD, |ui, value| {
        let mut state = TreeState::default();
        state.expanded.insert("fruit".to_owned());
        let mut tree = Tree::new("tree", "Produce");
        if let Some(value) = value {
            tree = tree.indent(value);
        }
        tree.show(ui, &nodes, &mut state, |_, _| {});
    });
}

#[cfg(feature = "data-views")]
mod data_views {
    use super::{BAD, assert_default};
    use rusty_components::{
        Board, BoardColumn, DashboardGrid, DashboardItem, DashboardTile, MatrixItem, RelationMatrix,
    };

    #[test]
    fn a_boards_columns_have_a_width() {
        // RC-BOARD-1.1
        let columns = [
            BoardColumn::new("todo", "To do"),
            BoardColumn::new("done", "Done"),
        ];
        let cards = ["apples", "pears"];
        assert_default(
            "column_width",
            &[BAD.as_slice(), &[0.0]].concat(),
            |ui, value| {
                let mut board = Board::new(
                    "Chores",
                    &columns,
                    &cards,
                    |card| (*card).to_owned(),
                    |_| "done".to_owned(),
                );
                if let Some(value) = value {
                    board = board.column_width(value);
                }
                board.show(ui, |ui, card, _| {
                    ui.label(*card);
                });
            },
        );
    }

    #[test]
    fn a_matrix_cell_has_a_size() {
        // RC-RELATION-MATRIX-1.4
        let items: Vec<MatrixItem> = (1..=3)
            .map(|n| MatrixItem::new(format!("{n}"), format!("Item {n}")))
            .collect();
        assert_default("column_width", &BAD, |ui, value| {
            let mut matrix = RelationMatrix::new("Coverage", &items, &items, &[]);
            if let Some(value) = value {
                matrix = matrix.column_width(value);
            }
            matrix.show(ui);
        });
        assert_default("row_height", &BAD, |ui, value| {
            let mut matrix = RelationMatrix::new("Coverage", &items, &items, &[]);
            if let Some(value) = value {
                matrix = matrix.row_height(value);
            }
            matrix.show(ui);
        });
        // The thinnest cell still draws.
        let thin = super::drawn(|ui| {
            RelationMatrix::new("Coverage", &items, &items, &[])
                .column_width(1e-30)
                .row_height(1e-30)
                .show(ui);
        });
        assert_ne!(thin.len(), 0);
    }

    #[test]
    fn a_dashboard_row_has_a_height() {
        // RC-DASHBOARD-GRID-1.1
        assert_default("row_height", &[f32::NAN, f32::INFINITY], |ui, value| {
            let mut layout = vec![DashboardItem::new("a", 0, 0, 2, 1)];
            let mut grid = DashboardGrid::new("Overview", &mut layout)
                .tile(|item| DashboardTile::new(item.id.clone()));
            if let Some(value) = value {
                grid = grid.row_height(value);
            }
            grid.show(ui, |ui, _| {
                ui.label("tile");
            });
        });
    }
}

#[test]
fn a_media_viewer_zooms_by_a_percentage() {
    // RC-MEDIA-VIEWER-2.1
    use rusty_components::{MediaItem, MediaViewer};
    let items = [MediaItem::new("wide", "wide.png", "test://400x200")];
    for own in [true, false] {
        assert_default("zoom", &BAD, |ui, value| {
            ui.ctx().add_image_loader(std::sync::Arc::new(TestImages));
            let mut zoom = f64::from(value.unwrap_or(100.0));
            let viewer = MediaViewer::new("viewer", &items);
            let viewer = if own {
                viewer.default_zoom(zoom)
            } else {
                viewer.zoom(&mut zoom)
            };
            viewer.show(ui.ctx(), &mut true);
        });
    }
}

#[cfg(feature = "canvas")]
mod canvas {
    use super::{BAD, TestImages, assert_default};
    use egui::{Rect, pos2, vec2};
    use rusty_components::{
        Annotation, AnnotationLayer, DiagramCanvas, DiagramEdge, DiagramEdgeEnd,
        DiagramEdgeRouting, DiagramNode, DiagramPort, DiagramPortSide, Hotspot, ImageHotspots,
        route_diagram_edge,
    };

    #[test]
    fn hotspots_have_a_height_and_a_zoom() {
        // RC-IMAGE-HOTSPOTS-1.1
        let hotspots = [Hotspot::new("a", "Corner", [10.0, 10.0, 20.0, 20.0])];
        let show = |ui: &mut egui::Ui, height: Option<f32>, zoom: Option<f32>| {
            ui.ctx().add_image_loader(std::sync::Arc::new(TestImages));
            let mut zoom = f64::from(zoom.unwrap_or(100.0));
            let mut image =
                ImageHotspots::new("test://400x200", "A card", vec2(400.0, 200.0), &hotspots)
                    .zoom(&mut zoom);
            if let Some(height) = height {
                image = image.height(height);
            }
            image.show(ui);
        };
        assert_default("height", &BAD, |ui, value| show(ui, value, None));
        assert_default("zoom", &BAD, |ui, value| show(ui, None, value));
    }

    #[test]
    fn an_annotation_without_a_place_draws_no_mark() {
        // RC-ANNOTATION-LAYER-1.1
        assert_default("rects", &BAD[..3], |ui, value| {
            let rects: Vec<Rect> = value
                .map(|x| Rect::from_min_size(pos2(x, 10.0), vec2(30.0, 14.0)))
                .into_iter()
                .collect();
            let annotations = [Annotation::rects("a", rects)];
            AnnotationLayer::new("review", &annotations).show(ui, |ui, _| {
                ui.label("Text");
            });
        });
    }

    fn nodes(position: Option<f32>) -> Vec<DiagramNode> {
        let mut port = DiagramPort::new("out", DiagramPortSide::Right, "out");
        if let Some(position) = position {
            port.position = position;
        }
        vec![
            DiagramNode::new("a", "Inlet", 0.0, 0.0)
                .size(120.0, 40.0)
                .ports(vec![port]),
            DiagramNode::new("b", "Outlet", 200.0, 0.0).size(120.0, 40.0),
        ]
    }

    #[test]
    fn a_diagram_has_a_grid_and_places_its_ports() {
        // RC-DIAGRAM-CANVAS-1.1
        let show = |ui: &mut egui::Ui, grid: Option<f32>, position: Option<f32>| {
            let mut nodes = nodes(position);
            let mut edges = vec![DiagramEdge::new("ab", "a", "b").ports(Some("out"), None)];
            let mut selection = std::iter::once("a".to_owned()).collect();
            let mut canvas = DiagramCanvas::new("Flow", &mut nodes, &mut edges)
                .editing(true)
                .selection(&mut selection);
            if let Some(grid) = grid {
                canvas = canvas.grid_size(grid);
            }
            canvas.show(ui);
        };
        assert_default("grid_size", &BAD, |ui, value| show(ui, value, None));
        assert_default("position", &BAD[..3], |ui, value| show(ui, None, value));
    }

    #[test]
    fn an_edge_between_boxes_without_a_place_still_routes() {
        // RC-DIAGRAM-CANVAS-2.1
        let good = DiagramEdgeEnd::of(Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 40.0)));
        for bad in &BAD[..3] {
            let bad = DiagramEdgeEnd::of(Rect::from_min_size(pos2(*bad, *bad), vec2(10.0, 10.0)));
            for routing in [
                DiagramEdgeRouting::Straight,
                DiagramEdgeRouting::Bezier,
                DiagramEdgeRouting::Orthogonal,
            ] {
                for (source, target) in [(good, bad), (bad, good), (bad, bad)] {
                    let route = route_diagram_edge(&source, &target, routing, 0.0);
                    assert!(route.start.is_finite(), "{routing:?}");
                    assert!(route.label.is_finite(), "{routing:?}");
                    assert!(route.arrow.iter().all(|at| at.is_finite()), "{routing:?}");
                }
            }
        }
    }
}

#[cfg(all(feature = "canvas", feature = "data-views"))]
mod numbers {
    use egui::vec2;
    use rusty_components::{
        Annotation, AnnotationLayer, AnnotationMargin, Hotspot, ImageHotspots, Table, TableColumn,
        TableState,
    };

    use super::{BAD, assert_default, drawn};

    #[test]
    fn notes_keep_a_gap() {
        // RC-ANNOTATION-LAYER-2.1
        let annotations = ["a", "b"].map(|id| Annotation::target(id, id));
        assert_default("gap", &BAD, |ui, value| {
            let mut margin = AnnotationMargin::new();
            if let Some(value) = value {
                margin = margin.gap(value);
            }
            AnnotationLayer::new("review", &annotations).show_with_margin(
                ui,
                margin,
                |ui, targets| {
                    for id in ["a", "b"] {
                        let place = ui.label(id).rect;
                        targets.mark(ui, id, place);
                    }
                },
                |ui, annotation, _| {
                    ui.label(format!("Note {}", annotation.id));
                },
            );
        });
    }

    #[test]
    fn an_image_without_a_size_draws_the_empty_stage() {
        // RC-IMAGE-HOTSPOTS-1.1
        let show = |natural| {
            drawn(move |ui| {
                let hotspots: [Hotspot; 0] = [];
                ImageHotspots::new("test://image", "A test card", natural, &hotspots).show(ui);
            })
        };
        let empty = show(vec2(0.0, 0.0));
        for bad in &BAD[..3] {
            assert_eq!(show(vec2(*bad, 1.0)), empty, "{bad} wide");
            assert_eq!(show(vec2(1.0, *bad)), empty, "{bad} tall");
        }
    }

    #[test]
    fn a_column_is_bounded_by_lengths() {
        // RC-TABLE-4.1
        for widest in [false, true] {
            assert_default("bound", &BAD, |ui, value| {
                let mut column = TableColumn::new("name", "Name", |row: &&str| (*row).into());
                match value {
                    Some(value) if widest => column = column.max_width(value),
                    Some(value) => column = column.min_width(value),
                    None => {}
                }
                let columns = [column];
                let mut state = TableState::default();
                Table::new("Fruit", &["Apple", "Pear"], &columns, |row| {
                    (*row).to_owned()
                })
                .show(ui, &mut state);
            });
        }
    }
}

/// Not a length: no number, or negative.
const NO_LENGTH: [f32; 3] = [f32::NAN, f32::NEG_INFINITY, -20.0];

/// Applies the setter to a value that is given.
fn with<W>(widget: W, value: Option<f32>, set: impl FnOnce(W, f32) -> W) -> W {
    match value {
        Some(value) => set(widget, value),
        None => widget,
    }
}

// RC-LAYOUT-1.6
#[test]
fn text_has_a_size() {
    use rusty_components::{Heading, Label, MetaItem, MetaLine};
    let sizes = [BAD.as_slice(), &[0.0]].concat();
    assert_default("Label::font_size", &sizes, |ui, value| {
        ui.add(with(Label::new("Name"), value, Label::font_size));
        ui.label("after");
    });
    assert_default("MetaLine::font_size", &sizes, |ui, value| {
        let line = MetaLine::new([MetaItem::from("One"), MetaItem::from("Two")]);
        ui.add(with(line, value, MetaLine::font_size));
        ui.label("after");
    });
    assert_default("Heading::line_height", &sizes, |ui, value| {
        ui.add(with(Heading::new("Head", 2), value, Heading::line_height));
        ui.label("after");
    });
}

// RC-LAYOUT-1.6
#[test]
fn spaces_and_lengths_are_lengths() {
    use rusty_components::{
        CardGrid, CardGridItem, Combobox, Orientation, OverflowList, ResizeHandle, SavePhase,
        SaveStatus, ScrollRegion, Separator,
    };
    assert_default("Separator::spacing", &BAD, |ui, value| {
        ui.add(with(Separator::horizontal(), value, Separator::spacing));
        ui.label("after");
    });
    assert_default("OverflowList::gap", &BAD, |ui, value| {
        let list = with(OverflowList::new("list"), value, OverflowList::gap);
        let items = ["One", "Two"];
        list.show(
            ui,
            &items,
            |item| *item,
            |ui, item, _| {
                ui.label(*item);
            },
            |_, _| {},
        );
    });
    assert_default("ResizeHandle::length", &NO_LENGTH, |ui, value| {
        let mut size = 200.0;
        let handle = ResizeHandle::new(&mut size, Orientation::Horizontal);
        ui.add(with(handle, value, ResizeHandle::length));
    });
    assert_default("CardGrid::min_item_width", &NO_LENGTH, |ui, value| {
        let cards = [CardGridItem::new("a", "A"), CardGridItem::new("b", "B")];
        let grid = with(CardGrid::new("cards"), value, CardGrid::min_item_width);
        grid.show(ui, &cards, &mut BTreeSet::default(), |ui, _, _| {
            ui.label("bed");
        });
    });
    assert_default("Combobox::width", &NO_LENGTH, |ui, value| {
        let mut picked = None;
        let combobox = Combobox::single("fruit", &mut picked).label("Fruit");
        with(combobox, value, Combobox::width).show(ui);
    });
    assert_default("SaveStatus::hide_saved_after", &BAD, |ui, value| {
        let status = SaveStatus::new("status", SavePhase::Saved);
        with(status, value, SaveStatus::hide_saved_after).show(ui);
    });
    assert_default("ScrollRegion::scroll_to", &[f32::NAN], |ui, value| {
        let region = ScrollRegion::new("region").max_height(100.0);
        let scroll = |region: ScrollRegion, value| region.scroll_to(egui::vec2(0.0, value));
        with(region, value, scroll).show(ui, |ui| {
            for index in 0..20 {
                ui.label(format!("Line {index}"));
            }
        });
    });
}

// RC-LAYOUT-1.6
#[test]
fn collections_have_a_greatest_height() {
    use rusty_components::{ListView, ListViewEntry, ListViewItem};
    let items: Vec<ListViewEntry<'_>> = (0..30)
        .map(|n| ListViewItem::new(format!("k{n}"), format!("Item {n}")).into())
        .collect();
    assert_default("ListView::max_height", &NO_LENGTH, |ui, value| {
        let list = with(ListView::new("list"), value, ListView::max_height);
        list.show(ui, &items, &mut BTreeSet::default(), |_, _| ());
    });
    let nodes: Vec<TreeNode> = (0..30)
        .map(|n| TreeNode::new(format!("k{n}"), format!("Item {n}")))
        .collect();
    assert_default("Tree::max_height", &NO_LENGTH, |ui, value| {
        let tree = with(Tree::new("tree", "Produce"), value, Tree::max_height);
        tree.show(ui, &nodes, &mut TreeState::default(), |_, _| {});
    });
}

// RC-LAYOUT-1.6
#[cfg(feature = "data-views")]
#[test]
fn tables_have_a_height_and_column_widths() {
    use rusty_components::{
        CellValue, PivotField, PivotLayout, PivotTable, PivotTableState, Table, TableColumn,
        TableState, TransferItem, TransferList,
    };
    let rows: Vec<u32> = (0..30).collect();
    let read = |row: &u32| CellValue::Number(f64::from(*row));
    let table = |ui: &mut Ui, height: Option<f32>, least: Option<f32>, most: Option<f32>| {
        let column = with(
            TableColumn::new("n", "Number", read),
            least,
            TableColumn::min_width,
        );
        let columns = [
            with(column, most, TableColumn::max_width),
            TableColumn::new("m", "Again", read),
        ];
        let table = Table::new("Numbers", &rows, &columns, ToString::to_string);
        with(table, height, Table::max_height).show(ui, &mut TableState::default());
    };
    assert_default("Table::max_height", &NO_LENGTH, |ui, value| {
        table(ui, value, None, None);
    });
    assert_default("TableColumn::min_width", &NO_LENGTH, |ui, value| {
        table(ui, None, value, None);
    });
    assert_default("TableColumn::max_width", &NO_LENGTH, |ui, value| {
        table(ui, None, None, value);
    });
    assert_default("PivotTable::max_height", &NO_LENGTH, |ui, value| {
        let fields = [PivotField::new("n", "Number")];
        let pivot = PivotTable::new("Pivot", &rows, &fields, |row: &u32, _: &str| read(row));
        let layout = PivotLayout {
            rows: vec!["n".to_owned()],
            ..PivotLayout::default()
        };
        with(pivot, value, PivotTable::max_height).show(ui, &mut PivotTableState::new(layout));
    });
    let items: Vec<TransferItem> = (0..5)
        .map(|n| TransferItem::new(format!("k{n}"), format!("Item {n}")))
        .collect();
    assert_default("TransferList::row_height", &BAD, |ui, value| {
        let list = TransferList::new("transfer", "Fruit", &items);
        with(list, value, TransferList::row_height).show(ui, &mut Vec::new());
    });
}

// RC-LAYOUT-1.6
#[cfg(feature = "conversation")]
#[test]
fn conversations_have_a_height() {
    use rusty_components::{
        Chat, ChatConversation, ChatList, ChatMessageData, ChatPart, MessageScroller, ScrollerItem,
    };
    let time = "2026-03-02T10:00:00Z";
    let parts = vec![ChatPart::text("Hello")];
    let messages = [ChatMessageData::new("m", Some("me"), time, parts)];
    assert_default("Chat::height", &NO_LENGTH, |ui, value| {
        with(Chat::new("chat", &messages, &[], "me"), value, Chat::height).show(ui);
    });
    let chats = [ChatConversation::new("a", "Harvest")];
    assert_default("ChatList::height", &NO_LENGTH, |ui, value| {
        with(ChatList::new("chats", &chats), value, ChatList::height).show(ui);
    });
    let items = [ScrollerItem::message("a")];
    assert_default("MessageScroller::height", &NO_LENGTH, |ui, value| {
        let scroller = MessageScroller::new("scroller", &items).label("Messages");
        with(scroller, value, MessageScroller::height).show(ui, |ui, _| {
            ui.label("Hello");
        });
    });
}

// RC-LAYOUT-1.6
#[cfg(feature = "canvas")]
#[test]
fn a_state_graph_has_a_height() {
    use rusty_components::{StateMachineGraph, StateMachineState};
    assert_default("StateMachineGraph::height", &NO_LENGTH, |ui, value| {
        let mut states = vec![StateMachineState::new("draft", "Draft")];
        let mut transitions = Vec::new();
        let graph = StateMachineGraph::new(&mut states, &mut transitions);
        with(graph, value, StateMachineGraph::height).show(ui);
        ui.label("after");
    });
}

// RC-LAYOUT-1.6
#[cfg(feature = "compare")]
#[test]
fn comparisons_have_a_greatest_height() {
    use rusty_components::TextDiff;
    let lines = |word: &str| {
        let lines: Vec<String> = (0..60).map(|n| format!("{word} {n}")).collect();
        lines.join("\n")
    };
    let (old, new) = (lines("old"), lines("new"));
    assert_default("TextDiff::max_height", &NO_LENGTH, |ui, value| {
        with(TextDiff::new(&old, &new), value, TextDiff::max_height).show(ui);
        ui.label("after");
    });
}
