//! Behaviour of the comment composer, driven by role and label with keys and clicks as a user
//! would.

use egui::{Key, Modifiers, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{Button, CommentComposer, MentionCandidate, MentionSearch, Submission};

use super::support::{Drive as _, names_of};

/// A host of one composer that saves at once, or later while `slow`.
#[derive(Default)]
struct Host {
    submitted: Vec<String>,
    cancels: u32,
    submission: Submission,
    slow: bool,
    disabled: bool,
    cancellable: bool,
    on_focus: bool,
    mentions: bool,
    queries: Vec<String>,
    draft: String,
}

fn people(query: &str) -> MentionSearch {
    let lower = query.to_lowercase();
    MentionSearch::Ready(
        [
            MentionCandidate::new("1", "Ana Lopez").description("Designer"),
            MentionCandidate::new("2", "Ben Okafor"),
            MentionCandidate::new("t", "Team").kind("group").count(4),
        ]
        .into_iter()
        .filter(|c| c.name.to_lowercase().starts_with(&lower))
        .collect(),
    )
}

fn harness(host: Host) -> Harness<'static, Host> {
    Harness::new_ui_state(
        |ui, host: &mut Host| {
            let mut queries = Vec::new();
            let mut search = |query: &str| {
                queries.push(query.to_owned());
                people(query)
            };
            let mut composer = CommentComposer::new("reply")
                .label("Reply")
                .submission(host.submission)
                .enabled(!host.disabled)
                .cancellable(host.cancellable)
                .actions_on_focus(host.on_focus)
                .width(360.0);
            if host.mentions {
                composer = composer.mentions(&mut search);
            }
            let response = composer.show(ui);
            host.draft.clone_from(&response.draft);
            host.queries.extend(queries);
            if response.cancelled {
                host.cancels += 1;
            }
            if let Some(text) = response.submitted {
                host.submitted.push(text);
                if host.slow {
                    host.submission = Submission::Pending;
                }
            }
            ui.add(Button::new("Elsewhere"));
        },
        host,
    )
}

fn type_reply(harness: &mut Harness<'_, Host>, text: &str) {
    let field = harness.get_by_role_and_label(Role::MultilineTextInput, "Reply");
    field.focus();
    harness.run();
    harness
        .type_in(Role::MultilineTextInput, "Reply", text)
        .run();
}

// RC-COMMENT-COMPOSER-1.1, 1.2: the text box is named by its label, submit is disabled while the
// draft is blank, and Ctrl+Enter submits the whole draft once and clears it.
#[test]
fn ctrl_enter_submits_and_clears() {
    let mut harness = harness(Host::default());
    harness.run();
    let submit = harness.get_by_role_and_label(Role::Button, "Comment");
    assert!(submit.accesskit_node().is_disabled());
    type_reply(&mut harness, " Looks good ");
    assert!(!harness.is_disabled(Role::Button, "Comment"));
    harness.press_with(Modifiers::COMMAND, Key::Enter).run();
    assert_eq!(harness.state().submitted, vec![" Looks good ".to_owned()]);
    assert_eq!(harness.state().draft, "");
    // Enter alone breaks the line.
    type_reply(&mut harness, "one");
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().submitted.len(), 1);
}

// RC-COMMENT-COMPOSER-1.3: a pending submit spins and refuses another; a failure keeps the draft
// and shows the alert, which an edit clears.
#[test]
fn pending_and_failed_submits_keep_the_draft() {
    let mut harness = harness(Host {
        slow: true,
        ..Host::default()
    });
    harness.run();
    type_reply(&mut harness, "Draft");
    harness.click(Role::Button, "Comment");
    // The pending button spins, so the frames never settle.
    harness.run_steps(3);
    assert_eq!(harness.state().submitted.len(), 1);
    harness
        .press_with(Modifiers::COMMAND, Key::Enter)
        .run_steps(2);
    assert_eq!(
        harness.state().submitted.len(),
        1,
        "no second submit while pending"
    );
    assert_eq!(harness.state().draft, "Draft");
    harness.state_mut().submission = Submission::Failed;
    harness.run();
    harness.run();
    assert_eq!(harness.state().draft, "Draft");
    assert!(
        harness
            .query_by_label_contains("could not be completed")
            .is_some()
    );
    harness.state_mut().submission = Submission::Idle;
    harness.state_mut().slow = false;
    type_reply(&mut harness, "!");
    assert!(
        harness
            .query_by_label_contains("could not be completed")
            .is_none()
    );
    harness.press_with(Modifiers::COMMAND, Key::Enter).run();
    harness.run();
    assert_eq!(harness.state().draft, "");
}

