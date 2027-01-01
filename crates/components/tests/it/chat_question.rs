//! Behaviour of a card of questions, driven by role and label as a user would.

use egui::{
    Key,
    accesskit::{Role, Toggled},
};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{
    ChatQuestion, ChatQuestionAnswer, ChatQuestionData, ChatQuestionItem, ChatQuestionOption,
    ChatQuestionStatus, QuestionRequest, QuestionSelection,
};

use super::support::{Drive as _, page_of, window, window_of};

struct Host {
    data: ChatQuestionData,
    answerable: bool,
    request: QuestionRequest,
    submitted: Vec<Vec<ChatQuestionAnswer>>,
    dismissed: usize,
    dismissible: bool,
}

fn loaves() -> ChatQuestionData {
    ChatQuestionData {
        id: "q1".to_owned(),
        questions: vec![
            ChatQuestionItem {
                header: Some("Bread".to_owned()),
                options: vec![
                    ChatQuestionOption::new("rye", "Rye").description("Dense and dark."),
                    ChatQuestionOption::new("wheat", "Wheat").recommended(true),
                    ChatQuestionOption::new("spelt", "Spelt"),
                ],
                allows_other: true,
                ..ChatQuestionItem::new("bread", "Which loaf?", QuestionSelection::Single)
            },
            ChatQuestionItem::new("when", "When should it be ready?", QuestionSelection::None),
        ],
        status: ChatQuestionStatus::Pending,
        answers: Vec::new(),
    }
}

fn harness(data: ChatQuestionData, answerable: bool) -> Harness<'static, Host> {
    window_of(
        egui::vec2(700.0, 800.0),
        Host {
            data,
            answerable,
            request: QuestionRequest::Idle,
            submitted: Vec::new(),
            dismissed: 0,
            dismissible: true,
        },
        |ui, host| {
            rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
            let data = host.data.clone();
            let response = ChatQuestion::new(&data)
                .answerable(host.answerable)
                .dismissible(host.dismissible)
                .request(host.request.clone())
                .show(ui);
            host.submitted.extend(response.submitted);
            if response.dismissed {
                host.dismissed += 1;
            }
        },
    )
}

/// A card the reader may answer, settled.
fn shown(data: ChatQuestionData) -> Harness<'static, Host> {
    let mut harness = harness(data, true);
    harness.run_steps(3);
    harness
}

fn chosen(harness: &Harness<'_, Host>, role: Role, label: &str) -> Option<Toggled> {
    harness.toggled(role, label)
}

#[test]
fn rc_chat_question_1_5_pressing_the_label_selects_its_row() {
    let mut harness = shown(loaves());
    let row = harness.rect_of(Role::RadioButton, "Spelt");
    // Press on the word itself, well away from both the centre and the mark.
    let pos = row.left_center() + egui::vec2(20.0, 0.0);
    harness.event(egui::Event::PointerMoved(pos));
    harness.run_steps(2);
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run_steps(2);
    }
    assert_eq!(
        chosen(&harness, Role::RadioButton, "Spelt"),
        Some(Toggled::True)
    );
}

// RC-CHAT-QUESTION-1.1, 1.2, 2.1, 2.2, 3.1, 3.2, 3.4: the card is named by its first question;
// one question shows at a time under tabs and a counter; Next waits for an answer; Submit sends
// one answer per question.
#[test]
fn answers_question_by_question() {
    let mut harness = shown(loaves());
    harness.get_by_role_and_label(Role::Group, "2 questions: Which loaf?");
    harness.get_by_role_and_label(Role::Tab, "Bread");
    harness.get_by_role_and_label(Role::Tab, "Question 2");
    harness.get_by_role_and_label(Role::Label, "Question 1 of 2");
    harness.get_by_role_and_label(Role::RadioGroup, "Which loaf?");
    harness.get_by_role_and_label(Role::RadioButton, "Wheat Recommended");
    assert!(!harness.shows(Role::Button, "Submit"));
    harness.click(Role::Button, "Next").run_steps(3);
    harness.get_by_role_and_label(Role::RadioGroup, "Which loaf?");
    harness.click(Role::RadioButton, "Rye").run_steps(3);
    assert_eq!(
        chosen(&harness, Role::RadioButton, "Rye"),
        Some(Toggled::True)
    );
    harness.click(Role::Button, "Next").run_steps(3);
    harness.get_by_role_and_label(Role::Label, "Question 2 of 2");
    harness
        .type_in(Role::TextInput, "When should it be ready?", "  Friday  ")
        .run_steps(2);
    harness.click(Role::Button, "Submit").run_steps(3);
    assert_eq!(
        harness.state().submitted,
        vec![vec![
            ChatQuestionAnswer {
                question_id: "bread".to_owned(),
                option_ids: vec!["rye".to_owned()],
                other_text: None,
            },
            ChatQuestionAnswer {
                question_id: "when".to_owned(),
                option_ids: Vec::new(),
                other_text: Some("Friday".to_owned()),
            },
        ]]
    );
}

