//! Behaviour of what floats over a view: overlays that keep clear of one another, tool cards and
//! legends, and the strip of tools along a view's edge.

use egui::{Align2, Color32, Key, Rect, Role, Sense, Ui, pos2, vec2};
use egui_kittest::{Harness, kittest::Queryable as _};
use rusty_components::{
    Banner, Button, FeedbackAction, Glyph, Legend, LegendItem, LegendLayout, PropertyRow, Space,
    ToolCard, ToolbarRow, ViewOverlay, context_menu,
};

use super::support::{Drive as _, names_down, primary, right_click, window, window_of};

/// The view of the tests, inside the window's margin.
const VIEW: Rect = Rect {
    min: pos2(20.0, 20.0),
    max: pos2(620.0, 420.0),
};

fn over(ui: &Ui) -> ViewOverlay {
    ViewOverlay::new(ui, "map", VIEW)
}

/// A block of a known size, found by its name.
fn block(ui: &mut Ui, name: &str, width: f32) {
    ui.add_sized(vec2(width, 20.0), egui::Button::new(name));
}

/// A quick press at `at`, wherever that is.
fn click_at(harness: &mut Harness<'_, impl Sized>, at: egui::Pos2) {
    harness.event(egui::Event::PointerMoved(at));
    harness.event(primary(at, true));
    harness.event(primary(at, false));
    harness.run();
}

fn rect(harness: &Harness<'_, impl Sized>, name: &str) -> Rect {
    harness.rect_of(Role::Button, name)
}

/// RC-VIEW-OVERLAY-1.1: nine anchors, each at its side of the view within the inset, and no room
/// taken from the page.
#[test]
fn overlays_stand_at_nine_anchors() {
    let anchors = [
        ("left top", Align2::LEFT_TOP),
        ("top", Align2::CENTER_TOP),
        ("right top", Align2::RIGHT_TOP),
        ("left", Align2::LEFT_CENTER),
        ("middle", Align2::CENTER_CENTER),
        ("right", Align2::RIGHT_CENTER),
        ("left bottom", Align2::LEFT_BOTTOM),
        ("bottom", Align2::CENTER_BOTTOM),
        ("right bottom", Align2::RIGHT_BOTTOM),
    ];
    let mut harness = window_of(vec2(640.0, 440.0), false, move |ui, moved| {
        let before = ui.cursor();
        for (name, anchor) in anchors {
            let item = over(ui).at(anchor, name).framed(false);
            item.show(ui, |ui| block(ui, name, 80.0));
        }
        *moved = ui.cursor() != before;
    });
    harness.run();
    let room = VIEW.shrink(10.0);
    for (name, anchor) in anchors {
        let shown = anchor.pos_in_rect(&rect(&harness, name));
        let distance = (shown - anchor.pos_in_rect(&room)).length();
        assert!(distance < 1.5, "{name} is {distance} away");
    }
    assert!(!harness.state(), "an overlay takes no room");
}

/// RC-VIEW-OVERLAY-1.2: a press on an overlay is not one on the view, and a press beside it is.
#[test]
fn the_view_gets_only_the_presses_beside_an_overlay() {
    let mut harness = window_of(vec2(640.0, 440.0), (0, 0), |ui, (view, tool)| {
        // Drawn before the view, as well as after it.
        let zoom = over(ui).at(Align2::CENTER_BOTTOM, "zoom");
        zoom.show(ui, |ui| {
            *tool += u32::from(ui.button("Zoom").clicked());
        });
        let map = ui.interact(VIEW, ui.scope_id().with("view"), Sense::click());
        *view += u32::from(map.clicked());
    });
    harness.run();
    harness.click(Role::Button, "Zoom").run();
    assert_eq!(*harness.state(), (0, 1));
    click_at(&mut harness, VIEW.center());
    assert_eq!(*harness.state(), (1, 1));
}