// RC-COMMENT-COMPOSER-1.4, 1.6: Escape clears a draft and cancels; disabled refuses everything.
#[test]
fn escape_cancels_and_disabled_refuses() {
    let mut harness = harness(Host::default());
    harness.run();
    assert!(!harness.shows_label("Cancel"));
    type_reply(&mut harness, "Gone soon");
    assert!(harness.shows_label("Cancel"));
    harness.press(Key::Escape).run();
    assert_eq!(harness.state().draft, "");
    assert_eq!(harness.state().cancels, 1);
    assert!(harness.has_focus(Role::MultilineTextInput, "Reply"));

    let mut disabled = self::harness(Host {
        disabled: true,
        cancellable: true,
        ..Host::default()
    });
    disabled.run();
    assert!(!disabled.shows_label("Cancel"));
    assert!(disabled.is_disabled(Role::Button, "Comment"));
}

// RC-COMMENT-COMPOSER-1.8: with actions on focus, the buttons show only while focus is inside.
#[test]
fn actions_show_on_focus() {
    let mut harness = harness(Host {
        on_focus: true,
        cancellable: true,
        ..Host::default()
    });
    harness.run();
    assert!(!harness.shows_label("Comment"));
    harness.focus(Role::MultilineTextInput, "Reply").run();
    harness.run();
    assert!(harness.shows_label("Comment"));
    assert!(harness.shows_label("Cancel"));
    harness.click(Role::Button, "Cancel").run();
    harness.run();
    assert!(!harness.shows_label("Comment"));
}

// RC-COMMENT-COMPOSER-2.1, 2.2, 2.3: `@` asks the search, Enter inserts the active person as a
// token and a space, and Backspace after the pill removes it whole.
#[test]
fn mentions_insert_tokens_and_remove_whole() {
    let mut harness = harness(Host {
        mentions: true,
        ..Host::default()
    });
    harness.run();
    type_reply(&mut harness, "Hi @an");
    harness.run();
    assert!(harness.state().queries.iter().any(|q| q == "an"));
    assert!(harness.query_by_label_contains("Ana Lopez").is_some());
    harness.press(Key::Enter).run();
    harness.run();
    assert_eq!(harness.state().draft, "Hi @[Ana Lopez](1) ");
    // Backspace takes the space, then the whole pill.
    harness.press(Key::Backspace).run();
    harness.press(Key::Backspace).run();
    harness.run();
    assert_eq!(harness.state().draft, "Hi ");
}

// RC-COMMENT-COMPOSER-2.2: Enter on a suggestion and what is typed before the next frame land in
// order: the pill, then the text.
#[test]
fn typing_after_a_choice_follows_the_pill() {
    let mut harness = harness(Host {
        mentions: true,
        ..Host::default()
    });
    harness.run();
    type_reply(&mut harness, "Hi @an");
    harness.run();
    for pressed in [true, false] {
        harness.event(egui::Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
    }
    harness.event(egui::Event::Text("now".to_owned()));
    harness.run();
    assert_eq!(harness.state().draft, "Hi @[Ana Lopez](1) now");
}

// RC-COMMENT-COMPOSER-2.2: arrows wrap through the suggestions and Escape closes the list.
#[test]
fn arrows_wrap_and_escape_closes_the_list() {
    let mut harness = harness(Host {
        mentions: true,
        ..Host::default()
    });
    harness.run();
    type_reply(&mut harness, "@");
    harness.run();
    assert!(harness.query_by_label_contains("Team").is_some());
    harness.press(Key::ArrowUp).run();
    harness.press(Key::Enter).run();
    harness.run();
    assert_eq!(harness.state().draft, "@group[Team](t) ");
    type_reply(&mut harness, "@b");
    assert!(harness.query_by_label_contains("Ben Okafor").is_some());
    harness.press(Key::Escape).run();
    harness.run();
    assert!(harness.query_by_label_contains("Ben Okafor").is_none());
    assert_eq!(
        harness.state().cancels,
        0,
        "the first Escape only closes the list"
    );
}

/// A composer over `draft`, which holds mention tokens, focused with the caret at its start.
fn drafted(draft: &str) -> Harness<'static, String> {
    let mut harness = Harness::new_ui_state(
        |ui, draft: &mut String| {
            let mut search = people;
            let _ = CommentComposer::new("reply")
                .label("Reply")
                .value(draft)
                .mentions(&mut search)
                .show(ui);
        },
        draft.to_owned(),
    );
    harness.run();
    harness.focus(Role::MultilineTextInput, "Reply").run();
    harness.press_with(Modifiers::COMMAND, Key::Home).run();
    harness
}

