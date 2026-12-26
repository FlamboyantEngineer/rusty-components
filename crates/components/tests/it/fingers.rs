//! Fingers on collections whose items drag: a swipe scrolls and a long press picks an item up.

use std::collections::BTreeSet;

use egui::{Event, Pos2, Role, TouchDeviceId, TouchId, TouchPhase, Vec2, pos2, vec2};
use egui_kittest::Harness;
#[cfg(feature = "charts")]
use rusty_components::{ChartCursor, LinkedChannel, LinkedLineChart};
use rusty_components::{DragTrigger, ListView, ListViewItem, Tabs};

use super::support::{Drive as _, primary};

/// A finger's events, as eframe sends them: the touch and the pointer it stands for in one pass.
fn finger<S>(harness: &mut Harness<'_, S>, phase: TouchPhase, pos: Pos2) {
    let pressed = match phase {
        TouchPhase::Start => Some(true),
        TouchPhase::End | TouchPhase::Cancel => Some(false),
        TouchPhase::Move => None,
    };
    let events = &mut harness.input_mut().events;
    events.push(Event::Touch {
        device_id: TouchDeviceId(1),
        id: TouchId(1),
        phase,
        pos,
        force: None,
    });
    if phase != TouchPhase::End {
        events.push(Event::PointerMoved(pos));
    }
    if let Some(pressed) = pressed {
        events.push(primary(pos, pressed));
    }
    if phase == TouchPhase::End {
        events.push(Event::PointerGone);
    }
    harness.step();
}

/// A finger that taps an empty place: egui scrolls by finger once it knows of a touch screen.
pub(super) fn tap<S>(harness: &mut Harness<'_, S>, at: Pos2) {
    finger(harness, TouchPhase::Start, at);
    finger(harness, TouchPhase::End, at);
    harness.run();
}

/// A finger put down at `from`, held for `hold` passes, moved by `by` in steps and lifted.
pub(super) fn swipe<S>(harness: &mut Harness<'_, S>, from: Pos2, by: Vec2, hold: usize) {
    finger(harness, TouchPhase::Start, from);
    for _ in 0..hold {
        harness.step();
    }
    for step in 1..=8_u8 {
        finger(
            harness,
            TouchPhase::Move,
            from + by * (f32::from(step) / 8.0),
        );
    }
    finger(harness, TouchPhase::End, from + by);
    for _ in 0..4 {
        harness.step();
    }
}

/// The middle of the thing `role` names `label`.
fn middle<S>(harness: &Harness<'_, S>, role: Role, label: &str) -> Pos2 {
    harness.rect_of(role, label).center()
}

// RC-DRAG-HANDLE-1.4
#[cfg(feature = "data-views")]
#[test]
fn a_swipe_over_a_board_scrolls_it_and_a_long_press_carries_a_card() {
    use rusty_components::{Board, BoardColumn};
    let mut harness = Harness::builder()
        .with_size(vec2(400.0, 400.0))
        .build_ui_state(
            |ui, moves: &mut Vec<String>| {
                let columns = ["one", "two", "three", "four"].map(|id| BoardColumn::new(id, id));
                let cards = [("apples", "one"), ("pears", "one"), ("plums", "two")];
                let out = Board::new(
                    "Chores",
                    &columns,
                    &cards,
                    |card| card.0.to_owned(),
                    |card| card.1.to_owned(),
                )
                .text(|card: &(&str, &str)| card.0.to_owned())
                .reorder(true)
                .show(ui, |ui, card, _| {
                    ui.label(card.0);
                });
                moves.extend(
                    out.moved
                        .map(|moved| format!("{} {}", moved.key, moved.column)),
                );
            },
            Vec::new(),
        );
    harness.run();
    tap(&mut harness, pos2(390.0, 390.0));
    let from = middle(&harness, Role::Row, "apples");
    swipe(&mut harness, from, vec2(-120.0, 0.0), 0);
    assert!(harness.state().is_empty(), "a swipe moves no card");
    let scrolled = from.x - middle(&harness, Role::Row, "apples").x;
    assert!(scrolled > 90.0, "the board follows the finger: {scrolled}");
    harness.run();
    let plums = middle(&harness, Role::Row, "plums");
    swipe(&mut harness, plums, vec2(-160.0, 0.0), 60);
    assert_eq!(*harness.state(), ["plums one"]);
}