/// RC-VIEW-OVERLAY-1.3: a window over the view stays over its overlays, also after a press on one.
#[test]
fn a_window_stays_over_the_overlays() {
    let mut harness = window_of(vec2(640.0, 440.0), (0, 0), |ui, (tool, inside)| {
        over(ui).at(Align2::LEFT_TOP, "tool").show(ui, |ui| {
            *tool += u32::from(
                ui.add_sized([200.0, 30.0], egui::Button::new("Wide"))
                    .clicked(),
            );
        });
        egui::Window::new("Window")
            .title_bar(false)
            .fixed_pos(pos2(150.0, 25.0))
            .show(ui.ctx(), |ui| {
                *inside += u32::from(ui.button("In the window").clicked());
            });
    });
    harness.run();
    let free = rect(&harness, "Wide").left_center() + vec2(10.0, 0.0);
    let shared = rect(&harness, "In the window").center();
    assert!(rect(&harness, "Wide").contains(shared), "they overlap");
    for at in [free, shared] {
        click_at(&mut harness, at);
    }
    assert_eq!(*harness.state(), (1, 1));
}

/// RC-VIEW-OVERLAY-1.4, RC-FOCUS-1.6: controls are one toolbar, whose arrows move between them.
#[test]
fn controls_are_a_toolbar() {
    let mut harness = window(vec2(640.0, 440.0), |ui| {
        let zoom = over(ui).at(Align2::CENTER_BOTTOM, "zoom").label("Zoom");
        zoom.controls(ui, |ui| {
            ui.add(Button::tool(Glyph::Plus, "Zoom in"));
            ui.add(Button::tool(Glyph::Minus, "Zoom out"));
        });
        let note = over(ui).at(Align2::LEFT_BOTTOM, "note").label("Scale");
        note.show(ui, |ui| ui.label("1 : 500"));
    });
    harness.run();
    assert!(harness.shows(Role::Toolbar, "Zoom"));
    assert!(harness.shows(Role::Group, "Scale"));
    harness.focus(Role::Button, "Zoom in").run();
    harness.press(Key::ArrowRight).run();
    assert!(harness.has_focus(Role::Button, "Zoom out"));
}

/// Controls in the middle of the bottom edge and a note of 150 points in the corner.
fn strip_and_note(ui: &Ui, view: Rect) {
    let over = ViewOverlay::new(ui, "map", view);
    let strip = over.at(Align2::CENTER_BOTTOM, "strip");
    strip.show(ui, |ui| block(ui, "Strip", 160.0));
    let note = over.at(Align2::RIGHT_BOTTOM, "note");
    note.show(ui, |ui| block(ui, "Note", 150.0));
}

/// RC-VIEW-OVERLAY-2.1: a note stands beside the controls placed before it, and over them where it
/// has no room there.
#[test]
fn a_note_makes_room_for_the_controls() {
    let mut harness = window_of(vec2(640.0, 440.0), 600.0_f32, |ui, width| {
        strip_and_note(ui, VIEW.with_max_x(VIEW.left() + *width));
    });
    harness.run();
    let (strip, note) = (rect(&harness, "Strip"), rect(&harness, "Note"));
    assert!((strip.bottom() - note.bottom()).abs() < 1.0, "on one line");
    assert!(note.left() > strip.right());
    *harness.state_mut() = 400.0;
    harness.run();
    let (strip, note) = (rect(&harness, "Strip"), rect(&harness, "Note"));
    assert!(note.bottom() < strip.top(), "{note:?} over {strip:?}");
    assert!((note.right() - 405.0).abs() < 2.0, "still at the right");
}