// RC-CHAT-QUESTION-1.2, 1.5: the arrow keys walk the radios, choosing as they go, and wrap;
// Other's field follows once chosen and takes the reader's words.
#[test]
fn walks_radios_and_answers_other() {
    let mut harness = shown(loaves());
    harness.focus(Role::RadioButton, "Rye").run_steps(2);
    harness.press(Key::ArrowDown).run_steps(3);
    assert_eq!(
        chosen(&harness, Role::RadioButton, "Wheat Recommended"),
        Some(Toggled::True)
    );
    harness.press(Key::ArrowUp).run_steps(2);
    harness.press(Key::ArrowUp).run_steps(3);
    assert_eq!(
        chosen(&harness, Role::RadioButton, "Other"),
        Some(Toggled::True)
    );
    assert_eq!(
        chosen(&harness, Role::RadioButton, "Rye"),
        Some(Toggled::False)
    );
    harness
        .click(Role::MultilineTextInput, "Other answer")
        .run_steps(2);
    harness
        .type_in(Role::MultilineTextInput, "Other answer", "Oat")
        .run_steps(2);
    harness.click(Role::Tab, "Question 2").run_steps(3);
    harness.get_by_role_and_label(Role::TextInput, "When should it be ready?");
    let tab = harness.get_by_role_and_label(Role::Tab, "Bread");
    assert_eq!(tab.accesskit_node().data().description(), Some("Answered"));
}

// RC-CHAT-QUESTION-2.8, 2.9: a refused request shows why; a card without Submit is read-only.
#[test]
fn shows_refusals_and_read_only_cards() {
    let mut harness = harness(loaves(), true);
    harness.state_mut().request = QuestionRequest::Failed(None);
    harness.run_steps(3);
    harness.get_by_label("The answers could not be sent. Try again.");
    let mut read_only = self::harness(loaves(), false);
    read_only.run_steps(3);
    read_only.click(Role::RadioButton, "Rye").run_steps(3);
    assert_eq!(
        chosen(&read_only, Role::RadioButton, "Rye"),
        Some(Toggled::False)
    );
    read_only.get_by_role_and_label(Role::Button, "Next");
    read_only.click(Role::Button, "Dismiss").run_steps(2);
    assert_eq!(read_only.state().dismissed, 1);
}

// RC-CHAT-QUESTION-4.1, 4.2: an answered card sums up the answers; a dismissed one says so.
#[test]
fn sums_up_answers() {
    let mut data = loaves();
    data.status = ChatQuestionStatus::Answered;
    data.answers = vec![ChatQuestionAnswer {
        question_id: "bread".to_owned(),
        option_ids: vec!["rye".to_owned()],
        other_text: None,
    }];
    let mut harness = shown(data);
    harness.get_by_role_and_label(Role::ListItem, "Rye");
    harness.get_by_label("No answer");
    harness.state_mut().data.status = ChatQuestionStatus::Dismissed;
    harness.run_steps(3);
    harness.get_by_label("Dismissed");
    assert!(!harness.shows(Role::ListItem, "Rye"));
}

// RC-LAYOUT-4.1
#[test]
fn stands_in_its_place_from_the_first_frame() {
    super::first_frame::assert_stands_from_its_first_frame(
        "ChatQuestion",
        &mut harness(loaves(), true),
    );
}

fn type_answer(harness: &mut Harness<'_, Host>, name: &str, text: &str) {
    type_answer_in(harness, Role::TextInput, name, text);
}

fn type_answer_in(harness: &mut Harness<'_, Host>, role: Role, name: &str, text: &str) {
    harness.focus(role, name).run_steps(2);
    harness.type_in(role, name, text).run_steps(2);
}

