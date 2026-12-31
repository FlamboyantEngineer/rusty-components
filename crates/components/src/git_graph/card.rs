//! A commit's card, laid out as a code editor's graph hover: the author and when, the co-authors
//! and the committer, the whole message, how much it changed, the refs, and the hash to copy with
//! a link to the commit's page (RC-GIT-GRAPH-1.3).

use egui::{Stroke, Ui, vec2};
use rusty_theme::{Size, Theme, Weight};

use super::model::{GitChangeStats, GitCommit, GitCommitLink, GitPerson};
use super::rows::{chips_width, lane_fill, paint_chips};
use crate::common::text;
use crate::{Avatar, CopyButton, Glyph, Link, RelativeTime, Underline};

/// What one person did for a commit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    Author,
    CoAuthor,
    Committer,
}

/// The card's width (`.ui-git-graph-card { width: 420px }`) less the hover card's padding.
const WIDTH: f32 = 396.0;
/// The date reads relative to now for this many days, as `30 days ago`, before the full date.
const RELATIVE_DAYS: u32 = 3650;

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

/// The person's name: a `mailto:` link where the address is known.
fn name(ui: &mut Ui, person: &GitPerson, theme: &Theme) {
    let size = theme.tokens.font_size_sm;
    match &person.email {
        Some(email) => {
            ui.add(
                Link::new(person.name.clone())
                    .url(format!("mailto:{email}"))
                    .underline(Underline::Hover)
                    .standalone(true)
                    .font_size(size),
            );
        }
        None => {
            text(
                ui,
                &person.name,
                theme.font(size, Weight::Strong),
                theme.text(),
            );
        }
    }
}

/// When the author made the change: a clock, relative to now, then the full date.
fn author_date(ui: &mut Ui, date: &str, now: f64, theme: &Theme) {
    let size = theme.tokens.font_size_sm;
    let (glyph, _) = ui.allocate_exact_size(vec2(12.0, 12.0), egui::Sense::hover());
    Glyph::Clock.paint(ui.painter(), glyph, theme.muted());
    ui.visuals_mut().override_text_color = Some(theme.muted());
    ui.add(
        RelativeTime::new(date.to_owned(), now)
            .fallback_after_days(RELATIVE_DAYS)
            .show_tooltip(false)
            .font_size(size),
    );
    if let Some(long) = crate::relative_time::long_date_time(date) {
        let note = crate::strings::git_graph_date(&long);
        text(ui, &note, theme.font(size, Weight::Regular), theme.muted());
    }
}

fn contributor_row(ui: &mut Ui, (person, role): (&GitPerson, Role), date: &str, now: f64) {
    let theme = Theme::of(ui);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
        ui.add(avatar(person, Size::Xs));
        name(ui, person, &theme);
        match role {
            Role::Author => author_date(ui, date, now, &theme),
            Role::CoAuthor | Role::Committer => {
                let note = crate::strings::git_graph_role_note(role == Role::CoAuthor);
                let font = egui::FontId::new(
                    theme.tokens.font_size_sm,
                    theme
                        .font(theme.tokens.font_size_sm, Weight::Regular)
                        .family,
                );
                ui.label(
                    egui::RichText::new(note)
                        .font(font)
                        .italics()
                        .color(theme.muted()),
                );
            }
        }
    });
}

/// `3 files changed, 12 insertions(+), 1 deletion(-)`, the lines in the colors of a diff.
fn change_stats(ui: &mut Ui, stats: GitChangeStats, theme: &Theme) {
    let font = theme.font(theme.tokens.font_size_sm, Weight::Regular);
    let mut parts = vec![(
        crate::strings::git_graph_files_changed(stats.files),
        theme.text(),
    )];
    if stats.insertions > 0 {
        parts.push((
            crate::strings::git_graph_insertions(stats.insertions),
            theme.tokens.success.color(),
        ));
    }
    if stats.deletions > 0 {
        parts.push((
            crate::strings::git_graph_deletions(stats.deletions),
            theme.tokens.danger.color(),
        ));
    }
    let mut job = egui::text::LayoutJob::default();
    for (index, (words, color)) in parts.into_iter().enumerate() {
        if index > 0 {
            job.append(
                ", ",
                0.0,
                egui::TextFormat::simple(font.clone(), theme.text()),
            );
        }
        job.append(&words, 0.0, egui::TextFormat::simple(font.clone(), color));
    }
    ui.label(job);
}

/// Draws the card's content (`.ui-git-graph-card`).
pub(crate) fn card_ui(
    ui: &mut Ui,
    commit: &GitCommit,
    (now, color, link): (f64, usize, Option<GitCommitLink>),
) {
    let theme = Theme::of(ui);
    ui.set_width(WIDTH);
    ui.spacing_mut().item_spacing.y = 4.0;
    let people = egui::UiBuilder::new()
        .accessibility_role(egui::accesskit::Role::List)
        .accessibility_label(crate::strings::GIT_GRAPH_CONTRIBUTORS);
    crate::common::access::scope(ui, people, |ui| {
        for person in contributors(commit) {
            contributor_row(ui, person, &commit.date, now);
        }
    });
    ui.add_space(8.0);
    let font = theme.font(theme.tokens.font_size_sm, Weight::Regular);
    text(ui, &commit.subject, font.clone(), theme.text());
    if let Some(body) = &commit.body {
        ui.add_space(4.0);
        text(ui, body, font, theme.text());
    }
    if let Some(stats) = commit.stats {
        rule(ui, &theme);
        change_stats(ui, stats, &theme);
    }
    let refs = commit.ordered_refs();
    if !refs.is_empty() {
        ui.add_space(4.0);
        let width = chips_width(ui, &refs, &theme);
        let (rect, _) = ui.allocate_exact_size(vec2(width, 18.0), egui::Sense::hover());
        let fill = lane_fill(&theme, color);
        paint_chips(ui, ui.painter(), (rect.min.x, rect.center().y), &refs, fill);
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
        if let Some(link) = link {
            let (bar, _) = ui.allocate_exact_size(vec2(9.0, 16.0), egui::Sense::hover());
            ui.painter().vline(
                bar.center().x,
                bar.y_range(),
                Stroke::new(1.0, theme.border()),
            );
            ui.add(
                Link::new(link.label)
                    .url(link.url)
                    .external(true)
                    .underline(Underline::Hover)
                    .font_size(theme.tokens.font_size_sm),
            );
        }
    });
}