/// RC-VIEW-OVERLAY-2.2: a frame laid out twice places everything as one laid out once.
#[test]
fn a_repeated_layout_moves_nothing() {
    let mut harness = window_of(vec2(640.0, 440.0), (false, 0), |ui, (repeat, passes)| {
        strip_and_note(ui, VIEW.with_max_x(420.0));
        *passes += 1;
        if *repeat && ui.ctx().current_pass_index() == 0 {
            ui.ctx().request_discard("a test");
        }
    });
    harness.run();
    let before = (rect(&harness, "Strip"), rect(&harness, "Note"));
    *harness.state_mut() = (true, 0);
    harness.step();
    assert_eq!(harness.state().1, 2);
    assert_eq!((rect(&harness, "Strip"), rect(&harness, "Note")), before);
}

/// RC-VIEW-OVERLAY-2.3, RC-VIEW-OVERLAY-2.4: overlays keep clear of what the view draws itself, and
/// those of another view do not count.
#[test]
fn a_reserved_place_stays_free() {
    let cube = Rect::from_min_max(pos2(540.0, 20.0), pos2(620.0, 100.0));
    let mut harness = window(vec2(640.0, 440.0), move |ui| {
        let map = over(ui);
        map.reserve(ui, cube);
        let list = map.at(Align2::RIGHT_TOP, "list");
        list.show(ui, |ui| block(ui, "List", 80.0));
        let other = ViewOverlay::new(ui, "other", VIEW);
        let list = other.at(Align2::RIGHT_TOP, "list");
        list.show(ui, |ui| block(ui, "Other list", 80.0));
    });
    harness.run();
    assert!(rect(&harness, "List").top() > cube.bottom() + 5.0);
    assert!(rect(&harness, "Other list").top() < 40.0);
}

/// RC-VIEW-OVERLAY-2.5: in a view without room for all, an overlay stays inside the view.
#[test]
fn overlays_stay_in_a_small_view() {
    let small = Rect::from_min_size(pos2(20.0, 20.0), vec2(200.0, 60.0));
    let mut harness = window(vec2(640.0, 440.0), move |ui| {
        let over = ViewOverlay::new(ui, "small", small);
        for name in ["One", "Two", "Three"] {
            let item = over.at(Align2::RIGHT_BOTTOM, name);
            item.show(ui, |ui| block(ui, name, 100.0));
        }
    });
    harness.run();
    for name in ["One", "Two", "Three"] {
        let shown = rect(&harness, name);
        assert!(small.contains_rect(shown), "{name} at {shown:?}");
    }
}

/// RC-VIEW-OVERLAY-3.1, RC-VIEW-OVERLAY-3.2: the room left at an anchor.
#[test]
fn the_room_left_is_known() {
    let mut harness = window_of(
        vec2(640.0, 440.0),
        (Rect::NOTHING, [0.0_f32; 3]),
        |ui, (free, widths)| {
            let over = over(ui);
            over.reserve(ui, Rect::from_min_max(pos2(560.0, 30.0), pos2(610.0, 80.0)));
            over.reserve(
                ui,
                Rect::from_min_max(pos2(220.0, 380.0), pos2(420.0, 410.0)),
            );
            over.reserve(
                ui,
                Rect::from_min_max(pos2(500.0, 380.0), pos2(610.0, 410.0)),
            );
            *free = over.free_rect(ui, Align2::RIGHT_TOP, 240.0);
            *widths = [Align2::LEFT_BOTTOM, Align2::RIGHT_BOTTOM, Align2::LEFT_TOP]
                .map(|anchor| over.free_width(ui, anchor));
        },
    );
    harness.run();
    let (free, [left, right, top]) = *harness.state();
    // Under the first, over the last two, 6 points away.
    assert_eq!(
        free,
        Rect::from_min_max(pos2(370.0, 86.0), pos2(610.0, 374.0))
    );
    // Less the frame's padding and lines, 10 points.
    assert!((left - (214.0 - 30.0 - 10.0)).abs() < 0.1, "{left}");
    assert!(right.abs() < f32::EPSILON, "{right}");
    assert!((top - (554.0 - 30.0 - 10.0)).abs() < 0.1, "{top}");
}

