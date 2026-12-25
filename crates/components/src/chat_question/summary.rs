//! An answered card's summary and a dismissed card's line (RC-CHAT-QUESTION-4).

use egui::{Frame, Margin, Pos2, Rect, Stroke, Ui, Vec2, accesskit::Role};
use rusty_theme::{Theme, Weight};

use super::{
    model::{ChatQuestionData, answer_choices},
    split_question,
};
use crate::{Glyph, Markdown, strings};

/// One group per question: its title, then the chosen options and words as raised rows with a
/// check, or "No answer". Answers the link followed in an option's description.
pub(super) fn answered(
    ui: &mut Ui,
    data: &ChatQuestionData,
    images: crate::MarkupImagePolicy,
) -> Option<String> {
    let mut followed = None;
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    // .ui-chat-question__summary { gap: 14px }
    ui.spacing_mut().item_spacing.y = 14.0;
    for item in &data.questions {
        let split = split_question(ui.ctx(), &item.question);
        let title: &str = &split.title;
        let answer = data
            .answers
            .iter()
            .find(|answer| answer.question_id == item.id);
        let group = ui.scope(|ui| {
            // .ui-chat-question__summary-item { gap: 8px }
            ui.spacing_mut().item_spacing.y = 8.0;
            // .ui-chat-question__summary-question { muted; font-size: lg; line-height: 1.4 }
            crate::common::muted_text(ui, title, tokens.font_size_lg);
            let choices = answer
                .map(|answer| answer_choices(item, answer))
                .unwrap_or_default();
            if choices.is_empty() {
                ui.label(
                    crate::common::rich_body(ui, strings::QUESTION_NO_ANSWER).color(theme.muted()),
                );
                return;
            }
            let list = ui.scope(|ui| {
                // .ui-chat-question__summary-choices { gap: 4px; margin: 0 -inset }
                ui.spacing_mut().item_spacing.y = 4.0;
                for (index, choice) in choices.iter().enumerate() {
                    let full = ui.available_width();
                    let left = ui.cursor().min.x;
                    let background = ui.painter().add(egui::Shape::Noop);
                    let row = Frame::new()
                        .inner_margin(Margin {
                            left: 0,
                            right: 30,
                            top: 10,
                            bottom: 10,
                        })
                        .show(ui, |ui| {
                            ui.set_width((full - 30.0).max(0.0));
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.label(
                                crate::common::rich(
                                    &theme,
                                    &choice.label,
                                    theme.font(tokens.font_size_md, Weight::Medium),
                                )
                                .color(theme.text()),
                            );
                            if let Some(description) = choice.description {
                                ui.scope(|ui| {
                                    ui.visuals_mut().override_text_color = Some(theme.muted());
                                    let shown =
                                        Markdown::new(("summary", &item.id, index), description)
                                            .images(images)
                                            .show(ui);
                                    followed = shown.clicked_link.or(followed.take());
                                });
                            }
                        });
                    let rect = Rect::from_min_max(
                        Pos2::new(left - 10.0, row.response.rect.min.y),
                        Pos2::new(left + full + 10.0, row.response.rect.max.y),
                    );
                    let corner = rusty_theme::radius(tokens.radius_lg);
                    ui.painter().set(
                        background,
                        egui::Shape::Vec(vec![
                            egui::Shape::rect_filled(rect, corner, theme.raised()),
                            egui::Shape::rect_stroke(
                                rect,
                                corner,
                                Stroke::new(1.0, theme.border()),
                                egui::StrokeKind::Inside,
                            ),
                        ]),
                    );
                    Glyph::Check.paint(
                        ui.painter(),
                        Rect::from_center_size(
                            Pos2::new(rect.max.x - 20.0, rect.center().y),
                            Vec2::splat(16.0),
                        ),
                        theme.text(),
                    );
                    let label = choice.label.clone();
                    crate::common::access::info_labeled(
                        &row.response,
                        Role::ListItem,
                        true,
                        &label,
                    );
                }
            });
            crate::common::access::info_labeled(&list.response, Role::List, true, title);
        });
        crate::common::access::info_labeled(&group.response, Role::Group, true, title);
    }
    followed
}

/// The first question's title and "Dismissed", muted on one row.
pub(super) fn dismissed(ui: &mut Ui, data: &ChatQuestionData) {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let title = data
        .questions
        .first()
        .map(|item| split_question(ui.ctx(), &item.question).title.clone())
        .unwrap_or_default();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.label(
            crate::common::rich(
                &theme,
                title,
                theme.font(tokens.font_size_md, Weight::Medium),
            )
            .color(theme.muted()),
        );
        ui.label(
            crate::common::rich(
                &theme,
                strings::QUESTION_DISMISSED,
                theme.font(tokens.font_size_sm, Weight::Regular),
            )
            .color(theme.muted()),
        );
    });
}
