//! The dock panel's separator and flush panes (specs/DOCK-PANEL.md).

use egui::{Event, Modifiers, PointerButton, Pos2, Rect, Role, Sense, Ui, vec2};
use egui_kittest::{Harness, kittest::Queryable as _};
use rusty_components::{Button, DockPane, DockPanel, DockPosition, Theme, Tone};

// RC-DOCK-PANEL-1.2, RC-DOCK-PANEL-1.3, RC-TABS-1.7: only the marked pane's nonzero
// count has the chosen fill, even when another pane is active or the dock collapses.
#[test]
fn a_highlighted_count_follows_its_pane_to_the_rail() {
    let mut harness = Harness::builder()
        .with_size(vec2(900.0, 500.0))
        .build_ui_state(
            |ui, count: &mut u32| {
                DockPanel::new("counts", "Details")
                    .pane(DockPane::new("notes", "Notes").count(2))
                    .pane(
                        DockPane::new("tasks", "Tasks")
                            .count(*count)
                            .count_tone(Tone::Warning),
                    )
                    .show(ui, |_| {});
            },
            1,
        );
    harness.run();
    let fill = Tone::Warning.fill(&Theme::of_ctx(&harness.ctx));
    let highlights = |h: &Harness<'_, u32>| {
        h.output()
            .shapes
            .iter()
            .filter_map(|clipped| {
                if let egui::Shape::Rect(rect) = &clipped.shape {
                    return (rect.fill == fill).then_some(rect.rect);
                }
                None
            })
            .collect::<Vec<_>>()
    };
    for role in [Role::Tab, Role::Button] {
        let tasks = harness.get_by_role_and_label(role, "Tasks").rect();
        let badges = highlights(&harness);
        assert_eq!(badges.len(), 1);
        assert!(tasks.contains_rect(badges[0]));
        if role == Role::Tab {
            harness
                .get_by_role_and_label(Role::Button, "Collapse Details")
                .click();
            harness.run();
        }
    }
    *harness.state_mut() = 0;
    harness.run();
    assert_eq!(highlights(&harness).len(), 0);
}

#[derive(Default)]
struct Frame {
    position: Option<DockPosition>,
    flush: bool,
    main_rect: Option<Rect>,
    panel: Option<Rect>,
    main_drags: usize,
    size: f32,
}

fn show(ui: &mut Ui, frame: &mut Frame) {
    let flush = frame.flush;
    let out = DockPanel::new("edges", "Details")
        .position(frame.position.unwrap_or(DockPosition::End))
        .pane(DockPane::new("properties", "Properties"))
        .show(ui, |pane| {
            let canvas = |ui: &mut Ui| {
                let _ = ui.add_sized(ui.available_size(), Button::new("Canvas"));
            };
            if flush {
                pane.content_flush(canvas);
            } else {
                pane.content(canvas);
            }
        });
    frame.size = out.state.size;
    frame.main_rect = Some(out.main_rect);
    frame.panel = Some(out.rect);
    let dragged = out.main(ui, |ui| {
        ui.interact(ui.max_rect(), ui.scope_id().with("main"), Sense::drag())
            .dragged()
    });
    frame.main_drags += usize::from(dragged);
}

fn harness(frame: Frame) -> Harness<'static, Frame> {
    let mut harness = Harness::builder()
        .with_size(vec2(900.0, 500.0))
        .build_ui_state(show, frame);
    harness.run();
    harness
}

fn send(harness: &mut Harness<'_, Frame>, event: Event) {
    harness.input_mut().events.push(event);
    harness.step();
}

fn press(harness: &mut Harness<'_, Frame>, pos: Pos2, pressed: bool) {
    send(
        harness,
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        },
    );
}

// RC-DOCK-PANEL-3.8: at every edge, the main content's rectangle stops where the separator starts.
#[test]
fn the_main_rect_leaves_the_separator_out() {
    for position in [DockPosition::Start, DockPosition::End, DockPosition::Bottom] {
        let harness = harness(Frame {
            position: Some(position),
            ..Frame::default()
        });
        let handle = harness
            .get_by_role_and_label(Role::Splitter, "Resize Details")
            .rect();
        let main = harness.state().main_rect.unwrap_or(Rect::NOTHING);
        assert!(
            !main.intersects(handle.shrink(0.01)),
            "{position:?}: the main rect {main:?} reaches the separator {handle:?}"
        );
        assert!(main.width() > 0.0 && main.height() > 0.0, "{position:?}");
    }
}

