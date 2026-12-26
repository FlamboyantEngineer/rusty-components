//! Behaviour of the message scroller, driven by role and label with keys and clicks as a user
//! would.

use egui::{Key, Role, vec2};
use egui_kittest::{Harness, kittest::Queryable as _};

use rusty_components::{
    MessageScroller, ScrollerEdge, ScrollerItem, ScrollerMode, ScrollerOpening,
};

use super::support::Drive as _;

/// Each row is this tall, so positions are exact.
const ROW: f32 = 60.0;
const VIEWPORT: f32 = 300.0;

#[derive(Clone)]
struct Row {
    id: String,
    mine: bool,
    lines: usize,
    streaming: bool,
}

struct Host {
    rows: Vec<Row>,
    mode: ScrollerMode,
    opening: ScrollerOpening,
    jumped: Vec<ScrollerEdge>,
}

fn host(count: usize, mode: ScrollerMode, opening: ScrollerOpening) -> Host {
    Host {
        rows: (0..count)
            .map(|n| Row {
                id: format!("m{n}"),
                mine: n % 2 == 0,
                lines: 1,
                streaming: false,
            })
            .collect(),
        mode,
        opening,
        jumped: Vec::new(),
    }
}

fn harness(host: Host) -> Harness<'static, Host> {
    Harness::builder()
        .with_size(vec2(500.0, 400.0))
        .build_ui_state(
            |ui, host: &mut Host| {
                let items: Vec<ScrollerItem> = host
                    .rows
                    .iter()
                    .map(|r| {
                        ScrollerItem::message(r.id.clone())
                            .scroll_anchor(r.mine)
                            .streaming(r.streaming)
                    })
                    .collect();
                let rows = &host.rows;
                let out = MessageScroller::new("scroller", &items)
                    .scroll_mode(host.mode)
                    .default_position(host.opening)
                    .height(VIEWPORT)
                    .jump_button(ScrollerEdge::Start, None)
                    .jump_button(ScrollerEdge::End, None)
                    .show(ui, |ui, index| {
                        let row = &rows[index];
                        let width = ui.available_width();
                        ui.add_sized(
                            vec2(width, ROW * row.lines as f32),
                            egui::Label::new(format!("Row {}", row.id)),
                        );
                    });
                host.jumped.extend(out.jumped);
            },
            host,
        )
}

/// The top of a row relative to the viewport's top, or none when it is out of view.
fn top_in_view(harness: &Harness<'_, Host>, id: &str) -> Option<f32> {
    let viewport = harness.rect_of(Role::Region, "Conversation");
    let row = harness.query_by_label(&format!("Row {id}"))?.rect();
    (row.max.y > viewport.min.y + 0.5 && row.min.y < viewport.max.y - 0.5)
        .then_some(row.min.y - viewport.min.y)
}

fn visible(harness: &Harness<'_, Host>, id: &str) -> bool {
    top_in_view(harness, id).is_some()
}

// RC-MESSAGE-SCROLLER-1.1: a region named "Conversation" holding a log, one keyboard scroll
// stop whose arrows, page keys, Home and End scroll it.
#[test]
fn a_named_region_that_scrolls_by_keyboard() {
    let mut harness = harness(host(20, ScrollerMode::None, ScrollerOpening::End));
    harness.run_steps(6);
    harness.get_by_role(Role::Log);
    assert!(visible(&harness, "m19"));
    assert!(!visible(&harness, "m0"));
    harness.press(Key::Tab).run_steps(2);
    assert!(harness.has_focus(Role::Region, "Conversation"));
    harness.press(Key::Home).run_steps(4);
    assert!(visible(&harness, "m0"));
    harness.press(Key::PageDown).run_steps(4);
    assert!(!visible(&harness, "m0"));
    harness.press(Key::End).run_steps(4);
    assert!(visible(&harness, "m19"));
}

// RC-MESSAGE-SCROLLER-2.2: a conversation opens at its end, its start or its last anchor.
#[test]
fn opens_at_the_default_position() {
    let mut start = harness(host(20, ScrollerMode::None, ScrollerOpening::Start));
    start.run_steps(6);
    assert!(top_in_view(&start, "m0").is_some_and(|top| top < ROW));

    let mut end = harness(host(20, ScrollerMode::Follow, ScrollerOpening::End));
    end.run_steps(6);
    assert!(visible(&end, "m19"));

    let mut rows = host(20, ScrollerMode::None, ScrollerOpening::LastAnchor);
    for row in &mut rows.rows[11..] {
        row.mine = false;
    }
    let mut anchor = harness(rows);
    anchor.run_steps(6);
    // m10 is the last row the reader sent: it opens at the top of the view.
    let top = top_in_view(&anchor, "m10");
    assert!(top.is_some_and(|top| top < 20.0), "{top:?}");
}