// RC-CHAT-QUESTION-2.4, 2.5: Enter in an answer field goes on to the next question, submits from
// the last one, and shows what is missing in an empty one; an Enter that ends a composition stays
// with the input method.
#[test]
fn enter_goes_on_from_an_answer_field() {
    let mut data = loaves();
    data.questions.swap(0, 1);
    let mut harness = shown(data);
    let when = "When should it be ready?";
    harness.focus(Role::TextInput, when).run_steps(2);
    harness.press(Key::Enter).run_steps(3);
    harness.get_by_label_contains("A value is required.");
    type_answer(&mut harness, when, "Friday");
    harness.event(egui::Event::Ime(egui::ImeEvent::Preedit {
        text: "k".into(),
        active_range_chars: None,
    }));
    harness.press(Key::Enter).run_steps(3);
    harness.get_by_role_and_label(Role::Label, "Question 1 of 2");
    harness.event(egui::Event::Ime(egui::ImeEvent::Preedit {
        text: String::new(),
        active_range_chars: None,
    }));
    harness.run_steps(2);
    harness.press(Key::Enter).run_steps(3);
    harness.get_by_role_and_label(Role::Label, "Question 2 of 2");
    harness.click(Role::RadioButton, "Other").run_steps(3);
    type_answer_in(
        &mut harness,
        Role::MultilineTextInput,
        "Other answer",
        "Oat",
    );
    harness.press(Key::Enter).run_steps(3);
    let answers = harness.state().submitted.first().expect("submitted");
    assert_eq!(answers[0].other_text.as_deref(), Some("Friday"));
    assert_eq!(answers[1].other_text.as_deref(), Some("Oat"));
}

// RC-CHAT-QUESTION-1.5, 2.4: the Other answer is a text area: Shift+Enter starts a new line and
// the words keep it, while a plain Enter still goes on and submits.
#[test]
fn rc_chat_question_2_4_shift_enter_breaks_the_other_answer() {
    let mut harness = shown(loaves());
    harness.click(Role::RadioButton, "Other").run_steps(3);
    type_answer_in(
        &mut harness,
        Role::MultilineTextInput,
        "Other answer",
        "Oat",
    );
    harness
        .press_with(egui::Modifiers::SHIFT, Key::Enter)
        .run_steps(2);
    harness
        .type_in(Role::MultilineTextInput, "Other answer", "Spelt")
        .run_steps(2);
    harness.get_by_role_and_label(Role::Label, "Question 1 of 2");
    let field = harness.get_by_role_and_label(Role::MultilineTextInput, "Other answer");
    assert_eq!(
        field.accesskit_node().value().as_deref(),
        Some("Oat\nSpelt")
    );
    harness.press(Key::Enter).run_steps(3);
    harness.get_by_role_and_label(Role::Label, "Question 2 of 2");
    let field = harness.get_by_role_and_label(Role::TextInput, "When should it be ready?");
    assert_eq!(field.accesskit_node().value().unwrap_or_default(), "");
}

// RC-CHAT-QUESTION-1.7: a card in a panel dragged closed draws at every narrow width.
#[test]
fn narrow_widths_draw() {
    for width in [0.0, 1.0, 4.0, 10.0, 16.0, 24.0, 32.0, 40.0, 45.0] {
        for status in [ChatQuestionStatus::Pending, ChatQuestionStatus::Answered] {
            let mut data = loaves();
            data.status = status;
            data.answers = vec![ChatQuestionAnswer {
                question_id: "bread".to_owned(),
                option_ids: vec!["rye".to_owned()],
                ..ChatQuestionAnswer::default()
            }];
            let mut harness = harness(data, true);
            harness.set_size(egui::vec2(width + 16.0, 800.0));
            harness.run_steps(3);
            assert!(
                harness
                    .query_all_by_label_contains("Which loaf?")
                    .next()
                    .is_some(),
                "the question still reads at {width}"
            );
        }
    }
}

