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

struct Host {
    data: ChatQuestionData,
    answerable: bool,
    request: QuestionRequest,
    submitted: Vec<Vec<ChatQuestionAnswer>>,
    dismissed: usize,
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
    Harness::builder()
        .with_size(egui::vec2(700.0, 800.0))
        .build_ui_state(
            |ui, host: &mut Host| {
                rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
                let data = host.data.clone();
                let response = ChatQuestion::new(&data)
                    .answerable(host.answerable)
                    .dismissible(true)
                    .request(host.request.clone())
                    .show(ui);
                host.submitted.extend(response.submitted);
                if response.dismissed {
                    host.dismissed += 1;
                }
            },
            Host {
                data,
                answerable,
                request: QuestionRequest::Idle,
                submitted: Vec::new(),
                dismissed: 0,
            },
        )
}

fn chosen(harness: &Harness<'_, Host>, role: Role, label: &str) -> Option<Toggled> {
    harness
        .get_by_role_and_label(role, label)
        .accesskit_node()
        .data()
        .toggled()
}

// RC-CHAT-QUESTION-1.1, 1.2, 2.1, 2.2, 3.1, 3.2, 3.4: the card is named by its first question;
// one question shows at a time under tabs and a counter; Next waits for an answer; Submit sends
// one answer per question.
#[test]
fn answers_question_by_question() {
    let mut harness = harness(loaves(), true);
    harness.run_steps(3);
    harness.get_by_role_and_label(Role::Group, "2 questions: Which loaf?");
    harness.get_by_role_and_label(Role::Tab, "Bread");
    harness.get_by_role_and_label(Role::Tab, "Question 2");
    harness.get_by_role_and_label(Role::Label, "Question 1 of 2");
    harness.get_by_role_and_label(Role::RadioGroup, "Which loaf?");
    harness.get_by_role_and_label(Role::RadioButton, "Wheat Recommended");
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Submit")
            .is_none()
    );
    harness.get_by_role_and_label(Role::Button, "Next").click();
    harness.run_steps(3);
    harness.get_by_role_and_label(Role::RadioGroup, "Which loaf?");
    harness
        .get_by_role_and_label(Role::RadioButton, "Rye")
        .click();
    harness.run_steps(3);
    assert_eq!(
        chosen(&harness, Role::RadioButton, "Rye"),
        Some(Toggled::True)
    );
    harness.get_by_role_and_label(Role::Button, "Next").click();
    harness.run_steps(3);
    harness.get_by_role_and_label(Role::Label, "Question 2 of 2");
    harness
        .get_by_role_and_label(Role::TextInput, "When should it be ready?")
        .type_text("  Friday  ");
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::Button, "Submit")
        .click();
    harness.run_steps(3);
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
    let mut harness = harness(loaves(), true);
    harness.run_steps(3);
    harness
        .get_by_role_and_label(Role::RadioButton, "Rye")
        .focus();
    harness.run_steps(2);
    harness.key_press(Key::ArrowDown);
    harness.run_steps(3);
    assert_eq!(
        chosen(&harness, Role::RadioButton, "Wheat Recommended"),
        Some(Toggled::True)
    );
    harness.key_press(Key::ArrowUp);
    harness.run_steps(2);
    harness.key_press(Key::ArrowUp);
    harness.run_steps(3);
    assert_eq!(
        chosen(&harness, Role::RadioButton, "Other"),
        Some(Toggled::True)
    );
    assert_eq!(
        chosen(&harness, Role::RadioButton, "Rye"),
        Some(Toggled::False)
    );
    harness
        .get_by_role_and_label(Role::TextInput, "Other answer")
        .click();
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::TextInput, "Other answer")
        .type_text("Oat");
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::Tab, "Question 2")
        .click();
    harness.run_steps(3);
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
    read_only
        .get_by_role_and_label(Role::RadioButton, "Rye")
        .click();
    read_only.run_steps(3);
    assert_eq!(
        chosen(&read_only, Role::RadioButton, "Rye"),
        Some(Toggled::False)
    );
    read_only.get_by_role_and_label(Role::Button, "Next");
    read_only
        .get_by_role_and_label(Role::Button, "Dismiss")
        .click();
    read_only.run_steps(2);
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
    let mut harness = harness(data, true);
    harness.run_steps(3);
    harness.get_by_role_and_label(Role::ListItem, "Rye");
    harness.get_by_label("No answer");
    harness.state_mut().data.status = ChatQuestionStatus::Dismissed;
    harness.run_steps(3);
    harness.get_by_label("Dismissed");
    assert!(
        harness
            .query_by_role_and_label(Role::ListItem, "Rye")
            .is_none()
    );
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
    harness.get_by_role_and_label(Role::TextInput, name).focus();
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::TextInput, name)
        .type_text(text);
    harness.run_steps(2);
}

