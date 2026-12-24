//! A command palette's entries: the commands on each page, and how a query ranks them
//! (RC-COMMAND-PALETTE-2.7, RC-COMMAND-PALETTE-2.8).

use std::sync::Arc;

use crate::common::sort::OrderOnce as _;
use crate::{Glyph, MatchOptions, Tone, normalize_match_text};

/// One entry of a command palette.
#[derive(Clone, Debug, PartialEq)]
pub enum CommandEntry {
    /// A command.
    Command(Command),
    /// A section of entries under a heading.
    Section {
        /// The heading.
        title: String,
        /// Its entries.
        entries: Vec<CommandEntry>,
    },
    /// A line between groups.
    Separator,
}

impl CommandEntry {
    /// A section of `entries` headed `title`.
    pub fn section(title: impl Into<String>, entries: Vec<CommandEntry>) -> Self {
        Self::Section {
            title: title.into(),
            entries,
        }
    }
}

impl From<Command> for CommandEntry {
    fn from(command: Command) -> Self {
        Self::Command(command)
    }
}

/// A command: a menu row that may carry search keywords, or open a page of further commands.
#[must_use]
#[derive(Clone, Debug, PartialEq)]
pub struct Command {
    /// What running it reports.
    pub id: String,
    /// What it reads.
    pub label: String,
    /// Words that find it without showing in it, such as synonyms.
    pub keywords: Vec<String>,
    /// A glyph before the label.
    pub glyph: Option<Glyph>,
    /// A second, muted line.
    pub description: Option<String>,
    /// The keys that run it elsewhere, shown at the row's end.
    pub shortcut: Option<String>,
    /// Danger for destructive commands.
    pub tone: Tone,
    /// Disabled commands show dimmed, match like the others and never run.
    pub enabled: bool,
    /// Running it keeps the palette open (`shouldCloseOnSelect={false}`).
    pub keep_open: bool,
    /// The commands of the page it opens; it then opens the page instead of running.
    pub commands: Option<Vec<CommandEntry>>,
}

impl Command {
    /// A command with `id` reading `label`.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            keywords: Vec::new(),
            glyph: None,
            description: None,
            shortcut: None,
            tone: Tone::Neutral,
            enabled: true,
            keep_open: false,
            commands: None,
        }
    }

    /// Search keywords.
    pub fn keywords<S: Into<String>>(mut self, keywords: impl IntoIterator<Item = S>) -> Self {
        self.keywords = keywords.into_iter().map(Into::into).collect();
        self
    }

    /// A glyph before the label.
    pub fn glyph(mut self, glyph: Glyph) -> Self {
        self.glyph = Some(glyph);
        self
    }

    /// A second, muted line.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// The keys that run it elsewhere, such as `"Ctrl+S"`.
    pub fn shortcut(mut self, shortcut: impl Into<String>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }

    /// Danger for destructive commands.
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// Enables or disables it.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Keeps the palette open after it runs.
    pub fn keep_open(mut self, keep_open: bool) -> Self {
        self.keep_open = keep_open;
        self
    }

    /// Makes it open a page of `commands` instead of running.
    pub fn page(mut self, commands: Vec<CommandEntry>) -> Self {
        self.commands = Some(commands);
        self
    }
}

/// A caller's test of a command's text (its label or a keyword) against the typed text.
pub type CommandFilter<'a> = &'a dyn Fn(&str, &str) -> bool;

/// Case and accents ignored, as the palette compares.
fn fold(text: &str) -> String {
    normalize_match_text(
        text,
        MatchOptions {
            match_words: false,
            ignore_accents: true,
        },
    )
}

/// How well one command, its label and keywords folded, matches one folded query, lower first:
/// its whole label, the start of its label, the start of a word of it, anywhere in it, then the
/// same for each keyword.
fn score_text(texts: &[String], query: &str) -> Option<u32> {
    for (position, text) in texts.iter().enumerate() {
        let base = if position == 0 { 0 } else { 4 };
        if text.starts_with(query) {
            return Some(if text == query { base } else { base + 1 });
        }
        if text
            .split(|c: char| c.is_whitespace() || c.is_ascii_punctuation())
            .any(|word| word.starts_with(query))
        {
            return Some(base + 2);
        }
        if text.contains(query) {
            return Some(base + 3);
        }
    }
    None
}

/// A command matching every typed word but not the phrase ranks after every phrase match.
const WORDS_BASE: u32 = 8;

fn score_command(
    command: &Command,
    fold: fn(&str) -> String,
    phrase: &str,
    words: &[String],
) -> Option<u32> {
    // Folded once for the phrase and every word.
    let texts: Vec<String> = std::iter::once(&command.label)
        .chain(&command.keywords)
        .map(|text| fold(text))
        .collect();
    if let Some(score) = score_text(&texts, phrase) {
        return Some(score);
    }
    if words.len() < 2 {
        return None;
    }
    let mut best = u32::MAX;
    for word in words {
        best = best.min(score_text(&texts, word)?);
    }
    Some(WORDS_BASE + best)
}