/// RC-VIEW-OVERLAY-4.1, RC-LAYOUT-2.8: a strip of tools runs along the top of the view, which starts
/// right under it.
#[test]
fn a_strip_of_tools_leaves_the_rest_to_the_view() {
    let mut harness = window_of(vec2(640.0, 440.0), Rect::NOTHING, |ui, left| {
        let start = ui.cursor().top();
        ToolbarRow::new("tools")
            .label("Map tools")
            .edge(true)
            .size(rusty_components::Size::Sm)
            .space(Space::Xs)
            .show(ui, |row| {
                row.leading(|ui| ui.add(Button::tool(Glyph::Plus, "Add")));
            });
        *left = ui.available_rect_before_wrap();
        left.min.y -= start;
    });
    harness.run();
    assert!(harness.shows(Role::Toolbar, "Map tools"));
    // A small control and the padding, 4 points above and below it.
    assert!((harness.state().top() - 32.0).abs() < 0.5);
}

/// RC-VIEW-OVERLAY-4.2: a tool's tooltip says its name, then more about it; its name stays short.
#[test]
fn a_tool_says_more_in_its_tooltip() {
    let mut harness = window(vec2(640.0, 440.0), |ui| {
        ui.add(Button::tool(Glyph::Plus, "Measure").about("the distance between two places"));
    });
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Measure")
        .hover();
    harness.run_steps(120);
    assert!(harness.shows_label("Measure: the distance between two places"));
}

/// RC-VIEW-OVERLAY-4.3: a banner offers something over the view.
#[test]
fn a_banner_makes_an_offer_over_the_view() {
    let mut harness = window_of(
        vec2(640.0, 440.0),
        None,
        |ui, chosen: &mut Option<String>| {
            let offer = over(ui).at(Align2::RIGHT_TOP, "offer");
            let shown = offer.framed(false).max_width(300.0).show(ui, |ui| {
                Banner::new("offer")
                    .description("The map changed since it was opened.")
                    .action(FeedbackAction::new("review", "Review"))
                    .action(FeedbackAction::new("keep", "Keep"))
                    .show(ui)
            });
            if let Some(action) = shown.inner.action {
                *chosen = Some(action);
            }
        },
    );
    harness.run();
    assert!(VIEW.contains_rect(rect(&harness, "Keep")));
    harness.click(Role::Button, "Review").run();
    assert_eq!(harness.state().as_deref(), Some("review"));
}

struct Cards {
    open: bool,
    rows: usize,
}

fn cards(ui: &mut Ui, state: &mut Cards) {
    let over = over(ui);
    if state.open {
        let card = ToolCard::new("measure", "Measure").show(ui, &over, |ui| {
            for name in ["From", "A longer name"] {
                PropertyRow::new(name).show(ui, |ui| ui.button(format!("{name} place")));
            }
            for index in 0..state.rows {
                ui.label(format!("Length {index}"));
            }
            ui.add(Button::new("Last")).clicked()
        });
        state.open = !card.closed;
    }
    let _ = ToolCard::new("section", "Section").show(ui, &over, |ui| ui.button("Turn"));
}

/// RC-TOOL-CARD-1.1, RC-TOOL-CARD-1.2, RC-TOOL-CARD-1.4: cards stand one under the other, their
/// controls on one column; the close button reports, and the next card takes the place.
#[test]
fn tool_cards_align_their_rows_and_close() {
    let state = Cards {
        open: true,
        rows: 1,
    };
    let mut harness = window_of(vec2(640.0, 440.0), state, cards);
    harness.run();
    assert!(harness.shows(Role::Group, "Measure"));
    let (from, longer) = (
        rect(&harness, "From place"),
        rect(&harness, "A longer name place"),
    );
    assert!((from.left() - longer.left()).abs() < 0.5);
    let (measure, section) = (
        harness.rect_of(Role::Group, "Measure"),
        harness.rect_of(Role::Group, "Section"),
    );
    assert!((measure.width() - 240.0).abs() < 1.0, "{measure:?}");
    assert!((section.top() - measure.bottom() - 6.0).abs() < 1.0);
    harness.click(Role::Button, "Close Measure").run();
    assert!(!harness.shows(Role::Group, "Measure"));
    let section = harness.rect_of(Role::Group, "Section");
    assert!((section.top() - measure.top()).abs() < 1.0);
}