// RC-CHAT-QUESTION-2.4, 2.5: Enter in an answer field goes on to the next question, submits from
// the last one, and shows what is missing in an empty one; an Enter that ends a composition stays
// with the input method.
#[test]
fn enter_goes_on_from_an_answer_field() {
    let mut data = loaves();
    data.questions.swap(0, 1);
    let mut harness = harness(data, true);
    harness.run_steps(3);
    let when = "When should it be ready?";
    harness.get_by_role_and_label(Role::TextInput, when).focus();
    harness.run_steps(2);
    harness.key_press(Key::Enter);
    harness.run_steps(3);
    harness.get_by_label_contains("A value is required.");
    type_answer(&mut harness, when, "Friday");
    harness.event(egui::Event::Ime(egui::ImeEvent::Preedit {
        text: "k".into(),
        active_range_chars: None,
    }));
    harness.key_press(Key::Enter);
    harness.run_steps(3);
    harness.get_by_role_and_label(Role::Label, "Question 1 of 2");
    harness.event(egui::Event::Ime(egui::ImeEvent::Preedit {
        text: String::new(),
        active_range_chars: None,
    }));
    harness.run_steps(2);
    harness.key_press(Key::Enter);
    harness.run_steps(3);
    harness.get_by_role_and_label(Role::Label, "Question 2 of 2");
    harness
        .get_by_role_and_label(Role::RadioButton, "Other")
        .click();
    harness.run_steps(3);
    type_answer(&mut harness, "Other answer", "Oat");
    harness.key_press(Key::Enter);
    harness.run_steps(3);
    let answers = harness.state().submitted.first().expect("submitted");
    assert_eq!(answers[0].other_text.as_deref(), Some("Friday"));
    assert_eq!(answers[1].other_text.as_deref(), Some("Oat"));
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
    let mut harness = harness(data, true);
    harness.run_steps(3);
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
        let mut harness = Harness::builder()
            .with_size(egui::vec2(700.0, 800.0))
            .build_ui(|ui| {
                let show = |ui: &mut egui::Ui| drop(ChatQuestion::new(&data).show(ui));
                if row {
                    ui.horizontal(show);
                } else {
                    show(ui);
                }
            });
        harness.run_steps(3);
        harness
            .get_by_role_and_label(Role::Group, "2 questions: Which loaf?")
            .rect()
    };
    assert!((card(true).top() - card(false).top()).abs() < 0.5);
}

// RC-CHAT-QUESTION-2.7: while the host's request is pending, Submit does nothing, the other
// actions are unavailable and the answers read-only.
#[test]
fn a_pending_request_holds_the_card() {
    let mut harness = harness(loaves(), true);
    harness.run_steps(3);
    harness
        .get_by_role_and_label(Role::RadioButton, "Rye")
        .click();
    harness.run_steps(3);
    harness.get_by_role_and_label(Role::Button, "Next").click();
    harness.run_steps(3);
    harness
        .get_by_role_and_label(Role::TextInput, "When should it be ready?")
        .type_text("Friday");
    harness.run_steps(2);

    harness.state_mut().request = QuestionRequest::Pending;
    harness.run_steps(3);
    for name in ["Back", "Dismiss"] {
        assert!(
            harness
                .get_by_role_and_label(Role::Button, name)
                .accesskit_node()
                .is_disabled(),
            "{name} is unavailable"
        );
    }
    harness
        .get_by_role_and_label(Role::Button, "Dismiss")
        .click();
    harness
        .get_by_role_and_label(Role::Button, "Submit")
        .click();
    harness.run_steps(3);
    assert_eq!(harness.state().dismissed, 0);
    assert_eq!(
        harness.state().submitted,
        Vec::<Vec<ChatQuestionAnswer>>::new()
    );
    harness
        .get_by_role_and_label(Role::TextInput, "When should it be ready?")
        .type_text(" morning");
    harness.run_steps(2);

    harness.state_mut().request = QuestionRequest::Idle;
    harness.run_steps(3);
    harness
        .get_by_role_and_label(Role::Button, "Submit")
        .click();
    harness.run_steps(3);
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
