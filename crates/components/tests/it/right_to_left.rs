//! Widgets in the layouts egui runs from the right or from the bottom, as a host puts controls at
//! the end of a toolbar (specs/LAYOUT.md).

use std::collections::BTreeSet;

use egui::{Align, Layout, Rect, Ui, Widget as _, accesskit::Role, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    Accordion, ActionRow, AttachmentData, AttachmentList, Attribution, Avatar, AvatarGroup, Badge,
    Banner, Button, ButtonGroup, Card, CardGrid, CardGridItem, Carousel, CharacterGrid, Checkbox,
    ColorField, Columns, Combobox, DateTimeField, DescriptionList, DescriptionRow, Dialog,
    Disclosure, Drawer, EmojiPicker, EmptyState, FeedbackAction, FindBar, FourSidePropertyStrip,
    Grid, InlineEdit, InlineTextField, Input, InputGroup, List, ListRow, ListView, ListViewEntry,
    ListViewItem, NumberField, OverflowList, Pagination, Person, PickerOption, ProseColumn,
    ProseTable, Reaction, ReactionBar, RowAction, SearchField, SectionHeader, Segment,
    SegmentedBar, SelectField, Step, Steps, Switch, Tabs, Tag, TagGroup, TagsInput, TextField,
    Textarea, Trace, TraceLine, Tree, TreeNode, TreeState, Wizard, WizardStep, ZoomControl,
};

use super::support::Drive as _;

pub(super) type Show = fn(&mut Ui);

fn options() -> Vec<PickerOption> {
    vec![
        PickerOption::new("a", "Apple"),
        PickerOption::new("b", "Banana"),
    ]
}