/// RC-TOOL-CARD-1.3: a card is at most as high as the room in the view, its title in place while
/// its content scrolls.
#[test]
fn a_long_tool_card_scrolls_in_the_view() {
    let state = Cards {
        open: true,
        rows: 60,
    };
    let mut harness = window_of(vec2(640.0, 440.0), state, |ui, state| {
        over(ui).reserve(
            ui,
            Rect::from_min_max(pos2(300.0, 380.0), pos2(610.0, 410.0)),
        );
        cards(ui, state);
    });
    harness.run();
    let card = harness.rect_of(Role::Group, "Measure");
    assert!((card.bottom() - 374.0).abs() < 1.5, "{card:?}");
    assert!(rect(&harness, "Last").top() > card.bottom());
    harness.focus(Role::Button, "Last").run();
    let card = harness.rect_of(Role::Group, "Measure");
    assert!(card.contains_rect(rect(&harness, "Last")));
    assert!(card.contains_rect(rect(&harness, "Close Measure")));
}

/// RC-LEGEND-1.1, RC-LEGEND-1.2: a list whose items say their text and value, one under the other.
#[test]
fn a_legend_is_a_list_of_texts_and_values() {
    let mut harness = window(vec2(400.0, 200.0), |ui| {
        ui.add(
            Legend::new([
                LegendItem::new("Footpath")
                    .line(Color32::BROWN)
                    .value("3.2 km"),
                LegendItem::new("Ferry")
                    .dot(Color32::BLUE)
                    .value("None")
                    .muted_value(true),
                LegendItem::new("Viewpoint").glyph(Glyph::Eye),
            ])
            .name("Routes")
            .full_width(true),
        );
    });
    harness.run();
    assert!(harness.shows(Role::List, "Routes"));
    assert_eq!(
        names_down(&harness, Role::ListItem),
        ["Footpath 3.2 km", "Ferry None", "Viewpoint"]
    );
    let list = harness.rect_of(Role::List, "Routes");
    assert!(list.width() > 350.0, "it takes the width there is");
}

/// RC-LEGEND-1.2: in rows every label wraps in the room the widest value leaves, so a long label
/// beside another item's value keeps the legend inside the width it is given.
#[test]
fn legend_rows_stay_in_the_room() {
    let mut harness = window_of(vec2(260.0, 300.0), 0.0_f32, |ui, room| {
        ui.set_max_width(200.0);
        *room = ui.available_width();
        ui.add(
            Legend::new([
                LegendItem::new(
                    "A rather long label that has to wrap over several lines of the legend",
                )
                .dot(Color32::RED),
                LegendItem::new("Ferry")
                    .dot(Color32::BLUE)
                    .value("1234.5 km"),
            ])
            .name("Routes"),
        );
    });
    harness.run();
    let room = *harness.state();
    let list = harness.rect_of(Role::List, "Routes");
    assert!(
        list.width() <= room + 0.5,
        "legend {} wide in a room of {room}",
        list.width()
    );
    let ferry = harness.rect_of(Role::ListItem, "Ferry 1234.5 km");
    assert!(
        ferry.right() <= list.left() + room + 0.5,
        "{ferry:?} in {list:?}"
    );
}

