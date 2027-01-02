//! The data of an agent's questions, the reader's drafts and the answers they send, as
//! ui-components' `chat-question-model.ts`.

use crate::common::setters;

/// How the reader answers a question.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub enum QuestionSelection {
    /// One option (radios): the default.
    #[default]
    Single,
    /// Any options (checkboxes).
    Multiple,
    /// The reader's own words only.
    None,
}

impl QuestionSelection {
    fn is_text(self) -> bool {
        self == Self::None
    }
}

/// Where a card of questions stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub enum ChatQuestionStatus {
    /// It asks.
    #[default]
    Pending,
    /// The reader answered: it sums the answers up.
    Answered,
    /// The reader dismissed it.
    Dismissed,
}

/// One answer the agent offers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub struct ChatQuestionOption {
    /// Identifies the option in the answers.
    pub id: String,
    /// Names its radio or checkbox.
    pub label: String,
    /// A line under the label, as Markdown.
    pub description: Option<String>,
    /// The agent recommends it: a "Recommended" badge.
    pub recommended: bool,
    /// Markdown shown beside the options while the option has focus or is chosen.
    pub preview: Option<String>,
}

impl ChatQuestionOption {
    /// Option `id` labelled `label`.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            ..Self::default()
        }
    }

    setters! {
        /// A line under the label, as Markdown.
        #[must_use]
        description(description: impl Into<String>) = Some(description.into());
        /// Marks it recommended.
        #[must_use]
        recommended(recommended: bool) = recommended;
        /// Markdown shown beside the options while it has focus or is chosen.
        #[must_use]
        preview(preview: impl Into<String>) = Some(preview.into());
    }

    /// It has a preview with visible text.
    pub(crate) fn has_preview(&self) -> bool {
        has_text(self.preview.as_deref())
    }
}

/// One question of a card.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub struct ChatQuestionItem {
    /// Identifies the question in the answers.
    pub id: String,
    /// The question, in Markdown: its opening paragraph is its title, the blocks after it say more.
    pub question: String,
    /// A short label for its tab.
    pub header: Option<String>,
    /// How the reader answers.
    pub selection: QuestionSelection,
    /// The answers offered, in order; ignored for [`QuestionSelection::None`].
    pub options: Vec<ChatQuestionOption>,
    /// Adds an "Other" option with a field for the reader's own words.
    pub allows_other: bool,
}

impl ChatQuestionItem {
    /// Question `id` asking `question`, answered by `selection`.
    pub fn new(
        id: impl Into<String>,
        question: impl Into<String>,
        selection: QuestionSelection,
    ) -> Self {
        Self {
            id: id.into(),
            question: question.into(),
            selection,
            ..Self::default()
        }
    }
}

/// The reader's answer to one question.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub struct ChatQuestionAnswer {
    /// The question's id.
    pub question_id: String,
    /// The options chosen, in the order they are offered.
    pub option_ids: Vec<String>,
    /// The reader's own words: for Other, or a free-text answer, trimmed.
    pub other_text: Option<String>,
}

/// A card of questions, as a message part carries it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub struct ChatQuestionData {
    /// Identifies the card: its drafts belong to it.
    pub id: String,
    /// The questions, in order; several are asked one at a time.
    pub questions: Vec<ChatQuestionItem>,
    /// Where it stands.
    pub status: ChatQuestionStatus,
    /// The answers an answered card sums up.
    pub answers: Vec<ChatQuestionAnswer>,
}

/// What the reader has chosen and typed for one question so far.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct QuestionDraft {
    pub(crate) option_ids: Vec<String>,
    pub(crate) other: bool,
    pub(crate) other_text: String,
}

impl QuestionDraft {
    /// Nothing was chosen or written.
    pub(crate) fn is_empty(&self) -> bool {
        self.option_ids.is_empty() && !self.other && self.other_text.is_empty()
    }
}

fn has_text(text: Option<&str>) -> bool {
    text.is_some_and(|text| !text.trim().is_empty())
}

/// A draft as the question now reads it: options it no longer offers dropped, one option at most
/// for a single choice (none with Other), Other only while allowed; a free-text question keeps
/// only its words (RC-CHAT-QUESTION-2.1).
pub(crate) fn normalize_draft(item: &ChatQuestionItem, draft: &QuestionDraft) -> QuestionDraft {
    let text = item.selection.is_text();
    let other = !text && draft.other && item.allows_other;
    let mut option_ids: Vec<String> = if text {
        Vec::new()
    } else {
        draft
            .option_ids
            .iter()
            .filter(|id| item.options.iter().any(|option| option.id == **id))
            .cloned()
            .collect()
    };
    if item.selection == QuestionSelection::Single {
        if other {
            option_ids.clear();
        } else {
            option_ids.truncate(1);
        }
    }
    QuestionDraft {
        option_ids,
        other,
        other_text: draft.other_text.clone(),
    }
}