/// The entries a query keeps, ranked: in each section (and at the top level) the matching
/// commands by score, ties in their given order; sections keep their order and drop out without
/// a match, and separators drop out while a query narrows. A `filter` replaces the ranking: it
/// keeps a command when it accepts the label or a keyword, in the given order. A blank query
/// keeps every entry (RC-COMMAND-PALETTE-2.7).
pub fn rank_commands(
    entries: &[CommandEntry],
    query: &str,
    filter: Option<CommandFilter<'_>>,
) -> Vec<CommandEntry> {
    let text = query.trim();
    if text.is_empty() {
        return entries.to_vec();
    }
    // Separators fold to spaces: typed alone they are looked for as they are.
    let fold = if fold(text).trim().is_empty() {
        str::to_lowercase
    } else {
        fold
    };
    let phrase = fold(text);
    let words: Vec<String> = text.split_whitespace().map(fold).collect();
    let score = |command: &Command| match filter {
        Some(filter) => std::iter::once(&command.label)
            .chain(&command.keywords)
            .any(|candidate| filter(candidate, text))
            .then_some(0),
        None => score_command(command, fold, &phrase, &words),
    };
    rank_entries(entries, &score)
}

fn rank_entries(
    entries: &[CommandEntry],
    score: &dyn Fn(&Command) -> Option<u32>,
) -> Vec<CommandEntry> {
    let mut kept = Vec::new();
    let mut run: Vec<(u32, &Command)> = Vec::new();
    let flush = |run: &mut Vec<(u32, &Command)>, kept: &mut Vec<CommandEntry>| {
        // A stable sort keeps ties in their given order.
        run.order_by_key(|(score, _)| *score);
        kept.extend(
            run.drain(..)
                .map(|(_, command)| CommandEntry::Command(command.clone())),
        );
    };
    for entry in entries {
        match entry {
            CommandEntry::Section { title, entries } => {
                flush(&mut run, &mut kept);
                let inner = rank_entries(entries, score);
                if !inner.is_empty() {
                    kept.push(CommandEntry::Section {
                        title: title.clone(),
                        entries: inner,
                    });
                }
            }
            CommandEntry::Command(command) => {
                if let Some(value) = score(command) {
                    run.push((value, command));
                }
            }
            CommandEntry::Separator => {}
        }
    }
    flush(&mut run, &mut kept);
    kept
}

/// The command with `id` among `entries`, inside sections too.
pub(crate) fn find_command<'e>(entries: &'e [CommandEntry], id: &str) -> Option<&'e Command> {
    entries.iter().find_map(|entry| match entry {
        CommandEntry::Command(command) if command.id == id => Some(command),
        CommandEntry::Section { entries, .. } => find_command(entries, id),
        CommandEntry::Command(_) | CommandEntry::Separator => None,
    })
}

/// The page a path of branch command ids leads to: its entries and the labels of the pages on
/// the way, following the path as far as its commands still exist and still open pages.
pub(crate) fn resolve_page<'e>(
    entries: &'e [CommandEntry],
    path: &[String],
) -> (&'e [CommandEntry], Vec<String>) {
    let mut current = entries;
    let mut labels = Vec::new();
    for id in path {
        let Some(commands) = find_command(current, id).and_then(|branch| {
            branch
                .commands
                .as_deref()
                .map(|commands| (branch.label.clone(), commands))
        }) else {
            break;
        };
        labels.push(commands.0);
        current = commands.1;
    }
    (current, labels)
}

/// The commands of `entries` in reading order, inside sections too.
pub(crate) fn commands_in(entries: &[CommandEntry]) -> Vec<&Command> {
    let mut out = Vec::new();
    for entry in entries {
        match entry {
            CommandEntry::Command(command) => out.push(command),
            CommandEntry::Section { entries, .. } => out.extend(commands_in(entries)),
            CommandEntry::Separator => {}
        }
    }
    out
}

/// The commands a typed text keeps on a page, ranked once for as long as neither changes
/// (RC-COMMAND-PALETTE-2.9).
#[derive(Debug)]
pub(crate) struct Ranked {
    query: String,
    page: Vec<CommandEntry>,
    pub shown: Vec<CommandEntry>,
}

impl Ranked {
    /// The ranking of `page` for `query`: the one `kept`, where it still holds.
    pub fn of(kept: &mut Option<Arc<Self>>, page: &[CommandEntry], query: &str) -> Arc<Self> {
        if let Some(kept) = kept
            && kept.query == query
            && kept.page == page
        {
            return Arc::clone(kept);
        }
        Arc::clone(kept.insert(Arc::new(Self {
            query: query.to_owned(),
            page: page.to_vec(),
            shown: rank_commands(page, query, None),
        })))
    }
}

