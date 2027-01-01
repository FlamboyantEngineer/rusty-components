//! The shown question: its title and text, its options, Other and free-text fields, and the
//! preview of an option (RC-CHAT-QUESTION-1).

use egui::{
    Frame, Id, Key, Margin, Modifiers, Pos2, Rect, Shape, Stroke, Ui, Vec2, accesskit::Role, pos2,
    vec2,
};
use rusty_theme::{Size, Theme, Weight};

use super::{Kept, OTHER, model::QuestionDraft, split_question};
use crate::choice::{CheckMark, paint_checkbox_mark};
use crate::common::access::accesskit_node;
use crate::common::memory;
use crate::common::rove::{Group, focus_clicked};
use crate::{
    Badge, ChatQuestionItem, ChatQuestionOption, Glyph, Input, Markdown, QuestionSelection,
    Textarea, Tone,
    common::{
        focus_visible,
        keys::{CommitRule, commit_keys, has_or_had_focus},
        paint_focus_inset,
    },
    heading::{Heading, next_level},
    strings,
};

/// `--ref-chat-question-inset`: how far a row's fill reaches past the text.
const INSET: f32 = 10.0;
/// `--ref-chat-question-mark`: the room at a row's end for its check or box.
const MARK: f32 = 40.0;

/// Draws the shown question and keeps its draft; answers whether Enter was pressed in one of its
/// fields.
pub(super) fn question(
    ui: &mut Ui,
    card: Id,
    item: &ChatQuestionItem,
    mut draft: QuestionDraft,
    kept: &mut Kept,
    editable: bool,
) -> bool {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let split = split_question(ui.ctx(), &item.question);
    let title: &str = &split.title;
    let mut enter = false;
    ui.scope(|ui| {
        // .ui-chat-question__item { gap: 8px } and the title's own 8px below it.
        ui.spacing_mut().item_spacing.y = 8.0;
        // .ui-chat-question__question { font-size: lg; strong; line-height: 1.3 }
        if split.heads {
            let font = theme.font(tokens.font_size_lg, Weight::Strong);
            ui.add(Heading::new(title, next_level(ui)).font(font));
        }
        if let Some(body) = &split.body {
            let shown = Markdown::new("body", body).images(kept.images).show(ui);
            kept.follow(shown.clicked_link);
        }
        let focus_answer = std::mem::take(&mut kept.focus_answer);
        match item.selection {
            QuestionSelection::None => {
                let asked = kept.asking.contains(&item.id);
                let field = answer_field(
                    ui,
                    "text",
                    title,
                    &mut draft.other_text,
                    editable,
                    asked,
                    focus_answer,
                    AnswerLines::One,
                );
                enter |= field.enter;
                if field.left || field.enter {
                    ask_if_blank(kept, item, &draft);
                }
            }
            QuestionSelection::Single | QuestionSelection::Multiple => {
                enter |= choices(
                    ui,
                    card,
                    item,
                    title,
                    &mut draft,
                    kept,
                    editable,
                    focus_answer,
                );
            }
        }
    });
    if enter && !super::is_answered(item, &draft) {
        kept.asking.insert(item.id.clone());
    }
    if super::is_answered(item, &draft) {
        kept.asking.remove(&item.id);
    }
    kept.drafts.insert(item.id.clone(), draft);
    enter
}

/// Marks a field's validation shown when the question has no answer.
fn ask_if_blank(kept: &mut Kept, item: &ChatQuestionItem, draft: &QuestionDraft) {
    if !super::is_answered(item, draft) {
        kept.asking.insert(item.id.clone());
    }
}

/// What an answer field did.
struct FieldResponse {
    enter: bool,
    left: bool,
}

/// How many lines an answer field takes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum AnswerLines {
    /// A single-line field, for free text.
    One,
    /// A text area, for Other.
    Several,
}