/// Every widget that lays its parts out itself, with a name.
pub(super) fn widgets() -> Vec<(&'static str, Show)> {
    let widgets: &[(&'static str, Show)] = &[
        ("ActionRow", |ui| {
            let actions = [RowAction::new("a", "Edit"), RowAction::new("b", "Copy")];
            ActionRow::new("row").show(ui, &actions);
        }),
        ("Attribution", |ui| {
            Attribution::new("2026-01-01", 1_800_000_000.0)
                .person(Person::new("Maria Santos"))
                .show(ui);
        }),
        ("AttachmentList", |ui| {
            let files = [AttachmentData::new("a", "notes.txt", "text/plain")];
            AttachmentList::new(&files).show(ui);
        }),
        ("AvatarGroup", |ui| {
            ui.add(AvatarGroup::new(
                (0..4).map(|index| Avatar::new(format!("Person {index}"))),
            ));
        }),
        ("Banner", |ui| {
            Banner::new("banner")
                .title("Saved")
                .action(FeedbackAction::new("undo", "Undo"))
                .show(ui);
        }),
        ("ButtonGroup", |ui| {
            ButtonGroup::new()
                .button(Button::new("One"))
                .button(Button::new("Two"))
                .show(ui);
        }),
        ("Card", |ui| {
            Card::new("card").show(ui, |ui| ui.label("Body"));
        }),
        ("CardGrid", |ui| {
            let items = [CardGridItem::new("a", "One"), CardGridItem::new("b", "Two")];
            CardGrid::new("grid").show(ui, &items, &mut BTreeSet::new(), |ui, item, _| {
                ui.label(item.key());
            });
        }),
        ("Carousel", |ui| {
            Carousel::new("carousel", "Pictures", 3).show(ui, |ui, index| {
                ui.label(format!("Slide {index}"));
            });
        }),
        ("CharacterGrid", |ui| {
            CharacterGrid::new("characters", &[]).show(ui);
        }),
        ("Checkbox", |ui| {
            ui.add(Checkbox::new(&mut true, "Keep"));
        }),
        ("ColorField", |ui| {
            ColorField::new("Accent", &mut Some("#336699".to_owned())).show(ui);
        }),
        ("Combobox", |ui| {
            Combobox::single("combobox", &mut None)
                .label("Fruit")
                .default_items(options())
                .show(ui);
        }),
        ("DateTimeField", |ui| {
            DateTimeField::date("Day", &mut None).show(ui);
        }),
        ("DescriptionList", |ui| {
            DescriptionList::new([DescriptionRow::new("Name", "Notes")]).ui(ui);
        }),
        ("Disclosure", |ui| {
            Disclosure::new("more", "More")
                .default_expanded(true)
                .show(ui, |ui| ui.label("Body"));
        }),
        ("Accordion", |ui| {
            Accordion::new("sections").show(ui, |accordion| {
                accordion.item("a", "First", |ui| ui.label("Body"));
            });
        }),
        ("EmojiPicker", |ui| {
            EmojiPicker::new("emoji").show(ui);
        }),
        ("EmptyState", |ui| {
            EmptyState::new("Nothing here").show(ui, |ui| {
                ui.add(Button::new("Add"));
            });
        }),
        ("FindBar", |ui| {
            FindBar::new(&mut String::new()).show(ui);
        }),
        ("FourSidePropertyStrip", |ui| {
            FourSidePropertyStrip::new("Margin", &mut Default::default()).show(ui);
        }),
        ("Grid", |ui| {
            Grid::new(Columns::Count(2)).show(ui, |grid| {
                grid.cell(|ui| ui.label("One"));
                grid.cell(|ui| ui.label("Two"));
            });
        }),
        ("InlineEdit", |ui| {
            InlineEdit::new("Title", "Notes")
                .default_editing(true)
                .show(ui);
        }),
        ("InlineTextField", |ui| {
            InlineTextField::new("Name", "Notes").width(120.0).show(ui);
        }),
        ("Input", |ui| {
            ui.add(Input::new(&mut String::new()).label("Name").width(120.0));
        }),
        ("InputGroup", |ui| {
            ui.add(InputGroup::input(&mut String::new()).label("Amount"));
        }),
        ("List", |ui| {
            List::new("list").show(ui, |list| {
                list.row(ListRow::new("a", "One"));
            });
        }),
        ("ListView", |ui| {
            let entries = [ListViewEntry::from(ListViewItem::new("a", "One"))];
            ListView::new("view").show(ui, &entries, &mut BTreeSet::new(), |_, _| {});
        }),
        #[cfg(feature = "conversation")]
        ("Markdown", |ui| {
            rusty_components::Markdown::new("markdown", "# Title\n\n- one\n- two").show(ui);
        }),
        #[cfg(feature = "conversation")]
        ("MessageScroller", |ui| {
            rusty_components::MessageScroller::new("messages", &[]).show(ui, |_, _| {});
        }),
        ("NumberField", |ui| {
            NumberField::new("Count", &mut None).show(ui);
        }),
        ("OverflowList", |ui| {
            OverflowList::new("fruit").show(
                ui,
                &["Apple", "Banana"],
                |fruit| *fruit,
                |ui, fruit, _| {
                    ui.add(Badge::new(*fruit));
                },
                |ui, hidden| {
                    ui.add(Badge::new(format!("+{}", hidden.len())));
                },
            );
        }),
        ("Pagination", |ui| {
            Pagination::new(&mut 1, 5).show(ui);
        }),
        ("ProseTable", |ui| {
            ui.add(ProseTable::new([
                ProseColumn::new("Name"),
                ProseColumn::new("Note"),
            ]));
        }),
        ("ReactionBar", |ui| {
            let reactions = [Reaction::new("👍").count(2), Reaction::new("🎉").count(1)];
            ReactionBar::new(&reactions).show(ui);
        }),
        ("SearchField", |ui| {
            SearchField::new("Search", &mut String::new())
                .width(120.0)
                .show(ui);
        }),
        ("SectionHeader", |ui| {
            SectionHeader::new("Files").show(ui, |ui| {
                ui.add(Button::new("Add"));
            });
        }),
        ("SegmentedBar", |ui| {
            ui.add(SegmentedBar::new([
                Segment::new("Used", 3.0),
                Segment::new("Free", 5.0),
            ]));
        }),
        ("SelectField", |ui| {
            SelectField::single("Fruit", &mut None)
                .options(options())
                .show(ui);
        }),
        ("Steps", |ui| {
            Steps::new([Step::new("a", "First"), Step::new("b", "Second")]).show(ui);
        }),
        ("Switch", |ui| {
            ui.add(Switch::new(&mut true, "Wrap"));
        }),
        ("Tabs", |ui| {
            Tabs::new(&mut 0, [(0, "One"), (1, "Two")]).show(ui);
        }),
        ("TagGroup", |ui| {
            let tags = [Tag::new("a", "One"), Tag::new("b", "Two")];
            TagGroup::new("Labels").show(ui, &tags, &mut BTreeSet::new());
        }),
        ("TagsInput", |ui| {
            TagsInput::new("Labels", &mut vec!["one".to_owned()]).show(ui);
        }),
        ("TextField", |ui| {
            TextField::new("Name", &mut String::new()).show(ui);
        }),
        ("Textarea", |ui| {
            ui.add(Textarea::new(&mut String::new()).label("Note").width(200.0));
        }),
        ("Trace", |ui| {
            Trace::new().show(ui, |trace| {
                trace.line(TraceLine::new("Read notes.txt"));
            });
        }),
        #[cfg(feature = "data-views")]
        ("TransferList", |ui| {
            use rusty_components::{TransferItem, TransferList};
            let items = [TransferItem::new("a", "One"), TransferItem::new("b", "Two")];
            TransferList::new("transfer", "Columns", &items).show(ui, &mut vec!["a".to_owned()]);
        }),
        ("Tree", |ui| {
            let nodes = [TreeNode::new("a", "One")];
            Tree::new("tree", "Files").show(ui, &nodes, &mut TreeState::default(), |_, _| {});
        }),
        ("Wizard", |ui| {
            let steps = [
                WizardStep::new("a", "First"),
                WizardStep::new("b", "Second"),
            ];
            Wizard::new("wizard", &steps).show(ui, |ui, _| ui.label("Body"));
        }),
        ("ZoomControl", |ui| {
            ZoomControl::new(&mut 1.0).show(ui);
        }),
    ];
    widgets.to_vec()
}

/// Everything a reader can see or reach stands inside the window.
fn assert_in_window(harness: &Harness<'_>, name: &str) {
    let window = Rect::from_min_size(egui::Pos2::ZERO, vec2(1000.0, 700.0)).expand(1.0);
    for node in harness
        .query_all_by(|node| node.role() != Role::GenericContainer && node.raw_bounds().is_some())
    {
        let rect = node.rect();
        if rect.area() > 0.0 {
            assert!(
                rect.is_finite() && window.intersects(rect),
                "{name}: {rect:?}"
            );
        }
    }
    let drawn = harness.output().shapes.iter().any(|clipped| {
        let rect = clipped.shape.visual_bounding_rect();
        rect.is_finite() && rect.is_positive() && window.contains_rect(rect)
    });
    assert!(drawn, "{name} draws nothing in the window");
}

// RC-LAYOUT-3.1: in a right-to-left row and in a layout from the bottom, a widget takes the place
// next to the ones before it, and leaves the next one its own.
#[test]
fn every_widget_shows_in_a_right_to_left_or_bottom_up_layout() {
    for (name, show) in widgets() {
        for layout in [
            Layout::right_to_left(Align::Center),
            Layout::right_to_left(Align::Min),
            Layout::bottom_up(Align::Min),
        ] {
            let mut harness =
                Harness::builder()
                    .with_size(vec2(1000.0, 700.0))
                    .build_ui(move |ui| {
                        ui.with_layout(layout, |ui| {
                            show(ui);
                        });
                    });
            harness.run_steps(6);
            assert_in_window(&harness, &format!("{name} in {layout:?}"));
        }
    }
}

// RC-LAYOUT-3.1: a search field and a button at the end of a toolbar stand side by side at its end.
#[test]
fn a_control_hugs_the_end_of_a_right_to_left_row() {
    let mut harness = Harness::builder()
        .with_size(vec2(800.0, 200.0))
        .build_ui(|ui| {
            ui.horizontal(|ui| {
                ui.label("Files");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add(Button::new("Last"));
                    SearchField::new("Search", &mut String::new())
                        .width(120.0)
                        .show(ui);
                    ui.add(Button::new("New"));
                });
            });
        });
    harness.run();
    let last = harness.rect_of_label("Last");
    let new = harness.rect_of_label("New");
    assert!(last.right() > 780.0, "{last:?}");
    let between = last.left() - new.right();
    assert!((120.0..150.0).contains(&between), "{new:?} {last:?}");
}