/// One row of a palette's list.
#[derive(Clone, Copy, Debug)]
pub(crate) enum PaletteRow<'e> {
    /// A line between groups.
    Separator,
    /// A section's heading.
    Title(&'e str),
    /// A command.
    Command(&'e Command),
}

/// What a row's height depends on: its texts never wrap, so its lines are those it is written in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum RowKind {
    /// A line between groups.
    Separator,
    /// A heading of so many lines.
    Title(usize),
    /// A command whose label and description have so many lines.
    Command(usize, Option<usize>),
}

impl PaletteRow<'_> {
    /// What its height depends on.
    pub fn kind(&self) -> RowKind {
        let lines = |text: &str| text.matches('\n').count();
        match self {
            Self::Separator => RowKind::Separator,
            Self::Title(title) => RowKind::Title(lines(title)),
            Self::Command(command) => RowKind::Command(
                lines(&command.label),
                command.description.as_deref().map(lines),
            ),
        }
    }
}

/// The rows of `entries` in reading order, the sections' under their headings.
pub(crate) fn rows_of(entries: &[CommandEntry]) -> Vec<PaletteRow<'_>> {
    let mut rows = Vec::new();
    for entry in entries {
        match entry {
            CommandEntry::Separator => rows.push(PaletteRow::Separator),
            CommandEntry::Command(command) => rows.push(PaletteRow::Command(command)),
            CommandEntry::Section { title, entries } => {
                rows.push(PaletteRow::Title(title));
                rows.extend(rows_of(entries));
            }
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-COMMAND-PALETTE-2.9: the commands are ranked again only for another text or page.
    #[test]
    fn a_ranking_is_kept_while_nothing_changed() {
        let mut kept = None;
        let mut page = sample();
        let first = Ranked::of(&mut kept, &page, "open");
        assert_eq!(labels(&first.shown).len(), 3);
        assert!(Arc::ptr_eq(
            &first,
            &Ranked::of(&mut kept, &page.clone(), "open")
        ));
        let typed = Ranked::of(&mut kept, &page, "open re");
        assert_eq!(labels(&typed.shown), ["Open recent", "Reopen closed tab"]);
        page.push(Command::new("h", "Open remote").into());
        let grown = Ranked::of(&mut kept, &page, "open re");
        assert_eq!(
            labels(&grown.shown),
            ["Open recent", "Reopen closed tab", "Open remote"]
        );
    }

    fn labels(entries: &[CommandEntry]) -> Vec<String> {
        commands_in(entries)
            .iter()
            .map(|command| command.label.clone())
            .collect()
    }

    fn sample() -> Vec<CommandEntry> {
        vec![
            Command::new("a", "Open recent").into(),
            Command::new("b", "Reopen closed tab").into(),
            Command::new("c", "Open").into(),
            Command::new("d", "Copy path")
                .keywords(["clipboard"])
                .into(),
            Command::new("e", "Résumé export").into(),
            CommandEntry::Separator,
            CommandEntry::section(
                "Window",
                vec![
                    Command::new("f", "New window").into(),
                    Command::new("g", "Close window").into(),
                ],
            ),
        ]
    }

    // RC-COMMAND-PALETTE-2.7: whole label, start, word start, anywhere, then keywords.
    #[test]
    fn ranks_by_where_the_text_matches() {
        let ranked = rank_commands(&sample(), "open", None);
        assert_eq!(
            labels(&ranked),
            ["Open", "Open recent", "Reopen closed tab"]
        );
        assert_eq!(
            labels(&rank_commands(&sample(), "CLIP", None)),
            ["Copy path"]
        );
        assert_eq!(
            labels(&rank_commands(&sample(), "resume", None)),
            ["Résumé export"]
        );
        assert_eq!(labels(&rank_commands(&sample(), "  ", None)).len(), 7);
    }

    // RC-COMMAND-PALETTE-2.7: a separator typed alone is looked for as it is.
    #[test]
    fn a_separator_alone_finds_the_commands_that_hold_it() {
        let entries = [
            Command::new("a", "Sign-in options").into(),
            Command::new("b", "Open recent").into(),
            Command::new("c", "Import/export").into(),
        ];
        let found = |query| labels(&rank_commands(&entries, query, None));
        assert_eq!(found("-"), ["Sign-in options"]);
        assert_eq!(found("/"), ["Import/export"]);
        assert_eq!(found("_").len(), 0);
        assert_eq!(found("sign_in"), ["Sign-in options"]);
    }

    // RC-COMMAND-PALETTE-2.7: words in any order match after phrases; sections keep order.
    #[test]
    fn words_match_in_any_order() {
        assert_eq!(
            labels(&rank_commands(&sample(), "window  close", None)),
            ["Close window"]
        );
        let ranked = rank_commands(&sample(), "window", None);
        assert!(matches!(&ranked[0], CommandEntry::Section { title, .. } if title == "Window"));
        let starts: &dyn Fn(&str, &str) -> bool = &|text, query| text.starts_with(query);
        assert_eq!(
            labels(&rank_commands(&sample(), "Open", Some(starts))),
            ["Open recent", "Open"]
        );
    }
}
