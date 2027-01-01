//! Corner cases of the layouts and navigation: rows inside scroll areas, titles and labels that
//! occur twice, texts longer than their room.

use std::collections::BTreeSet;

use egui::{
    Event, Key, Modifiers, Pos2, Rect, Role, Scene, Sense, Shape, Ui, emath::TSTransform, pos2,
    vec2,
};
use egui_kittest::{Harness, kittest::Queryable as _};
use rusty_components::{
    ActionOverflow, ActionRow, ActionRowResponse, AddonAlign, Button, Carousel, DockPane,
    DockPanel, DragTrigger, FileUpload, FileUploadItem, InputGroup, Label, ListView, ListViewEntry,
    ListViewItem, Marker, MarkerVariant, NavigationRail, Orientation, Pane, RailItem, RowAction,
    Section, SectionHeader, SplitTabs, SplitTabsNode, SplitView, Tabs, ToolbarRow,
};

use super::drawing::texts;
use super::support::{Drive as _, hold, page_of, press_at, primary, window, window_of};

/// Where the text `words` shows this frame, cut by its clip rectangle; `None` where it is not
/// painted or wholly cut away.
fn shown_text(harness: &Harness<'_, impl Sized>, words: &str) -> Option<Rect> {
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "egui's shapes: only the named ones hold text, and epaint adds more"
    )]
    fn walk(shape: &Shape, words: &str) -> Option<Rect> {
        match shape {
            Shape::Text(text) if text.galley.text() == words => {
                Some(text.galley.rect.translate(text.pos.to_vec2()))
            }
            Shape::Vec(shapes) => shapes.iter().find_map(|shape| walk(shape, words)),
            _ => None,
        }
    }
    harness.output().shapes.iter().find_map(|clipped| {
        let seen = walk(&clipped.shape, words)?.intersect(clipped.clip_rect);
        seen.is_positive().then_some(seen)
    })
}

fn click_at(harness: &mut Harness<'_, impl Sized>, at: Pos2) {
    harness.event(Event::PointerMoved(at));
    harness.run_steps(1);
    harness.event(primary(at, true));
    harness.run_steps(1);
    harness.event(primary(at, false));
    harness.run_steps(2);
}

/// A page 100 points under the top whose scroll area shows 80 points of `content`, scrolled by
/// `offset`.
fn scrolled(
    offset: f32,
    mut content: impl FnMut(&mut Ui, &mut usize) + 'static,
) -> Harness<'static, usize> {
    let mut harness = window_of(vec2(400.0, 300.0), 0, move |ui, presses: &mut usize| {
        ui.add_space(100.0);
        egui::ScrollArea::vertical()
            .max_height(80.0)
            .vertical_scroll_offset(offset)
            .show(ui, |ui| {
                content(ui, presses);
                ui.add_space(400.0);
            });
    });
    harness.run_steps(8);
    harness
}

// RC-LAYOUT-2.3: what a scroll area hides of a toolbar row hides its trailing group too, which then
// takes no click there.
#[test]
fn a_toolbar_rows_end_stays_inside_the_scroll_area() {
    let row = |ui: &mut Ui, presses: &mut usize| {
        ToolbarRow::new("Tools").show(ui, |row| {
            row.leading(|ui| ui.label("Lead"));
            row.trailing(|ui| *presses += usize::from(ui.add(Button::new("Save")).clicked()));
        });
    };
    let mut harness = scrolled(0.0, row);
    assert!(shown_text(&harness, "Lead").is_some());
    assert!(shown_text(&harness, "Save").is_some());
    let inside = harness.rect_of_label("Save").center();
    click_at(&mut harness, inside);
    assert_eq!(*harness.state(), 1);

    let mut harness = scrolled(30.0, row);
    assert_eq!(shown_text(&harness, "Lead"), None);
    assert_eq!(shown_text(&harness, "Save"), None);
    let above = pos2(harness.rect_of_label("Save").center().x, 104.0);
    click_at(&mut harness, above);
    assert_eq!(*harness.state(), 0, "clicked above the scroll area");
}