// RC-CHAT-QUESTION-1.5: an option is described by its description's text, not its Markdown.
#[test]
fn an_option_is_described_without_its_markup() {
    let mut data = loaves();
    data.questions[0].options[0] = ChatQuestionOption::new("rye", "Rye").description(
        "Dense crumb, *tangy* flavour.\n\n> Keeps **well**\n\n- [Caraway](https://a.example)\n- Salt\n\n| Crust | Hours |\n| --- | --- |\n| Dark | 2 |\n\n```\nbake()\n```",
    );
    let harness = shown(data);
    assert_eq!(
        harness
            .get_by_role_and_label(Role::RadioButton, "Rye")
            .accesskit_node()
            .description()
            .as_deref(),
        Some("Dense crumb, tangy flavour. Keeps well Caraway Salt Crust Hours Dark 2 bake()")
    );
}

// RC-CHAT-QUESTION-1.1: in a plain row the card starts at the row's top, like in a column.
#[test]
fn the_card_starts_at_the_top_of_a_row() {
    let data = loaves();
    let card = |row: bool| {
        let mut harness = window(egui::vec2(700.0, 800.0), |ui| {
            let show = |ui: &mut egui::Ui| drop(ChatQuestion::new(&data).show(ui));
            if row {
                ui.horizontal(show);
            } else {
                show(ui);
            }
        });
        harness.run_steps(3);
        harness.rect_of(Role::Group, "2 questions: Which loaf?")
    };
    assert!((card(true).top() - card(false).top()).abs() < 0.5);
}

// RC-CHAT-QUESTION-2.7: while the host's request is pending, Submit does nothing, the other
// actions are unavailable and the answers read-only.
#[test]
fn a_pending_request_holds_the_card() {
    let mut harness = shown(loaves());
    harness.click(Role::RadioButton, "Rye").run_steps(3);
    harness.click(Role::Button, "Next").run_steps(3);
    harness
        .type_in(Role::TextInput, "When should it be ready?", "Friday")
        .run_steps(2);

    harness.state_mut().request = QuestionRequest::Pending;
    harness.run_steps(3);
    for name in ["Back", "Dismiss"] {
        assert!(
            harness.is_disabled(Role::Button, name),
            "{name} is unavailable"
        );
    }
    harness.click(Role::Button, "Dismiss");
    harness.click(Role::Button, "Submit").run_steps(3);
    assert_eq!(harness.state().dismissed, 0);
    assert_eq!(
        harness.state().submitted,
        Vec::<Vec<ChatQuestionAnswer>>::new()
    );
    harness
        .focus(Role::TextInput, "When should it be ready?")
        .run_steps(2);
    harness
        .type_in(Role::TextInput, "When should it be ready?", " morning")
        .run_steps(2);

    harness.state_mut().request = QuestionRequest::Idle;
    harness.run_steps(3);
    harness.click(Role::Button, "Submit").run_steps(3);
    let [answers] = &harness.state().submitted[..] else {
        panic!("one submission: {:?}", harness.state().submitted);
    };
    assert_eq!(
        answers
            .last()
            .and_then(|answer| answer.other_text.as_deref()),
        Some("Friday"),
        "the answer stayed as it was"
    );
}

fn one_question(item: ChatQuestionItem) -> ChatQuestionData {
    ChatQuestionData {
        id: "q2".to_owned(),
        questions: vec![item],
        status: ChatQuestionStatus::Pending,
        answers: Vec::new(),
    }
}

fn toppings() -> ChatQuestionItem {
    ChatQuestionItem {
        options: vec![
            ChatQuestionOption::new("seeds", "Seeds"),
            ChatQuestionOption::new("oats", "Oats"),
        ],
        ..ChatQuestionItem::new("top", "Which toppings?", QuestionSelection::Multiple)
    }
}

// RC-CHAT-QUESTION-1.3: a multiple choice question's options are checkboxes in a group named by
// the title, each a Tab stop; a press or Space toggles one.
#[test]
fn rc_chat_question_1_3_multiple_choice_is_checkboxes() {
    let mut harness = shown(one_question(toppings()));
    harness.get_by_role_and_label(Role::Group, "Which toppings?");
    assert_eq!(harness.query_all_by_role(Role::RadioButton).count(), 0);
    harness.click(Role::CheckBox, "Seeds").run_steps(3);
    assert_eq!(
        chosen(&harness, Role::CheckBox, "Seeds"),
        Some(Toggled::True)
    );
    harness.focus(Role::CheckBox, "Seeds").run_steps(2);
    harness.press(Key::Tab).run_steps(2);
    assert!(
        harness.has_focus(Role::CheckBox, "Oats"),
        "each option is a Tab stop"
    );
    harness.press(Key::Space).run_steps(3);
    assert_eq!(
        chosen(&harness, Role::CheckBox, "Oats"),
        Some(Toggled::True)
    );
    assert_eq!(
        chosen(&harness, Role::CheckBox, "Seeds"),
        Some(Toggled::True),
        "both held"
    );
    harness.press(Key::Space).run_steps(3);
    assert_eq!(
        chosen(&harness, Role::CheckBox, "Oats"),
        Some(Toggled::False)
    );
}

