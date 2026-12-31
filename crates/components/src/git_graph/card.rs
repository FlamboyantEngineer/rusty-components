//! A commit's card: who contributed, when, the whole message, the refs and the hash to copy
//! (RC-GIT-GRAPH-1.3).

use egui::{Align, Layout, Stroke, Ui, vec2};
use rusty_theme::{Size, Theme, Weight};

use super::model::{GitCommit, GitPerson};
use super::rows::{chips_width, lane_color, paint_chips};
use crate::common::{galley, text};
use crate::{Avatar, CopyButton, RelativeTime};

/// What one person did for a commit (`gitGraphRole`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    Author,
    CoAuthor,
    Committer,
}

impl Role {
    fn words(self) -> &'static str {
        match self {
            Self::Author => "Author",
            Self::CoAuthor => "Co-author",
            Self::Committer => "Committer",
        }
    }
}

/// The author, the co-authors and the committer, each person once, in their first role.
pub(crate) fn contributors(commit: &GitCommit) -> Vec<(&GitPerson, Role)> {
    let everyone = std::iter::once((&commit.author, Role::Author))
        .chain(
            commit
                .co_authors
                .iter()
                .map(|person| (person, Role::CoAuthor)),
        )
        .chain(
            commit
                .committer
                .iter()
                .map(|person| (person, Role::Committer)),
        );
    let mut listed: Vec<(&GitPerson, Role)> = Vec::new();
    for (person, role) in everyone {
        if !listed.iter().any(|(known, _)| known.same_as(person)) {
            listed.push((person, role));
        }
    }
    listed
}

fn avatar(person: &GitPerson, size: Size) -> Avatar {
    let key = person.email.clone().unwrap_or_else(|| person.name.clone());
    Avatar::new(person.name.clone())
        .color_key(key)
        .size(size)
        .decorative(true)
}

fn rule(ui: &mut Ui, theme: &Theme) {
    ui.add_space(8.0);
    let y = ui.cursor().min.y;
    ui.painter()
        .hline(ui.max_rect().x_range(), y, Stroke::new(1.0, theme.border()));
    ui.add_space(8.0);
}

fn summary(ui: &mut Ui, commit: &GitCommit, others: usize, now: f64) {
    let theme = Theme::of(ui);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.add(avatar(&commit.author, Size::Sm));
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let headline =
                crate::strings::git_graph_contributor_summary(&commit.author.name, others);
            text(
                ui,
                &headline,
                theme.font(theme.tokens.font_size, Weight::Strong),
                theme.text(),
            );
            ui.visuals_mut().override_text_color = Some(theme.muted());
            ui.add(
                RelativeTime::new(commit.date.clone(), now).font_size(theme.tokens.font_size_sm),
            );
        });
    });
}

fn contributor_row(ui: &mut Ui, person: &GitPerson, role: Role) {
    let theme = Theme::of(ui);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.add(avatar(person, Size::Xs));
        let role_text = galley(
            ui,
            role.words(),
            theme.font(theme.tokens.font_size_sm, Weight::Regular),
        );
        let room = ui.available_width() - role_text.size().x - 8.0;
        ui.allocate_ui_with_layout(
            vec2(room.max(0.0), 0.0),
            Layout::top_down(Align::Min),
            |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                text(
                    ui,
                    &person.name,
                    theme.font(theme.tokens.font_size, Weight::Regular),
                    theme.text(),
                );
                if let Some(email) = &person.email {
                    text(
                        ui,
                        email,
                        theme.font(theme.tokens.font_size_sm, Weight::Regular),
                        theme.muted(),
                    );
                }
            },
        );
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            text(
                ui,
                role.words(),
                theme.font(theme.tokens.font_size_sm, Weight::Regular),
                theme.muted(),
            );
        });
    });
}

/// Draws the card's content (`.ui-git-graph-card`).
pub(crate) fn card_ui(ui: &mut Ui, commit: &GitCommit, (now, color): (f64, usize)) {
    let theme = Theme::of(ui);
    ui.set_width(276.0);
    ui.spacing_mut().item_spacing.y = 4.0;
    let people = contributors(commit);
    summary(ui, commit, people.len().saturating_sub(1), now);
    ui.add_space(8.0);
    text(
        ui,
        &commit.subject,
        theme.font(theme.tokens.font_size, Weight::Medium),
        theme.text(),
    );
    if let Some(body) = &commit.body {
        text(
            ui,
            body,
            theme.font(theme.tokens.font_size_sm, Weight::Regular),
            theme.muted(),
        );
    }
    rule(ui, &theme);
    let title = crate::strings::GIT_GRAPH_CONTRIBUTORS.to_uppercase();
    text(
        ui,
        &title,
        theme.font(theme.tokens.font_size_xs, Weight::Medium),
        theme.muted(),
    );
    let group = egui::UiBuilder::new()
        .accessibility_role(egui::accesskit::Role::Group)
        .accessibility_label(crate::strings::GIT_GRAPH_CONTRIBUTORS);
    crate::common::access::scope(ui, group, |ui| {
        for (person, role) in &people {
            contributor_row(ui, person, *role);
        }
    });
    let refs = commit.ordered_refs();
    if !refs.is_empty() {
        ui.add_space(4.0);
        let width = chips_width(ui, &refs, &theme);
        let (rect, _) = ui.allocate_exact_size(vec2(width, 18.0), egui::Sense::hover());
        let lane = lane_color(&theme, color);
        paint_chips(ui, ui.painter(), (rect.min.x, rect.center().y), &refs, lane);
    }
    rule(ui, &theme);
    ui.horizontal(|ui| {
        let short: String = commit.hash.chars().take(7).collect();
        text(
            ui,
            &short,
            theme.mono(theme.tokens.font_size_sm),
            theme.muted(),
        );
        drop(
            CopyButton::new(commit.hash.as_str())
                .label(crate::strings::GIT_GRAPH_COPY_HASH)
                .size(Size::Sm)
                .id_salt(("git-graph-copy", &commit.hash))
                .show(ui),
        );
    });
}