const FRUIT: [&str; 12] = [
    "Apples", "Pears", "Plums", "Figs", "Limes", "Dates", "Kiwis", "Melons", "Quinces", "Cherries",
    "Lemons", "Grapes",
];

// RC-DRAG-HANDLE-1.4
#[test]
fn a_swipe_over_a_list_whose_rows_drag_scrolls_it() {
    let mut harness = Harness::builder()
        .with_size(vec2(300.0, 400.0))
        .build_ui_state(
            |ui, moves: &mut usize| {
                let items: Vec<_> = FRUIT
                    .iter()
                    .map(|name| ListViewItem::new(*name, *name).into())
                    .collect();
                let out = ListView::new("fruit")
                    .max_height(200.0)
                    .reorder(Some(DragTrigger::Row))
                    .show(ui, &items, &mut BTreeSet::new(), |_, _| ());
                *moves += usize::from(out.moved.is_some());
            },
            0,
        );
    harness.run();
    tap(&mut harness, pos2(290.0, 390.0));
    let from = middle(&harness, Role::Row, "Figs");
    swipe(&mut harness, from, vec2(0.0, -90.0), 0);
    let scrolled = from.y - middle(&harness, Role::Row, "Figs").y;
    assert!(scrolled > 60.0, "the list follows the finger: {scrolled}");
    assert_eq!(*harness.state(), 0, "a swipe moves no row");
}

// RC-DRAG-HANDLE-1.4
#[test]
fn a_swipe_over_tabs_that_reorder_scrolls_the_strip() {
    let mut harness = Harness::builder()
        .with_size(vec2(300.0, 200.0))
        .build_ui_state(
            |ui, moves: &mut usize| {
                let tabs = FRUIT.map(|name| (name, name)).to_vec();
                let out = Tabs::new(&mut "Apples", tabs).reorder(true).show(ui);
                *moves += usize::from(out.moved.is_some());
            },
            0,
        );
    harness.run();
    tap(&mut harness, pos2(290.0, 190.0));
    let from = middle(&harness, Role::Tab, "Plums");
    swipe(&mut harness, from, vec2(-100.0, 0.0), 0);
    let scrolled = from.x - middle(&harness, Role::Tab, "Plums").x;
    assert!(scrolled > 70.0, "the strip follows the finger: {scrolled}");
    assert_eq!(*harness.state(), 0, "a swipe moves no tab");
}

