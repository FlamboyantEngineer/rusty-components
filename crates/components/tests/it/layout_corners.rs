//! Corner cases of the layouts and navigation: rows inside scroll areas, titles and labels that
//! occur twice, texts longer than their room.

use std::collections::BTreeSet;

use egui::{
    Event, Key, Modifiers, PointerButton, Pos2, Rect, Role, Scene, Sense, Shape, Ui,
    emath::TSTransform, pos2, vec2,
};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    ActionOverflow, ActionRow, ActionRowResponse, Button, Carousel, DragTrigger, Label, ListView,
    ListViewEntry, ListViewItem, Marker, MarkerVariant, NavigationRail, Orientation, Pane,
    RailItem, RowAction, Section, SectionHeader, SplitTabs, SplitTabsNode, SplitView, Tabs,
    ToolbarRow,
};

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

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

fn click_at(harness: &mut Harness<'_, impl Sized>, at: Pos2) {
    harness.event(Event::PointerMoved(at));
    harness.run_steps(1);
    harness.event(button(at, true));
    harness.run_steps(1);
    harness.event(button(at, false));
    harness.run_steps(2);
}

/// A page 100 points under the top whose scroll area shows 80 points of `content`, scrolled by
/// `offset`.
fn scrolled(
    offset: f32,
    mut content: impl FnMut(&mut Ui, &mut usize) + 'static,
) -> Harness<'static, usize> {
    let mut harness = Harness::builder()
        .with_size(vec2(400.0, 300.0))
        .build_ui_state(
            move |ui, presses: &mut usize| {
                ui.add_space(100.0);
                egui::ScrollArea::vertical()
                    .max_height(80.0)
                    .vertical_scroll_offset(offset)
                    .show(ui, |ui| {
                        content(ui, presses);
                        ui.add_space(400.0);
                    });
            },
            0,
        );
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
    let inside = harness.get_by_label("Save").rect().center();
    click_at(&mut harness, inside);
    assert_eq!(*harness.state(), 1);

    let mut harness = scrolled(30.0, row);
    assert_eq!(shown_text(&harness, "Lead"), None);
    assert_eq!(shown_text(&harness, "Save"), None);
    let above = pos2(harness.get_by_label("Save").rect().center().x, 104.0);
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
    Harness::builder()
        .with_size(vec2(width, 100.0))
        .build_ui_state(
            move |ui, label: &mut String| {
                let actions = [RowAction::new("a", label.as_str())];
                let _: ActionRowResponse = ActionRow::new("row")
                    .overflow(ActionOverflow::Menu)
                    .show_with_lead(ui, &actions, |ui| {
                        ui.add(Label::new(title).truncate(true));
                    });
            },
            "Alpha".to_owned(),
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

// RC-SECTION-HEADER-2.2: two sections of one title open and close each on its own, and a section
// keeps its state when its title changes.
#[test]
fn sections_of_one_title_keep_apart() {
    let mut harness = Harness::new_ui_state(
        |ui, title: &mut &'static str| {
            for body in ["First body", "Second body"] {
                let _ = Section::new(*title).collapsible(true).show(
                    ui,
                    |_| {},
                    |ui| {
                        ui.label(body);
                    },
                );
            }
        },
        "Details",
    );
    harness.run();
    let first = harness
        .get_all_by_role_and_label(Role::Button, "Details")
        .next();
    first.expect("the first section's trigger").click();
    harness.run();
    assert!(harness.query_by_label("First body").is_none());
    assert!(harness.query_by_label("Second body").is_some());
    *harness.state_mut() = "Details (2)";
    harness.run();
    assert!(harness.query_by_label("First body").is_none());
    assert!(harness.query_by_label("Second body").is_some());
}

// RC-SECTION-HEADER-1.6: actions that dropped below the title come back beside it once they fit.
#[test]
fn a_section_headers_actions_come_back_beside_the_title() {
    let mut harness = Harness::builder()
        .with_size(vec2(404.0, 200.0))
        .build_ui_state(
            |ui, count: &mut usize| {
                SectionHeader::new("Files").show(ui, |ui| {
                    for n in 1..=*count {
                        ui.add(Button::new(format!("Action {n}")));
                    }
                });
            },
            1_usize,
        );
    harness.run();
    let beside = harness.get_by_label("Action 1").rect();
    let title = harness.get_by_label("Files").rect();
    assert!(beside.left() > title.right() && beside.top() < title.bottom());
    *harness.state_mut() = 4;
    harness.run();
    assert!(harness.get_by_label("Action 1").rect().top() >= title.bottom());
    *harness.state_mut() = 1;
    harness.run();
    assert_eq!(harness.get_by_label("Action 1").rect(), beside);
}

// RC-NAVIGATION-RAIL-2.2, 2.5: links of one label in two groups, or twice in one, are links of
// their own.
#[test]
fn rail_links_of_one_label_keep_apart() {
    let mut harness = Harness::builder()
        .with_size(vec2(400.0, 500.0))
        .build_ui_state(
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
            Vec::new(),
        );
    harness.run();
    for group in ["Water", "Soil"] {
        harness.get_by_role_and_label(Role::Button, group).click();
        harness.run();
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
    let mut harness = Harness::builder()
        .with_size(vec2(400.0, 300.0))
        .build_ui(|ui| {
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
        .filter(|clipped| holds_text(&clipped.shape, "Collapse navigation"))
        .count();
    assert_eq!(tooltips, 1);
}

/// Whether `shape` paints the text `words`.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "egui's shapes: only the named ones hold text, and epaint adds more"
)]
fn holds_text(shape: &Shape, words: &str) -> bool {
    match shape {
        Shape::Text(text) => text.galley.text() == words,
        Shape::Vec(shapes) => shapes.iter().any(|shape| holds_text(shape, words)),
        _ => false,
    }
}

// RC-FOCUS-1.4, RC-SPLIT-1.2: a held Enter collapses the pane once, whatever its repeats.
#[test]
fn a_held_enter_toggles_a_pane_once() {
    let mut harness = Harness::builder()
        .with_size(vec2(400.0, 200.0))
        .build_ui_state(
            |ui, collapsed: &mut Vec<bool>| {
                let out = SplitView::new("split")
                    .pane(Pane::percent("a").collapsible(true))
                    .pane(Pane::percent("b"))
                    .show(ui, |ui, pane| {
                        ui.label(pane);
                    });
                collapsed.push(out.state.is_collapsed("a"));
            },
            Vec::new(),
        );
    harness.run();
    harness.get_by_role(Role::Splitter).focus();
    harness.run();
    harness.state_mut().clear();
    for repeat in [false, true, true, true, true] {
        harness.event(Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat,
            modifiers: Modifiers::NONE,
        });
        harness.run_steps(1);
    }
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
        let mut harness = Harness::builder()
            .with_size(vec2(216.0, 200.0))
            .build_ui(move |ui| {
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