/// A required field for the reader's words, named `name`, showing its message once `asked`
/// (RC-CHAT-QUESTION-1.4, 2.5): one line for free text, a text area for Other (RC-CHAT-QUESTION-1.5, 2.4).
#[expect(
    clippy::too_many_arguments,
    reason = "a drawing step of one pass, split out for length: its arguments are that pass's state, not an API"
)]
fn answer_field(
    ui: &mut Ui,
    salt: &str,
    name: &str,
    text: &mut String,
    editable: bool,
    asked: bool,
    focus: bool,
    lines: AnswerLines,
) -> FieldResponse {
    let multiline = lines == AnswerLines::Several;
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let invalid = asked && editable && text.trim().is_empty();
    // .ui-chat-question__text { max-width: 360px }
    let width = ui.available_width().min(360.0);
    // The Enter that ends an input method composition is the input method's. Read before the field
    // draws, so a text area's plain Enter goes on instead of breaking the line (RC-CHAT-QUESTION-2.4).
    // The field's own id, kept from last pass: its focus decides whether this pass's Enter is its.
    let kept_id = ui.make_persistent_id(("answer-field", salt));
    let control: Option<Id> = memory::load(ui.ctx(), kept_id);
    let composing_id = kept_id.with("composing");
    let focused = control.is_some_and(|control| has_or_had_focus(ui.ctx(), control));
    let was_composing = memory::load(ui.ctx(), composing_id).unwrap_or(false);
    let mut composing = was_composing;
    let rule = CommitRule {
        plain_enter: true,
        ..CommitRule::default()
    };
    let enter = commit_keys(ui, focused, &mut composing, rule).enter && editable;
    if composing != was_composing {
        memory::store(ui.ctx(), composing_id, composing);
    }
    if enter && multiline {
        ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter));
    }
    let response = if multiline {
        // .ui-chat-question__other: a text area two rows tall; egui has no resize handle, so it
        // grows with its lines up to six before it scrolls.
        ui.add(
            Textarea::new(text)
                .label(name)
                .placeholder(strings::QUESTION_ANSWER_PLACEHOLDER)
                .rows(2, Some(6))
                .width(width)
                .read_only(!editable)
                .invalid(invalid)
                .id_salt(salt),
        )
    } else {
        ui.add(
            Input::new(text)
                .label(name)
                .placeholder(strings::QUESTION_ANSWER_PLACEHOLDER)
                .width(width)
                .read_only(!editable)
                .invalid(invalid)
                .id_salt(salt),
        )
    };
    if control != Some(response.id) {
        memory::store(ui.ctx(), kept_id, response.id);
    }
    // The field must be answered: it says so to assistive technology (RC-CHAT-QUESTION-1.4).
    crate::common::access::accesskit_node(ui.ctx(), response.id, &mut |node| {
        node.set_required();
    });
    if focus {
        response.request_focus();
    }
    if invalid {
        ui.label(
            crate::common::rich(
                &theme,
                strings::VALUE_REQUIRED,
                theme.font(tokens.font_size_sm, Weight::Regular),
            )
            .color(Tone::Danger.color(&theme)),
        );
    }
    if enter {
        response.request_focus();
    }
    FieldResponse {
        enter,
        left: response.lost_focus() && !enter,
    }
}

