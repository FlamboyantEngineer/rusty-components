//! What comes back after the app is closed and opened again: egui's memory is written as eframe
//! writes it, and read into a new context. The `verify` gate runs these with `persistence`.

use egui::{Key, Role, vec2};
use egui_kittest::{Harness, kittest::Queryable as _};
use rusty_components::{
    DockPane, DockPanel, DockPosition, DockState, Pane, SplitState, SplitView, Tour, TourStep,
};

use super::support::Drive as _;

fn restore_memory(first: &egui::Context, again: &egui::Context) {
    let saved = first
        .data(serde_json::to_string)
        .expect("the memory is written");
    again.data_mut(|data| *data = serde_json::from_str(&saved).expect("the memory is read"));
}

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

        let mut again = window(view);
        restore_memory(&first.ctx, &again.ctx);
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

        let mut again = window(view);
        restore_memory(&first.ctx, &again.ctx);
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
    let again = egui::Context::default();
    restore_memory(&first.ctx, &again);
    assert!(Tour::completed(&again, "intro"));
    assert!(!Tour::completed(&again, "another tour"));
}

// RC-CHAT-2.3: the message a draft replies to comes back with the draft after a restart, once the
// message is listed; a cancelled reply does not.
#[cfg(feature = "conversation")]
#[test]
fn a_reply_comes_back_with_its_draft() {
    use super::support::window_of;
    use rusty_components::{Chat, ChatMessageData, ChatParticipant, ChatPreset};

    let open = |loaded: bool| {
        window_of(vec2(700.0, 600.0), loaded, |ui, loaded: &mut bool| {
            let people = [
                ChatParticipant::new("me", "Sam Rivera"),
                ChatParticipant::new("ana", "Ana Lopez"),
            ];
            let text = super::chat::text("Meet at nine?");
            let message =
                ChatMessageData::new("1", Some("ana"), "2025-12-15T10:00:00Z", vec![text]);
            let messages = if *loaded { vec![message] } else { Vec::new() };
            Chat::new("restart", &messages, &people, "me")
                .preset(ChatPreset::Standard)
                .composer(true)
                .replies(true)
                .conversation("trip")
                .show(ui);
        })
    };
    let mut first = open(true);
    first.run_steps(4);
    first.get_by_label("Meet at nine?").hover();
    first.run_steps(4);
    first.click(Role::Button, "Reply").run_steps(4);
    assert!(first.shows_label("Replying to"));

    let mut again = open(false);
    restore_memory(&first.ctx, &again.ctx);
    again.run_steps(4);
    assert!(!again.shows_label("Replying to"), "its message is not here");
    *again.state_mut() = true;
    again.run_steps(4);
    assert!(again.shows_label("Replying to"));

    again.click(Role::Button, "Cancel reply").run_steps(4);
    let mut third = open(true);
    restore_memory(&again.ctx, &third.ctx);
    third.run_steps(4);
    assert!(!third.shows_label("Replying to"));
}

// RC-CHAT-2.3: a host that lists the message under another id in the next run still gets the reply
// back, on the last message of that author that says the same.
#[cfg(feature = "conversation")]
#[test]
fn a_reply_finds_its_message_under_another_id() {
    use super::support::window_of;
    use rusty_components::{Chat, ChatMessageData, ChatParticipant, ChatPreset};

    let open = |rows: &'static [(&'static str, &'static str, &'static str)]| {
        window_of(vec2(700.0, 600.0), (), move |ui, (): &mut ()| {
            let people = [
                ChatParticipant::new("me", "Sam Rivera"),
                ChatParticipant::new("ana", "Ana Lopez"),
            ];
            let row = |(id, author, said): &(&str, &str, &str)| {
                let text = super::chat::text(said);
                ChatMessageData::new(*id, Some(*author), "2025-12-15T10:00:00Z", vec![text])
            };
            let messages: Vec<_> = rows.iter().map(row).collect();
            Chat::new("restart-ids", &messages, &people, "me")
                .preset(ChatPreset::Standard)
                .composer(true)
                .replies(true)
                .conversation("trip")
                .show(ui);
        })
    };
    let mut first = open(&[("live-1", "ana", "Meet at **nine**?")]);
    first.run_steps(4);
    first.get_by_label("Meet at nine?").hover();
    first.run_steps(4);
    first.click(Role::Button, "Reply").run_steps(4);
    assert!(first.shows_label("Replying to"));

    let mut other = open(&[
        ("m0", "ana", "Meet at ten?"),
        ("m1", "me", "Meet at **nine**?"),
    ]);
    restore_memory(&first.ctx, &other.ctx);
    other.run_steps(4);
    assert!(
        !other.shows_label("Replying to"),
        "no message of Ana says it"
    );

    let mut again = open(&[
        ("m0", "ana", "Meet at **nine**?"),
        ("m1", "me", "Meet at **nine**?"),
    ]);
    restore_memory(&first.ctx, &again.ctx);
    again.run_steps(4);
    assert!(again.shows_label("Replying to"));
}

// RC-CHAT-QUESTION-2.10: what the reader chose and wrote in a card of questions comes back after a
// restart, for that conversation alone, and is gone once the card is settled.
#[cfg(feature = "conversation")]
#[test]
fn a_begun_answer_comes_back() {
    use super::support::window_of;
    use rusty_components::{
        ChatQuestion, ChatQuestionData, ChatQuestionItem, ChatQuestionOption, ChatQuestionStatus,
        QuestionSelection,
    };

    let open = |key: &'static str, status: ChatQuestionStatus| {
        window_of(vec2(700.0, 600.0), (), move |ui, (): &mut ()| {
            let card = ChatQuestionData {
                id: "q1".to_owned(),
                questions: vec![ChatQuestionItem {
                    options: vec![ChatQuestionOption::new("rye", "Rye")],
                    allows_other: true,
                    ..ChatQuestionItem::new("bread", "Which loaf?", QuestionSelection::Single)
                }],
                status,
                answers: Vec::new(),
            };
            ChatQuestion::new(&card)
                .answerable(true)
                .persist_key(key)
                .show(ui);
        })
    };
    let words = |window: &Harness<'_>| {
        let field = window.query_by_role(Role::MultilineTextInput);
        field.and_then(|field| field.value())
    };
    let mut first = open("trip", ChatQuestionStatus::Pending);
    first.run_steps(4);
    first.click(Role::RadioButton, "Other").run_steps(4);
    first
        .type_in(
            Role::MultilineTextInput,
            "Other answer",
            "The one with seeds",
        )
        .run_steps(4);

    let mut again = open("trip", ChatQuestionStatus::Pending);
    restore_memory(&first.ctx, &again.ctx);
    again.run_steps(4);
    assert_eq!(words(&again).as_deref(), Some("The one with seeds"));

    let mut other = open("work", ChatQuestionStatus::Pending);
    restore_memory(&again.ctx, &other.ctx);
    other.run_steps(4);
    assert_eq!(words(&other), None);

    let mut settled = open("trip", ChatQuestionStatus::Dismissed);
    restore_memory(&again.ctx, &settled.ctx);
    settled.run_steps(4);
    let mut after = open("trip", ChatQuestionStatus::Pending);
    restore_memory(&settled.ctx, &after.ctx);
    after.run_steps(4);
    assert_eq!(words(&after), None);
}