// RC-LAYOUT-3.1: a dialog's header actions and a drawer's footer, which run from the right, take any
// control.
#[test]
fn dialog_and_drawer_slots_take_any_control() {
    let mut harness = Harness::new_ui(|ui| {
        Dialog::new("dialog")
            .title("Files")
            .header_actions(|ui| {
                SearchField::new("Search", &mut String::new())
                    .width(120.0)
                    .show(ui);
            })
            .show(ui.ctx(), &mut true, |ui, _| {
                ui.label("Body");
            });
    });
    harness.run_steps(6);
    let search = harness
        .get_by(|node| node.is_text_input() && node.raw_bounds().is_some())
        .rect();
    let window = Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 600.0));
    assert!(window.contains_rect(search), "{search:?}");
    let mut harness = Harness::new_ui(|ui| {
        Drawer::new("drawer")
            .title("Files")
            .footer(|ui, _| {
                ui.add(AvatarGroup::new(
                    (0..4).map(|index| Avatar::new(format!("Person {index}"))),
                ));
                ui.add(Button::new("Share"));
            })
            .show(ui.ctx(), &mut true, |ui, _| {
                ui.label("Body");
            });
    });
    harness.run_steps(6);
    let share = harness.rect_of_label("Share");
    assert!(window.contains_rect(share), "{share:?}");
}