// RC-CHAT-QUESTION-1.4: a free text question is answered in a required single-line field named
// by the title, hinted "Type your answer", at most 360 px wide; its options are ignored.
#[test]
fn rc_chat_question_1_4_free_text_is_one_field() {
    let item = ChatQuestionItem {
        options: vec![ChatQuestionOption::new("ignored", "Ignored")],
        ..ChatQuestionItem::new("note", "Any note?", QuestionSelection::None)
    };
    let harness = shown(one_question(item));
    let field = harness.get_by_role_and_label(Role::TextInput, "Any note?");
    assert!(field.accesskit_node().is_required(), "required");
    assert!(field.rect().width() <= 360.0 + 0.01, "{:?}", field.rect());
    assert_eq!(
        harness.query_all_by_role(Role::MultilineTextInput).count(),
        0,
        "one line"
    );
    crate::drawing::painted_text(&harness, "Type your answer");
    assert!(
        harness.query_by_label_contains("Ignored").is_none(),
        "no options"
    );
}

fn previewed() -> ChatQuestionData {
    one_question(ChatQuestionItem {
        options: vec![
            ChatQuestionOption::new("plain", "Plain"),
            ChatQuestionOption::new("rich", "Rich").preview("**Rich** crumb"),
        ],
        ..ChatQuestionItem::new("crust", "Which crust?", QuestionSelection::Single)
    })
}

// RC-CHAT-QUESTION-1.6: the focused option's preview, or else the first chosen one's, shows in a
// box named "Preview of <label>", beside the options when the card is wide and under them when
// it is narrow.
#[test]
fn rc_chat_question_1_6_previews_follow_focus_and_width() {
    let mut harness = shown(previewed());
    assert!(
        !harness.shows_label("Preview of Rich"),
        "nothing to preview yet"
    );
    harness.focus(Role::RadioButton, "Plain").run_steps(2);
    harness.press(Key::ArrowDown).run_steps(3);
    assert!(harness.has_focus(Role::RadioButton, "Rich"));
    let preview = harness.rect_of_label("Preview of Rich");
    let options = harness.rect_of(Role::RadioButton, "Plain");
    assert!(
        preview.left() > options.right(),
        "beside on a wide card: {options:?} {preview:?}"
    );
    assert!(preview.height() <= 240.0 + 0.01);
    assert!(
        crate::drawing::painted_texts(&harness)
            .iter()
            .any(|text| text.text.contains("crumb")),
        "the preview's Markdown"
    );
    harness.press(Key::ArrowUp).run_steps(3);
    assert!(!harness.shows_label("Preview of Rich"), "Plain has none");

    let mut narrow = window_of(
        egui::vec2(420.0, 800.0),
        previewed(),
        |ui, data: &mut ChatQuestionData| {
            rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
            let _ = ChatQuestion::new(data).answerable(true).show(ui);
        },
    );
    narrow.run_steps(3);
    narrow.click(Role::RadioButton, "Rich").run_steps(3);
    let preview = narrow.rect_of_label("Preview of Rich");
    let options = narrow.rect_of(Role::RadioButton, "Rich");
    assert!(
        preview.top() >= options.bottom(),
        "the chosen option's preview, under the options of a narrow card: {options:?} {preview:?}"
    );
}