// RC-CAROUSEL-1.3: thumbnails scrolled out of the page are gone, not drawn over what is above it.
#[test]
fn carousel_thumbnails_stay_inside_the_scroll_area() {
    let mut harness = scrolled(130.0, |ui, _| {
        Carousel::new("c", "Pots", 3)
            .thumbnails(|ui, slide| {
                ui.label(format!("T{slide}"));
            })
            .show(ui, |ui, slide| {
                ui.label(format!("Slide {slide}"));
            });
    });
    let thumbnail = shown_text(&harness, "T0");
    assert!(
        thumbnail.is_none_or(|rect| rect.top() >= 107.0),
        "{thumbnail:?}"
    );
    harness.run_steps(1);
}

/// An action row `width` wide with a lead that cuts its text to its room.
fn led_row(width: f32, title: &'static str) -> Harness<'static, String> {
    window_of(
        vec2(width, 100.0),
        "Alpha".to_owned(),
        move |ui, label: &mut String| {
            let actions = [RowAction::new("a", label.as_str())];
            let _: ActionRowResponse = ActionRow::new("row")
                .overflow(ActionOverflow::Menu)
                .show_with_lead(ui, &actions, |ui| {
                    ui.add(Label::new(title).truncate(true));
                });
        },
    )
}

// RC-ACTION-ROW-2.1, RC-ACTION-ROW-2.5, RC-LAYOUT-4.1: a lead that cuts its own text shows it in
// the first frame, up to half the row.
#[test]
fn an_action_rows_lead_shows_from_the_first_frame() {
    let mut harness = led_row(400.0, "Selected 12 files");
    let first = shown_text(&harness, "Selected 12 files");
    assert!(first.is_some_and(|rect| rect.width() > 60.0), "{first:?}");
    harness.run();
    assert_eq!(shown_text(&harness, "Selected 12 files"), first);

    let long = "Selected 12 files of the shared folder and every one of its subfolders";
    let mut harness = led_row(400.0, long);
    harness.run();
    let cut = shown_text(&harness, long);
    assert!(
        cut.is_some_and(|rect| rect.width() > 120.0 && rect.right() <= 201.0),
        "{cut:?}"
    );
}

// RC-LAYOUT-4.1: an action whose label grows is laid out again without another event.
#[test]
fn an_action_row_makes_room_for_a_longer_label() {
    let mut harness = led_row(400.0, "Lead");
    harness.run();
    "Alphabetical order".clone_into(harness.state_mut());
    harness.run();
    let label = shown_text(&harness, "Alphabetical order");
    assert!(label.is_some_and(|rect| rect.right() < 392.0), "{label:?}");
}

// RC-SECTION-HEADER-2.2: two sections of one title open and close each on its own.
#[test]
fn sections_of_one_title_keep_apart() {
    let mut harness = page_of((), |ui, ()| {
        for body in ["First body", "Second body"] {
            let _ = Section::new("Details").collapsible(true).show(
                ui,
                |_| {},
                |ui| {
                    ui.label(body);
                },
            );
        }
    });
    harness.run();
    let first = harness
        .get_all_by_role_and_label(Role::Button, "Details")
        .next();
    first.expect("the first section's trigger").click();
    harness.run();
    assert!(!harness.shows_label("First body"));
    assert!(harness.shows_label("Second body"));
}

// RC-SECTION-HEADER-2.2: a section with an `id_salt` keeps its state when its title changes.
#[test]
fn a_salted_section_keeps_its_state_through_a_new_title() {
    let mut harness = page_of("Details", |ui, title: &mut &'static str| {
        let _ = Section::new(*title)
            .id_salt("details")
            .collapsible(true)
            .show(
                ui,
                |_| {},
                |ui| {
                    ui.label("Body");
                },
            );
    });
    harness.run();
    harness.click(Role::Button, "Details").run();
    assert!(!harness.shows_label("Body"));
    *harness.state_mut() = "Details (2)";
    harness.run();
    assert!(!harness.shows_label("Body"));
}