// RC-COMMENT-COMPOSER-2.2: text typed before a mention moves the pill, whatever letters its name
// holds.
#[test]
fn typing_before_an_accented_mention_keeps_it() {
    let mut harness = drafted("@[José](1) hi");
    harness.event(egui::Event::Text("x".to_owned()));
    harness.run();
    assert_eq!(harness.state(), "x@[José](1) hi");
}

// RC-COMMENT-COMPOSER-2.2: text in a script of several bytes a letter may replace a whole draft
// that holds a mention.
#[test]
fn a_paste_over_a_draft_with_a_mention_replaces_it() {
    let mut harness = drafted("Hi @[Ana](1)");
    harness.press_with(Modifiers::COMMAND, Key::A).run();
    harness.event(egui::Event::Paste("Καλημέρα".to_owned()));
    harness.run();
    assert_eq!(harness.state(), "Καλημέρα");
}

/// A composer whose mention search always gives `answer`.
fn answering(answer: MentionSearch) -> Harness<'static, (String, u32)> {
    Harness::new_ui_state(
        move |ui, state: &mut (String, u32)| {
            let mut search = |_: &str| answer.clone();
            let shown = CommentComposer::new("reply")
                .label("Reply")
                .width(360.0)
                .mentions(&mut search)
                .show(ui);
            state.0 = shown.draft;
            state.1 += u32::from(shown.cancelled);
        },
        (String::new(), 0),
    )
}

// RC-COMMENT-COMPOSER-2.2: Escape closes a list that shows only a message (loading, failed, no
// results) and keeps the draft; a second Escape cancels.
#[test]
fn escape_closes_a_list_without_options() {
    for (answer, message) in [
        (MentionSearch::Loading, "Loading"),
        (MentionSearch::Failed, "The action could not be completed."),
        (MentionSearch::Ready(Vec::new()), "No results"),
    ] {
        let mut harness = answering(answer);
        harness.run_steps(2);
        harness
            .focus(Role::MultilineTextInput, "Reply")
            .run_steps(2);
        harness
            .type_in(Role::MultilineTextInput, "Reply", "Long careful answer @an")
            .run_steps(4);
        assert!(
            harness.query_by_label_contains(message).is_some(),
            "{message}"
        );
        harness.press(Key::Escape).run_steps(4);
        assert_eq!(harness.state().0, "Long careful answer @an", "{message}");
        assert_eq!(harness.state().1, 0);
        assert!(
            harness.query_by_label_contains(message).is_none(),
            "{message}"
        );
        harness.press(Key::Escape).run_steps(4);
        assert_eq!(harness.state(), &(String::new(), 1), "{message}");
    }
}

// RC-COMMENT-COMPOSER-1.2: a composition cut short by focus leaving holds no key back afterwards.
#[test]
fn a_composition_ends_when_focus_leaves() {
    let mut harness = harness(Host::default());
    harness.run();
    type_reply(&mut harness, "x");
    harness.event(egui::Event::Ime(egui::ImeEvent::Preedit {
        text: "k".into(),
        active_range_chars: None,
    }));
    harness.run_steps(2);
    harness.focus(Role::Button, "Elsewhere").run_steps(2);
    harness.event(egui::Event::Ime(egui::ImeEvent::Preedit {
        text: String::new(),
        active_range_chars: None,
    }));
    harness.run_steps(2);
    harness
        .focus(Role::MultilineTextInput, "Reply")
        .run_steps(2);
    harness
        .press_with(Modifiers::COMMAND, Key::Enter)
        .run_steps(2);
    assert_eq!(harness.state().submitted.len(), 1);
}