// RC-CHAT-QUESTION-2.3: with `dismissible(true)` a ghost Dismiss ends the actions and reports
// `dismissed`; without it there is none.
#[test]
fn rc_chat_question_2_3_dismiss_ends_the_actions() {
    let mut harness = shown(one_question(toppings()));
    let submit = harness.rect_of(Role::Button, "Submit");
    let dismiss = harness.rect_of(Role::Button, "Dismiss");
    assert!(
        dismiss.left() > submit.right(),
        "last: {submit:?} {dismiss:?}"
    );
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    assert_eq!(
        crate::drawing::painted_text(&harness, "Dismiss").color,
        theme.text(),
        "a ghost button's ink"
    );
    assert!(
        crate::drawing::frame_over(&harness.output().shapes, dismiss)
            .is_none_or(|(fill, stroke)| fill == egui::Color32::TRANSPARENT
                && (stroke.width == 0.0 || stroke.color == egui::Color32::TRANSPARENT)),
        "no fill or border at rest"
    );
    harness.click(Role::Button, "Dismiss").run_steps(2);
    assert_eq!(harness.state().dismissed, 1);
    harness.state_mut().dismissible = false;
    harness.run_steps(2);
    assert!(!harness.shows(Role::Button, "Dismiss"));
}

// RC-CHAT-QUESTION-2.6: when the card leaves pending with focus inside it, focus moves to the
// card.
#[test]
fn rc_chat_question_2_6_focus_moves_to_the_settled_card() {
    let mut harness = shown(one_question(toppings()));
    harness.focus(Role::CheckBox, "Seeds").run_steps(2);
    harness.state_mut().data.status = ChatQuestionStatus::Answered;
    harness.run_steps(4);
    assert!(
        harness.has_focus(Role::Group, "Question: Which toppings?"),
        "the card holds focus"
    );
}

// RC-CHAT-QUESTION-3.1, RC-CHAT-QUESTION-3.4: the arrow keys, Home and End go along the tabs and
// keep each draft; the first question has no Back, and Back focuses the chosen radio.
#[test]
fn the_tabs_keep_the_drafts() {
    let mut harness = shown(loaves());
    assert!(!harness.shows(Role::Button, "Back"));
    harness.click(Role::RadioButton, "Rye").run_steps(3);
    harness.focus(Role::Tab, "Bread").run_steps(2);
    let when = "When should it be ready?";
    for (key, second) in [
        (Key::ArrowRight, true),
        (Key::Home, false),
        (Key::End, true),
        (Key::ArrowLeft, false),
        (Key::ArrowRight, true),
    ] {
        harness.press(key).run_steps(3);
        assert_eq!(harness.shows(Role::TextInput, when), second, "{key:?}");
    }
    harness.focus(Role::TextInput, when).run_steps(2);
    harness
        .type_in(Role::TextInput, when, "Friday")
        .run_steps(2);
    harness.click(Role::Button, "Back").run_steps(4);
    assert!(harness.has_focus(Role::RadioButton, "Rye"));
    assert_eq!(
        chosen(&harness, Role::RadioButton, "Rye"),
        Some(Toggled::True)
    );
    harness.click(Role::Tab, "Question 2").run_steps(3);
    assert_eq!(
        harness.value_of(Role::TextInput, when).as_deref(),
        Some("Friday")
    );
}

// RC-CHAT-QUESTION-1.1, RC-CHAT-QUESTION-2.2: one question names its card alone, and Submit keeps
// the focus but sends nothing while a question has no answer.
#[test]
fn submit_waits_for_every_answer() {
    let mut harness = shown(one_question(toppings()));
    let first = toppings().question;
    harness.get_by_role_and_label(Role::Group, &format!("Question: {first}"));
    assert!(harness.is_disabled(Role::Button, "Submit"));
    harness.focus(Role::Button, "Submit").run_steps(2);
    assert!(harness.has_focus(Role::Button, "Submit"));
    harness.press(Key::Enter).run_steps(2);
    assert_eq!(harness.state().submitted.len(), 0);
}

// RC-CHAT-QUESTION-1.1, 1.2: a question that opens with a block other than a paragraph is drawn as
// Markdown, and its words name the card and its choices.
#[test]
fn a_question_that_opens_with_a_table_or_a_list_reads_as_words() {
    for (question, words) in [
        (
            "| Cut | Note |\n|---|---|\n| A | **big** |",
            "Cut Note A big",
        ),
        ("- one\n- two", "one two"),
        ("> **Which** loaf?", "Which loaf?"),
    ] {
        let mut data = loaves();
        data.questions = vec![ChatQuestionItem {
            options: vec![ChatQuestionOption::new("rye", "Rye")],
            ..ChatQuestionItem::new("bread", question, QuestionSelection::Single)
        }];
        let mut harness = harness(data, true);
        harness.run();
        assert!(
            harness.shows(Role::Group, &format!("Question: {words}")),
            "{question}"
        );
        assert!(harness.shows(Role::RadioGroup, words), "{question}");
        assert!(!harness.shows(Role::Heading, words), "{question}");
        let raw = super::drawing::painted_texts(&harness);
        assert!(
            !raw.iter()
                .any(|line| line.text.contains("**") || line.text.contains('|'))
        );
    }
}