// RC-DOCK-PANEL-3.8: a drag that starts on the separator's half over the main side resizes the
// panel and never reaches the main content.
#[test]
fn a_drag_on_the_outer_half_resizes_the_panel() {
    let mut harness = harness(Frame::default());
    let before = harness.state().size;
    let handle = harness
        .get_by_role_and_label(Role::Splitter, "Resize Details")
        .rect();
    let from = Pos2::new(handle.min.x + 1.0, handle.center().y);
    send(&mut harness, Event::PointerMoved(from));
    press(&mut harness, from, true);
    for step in 1..=6 {
        send(
            &mut harness,
            Event::PointerMoved(from - vec2(10.0 * step as f32, 0.0)),
        );
    }
    press(&mut harness, from - vec2(60.0, 0.0), false);
    harness.run();
    assert_eq!(
        harness.state().main_drags,
        0,
        "the main content took the drag"
    );
    assert!(
        (harness.state().size - (before + 60.0)).abs() < 1.0,
        "the panel grew from {before} to {}",
        harness.state().size
    );
}

// RC-DOCK-PANEL-1.5: flush content fills the pane to its edges; ordinary content keeps 8 px.
#[test]
fn flush_content_fills_the_pane() {
    let padded = harness(Frame::default());
    let flush = harness(Frame {
        flush: true,
        ..Frame::default()
    });
    let canvas =
        |harness: &Harness<'_, Frame>| harness.get_by_role_and_label(Role::Button, "Canvas").rect();
    let panel = flush.state().panel.unwrap_or(Rect::NOTHING);
    let filled = canvas(&flush);
    assert!(
        (filled.left() - panel.left()).abs() < 1.0 && (filled.right() - panel.right()).abs() < 1.0,
        "flush content {filled:?} fills the panel {panel:?} across"
    );
    assert!(
        (filled.bottom() - panel.bottom()).abs() < 1.0,
        "flush content reaches the pane's bottom: {filled:?} in {panel:?}"
    );
    assert!(
        canvas(&padded).width() <= panel.width() - 16.0 + 0.5,
        "padded content keeps 8 px on each side"
    );
}

// RC-DOCK-PANEL-1.2: the header is a strip of small tabs, 30 px high with 16 px glyphs, and the
// toggle stands on its middle.
#[test]
fn the_header_is_a_strip_of_small_tabs() {
    let harness = harness(Frame::default());
    let panel = harness.state().panel.expect("the panel is drawn");
    let tab = harness
        .get_by_role_and_label(Role::Tab, "Properties")
        .rect();
    let toggle = harness.get_by_label("Collapse Details").rect();
    assert_eq!(tab.height(), 30.0);
    assert!((toggle.center().y - tab.center().y).abs() <= 0.5);
    let content = harness.get_by_label("Canvas").rect();
    assert!(
        content.top() < panel.top() + 48.0,
        "{content:?} in {panel:?}"
    );
}

// RC-DOCK-PANEL-3.8: a panel that fills its frame leaves a main area of no size, not a negative
// one.
#[test]
fn a_panel_as_large_as_its_frame_leaves_no_main() {
    for position in [DockPosition::Start, DockPosition::End, DockPosition::Bottom] {
        for side in [45.0, 200.0, 241.0] {
            let harness = Harness::builder()
                .with_size(vec2(900.0, 500.0))
                .build_ui_state(
                    move |ui, main: &mut Rect| {
                        let frame = Rect::from_min_size(ui.max_rect().min, vec2(side, side));
                        let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(frame));
                        *main = DockPanel::new("filled", "Details")
                            .position(position)
                            .collapse_below(0.0)
                            .overlay_below(0.0)
                            .pane(DockPane::new("properties", "Properties"))
                            .show(&mut inner, |_| {})
                            .main_rect;
                    },
                    Rect::NOTHING,
                );
            let main = harness.state();
            assert!(
                main.width() >= 0.0 && main.height() >= 0.0,
                "{position:?} {side} {main:?}"
            );
        }
    }
}