/// The named parts of what `show` draws in `layout`, from left to right.
fn parts(show: Show, layout: Layout) -> Vec<String> {
    let mut harness = Harness::builder()
        .with_size(vec2(1000.0, 700.0))
        .build_ui(move |ui| {
            ui.with_layout(layout, |ui| show(ui));
        });
    harness.run_steps(6);
    let mut parts: Vec<(f32, f32, String)> = harness
        .query_all_by(|node| node.label().is_some() && node.raw_bounds().is_some())
        .map(|node| {
            let name = format!(
                "{:?} {}",
                node.accesskit_node().role(),
                node.accesskit_node().label().unwrap_or_default()
            );
            (node.rect().top(), node.rect().left(), name)
        })
        .collect();
    let first = parts.first().map_or(0.0, |(top, ..)| *top);
    // The parts of one line, whose tops differ by less than a line's height.
    parts.retain(|(top, ..)| (top - first).abs() < 12.0);
    parts.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.2.cmp(&b.2)));
    parts.into_iter().map(|(.., name)| name).collect()
}

// RC-LAYOUT-3.1: in a row from the right a widget keeps its own parts in reading order.
#[test]
fn every_widget_keeps_its_parts_in_reading_order() {
    let mut wrong = Vec::new();
    for (name, show) in widgets() {
        let left = parts(show, Layout::left_to_right(Align::Min));
        let right = parts(show, Layout::right_to_left(Align::Min));
        if left != right {
            wrong.push(format!("{name}: {right:?}, not {left:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