// RC-SECTION-HEADER-2.2: a note that appears before a collapsed section leaves it collapsed,
// and the section's trigger keeps the focus.
#[test]
fn a_section_keeps_its_state_when_a_note_appears_before_it() {
    let mut harness = page_of(false, |ui, note: &mut bool| {
        if *note {
            ui.label("Saving…");
        }
        let _ = Section::new("Files").collapsible(true).show(
            ui,
            |_| {},
            |ui| {
                ui.label("Body");
            },
        );
    });
    harness.run();
    harness.focus(Role::Button, "Files").run();
    harness.press(Key::Enter).run();
    assert!(!harness.shows_label("Body"));
    *harness.state_mut() = true;
    harness.run();
    assert!(!harness.shows_label("Body"));
    assert!(harness.has_focus(Role::Button, "Files"));
}

// RC-SECTION-HEADER-2.2: the trigger senses where it is drawn, 4 px before the text's start: its
// bounds are the drawn button's.
#[test]
fn a_section_trigger_senses_where_it_is_drawn() {
    let mut harness = page_of((), |ui, ()| {
        let _ = Section::new("Files").collapsible(true).show(
            ui,
            |_| {},
            |ui| {
                ui.label("Body");
            },
        );
    });
    harness.run();
    let trigger = harness.rect_of(Role::Button, "Files");
    let heading = harness.rect_of(Role::Heading, "Files");
    assert!(
        (trigger.left() - (heading.left() - 4.0)).abs() < 0.5,
        "{trigger:?} {heading:?}"
    );
    let mut click = |at: Pos2| {
        harness.event(Event::PointerMoved(at));
        harness.run();
        press_at(&mut harness, at, true);
        press_at(&mut harness, at, false);
        harness.run();
        harness.shows_label("Body")
    };
    // A press at its drawn start toggles it.
    assert!(!click(pos2(trigger.left() + 1.0, trigger.center().y)));
}

// RC-SECTION-HEADER-1.6: actions that dropped below the title come back beside it once they fit.
#[test]
fn a_section_headers_actions_come_back_beside_the_title() {
    let mut harness = window_of(vec2(404.0, 200.0), 1_usize, |ui, count: &mut usize| {
        SectionHeader::new("Files").show(ui, |ui| {
            for n in 1..=*count {
                ui.add(Button::new(format!("Action {n}")));
            }
        });
    });
    harness.run();
    let beside = harness.rect_of_label("Action 1");
    let title = harness.rect_of_label("Files");
    assert!(beside.left() > title.right() && beside.top() < title.bottom());
    *harness.state_mut() = 4;
    harness.run();
    assert!(harness.rect_of_label("Action 1").top() >= title.bottom());
    *harness.state_mut() = 1;
    harness.run();
    assert_eq!(harness.rect_of_label("Action 1"), beside);
}

// RC-NAVIGATION-RAIL-2.2, 2.5: links of one label in two groups, or twice in one, are links of
// their own.
#[test]
fn rail_links_of_one_label_keep_apart() {
    let mut harness = window_of(
        vec2(400.0, 500.0),
        Vec::new(),
        |ui, pressed: &mut Vec<String>| {
            let _ = NavigationRail::new("rail", "Main", &mut false).show(ui, |rail| {
                for group in ["Water", "Soil"] {
                    rail.group(group, None, |rail| {
                        for nth in 1..=2 {
                            if rail.item(RailItem::new("Overview")).clicked() {
                                pressed.push(format!("{group} {nth}"));
                            }
                        }
                    });
                }
            });
        },
    );
    harness.run();
    for group in ["Water", "Soil"] {
        harness.click(Role::Button, group).run();
    }
    let places: Vec<Pos2> = harness
        .get_all_by_role_and_label(Role::Link, "Overview")
        .map(|link| link.rect().center())
        .collect();
    assert_eq!(places.len(), 4);
    for place in places {
        click_at(&mut harness, place);
    }
    assert_eq!(*harness.state(), ["Water 1", "Water 2", "Soil 1", "Soil 2"]);
}