/// RC-LEGEND-1.3: one line where it fits the width given, else rows.
#[test]
fn a_legend_takes_one_line_where_it_fits() {
    let mut harness = window_of(vec2(400.0, 200.0), 300.0_f32, |ui, width| {
        let items = ["Pan", "Zoom", "Turn"].map(|name| LegendItem::new(name).glyph(Glyph::Eye));
        ui.add(Legend::new(items).layout(LegendLayout::LineWithin(*width)));
    });
    harness.run();
    let top = |harness: &Harness<'_, f32>, name| harness.rect_of(Role::ListItem, name).top();
    assert!((top(&harness, "Pan") - top(&harness, "Turn")).abs() < 0.5);
    // A line a little too long closes its gaps before it breaks into rows.
    let ends = |harness: &Harness<'_, f32>| {
        let first = harness.rect_of(Role::ListItem, "Pan").left();
        harness.rect_of(Role::ListItem, "Turn").right() - first
    };
    let natural = ends(&harness);
    *harness.state_mut() = natural - 10.0;
    harness.run();
    assert!((top(&harness, "Pan") - top(&harness, "Turn")).abs() < 0.5);
    assert!((ends(&harness) - natural + 10.0).abs() < 1.0);
    *harness.state_mut() = natural - 14.0;
    harness.run();
    assert!(top(&harness, "Pan") < top(&harness, "Turn"));
    *harness.state_mut() = 100.0;
    harness.run();
    assert!(top(&harness, "Pan") < top(&harness, "Zoom"));
    assert!(top(&harness, "Zoom") < top(&harness, "Turn"));
}

/// RC-LEGEND-1.4: its response takes a menu, over its items too.
#[test]
fn a_legend_takes_a_menu() {
    let mut harness = window(vec2(400.0, 300.0), |ui| {
        let legend = ui.add(Legend::new([LegendItem::new("Pan").glyph(Glyph::Eye)]));
        let _ = context_menu(&legend.interact(Sense::click()), |menu| {
            let _ = menu.item("Other gestures");
        });
    });
    harness.run();
    let at = harness.rect_of(Role::ListItem, "Pan").center();
    right_click(&mut harness, at);
    harness.run();
    assert!(harness.shows(Role::MenuItem, "Other gestures"));
}

// RC-VIEW-OVERLAY-1.3: a frame that is laid out twice leaves the focus on a control of an overlay.
#[test]
fn a_repeated_layout_keeps_the_focus() {
    let mut harness = window_of(vec2(400.0, 300.0), false, |ui, again: &mut bool| {
        if std::mem::take(again) {
            ui.ctx().request_discard("a test");
        }
        over(ui).at(Align2::LEFT_TOP, "tools").show(ui, |ui| {
            ui.add(egui::Button::new("Fit"));
        });
    });
    harness.run_steps(3);
    harness.focus_label("Fit").run_steps(2);
    *harness.state_mut() = true;
    harness.run_steps(2);
    assert!(harness.has_focus(Role::Button, "Fit"));
}

// RC-TOOL-CARD-1.3: the scroll bar of a long card stands beside its rows, not on them.
#[test]
fn a_tool_cards_bar_covers_no_content() {
    let mut harness = window_of(vec2(640.0, 440.0), (), |ui, ()| {
        let over = over(ui);
        let _ = ToolCard::new("long", "Long").show(ui, &over, |ui| {
            for index in 0..60 {
                let wide = vec2(ui.available_width(), 20.0);
                ui.add_sized(wide, egui::Button::new(format!("Row {index}")));
            }
        });
    });
    harness.run();
    let row = harness.rect_of(Role::Button, "Row 0");
    harness.hover_at(row.center());
    harness.run_steps(8);
    let bars: Vec<Rect> = super::drawing::rects(&harness.output().shapes)
        .map(|bar| bar.rect)
        .filter(|bar| bar.width() < 12.0 && bar.height() > 40.0)
        .collect();
    assert!(!bars.is_empty(), "the card scrolls");
    for bar in bars {
        assert!(bar.left() >= row.right(), "{bar:?} on {row:?}");
    }
}