// RC-CHAT-QUESTION-1.5: an option's description is smaller than the label it explains.
#[test]
fn a_description_is_smaller_than_its_label() {
    let mut harness = harness(loaves(), true);
    harness.run();
    let size = |text: &str| {
        super::drawing::painted_text(&harness, text)
            .format
            .font_id
            .size
    };
    assert!((size("Dense and dark.") - 12.0).abs() < 0.01);
    assert!(size("Dense and dark.") < size("Rye"));
}

// RC-QUESTIONNAIRE-1.1: a question passed over with Skip tells so by the name the host gave the
// questionnaire.
#[test]
fn a_skipped_question_has_its_status() {
    use rusty_components::{Answers, Question, QuestionStatus, Questionnaire};
    let mut harness = page_of(
        (Answers::default(), None),
        |ui, (answers, status): &mut (Answers, Option<QuestionStatus>)| {
            let questions = [Question::input("one", "One"), Question::input("two", "Two")];
            let _ = Questionnaire::new("survey", &questions, answers)
                .stepping(true)
                .show(ui);
            *status = Some(Questionnaire::status(ui, "survey", &questions[0], answers));
        },
    );
    harness.run();
    assert_eq!(harness.state().1, Some(QuestionStatus::Unanswered));
    harness.click_label("Skip").run();
    assert_eq!(harness.state().1, Some(QuestionStatus::Skipped));
}

// RC-CHAT-QUESTION-2.6: focus that a pressed button took with it lands on the settled card too.
#[test]
fn a_settled_card_takes_the_focus_nothing_holds() {
    let mut harness = shown(one_question(toppings()));
    harness.focus(Role::CheckBox, "Seeds").run_steps(2);
    harness.ctx.memory_mut(|memory| {
        if let Some(focused) = memory.focused() {
            memory.surrender_focus(focused);
        }
    });
    harness.run_steps(2);
    assert!(harness.ctx.memory(egui::Memory::focused).is_none());
    harness.state_mut().data.status = ChatQuestionStatus::Answered;
    harness.run_steps(4);
    assert!(harness.has_focus(Role::Group, "Question: Which toppings?"));
}

// RC-CHAT-QUESTION-1.1: the card is as wide as its room, at most 640 px.
#[test]
fn a_question_card_is_at_most_640_wide() {
    for (room, expected) in [(500.0, 500.0), (1200.0, 640.0)] {
        let data = loaves();
        let mut harness = window(egui::vec2(room + 16.0, 800.0), move |ui| {
            drop(ChatQuestion::new(&data).show(ui));
        });
        harness.run_steps(3);
        let card = harness
            .rect_of(Role::Group, "2 questions: Which loaf?")
            .width();
        assert!((card - expected).abs() < 1.0, "{card} in {room}");
    }
}

// RC-CHAT-QUESTION-1.2: the title reads one step above the chat's text, not as a page heading,
// so a long question wraps into lines of the large size rather than towering over its options.
#[test]
fn titles_stay_one_step_above_the_text() {
    let long = "Should the notes that were edited on two devices while both were offline keep both versions side by side, take the one saved last, or wait for you to choose?";
    let mut data = loaves();
    if let Some(first) = data.questions.first_mut() {
        first.question = long.to_owned();
    }
    let harness = shown(data);
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let row = |size: f32| {
        let font = theme.font(size, rusty_theme::Weight::Strong);
        harness.ctx.fonts_mut(|fonts| fonts.row_height(&font))
    };
    let (large, extra_large) = (
        row(theme.tokens.font_size_lg),
        row(theme.tokens.font_size_xl),
    );
    let title = harness.get_by_role_and_label(Role::Heading, long).rect();
    let lines = (title.height() / large).round();
    assert!(lines >= 2.0, "a long title wraps: {title:?}");
    assert!(
        (title.height() - lines * large).abs() < 1.0,
        "{lines} lines of {large} px, not of {extra_large} px: {title:?}"
    );
}