/// The options of a question with Other and its field, and the preview beside them; answers
/// whether Enter was pressed in the Other field.
#[expect(
    clippy::too_many_arguments,
    reason = "a drawing step of one pass, split out for length: its arguments are that pass's state, not an API"
)]
fn choices(
    ui: &mut Ui,
    card: Id,
    item: &ChatQuestionItem,
    title: &str,
    draft: &mut QuestionDraft,
    kept: &mut Kept,
    editable: bool,
    focus_answer: bool,
) -> bool {
    let width = ui.available_width();
    // The preview shows for last frame's focused option, else the first chosen one with one.
    let has_preview =
        super::model::preview_option(item, draft, kept.focused_option.as_deref()).is_some();
    // .ui-chat-question__options { flex: 1 1 220px } beside .ui-chat-question__preview
    // { flex: 1 1 240px }, 16px apart, wrapping below on a narrow card.
    let side = has_preview && width >= 220.0 + 240.0 + 16.0;
    let options_width = if side {
        ((width - 16.0) / 2.0).max(0.0)
    } else {
        width
    };
    let mut enter = false;
    let mut focused_option = None;
    let preview = |ui: &mut Ui, kept: &mut Kept, draft: &QuestionDraft| {
        if let Some(option) =
            super::model::preview_option(item, draft, kept.focused_option.as_deref())
        {
            let link = preview_panel(ui, option, kept.images);
            kept.follow(link);
        }
    };
    let mut body = |ui: &mut Ui, kept: &mut Kept, draft: &mut QuestionDraft| {
        ui.set_width(options_width);
        focused_option = rows(ui, card, item, title, draft, kept, editable, focus_answer);
        if draft.other && item.allows_other {
            // While the click that chose Other lasts, egui takes the focus from all it did not
            // press: the field gets it in the frame after.
            let clicking = ui.input(|input| input.pointer.any_click());
            let focus = !clicking && std::mem::take(&mut kept.focus_other);
            let asked = kept.asking.contains(&item.id);
            let field = answer_field(
                ui,
                "other",
                strings::QUESTION_OTHER_ANSWER,
                &mut draft.other_text,
                editable,
                asked,
                focus,
                AnswerLines::Several,
            );
            enter |= field.enter;
            if field.left || field.enter {
                ask_if_blank(kept, item, draft);
            }
        }
    };
    if side {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            ui.vertical(|ui| body(ui, kept, draft));
            ui.vertical(|ui| {
                ui.set_width(options_width);
                preview(ui, kept, draft);
            });
        });
    } else {
        body(ui, kept, draft);
        preview(ui, kept, draft);
    }
    kept.focused_option = focused_option;
    enter
}