// RC-MESSAGE-SCROLLER-2.1: in anchor mode a new prompt is held at the top while the reply
// grows below it, then the scroller follows once the reply outgrows the room.
#[test]
fn anchors_a_new_prompt_then_follows() {
    let mut harness = harness(host(10, ScrollerMode::Anchor, ScrollerOpening::End));
    harness.run_steps(6);
    harness.state_mut().rows.push(Row {
        id: "p".to_owned(),
        mine: true,
        lines: 1,
        streaming: false,
    });
    harness.state_mut().rows.push(Row {
        id: "r".to_owned(),
        mine: false,
        lines: 1,
        streaming: true,
    });
    harness.run_steps(6);
    let held = top_in_view(&harness, "p");
    assert!(held.is_some_and(|top| top < 20.0), "{held:?}");
    if let Some(reply) = harness.state_mut().rows.last_mut() {
        reply.lines = 2;
    }
    harness.run_steps(6);
    assert_eq!(top_in_view(&harness, "p"), held);
    if let Some(reply) = harness.state_mut().rows.last_mut() {
        reply.lines = 8;
    }
    harness.run_steps(6);
    assert!(!visible(&harness, "p"));
    let reply = harness.rect_of_label("Row r");
    let viewport = harness.rect_of(Role::Region, "Conversation");
    assert!(reply.max.y <= viewport.max.y + 0.5);
    assert!(reply.max.y >= viewport.max.y - 30.0);
}

// RC-MESSAGE-SCROLLER-2.2: history prepended while reading keeps the first visible message in
// place.
#[test]
fn keeps_its_place_when_history_is_prepended() {
    let mut harness = harness(host(10, ScrollerMode::None, ScrollerOpening::End));
    harness.run_steps(6);
    let before = top_in_view(&harness, "m9");
    assert!(before.is_some());
    let older: Vec<Row> = (0..5)
        .map(|n| Row {
            id: format!("o{n}"),
            mine: false,
            lines: 1,
            streaming: false,
        })
        .collect();
    harness.state_mut().rows.splice(0..0, older);
    harness.run_steps(6);
    assert_eq!(top_in_view(&harness, "m9"), before);
}

// RC-MESSAGE-SCROLLER-2.2: a jump button shows while its edge is out of view and brings it into
// view, returning focus to the viewport.
#[test]
fn jump_buttons() {
    let mut harness = harness(host(20, ScrollerMode::Follow, ScrollerOpening::End));
    harness.run_steps(6);
    assert!(!harness.shows(Role::Button, "Jump to latest"));
    harness.click(Role::Button, "Scroll backward").run_steps(6);
    assert!(visible(&harness, "m0"));
    assert_eq!(harness.state().jumped, vec![ScrollerEdge::Start]);
    assert!(harness.has_focus(Role::Region, "Conversation"));
    harness.click(Role::Button, "Jump to latest").run_steps(6);
    assert!(visible(&harness, "m19"));
    // Where the scroller follows nothing the button brings the end into view too.
    let mut harness = self::harness(host(20, ScrollerMode::None, ScrollerOpening::Start));
    harness.run_steps(6);
    assert!(!visible(&harness, "m19"));
    harness.click(Role::Button, "Jump to latest").run_steps(6);
    assert!(visible(&harness, "m19"));
}

// RC-MESSAGE-SCROLLER-1.2: a completed arrival is announced; a streaming one once it completes.
#[test]
fn announces_completed_arrivals() {
    let mut harness = harness(host(3, ScrollerMode::Follow, ScrollerOpening::End));
    harness.run_steps(4);
    assert!(harness.query_by_label_contains("new message").is_none());
    harness.state_mut().rows.push(Row {
        id: "r".to_owned(),
        mine: false,
        lines: 1,
        streaming: true,
    });
    harness.run_steps(4);
    assert!(harness.query_by_label_contains("new message").is_none());
    if let Some(reply) = harness.state_mut().rows.last_mut() {
        reply.streaming = false;
    }
    harness.run_steps(4);
    harness.get_by_label_contains("1 new message");
}

// RC-FOCUS-1.1: the viewport is a Tab stop, so it shows its focus.
#[test]
fn a_focused_viewport_draws_a_ring() {
    let mut harness = harness(host(12, ScrollerMode::Follow, ScrollerOpening::End));
    harness.run();
    let focus = rusty_theme::Theme::of_ctx(&harness.ctx).focus();
    let rings = |harness: &Harness<'_, Host>| {
        super::drawing::rings_in(&harness.output().shapes, focus).len()
    };
    let before = rings(&harness);
    harness.press(Key::Tab).run();
    assert!(harness.has_focus(Role::Region, "Conversation"));
    assert!(rings(&harness) > before);
}

// RC-MESSAGE-SCROLLER-2.1: rows that get shorter as the scroller widens (text wrapping into fewer
// lines) never show a frame past the conversation's new end: each frame is where it settles.
#[test]
fn widening_never_shows_a_frame_past_the_end() {
    let mut harness = Harness::builder()
        .with_size(vec2(320.0, 400.0))
        .build_ui(|ui| {
            let items: Vec<ScrollerItem> = (0..12)
                .map(|n| ScrollerItem::message(format!("m{n}")))
                .collect();
            let _ = MessageScroller::new("scroller", &items)
                .scroll_mode(ScrollerMode::Follow)
                .height(VIEWPORT)
                .show(ui, |ui, index| {
                    // A paragraph whose lines are 20 px tall and 300 px of text wide in all.
                    let width = ui.available_width();
                    let lines = (3000.0 / width).ceil();
                    ui.add_sized(
                        vec2(width, 20.0 * lines),
                        egui::Label::new(format!("Row m{index}")),
                    );
                });
        });
    harness.run_steps(6);
    let last = |harness: &Harness<'_>| harness.rect_of_label("Row m11");
    for frame in 1..=20_u8 {
        harness.set_size(vec2(320.0 + 15.0 * f32::from(frame), 400.0));
        harness.step();
        let drawn = last(&harness);
        harness.run_steps(4);
        assert_eq!(drawn, last(&harness), "frame {frame}");
    }
}
