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