/// The option rows (RC-CHAT-QUESTION-1.2, 1.3, 1.5): a single choice is a radio group with one
/// Tab stop walked by the arrow keys; a multiple choice is a checkbox per row. Answers the option
/// that has focus.
#[expect(
    clippy::too_many_arguments,
    reason = "a drawing step of one pass, split out for length: its arguments are that pass's state, not an API"
)]
fn rows(
    ui: &mut Ui,
    card: Id,
    item: &ChatQuestionItem,
    title: &str,
    draft: &mut QuestionDraft,
    kept: &mut Kept,
    editable: bool,
    focus_answer: bool,
) -> Option<String> {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let single = item.selection == QuestionSelection::Single;
    let mut values: Vec<(String, String, Option<&ChatQuestionOption>)> = item
        .options
        .iter()
        .map(|option| (option.id.clone(), option.label.clone(), Some(option)))
        .collect();
    if item.allows_other {
        values.push((OTHER.to_owned(), strings::QUESTION_OTHER.to_owned(), None));
    }
    let chosen = |draft: &QuestionDraft, value: &str| {
        if value == OTHER {
            draft.other
        } else {
            draft.option_ids.iter().any(|id| id == value)
        }
    };
    let stop = values
        .iter()
        .position(|(value, _, _)| chosen(draft, value))
        .unwrap_or(0);
    let request = kept.focus_option.take();
    let mut focused = None;
    let mut picked: Option<(usize, bool)> = None;
    let group_id = card.with(("options", &item.id));
    let group = ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let count = values.len();
        for (index, (value, label, option)) in values.iter().enumerate() {
            let row_id = group_id.with(index);
            let is_chosen = chosen(draft, value);
            let tab_stop = !single || index == stop;
            let last_rect: Option<Rect> = memory::load(ui.ctx(), row_id);
            let background = ui.painter().add(Shape::Noop);
            let divider = ui.painter().add(Shape::Noop);
            // The row reaches INSET past the text either side; the label column leaves MARK at
            // its end for the check or the box.
            let left = ui.cursor().min.x;
            let row_width = ui.available_width();
            let sense = crate::common::stop_sense(tab_stop);
            // Interact before the content, at last frame's size, so links in a description stay
            // pressable above the row.
            let guess = last_rect.unwrap_or_else(|| {
                Rect::from_min_size(
                    pos2(left - INSET, ui.cursor().min.y),
                    vec2(row_width + 2.0 * INSET, 40.0),
                )
            });
            let response = crate::common::press::once(ui.interact(guess, row_id, sense));
            let mut described = None;
            let content = Frame::new()
                .inner_margin(Margin {
                    left: 0,
                    right: (MARK - INSET) as i8,
                    top: 10,
                    bottom: 10,
                })
                .show(ui, |ui| {
                    ui.set_width((row_width - (MARK - INSET)).max(0.0));
                    ui.spacing_mut().item_spacing = vec2(4.0, 2.0);
                    ui.horizontal_wrapped(|ui| {
                        // The label belongs to the clickable row. Leave the question and
                        // surrounding transcript selectable while the card is open.
                        ui.style_mut().interaction.selectable_labels = false;
                        ui.label(
                            crate::common::rich(
                                &theme,
                                label,
                                theme.font(tokens.font_size_md, Weight::Medium),
                            )
                            .color(theme.text()),
                        );
                        if option.is_some_and(|option| option.recommended) {
                            ui.add(
                                Badge::new(strings::QUESTION_RECOMMENDED)
                                    .tone(Tone::Info)
                                    .size(Size::Sm),
                            );
                        }
                    });
                    if let Some(description) = option.and_then(|option| option.description.as_ref())
                    {
                        ui.scope(|ui| {
                            ui.visuals_mut().override_text_color = Some(theme.muted());
                            // The row takes the press: its description selects no text.
                            ui.style_mut().interaction.selectable_labels = false;
                            let shown = Markdown::new(("description", index), description.as_str())
                                .images(kept.images)
                                .small()
                                .show(ui);
                            described = Some(shown.document);
                            kept.follow(shown.clicked_link);
                        });
                    }
                });
            let rect = Rect::from_min_max(
                pos2(left - INSET, content.response.rect.min.y),
                pos2(left + row_width + INSET, content.response.rect.max.y),
            );
            memory::store(ui.ctx(), row_id, rect);
            if last_rect != Some(rect) {
                crate::common::lay_out_again(ui.ctx(), last_rect.is_none(), "an answer measured");
            }
            let hovered = response.hovered() && editable;
            let fill = if is_chosen {
                Some(theme.raised())
            } else if hovered {
                Some(theme.hover())
            } else {
                None
            };
            let corner = rusty_theme::radius(tokens.radius_lg);
            if let Some(fill) = fill {
                let mut shapes = vec![Shape::rect_filled(rect, corner, fill)];
                if is_chosen {
                    shapes.push(Shape::rect_stroke(
                        rect,
                        corner,
                        Stroke::new(1.0, theme.border()),
                        egui::StrokeKind::Inside,
                    ));
                }
                ui.painter().set(background, Shape::Vec(shapes));
            } else if index > 0 {
                let previous_marked: bool =
                    memory::load(ui.ctx(), group_id.with(("marked", index - 1))).unwrap_or(false);
                if !previous_marked {
                    ui.painter().set(
                        divider,
                        Shape::hline(
                            (rect.min.x + INSET)..=(rect.max.x - INSET),
                            rect.min.y + 0.5,
                            Stroke::new(1.0, theme.border()),
                        ),
                    );
                }
            }
            memory::store(ui.ctx(), group_id.with(("marked", index)), fill.is_some());
            let mark = Rect::from_center_size(
                Pos2::new(rect.max.x - 12.0 - 8.0, rect.center().y),
                Vec2::splat(16.0),
            );
            if single {
                if is_chosen {
                    Glyph::Check.paint(ui.painter(), mark, theme.text());
                }
            } else {
                // The checkbox of a question that can be answered: no dashes, as in ui-components.
                let state = CheckMark {
                    checked: is_chosen,
                    enabled: true,
                    ..CheckMark::default()
                };
                paint_checkbox_mark(ui, mark, state, &theme);
            }
            if focus_visible(&response) {
                paint_focus_inset(ui.painter(), rect, corner, &theme);
            }
            let name = match option {
                Some(option) if option.recommended => {
                    format!("{label} {}", strings::QUESTION_RECOMMENDED)
                }
                _ => label.clone(),
            };
            let role = if single {
                Role::RadioButton
            } else {
                Role::CheckBox
            };
            crate::common::access::info_selected(&response, role, true, is_chosen, &name);
            accesskit_node(ui.ctx(), row_id, &mut |node| {
                node.set_role(role);
                node.set_toggled(if is_chosen {
                    egui::accesskit::Toggled::True
                } else {
                    egui::accesskit::Toggled::False
                });
                if let Some(described) = &described {
                    node.set_description(crate::markdown::document_plain_text(described));
                }
                if !editable {
                    node.set_read_only();
                }
            });
            if request.as_deref() == Some(value.as_str()) || (focus_answer && index == stop) {
                response.request_focus();
            }
            focus_clicked(&response);
            if response.has_focus() {
                focused = option.map(|option| option.id.clone());
                if single {
                    let moved = Group::RADIOS.target(ui, row_id, index, count, |_| true);
                    if let Some(next) = moved {
                        picked = Some((next, true));
                    }
                }
            }
            if response.clicked() && editable {
                picked = Some((index, false));
            }
        }
    });
    let label = title.to_owned();
    let group_role = if single {
        Role::RadioGroup
    } else {
        Role::Group
    };
    crate::common::access::info_labeled(&group.response, group_role, true, &label);
    if let Some((index, by_arrow)) = picked
        && let Some((value, ..)) = values.get(index)
    {
        let value = value.clone();
        if single {
            if editable {
                if value == OTHER {
                    draft.option_ids.clear();
                    draft.other = true;
                } else {
                    draft.option_ids = vec![value.clone()];
                    draft.other = false;
                }
            }
            if by_arrow {
                kept.focus_option = Some(value.clone());
                ui.ctx().request_repaint();
            }
        } else if value == OTHER {
            draft.other = !draft.other;
        } else if let Some(at) = draft.option_ids.iter().position(|id| *id == value) {
            draft.option_ids.remove(at);
        } else {
            draft.option_ids.push(value.clone());
        }
        // Choosing Other by a press or Space moves to its field; an arrow keeps focus on the radio.
        if value == OTHER && draft.other && !by_arrow && editable {
            kept.focus_other = true;
            ui.ctx().request_repaint();
        }
    }
    focused
}

/// An option's preview: Markdown on the canvas in a bordered box, at most 240 px tall
/// (`.ui-chat-question__preview { padding: 8px 10px; max-height: 240px }`). Answers the link
/// followed in it.
fn preview_panel(
    ui: &mut Ui,
    option: &ChatQuestionOption,
    images: crate::MarkupImagePolicy,
) -> Option<String> {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let name = strings::question_preview(&option.label);
    let shown = Frame::new()
        .fill(theme.canvas())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(rusty_theme::radius(tokens.radius))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::ScrollArea::vertical()
                .id_salt(("preview", &option.id))
                .max_height(240.0 - 16.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    Markdown::new(
                        ("preview", &option.id),
                        option.preview.as_deref().unwrap_or(""),
                    )
                    .images(images)
                    .show(ui)
                    .clicked_link
                })
                .inner
        });
    crate::common::access::info_labeled(&shown.response, Role::Group, true, &name);
    shown.inner
}