// RC-BUTTON-1.4: the rail's collapse button shows its name in one tooltip.
#[test]
fn the_rails_collapse_button_has_one_tooltip() {
    let mut harness = window(vec2(400.0, 300.0), |ui| {
        let _ = NavigationRail::new("rail", "Main", &mut false).show(ui, |_| {});
    });
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Collapse navigation")
        .hover();
    harness.run_steps(120);
    let tooltips = harness
        .output()
        .shapes
        .iter()
        .filter(|clipped| holds_text(clipped, "Collapse navigation"))
        .count();
    assert_eq!(tooltips, 1);
}

/// Whether `shape` paints the text `words`.
fn holds_text(shape: &egui::epaint::ClippedShape, words: &str) -> bool {
    texts(std::slice::from_ref(shape)).any(|text| text.galley.text() == words)
}

// RC-FOCUS-1.4, RC-SPLIT-1.2: a held Enter collapses the pane once, whatever its repeats.
#[test]
fn a_held_enter_toggles_a_pane_once() {
    let mut harness = window_of(
        vec2(400.0, 200.0),
        Vec::new(),
        |ui, collapsed: &mut Vec<bool>| {
            let out = SplitView::new("split")
                .pane(Pane::percent("a").collapsible(true))
                .pane(Pane::percent("b"))
                .show(ui, |ui, pane| {
                    ui.label(pane);
                });
            collapsed.push(out.state.is_collapsed("a"));
        },
    );
    harness.run();
    harness.get_by_role(Role::Splitter).focus();
    harness.run();
    harness.state_mut().clear();
    hold(&mut harness, Modifiers::NONE, Key::Enter, |_| ());
    assert_eq!(*harness.state(), [true; 5]);
}

// RC-MARKER-1.1: a text longer than its room wraps: within 80% of the width in a separator, within
// the whole width else.
#[test]
fn a_long_marker_wraps_in_its_room() {
    let text = "Everything after this line was added while you were away from the shared folder";
    for (variant, share) in [
        (MarkerVariant::Separator, 0.8),
        (MarkerVariant::Border, 1.0),
        (MarkerVariant::Default, 1.0),
    ] {
        let mut harness = window(vec2(216.0, 200.0), move |ui| {
            ui.add(Marker::new(text).variant(variant));
        });
        harness.run();
        let node = harness.get_by_role_and_label(Role::Label, text);
        let marker = node.rect();
        let shown = shown_text(&harness, text).expect("the text is painted");
        assert!(marker.width() <= 200.5, "{variant:?} {marker:?}");
        assert!(
            shown.width() <= 200.0 * share + 0.5,
            "{variant:?} {shown:?}"
        );
        assert!(shown.left() >= marker.left() - 0.5 && shown.right() <= marker.right() + 0.5);
        assert!(marker.height() > 30.0, "the rows make it taller");
        if variant == MarkerVariant::Separator {
            assert!((shown.center().x - marker.center().x).abs() < 1.0);
        }
    }
}

/// The layer of the zoomed canvases below: 150%, moved off the corner.
fn zoomed() -> TSTransform {
    TSTransform::new(vec2(150.0, 75.0), 1.5)
}

/// `content` on a canvas at [`zoomed`]. Nodes keep their layer's rectangles; pointer events are on
/// the screen.
fn canvas<S: Default + 'static>(
    mut content: impl FnMut(&mut Ui, &mut S) + 'static,
) -> Harness<'static, S> {
    window_of(vec2(900.0, 600.0), S::default(), move |ui, state| {
        let view = ui.available_rect_before_wrap();
        let mut scene = zoomed().inverse() * view;
        Scene::new()
            .zoom_range(0.1..=4.0)
            .sense(Sense::hover())
            .max_inner_size(vec2(480.0, 380.0))
            .show(ui, &mut scene, |ui| content(ui, state));
    })
}