// RC-COMMENT-COMPOSER-1.7: `auto_focus` focuses the text box each time the composer comes back.
#[test]
fn auto_focus_works_each_time_it_shows() {
    let mut harness = Harness::new_ui_state(
        |ui, shown: &mut bool| {
            if *shown {
                CommentComposer::new("reply")
                    .label("Reply")
                    .auto_focus(true)
                    .show(ui);
            }
        },
        true,
    );
    for _ in 0..2 {
        *harness.state_mut() = true;
        harness.run();
        assert!(harness.has_focus(Role::MultilineTextInput, "Reply"));
        *harness.state_mut() = false;
        harness.run();
    }
}

// RC-COMMENT-COMPOSER-1.2: the button names the keys of the platform, and Control+Enter and
// Command+Enter both send on a Mac.
#[test]
fn the_submit_keys_follow_the_platform() {
    for (os, sends) in [
        (
            egui::os::OperatingSystem::Mac,
            vec![Modifiers::CTRL, Modifiers::MAC_CMD | Modifiers::COMMAND],
        ),
        (
            egui::os::OperatingSystem::Windows,
            vec![Modifiers::CTRL | Modifiers::COMMAND],
        ),
    ] {
        for modifiers in sends {
            let mut harness = harness(Host::default());
            harness.ctx.set_os(os);
            type_reply(&mut harness, "hello");
            let shown = harness
                .get_by_role_and_label(Role::Button, "Comment")
                .accesskit_node()
                .data()
                .keyboard_shortcut()
                .map(str::to_owned);
            let submit = egui::KeyboardShortcut::new(Modifiers::COMMAND, Key::Enter);
            let keys = harness.ctx.format_shortcut(&submit);
            assert_eq!(keys.contains("Ctrl"), !os.is_mac());
            assert_eq!(shown, Some(keys));
            harness.press_with(modifiers, Key::Enter).run();
            assert_eq!(harness.state().submitted, ["hello"], "{os:?} {modifiers:?}");
        }
    }
}

fn key_event(key: Key, repeat: bool, modifiers: Modifiers) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat,
        modifiers,
    }
}

// RC-COMMENT-COMPOSER-1.2: a held chord submits once: its repeats leave what is typed after it.
#[test]
fn a_held_chord_submits_once() {
    let mut harness = harness(Host::default());
    harness.run();
    type_reply(&mut harness, "one");
    harness.event(key_event(Key::Enter, false, Modifiers::COMMAND));
    harness.run_steps(3);
    type_reply(&mut harness, "two");
    harness.event(key_event(Key::Enter, true, Modifiers::COMMAND));
    harness.run_steps(3);
    assert_eq!(harness.state().submitted, ["one"]);
    assert_eq!(harness.state().draft, "two");
}

// RC-COMMENT-COMPOSER-2.2: Tab inserts the active option as Enter does and keeps focus in the
// text box, also the frame after the list opened.
#[test]
fn tab_chooses_a_mention() {
    let mut harness = harness(Host {
        mentions: true,
        ..Host::default()
    });
    harness.run();
    type_reply(&mut harness, "Hello ");
    harness
        .type_in(Role::MultilineTextInput, "Reply", "@An")
        .step();
    harness.press(Key::Tab).run();
    assert_eq!(harness.state().draft, "Hello @[Ana Lopez](1) ");
    harness.event(egui::Event::Text("ok".to_owned()));
    harness.run();
    assert_eq!(harness.state().draft, "Hello @[Ana Lopez](1) ok");
}

// RC-COMMENT-COMPOSER-2.2: Tab leaves a list that offers nothing, and never breaks the line.
#[test]
fn tab_leaves_a_list_without_options() {
    let mut harness = answering(MentionSearch::Loading);
    harness.run_steps(3);
    let field = harness.get_by_role(Role::MultilineTextInput);
    field.focus();
    harness.run_steps(2);
    harness
        .get_by_role(Role::MultilineTextInput)
        .type_text("@An");
    harness.run_steps(2);
    harness.press(Key::Tab).run_steps(3);
    assert_eq!(harness.state().0, "@An");
    assert!(!harness.get_by_role(Role::MultilineTextInput).is_focused());
}

