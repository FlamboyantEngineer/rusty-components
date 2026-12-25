//! What comes back after the app is closed and opened again: egui's memory is written as eframe
//! writes it, and read into a new context. The `verify` gate runs these with `persistence`.

use egui::{Key, Role, vec2};
use egui_kittest::Harness;
use rusty_components::{
    DockPane, DockPanel, DockPosition, DockState, Pane, SplitState, SplitView, Tour, TourStep,
};

use super::support::Drive as _;

/// The shown dock state of a panel of two panes.
fn dock(ui: &mut egui::Ui, persist: bool) -> DockState {
    DockPanel::new("restart-dock", "Details")
        .position(DockPosition::End)
        .pane(DockPane::new("a", "Notes"))
        .pane(DockPane::new("b", "Links"))
        .persist(persist)
        .show(ui, |pane| {
            pane.content(|ui| {
                ui.label("Content");
            });
        })
        .state
}

/// The shown sizes of a split of two panes.
fn split(ui: &mut egui::Ui, persist: bool) -> SplitState {
    SplitView::new("restart-split")
        .persist(persist)
        .pane(
            Pane::percent("nav")
                .default_size(30.0)
                .min(10.0)
                .collapsible(true),
        )
        .pane(Pane::percent("main"))
        .show(ui, |ui, pane| {
            ui.label(pane);
        })
        .state
}

/// A window that shows `view` and keeps what it reports.
fn window<S: Default + 'static>(
    view: impl Fn(&mut egui::Ui) -> S + 'static,
) -> Harness<'static, S> {
    Harness::builder()
        .with_size(vec2(900.0, 400.0))
        .build_ui_state(move |ui, state: &mut S| *state = view(ui), S::default())
}

// RC-DOCK-PANEL-3.5: with `persist(true)` the chosen pane and the dragged size come back after a
// restart; without it the panel starts from its defaults.
#[test]
fn a_dock_panel_comes_back_when_asked() {
    for persist in [true, false] {
        let view = move |ui: &mut egui::Ui| Some(dock(ui, persist));
        let mut first = window(view);
        first.run();
        let start = first.state().clone();
        first.click(Role::Tab, "Links").run();
        first.focus(Role::Splitter, "Resize Details").run();
        first.press(Key::ArrowLeft).run();
        let left = first.state().clone();
        let (Some(from), Some(to)) = (&start, &left) else {
            panic!("the panel reports its state");
        };
        assert_eq!(to.selected.as_deref(), Some("b"));
        assert!(to.size > from.size, "{from:?} {to:?}");

        let saved = first
            .ctx
            .data(serde_json::to_string)
            .expect("the memory is written");
        let mut again = window(view);
        again
            .ctx
            .data_mut(|data| *data = serde_json::from_str(&saved).expect("the memory is read"));
        again.run();
        let expected = if persist { &left } else { &start };
        assert_eq!(again.state(), expected, "persist({persist})");
    }
}

// RC-SPLIT-2.3: with `persist(true)` the sizes come back after a restart; without it the split
// starts from its defaults.
#[test]
fn a_split_comes_back_when_asked() {
    for persist in [true, false] {
        let view = move |ui: &mut egui::Ui| split(ui, persist);
        let mut first = window(view);
        first.run();
        let start = first.state().clone();
        first.focus(Role::Splitter, "Resize nav and main").run();
        first.press(Key::ArrowRight).run();
        let left = first.state().clone();
        assert_ne!(left.sizes, start.sizes);

        let saved = first
            .ctx
            .data(serde_json::to_string)
            .expect("the memory is written");
        let mut again = window(view);
        again
            .ctx
            .data_mut(|data| *data = serde_json::from_str(&saved).expect("the memory is read"));
        again.run();
        let expected = if persist { &left } else { &start };
        assert_eq!(again.state(), expected, "persist({persist})");
    }
}

// RC-TOUR-3.1: a tour skipped under a persist key stays completed after a restart, and only under
// that key.
#[test]
fn a_finished_tour_stays_finished() {
    let steps = [TourStep::new("Welcome", "A first look")];
    let mut first = Harness::builder()
        .with_size(vec2(900.0, 400.0))
        .build_ui_state(
            move |ui, open: &mut bool| {
                let _ = Tour::new("restart-tour", &steps).persist_key("intro").show(
                    ui.ctx(),
                    open,
                    &mut 0,
                );
            },
            true,
        );
    first.run_steps(6);
    assert!(!Tour::completed(&first.ctx, "intro"));
    first.press(Key::Escape).run_steps(3);
    let saved = first
        .ctx
        .data(serde_json::to_string)
        .expect("the memory is written");
    let again = egui::Context::default();
    again.data_mut(|data| *data = serde_json::from_str(&saved).expect("the memory is read"));
    assert!(Tour::completed(&again, "intro"));
    assert!(!Tour::completed(&again, "another tour"));
}