/// Drags the pointer over the screen from `from` to `to` in steps.
fn drag_over(harness: &mut Harness<'_, impl Sized>, from: Pos2, to: Pos2) {
    harness.event(Event::PointerMoved(from));
    harness.run_steps(1);
    harness.event(primary(from, true));
    harness.run_steps(1);
    for step in 1..=6 {
        harness.event(Event::PointerMoved(from.lerp(to, step as f32 / 6.0)));
        harness.run_steps(1);
    }
    harness.event(primary(to, false));
    harness.run_steps(2);
}

/// Where the canvas put its layer: its transform from the layer to the screen.
fn on_canvas(harness: &Harness<'_, impl Sized>, at: Pos2) -> Pos2 {
    let layers = harness.ctx.memory(|memory| memory.to_global.clone());
    assert_eq!(layers.len(), 1, "one canvas");
    let transform = layers.values().next().copied().unwrap_or_default();
    assert!((transform.scaling - 1.5).abs() < 0.01, "{transform:?}");
    transform * at
}

/// RC-LAYOUT-5.1: on a zoomed canvas a separator stays under the pointer.
#[test]
fn a_separator_on_a_zoomed_canvas_follows_the_pointer() {
    let mut harness = canvas(|ui, (): &mut ()| {
        ui.set_max_size(vec2(400.0, 200.0));
        SplitView::new("panes")
            .pane(Pane::pixel("a").default_size(100.0))
            .pane(Pane::percent("b"))
            .show(ui, |ui, _| {
                ui.label("Text");
            });
    });
    harness.run_steps(2);
    let before = harness.get_by_role(Role::Splitter).rect().center();
    let from = on_canvas(&harness, before);
    drag_over(&mut harness, from, from + vec2(60.0, 0.0));
    let moved = harness.get_by_role(Role::Splitter).rect().center().x - before.x;
    assert!((moved - 40.0).abs() < 1.0, "moved by {moved}");
}

/// RC-LAYOUT-5.1: on a zoomed canvas a tab lands where it is dropped.
#[test]
fn a_tab_on_a_zoomed_canvas_lands_under_the_pointer() {
    let mut harness = canvas(|ui, order: &mut Vec<String>| {
        ui.set_max_size(vec2(400.0, 200.0));
        let mut current = "One";
        let names = ["One", "Two", "Three"].map(|name| (name, name));
        let shown = Tabs::new(&mut current, names).reorder(true).show(ui);
        if let Some(moved) = shown.moved {
            order.push(format!(
                "{} {:?} {}",
                moved.key, moved.position, moved.target
            ));
        }
    });
    harness.run_steps(2);
    let from = on_canvas(&harness, harness.rect_of_label("One").center());
    let last = harness.rect_of_label("Three");
    let to = on_canvas(&harness, last.center() + vec2(last.width() / 4.0, 0.0));
    drag_over(&mut harness, from, to);
    assert_eq!(harness.state(), &["One After Three"]);
}