// RC-COMMENT-COMPOSER-1.5: an emptied draft leaves nothing behind, unless the composer starts
// with a text of its own, which the emptied draft must not bring back.
#[test]
fn an_emptied_draft_leaves_nothing_behind() {
    for (default, kept) in [("", None), ("Hello", Some(String::new()))] {
        let mut harness = Harness::new_ui_state(
            move |ui, id: &mut egui::Id| {
                *id = ui
                    .make_persistent_id(egui::IdSalt::new("reply"))
                    .with("draft");
                CommentComposer::new("reply")
                    .label("Reply")
                    .default_value(default)
                    .show(ui);
            },
            egui::Id::NULL,
        );
        harness.run();
        harness.focus(Role::MultilineTextInput, "Reply").run();
        harness.event(egui::Event::Text("x".to_owned()));
        harness.run();
        let id = *harness.state();
        let stored =
            |harness: &Harness<'_, egui::Id>| harness.ctx.data(|data| data.get_temp::<String>(id));
        assert!(stored(&harness).is_some_and(|draft| draft.contains('x')));
        harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
        harness.press(Key::Backspace).run();
        assert_eq!(stored(&harness), kept, "{default:?}");
    }
}

// RC-COMMENT-COMPOSER-2.4: suggestions are told apart by kind and id, a group's count follows its
// description after a middle dot, another kind writes `@kind[Name](id)`, and a candidate that
// cannot be written is left out.
#[test]
fn rc_comment_composer_2_4_kinds_of_mentions() {
    let mut harness = answering(MentionSearch::Ready(vec![
        MentionCandidate::new("1", "Ana Lopez"),
        MentionCandidate::new("1", "Ana crew")
            .kind("group")
            .description("Walkers")
            .count(4),
        MentionCandidate::new("2", "Zed").kind("Bad"),
    ]));
    harness.run_steps(2);
    harness.get_by_role(Role::MultilineTextInput).focus();
    harness.run_steps(2);
    harness.get_by_role(Role::MultilineTextInput).type_text("@");
    harness.run_steps(3);
    let options: Vec<String> = names_of(&harness, Role::ListBoxOption);
    assert_eq!(
        options.len(),
        2,
        "the same id of two kinds, and no Zed: {options:?}"
    );
    assert!(options.iter().all(|option| !option.contains("Zed")));
    harness.get_by_label_contains("Walkers \u{b7} 4 members");
    harness.press(Key::ArrowDown).run_steps(2);
    harness.press(Key::Enter).run_steps(3);
    assert_eq!(harness.state().0, "@group[Ana crew](1) ");
}

// RC-COMMENT-COMPOSER-2.2: Shift+Tab leaves an open list for the control before the text box, and
// picks nothing.
#[test]
fn shift_tab_goes_back_from_an_open_list() {
    let mut harness = Harness::new_ui_state(
        |ui, draft: &mut String| {
            ui.add(Button::new("Before"));
            let mut search = people;
            let response = CommentComposer::new("reply")
                .label("Reply")
                .mentions(&mut search)
                .show(ui);
            draft.clone_from(&response.draft);
        },
        String::new(),
    );
    harness.run();
    harness
        .focus(Role::MultilineTextInput, "Reply")
        .run_steps(3);
    harness.event(egui::Event::Text("@".to_owned()));
    harness.run_steps(4);
    assert!(harness.query_all_by_role(Role::ListBoxOption).count() > 0);
    harness.press_with(Modifiers::SHIFT, Key::Tab).run_steps(6);
    assert!(harness.has_focus(Role::Button, "Before"));
    assert_eq!(harness.state(), "@");
    assert_eq!(harness.query_all_by_role(Role::ListBoxOption).count(), 0);
}

// RC-COMMENT-COMPOSER-1.1: the text box keeps its border while it has focus, without the focus
// color or ring, plain or with mentions.
#[test]
fn rc_comment_composer_1_1_no_focus_frame() {
    for mentions in [false, true] {
        let mut harness = harness(Host {
            mentions,
            ..Host::default()
        });
        type_reply(&mut harness, "Hello");
        assert!(harness.has_focus(Role::MultilineTextInput, "Reply"));
        let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
        let field = harness.rect_of(Role::MultilineTextInput, "Reply");
        let frames: Vec<_> = crate::drawing::painted_rects(&harness.output().shapes)
            .into_iter()
            .filter(|frame| frame.rect.contains_rect(field) && frame.stroke.width > 0.0)
            .collect();
        assert!(
            frames
                .iter()
                .any(|frame| frame.stroke.color == theme.tokens.field_border.color()),
            "the rest border: {frames:?}"
        );
        assert!(
            frames
                .iter()
                .all(|frame| frame.stroke.color != theme.focus()),
            "no focus color or ring: {frames:?}"
        );
    }
}