/// Whether a question has an answer: words for free text, else an offered option or Other with
/// words.
pub(crate) fn is_answered(item: &ChatQuestionItem, draft: &QuestionDraft) -> bool {
    let draft = normalize_draft(item, draft);
    if item.selection.is_text() || draft.other {
        has_text(Some(&draft.other_text))
    } else {
        !draft.option_ids.is_empty()
    }
}

/// The answer a draft gives: chosen options in offered order, and the trimmed words when given.
pub(crate) fn to_answer(item: &ChatQuestionItem, draft: &QuestionDraft) -> ChatQuestionAnswer {
    let draft = normalize_draft(item, draft);
    let text = item.selection.is_text();
    let option_ids = if text {
        Vec::new()
    } else {
        item.options
            .iter()
            .filter(|option| draft.option_ids.contains(&option.id))
            .map(|option| option.id.clone())
            .collect()
    };
    ChatQuestionAnswer {
        question_id: item.id.clone(),
        option_ids,
        other_text: (text || draft.other).then(|| draft.other_text.trim().to_owned()),
    }
}

/// The option whose preview shows: the focused option (none when it has no preview), else the
/// first chosen option with a preview.
pub(crate) fn preview_option<'i>(
    item: &'i ChatQuestionItem,
    draft: &QuestionDraft,
    focused: Option<&str>,
) -> Option<&'i ChatQuestionOption> {
    match focused {
        Some(focused) => item
            .options
            .iter()
            .find(|option| option.id == focused && option.has_preview()),
        None => item
            .options
            .iter()
            .find(|option| draft.option_ids.contains(&option.id) && option.has_preview()),
    }
}

/// One thing an answer holds, as a summary shows it: a chosen option, or the reader's words.
pub(crate) struct AnswerChoice<'i> {
    pub(crate) label: String,
    pub(crate) description: Option<&'i str>,
}

/// What an answer holds: the chosen options in offered order, then the reader's words.
pub(crate) fn answer_choices<'i>(
    item: &'i ChatQuestionItem,
    answer: &ChatQuestionAnswer,
) -> Vec<AnswerChoice<'i>> {
    let mut choices: Vec<AnswerChoice<'i>> = if item.selection.is_text() {
        Vec::new()
    } else {
        item.options
            .iter()
            .filter(|option| answer.option_ids.contains(&option.id))
            .map(|option| AnswerChoice {
                label: option.label.clone(),
                description: option.description.as_deref(),
            })
            .collect()
    };
    if let Some(text) = answer
        .other_text
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
    {
        choices.push(AnswerChoice {
            label: text.to_owned(),
            description: None,
        });
    }
    choices
}

#[cfg(test)]
mod tests {
    use super::{
        ChatQuestionAnswer, ChatQuestionItem, ChatQuestionOption, QuestionDraft, QuestionSelection,
        is_answered, normalize_draft, to_answer,
    };

    fn item(selection: QuestionSelection) -> ChatQuestionItem {
        ChatQuestionItem {
            options: vec![
                ChatQuestionOption::new("a", "A"),
                ChatQuestionOption::new("b", "B"),
            ],
            allows_other: true,
            ..ChatQuestionItem::new("q", "Which?", selection)
        }
    }

    // RC-CHAT-QUESTION-2.1
    #[test]
    fn reads_drafts_against_the_question() {
        let single = item(QuestionSelection::Single);
        let draft = QuestionDraft {
            option_ids: vec!["b".to_owned(), "gone".to_owned(), "a".to_owned()],
            other: false,
            other_text: " mine ".to_owned(),
        };
        assert_eq!(
            normalize_draft(&single, &draft).option_ids,
            vec!["b".to_owned()]
        );
        let multiple = item(QuestionSelection::Multiple);
        assert_eq!(
            to_answer(&multiple, &draft),
            ChatQuestionAnswer {
                question_id: "q".to_owned(),
                option_ids: vec!["a".to_owned(), "b".to_owned()],
                other_text: None,
            }
        );
        let other = QuestionDraft {
            other: true,
            ..draft.clone()
        };
        assert_eq!(
            normalize_draft(&single, &other).option_ids,
            Vec::<String>::new()
        );
        assert_eq!(
            to_answer(&single, &other).other_text.as_deref(),
            Some("mine")
        );
        let blank = QuestionDraft {
            other: true,
            other_text: "  ".to_owned(),
            ..QuestionDraft::default()
        };
        assert!(!is_answered(&single, &blank));
        let text = item(QuestionSelection::None);
        assert!(is_answered(&text, &draft));
        assert_eq!(to_answer(&text, &draft).option_ids, Vec::<String>::new());
    }
}