/// RC-LAYOUT-5.1: on a zoomed canvas a row lands where it is dropped.
#[test]
fn a_row_on_a_zoomed_canvas_lands_under_the_pointer() {
    let mut harness = canvas(|ui, order: &mut Vec<String>| {
        ui.set_max_size(vec2(400.0, 300.0));
        let rows: [ListViewEntry; 3] =
            ["Apples", "Pears", "Plums"].map(|name| ListViewItem::new(name, name).into());
        let shown = ListView::new("fruit").reorder(Some(DragTrigger::Row)).show(
            ui,
            &rows,
            &mut BTreeSet::new(),
            |_, _| (),
        );
        if let Some(moved) = shown.moved {
            order.push(format!(
                "{:?} {:?} {}",
                moved.keys, moved.position, moved.target
            ));
        }
    });
    harness.run_steps(2);
    let from = harness.rect_of(Role::Row, "Plums");
    let from = on_canvas(&harness, from.center());
    let first = harness.rect_of(Role::Row, "Apples");
    let to = on_canvas(&harness, first.center() - vec2(0.0, first.height() / 4.0));
    drag_over(&mut harness, from, to);
    assert_eq!(harness.state(), &[r#"["Plums"] Before Apples"#]);
}

/// RC-LAYOUT-5.1: on a zoomed canvas a tab dropped on another view lands where it is dropped.
#[test]
fn a_tab_on_a_zoomed_canvas_changes_views_under_the_pointer() {
    struct Views(SplitTabsNode<&'static str>);
    impl Default for Views {
        fn default() -> Self {
            Self(SplitTabsNode::split(
                "root",
                Orientation::Horizontal,
                vec![
                    SplitTabsNode::group("left", vec!["One", "Two"]),
                    SplitTabsNode::group("right", vec!["Three"]),
                ],
            ))
        }
    }
    let mut harness = canvas(|ui, views: &mut Views| {
        ui.set_max_size(vec2(400.0, 200.0));
        SplitTabs::new("views", &mut views.0).show(
            ui,
            |tab| (*tab).into(),
            |ui, tab| {
                ui.label(format!("Panel {tab}"));
            },
        );
    });
    harness.run_steps(2);
    let from = harness.rect_of(Role::Tab, "Three");
    let from = on_canvas(&harness, from.center());
    let two = harness.rect_of(Role::Tab, "Two");
    let to = on_canvas(&harness, two.center() - vec2(two.width() / 4.0, 0.0));
    drag_over(&mut harness, from, to);
    let groups = harness.state().0.groups();
    assert_eq!(groups.len(), 1, "the emptied view closed");
    assert_eq!(
        groups.first().map(|group| group.tabs.as_slice()),
        Some(["One", "Three", "Two"].as_slice())
    );
}

/// Checks that a row whose trailing controls change width in each of ten frames lays each of those
/// frames out once.
fn assert_one_layout_a_frame(name: &str, mut show: impl FnMut(&mut Ui, &str) + 'static) {
    let mut harness = window_of(
        vec2(500.0, 200.0),
        ("x".to_owned(), 0),
        move |ui, (words, layouts): &mut (String, usize)| {
            *layouts += 1;
            show(ui, words);
        },
    );
    harness.run();
    harness.state_mut().1 = 0;
    for _ in 0..10 {
        harness.state_mut().0.push_str("xxx");
        harness.step();
    }
    assert_eq!(harness.state().1, 10, "{name}");
}

/// RC-LAYOUT-4.1: controls at a row's end that change width, as a counter does, do not have the whole
/// window laid out twice.
#[test]
fn trailing_controls_that_change_width_take_one_layout_a_frame() {
    assert_one_layout_a_frame("a toolbar row", |ui, words| {
        ToolbarRow::new("bar").show(ui, |bar| {
            bar.trailing(|ui| ui.label(words));
        });
    });
    let mut value = String::new();
    assert_one_layout_a_frame("an input group", move |ui, words| {
        ui.add(
            InputGroup::input(&mut value)
                .label("Amount")
                .addon(AddonAlign::InlineEnd, |ui| {
                    ui.label(words);
                }),
        );
    });
    assert_one_layout_a_frame("a file's row", |ui, words| {
        let size = 10_u64.pow(words.len() as u32 / 3);
        let files = [FileUploadItem::new("a", "plan.pdf").size(size)];
        let _ = FileUpload::new("Files").files(&files).show(ui);
    });
    assert_one_layout_a_frame("a dock pane's footer", |ui, words| {
        let _ = DockPanel::new("dock", "Details")
            .pane(DockPane::new("notes", "Notes"))
            .show(ui, |mut pane| {
                pane.footer(|ui| ui.add_space(20.0 + words.len() as f32));
                pane.content(|_| {});
            });
    });
}