// RC-CHART-14.2: a finger that moves down over a linked chart's axis or cursor scrolls the page; one
// that moves across carries the cursor.
#[cfg(feature = "charts")]
#[test]
fn a_swipe_over_a_linked_charts_axis_or_cursor_scrolls_the_page() {
    #[derive(Default)]
    struct Page {
        offset: f32,
        cursors: Vec<f64>,
    }
    let page = || {
        let mut harness = Harness::builder()
            .with_size(vec2(500.0, 300.0))
            .build_ui_state(
                |ui, page: &mut Page| {
                    let scrolled = egui::ScrollArea::vertical().show(ui, |ui| {
                        let samples = (0..=100).map(|x| (f64::from(x), f64::from(x % 5)));
                        let chart = LinkedLineChart::new("l", "Capture")
                            .show_readings(false)
                            .channel(LinkedChannel::new("a", "Alpha", samples))
                            .show(ui);
                        page.cursors = chart.cursors.iter().map(ChartCursor::value).collect();
                        ui.add_space(1000.0);
                    });
                    page.offset = scrolled.state.clamped_offset().y;
                },
                Page::default(),
            );
        harness.run_steps(3);
        harness
    };
    let axis = |harness: &Harness<'_, Page>| {
        let plot = harness.rect_of(Role::Pane, "Alpha plot");
        plot.left_center() - vec2(8.0, 0.0)
    };
    let cursor = |harness: &Harness<'_, Page>| middle(harness, Role::Slider, "Cursor A");

    let mut harness = page();
    let from = axis(&harness);
    swipe(&mut harness, from, vec2(0.0, -80.0), 0);
    assert!(harness.state().offset > 60.0, "{}", harness.state().offset);

    let mut harness = page();
    let (from, before) = (cursor(&harness), harness.state().cursors.clone());
    swipe(&mut harness, from, vec2(4.0, -80.0), 0);
    assert!(harness.state().offset > 60.0, "{}", harness.state().offset);
    assert_eq!(harness.state().cursors, before);

    let mut harness = page();
    let from = cursor(&harness);
    swipe(&mut harness, from, vec2(60.0, 4.0), 0);
    assert!(harness.state().offset.abs() < 1.0);
    assert!(harness.state().cursors[0] > before[0]);
}

/// How far a finger that swipes 90 points up from the middle of `text` moves it.
#[cfg(feature = "conversation")]
fn swiped<S>(harness: &mut Harness<'_, S>, role: Role, text: &str) -> f32 {
    harness.run_steps(6);
    tap(harness, pos2(299.0, 399.0));
    let from = middle(harness, role, text);
    swipe(harness, from, vec2(0.0, -90.0), 0);
    from.y - middle(harness, role, text).y
}

// RC-MARKDOWN-2.20: a finger that swipes over Markdown text scrolls what is behind it.
#[cfg(feature = "conversation")]
#[test]
fn a_swipe_over_markdown_scrolls_the_page() {
    let text: String = (0..60).fold(String::new(), |text, n| text + &format!("Line {n}\n\n"));
    let mut harness = Harness::builder()
        .with_size(vec2(300.0, 400.0))
        .build_ui(move |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                rusty_components::Markdown::new("doc", &text).show(ui);
            });
        });
    let moved = swiped(&mut harness, Role::Label, "Line 7");
    assert!(moved > 60.0, "the text follows the finger: {moved}");
}

// RC-MARKDOWN-2.20: so does one over an answer in a chat.
#[cfg(feature = "conversation")]
#[test]
fn a_swipe_over_an_answer_scrolls_the_chat() {
    use rusty_components::{
        Chat, ChatMessageData, ChatPart, ChatParticipant, ChatPreset, ChatTextPart,
    };
    let messages: Vec<ChatMessageData> = (0..40)
        .map(|n| {
            let text = ChatTextPart {
                text: format!("Answer {n}"),
                ..ChatTextPart::default()
            };
            let at = "2026-03-02T09:40:00Z";
            ChatMessageData::new(format!("m{n}"), Some("bot"), at, vec![ChatPart::Text(text)])
        })
        .collect();
    let people = [
        ChatParticipant::new("me", "Sam"),
        ChatParticipant::assistant("bot", "Planner"),
    ];
    let mut harness = Harness::builder()
        .with_size(vec2(300.0, 400.0))
        .build_ui(move |ui| {
            Chat::new("chat", &messages, &people, "me")
                .preset(ChatPreset::Assistant)
                .height(380.0)
                .show(ui);
        });
    harness.run_steps(6);
    tap(&mut harness, pos2(299.0, 399.0));
    let from = middle(&harness, Role::Label, "Answer 39");
    swipe(&mut harness, from, vec2(0.0, 80.0), 0);
    let moved = harness.rect_of(Role::Label, "Answer 39").center().y - from.y;
    assert!(moved > 50.0, "the transcript follows the finger: {moved}");
}
