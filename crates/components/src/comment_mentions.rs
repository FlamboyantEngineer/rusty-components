//! Mentions in a comment's stored text: what a mention names, and how a mention is written into
//! the text and read back out of it (`specs/COMMENT-COMPOSER.md`, RC-COMMENT-COMPOSER-2, after
//! ui-components' `comment-mentions.ts`).
//!
//! Offsets are byte offsets into the text. Every character the format looks at (`@`, `[`, `]`,
//! `(`, `)`, `\` and backticks) is ASCII, so the offsets always fall on character boundaries.

use std::collections::{HashMap, VecDeque};

/// The most UTF-16 code units a mention's name or id holds, as ui-components counts them.
const MAX_PART_LENGTH: usize = 256;

/// Someone or something the reader can mention: a person, a group, an assistant
/// (`MentionCandidate`, RC-COMMENT-COMPOSER-2.4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MentionCandidate {
    /// What the mention names: `person` (the default), `group`, `assistant` or a kind of the
    /// host's own, in lower-case ASCII letters, digits and hyphens.
    pub kind: String,
    /// The stable id within its kind.
    pub id: String,
    /// The displayed name.
    pub name: String,
    /// A second line in the suggestion list, such as a role.
    pub description: Option<String>,
    /// How many people a group holds, shown in the suggestion list.
    pub count: Option<u64>,
    /// The initials the avatar shows; taken from the name by default.
    pub initials: Option<String>,
    /// Picks the avatar's color slot; the name by default.
    pub color_key: Option<String>,
}

impl MentionCandidate {
    /// A person `id` named `name`.
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            kind: "person".to_owned(),
            id: id.into(),
            name: name.into(),
            description: None,
            count: None,
            initials: None,
            color_key: None,
        }
    }

    /// What the mention names: `group`, `assistant` or a kind of the host's own.
    #[must_use]
    pub fn kind(mut self, kind: impl Into<String>) -> Self {
        self.kind = kind.into();
        self
    }

    /// A second line in the suggestion list, such as a role.
    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// How many people a group holds.
    #[must_use]
    pub fn count(mut self, count: u64) -> Self {
        self.count = Some(count);
        self
    }

    /// The initials the avatar shows.
    #[must_use]
    pub fn initials(mut self, initials: impl Into<String>) -> Self {
        self.initials = Some(initials.into());
        self
    }

    /// Picks the avatar's color slot.
    #[must_use]
    pub fn color_key(mut self, key: impl Into<String>) -> Self {
        self.color_key = Some(key.into());
        self
    }

    /// The key that tells suggestions apart: kind and id together, so a group may share a
    /// person's id (`toMentionKey`).
    pub fn key(&self) -> String {
        mention_key(&self.kind, &self.id)
    }
}

/// The key of a mention of `kind` and `id`, unique within a list of suggestions.
pub fn mention_key(kind: &str, id: &str) -> String {
    format!("{kind}\u{1f}{id}")
}

/// A run of a comment's text: plain text, or one mention with the raw text it was written as and
/// what it names (`CommentTextSegment`, RC-COMMENT-COMPOSER-2.3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommentTextSegment {
    /// Plain text.
    Text(String),
    /// A mention.
    Mention {
        /// The raw token, as it stands in the text.
        text: String,
        /// The id it names.
        id: String,
        /// The name it shows.
        name: String,
        /// What it names: `person`, `group`, `assistant` or the host's own kind.
        kind: String,
    },
}

impl CommentTextSegment {
    /// The raw text of the run; the runs of a text join back into it.
    pub fn text(&self) -> &str {
        match self {
            Self::Text(text) | Self::Mention { text, .. } => text,
        }
    }
}

/// Why a candidate cannot be written as a mention token (RC-COMMENT-COMPOSER-2.4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MentionError {
    /// The kind is not lower-case ASCII letters, digits and hyphens starting with a letter, or is
    /// longer than 64.
    Kind(String),
    /// A name or id is blank, longer than 256 UTF-16 units or spans lines.
    Part,
}

impl std::fmt::Display for MentionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Kind(kind) => write!(f, "mention kind \"{kind}\" is not lower-case words"),
            Self::Part => f.write_str(
                "mention names and ids must each be a nonblank line of up to 256 UTF-16 units",
            ),
        }
    }
}

impl std::error::Error for MentionError {}

/// `^[a-z][a-z0-9-]{0,63}$`.
fn is_kind(kind: &str) -> bool {
    let mut chars = kind.chars();
    chars.next().is_some_and(|first| first.is_ascii_lowercase())
        && kind.len() <= 64
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// A nonblank line of at most 256 UTF-16 units.
fn is_mention_part(text: &str) -> bool {
    text.encode_utf16().count() <= MAX_PART_LENGTH
        && !text.trim().is_empty()
        && !text.contains(['\r', '\n'])
}

/// Whether a kind character may stand in an opener: `[a-zA-Z0-9_-]`.
fn is_opener_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-'
}

/// The opener `@kind[` starting at `at`: the end of its kind and of the opener.
fn opener_at(text: &str, at: usize) -> Option<(usize, usize)> {
    let bytes = text.as_bytes();
    if bytes.get(at) != Some(&b'@') {
        return None;
    }
    let mut end = at + 1;
    while bytes.get(end).copied().is_some_and(is_opener_char) {
        end += 1;
    }
    (bytes.get(end) == Some(&b'[')).then_some((end, end + 1))
}

/// Quotes backslashes, the part's closer and embedded mention openers.
fn escape_mention_part(text: &str, closer: char) -> String {
    let mut out = String::with_capacity(text.len());
    for (at, c) in text.char_indices() {
        if c == '\\' || c == closer || (c == '@' && opener_at(text, at).is_some()) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// A name or id read from `start` up to its closer: its value and the end after the closer. A
/// line break or a fresh opener ends the read without a value, so an unfinished token cannot
/// swallow a later one.
fn read_mention_part(text: &str, start: usize, closer: u8) -> Option<(String, usize)> {
    let bytes = text.as_bytes();
    let mut value = String::new();
    // Room for a backslash before each unit; the decoded length is checked after.
    let mut budget = 2 * MAX_PART_LENGTH + 1;
    let mut at = start;
    while at < text.len() && budget > 0 {
        let c = text.get(at..).unwrap_or_default().chars().next()?;
        let byte = *bytes.get(at)?;
        if byte == closer {
            return Some((value, at + 1));
        }
        if byte == b'\n' || byte == b'\r' {
            return None;
        }
        if byte == b'@' && opener_at(text, at).is_some() {
            return None;
        }
        if byte == b'\\'
            && let Some(&next) = bytes.get(at + 1)
            && (next == b'\\' || next == closer || next == b'@')
        {
            value.push(next as char);
            at += 2;
            budget = budget.saturating_sub(2);
            continue;
        }
        value.push(c);
        at += c.len_utf8();
        budget = budget.saturating_sub(c.len_utf16());
    }
    None
}

/// Writes a candidate as the default mention token: `@[Name](id)` for a person,
/// `@kind[Name](id)` for another kind (`serializeMention`, RC-COMMENT-COMPOSER-2.4).
///
/// # Errors
///
/// Refuses a kind that is not lower-case words and a name or id the parser could not read back.
pub fn serialize_mention(candidate: &MentionCandidate) -> Result<String, MentionError> {
    let kind = candidate.kind.as_str();
    if !is_kind(kind) {
        return Err(MentionError::Kind(kind.to_owned()));
    }
    if !is_mention_part(&candidate.name) || !is_mention_part(&candidate.id) {
        return Err(MentionError::Part);
    }
    let prefix = if kind == "person" { "" } else { kind };
    Ok(format!(
        "@{prefix}[{}]({})",
        escape_mention_part(&candidate.name, ']'),
        escape_mention_part(&candidate.id, ')')
    ))
}

/// The mention, or the literal text of a malformed token, starting at `at` (`readMention`).
fn read_mention(text: &str, at: usize) -> Option<CommentTextSegment> {
    let (kind_end, open_end) = opener_at(text, at)?;
    let kind = match text.get(at + 1..kind_end).unwrap_or_default() {
        "" => "person",
        kind => kind,
    };
    let name = read_mention_part(text, open_end, b']');
    let id = name.as_ref().and_then(|(_, end)| {
        (text.as_bytes().get(*end) == Some(&b'('))
            .then(|| read_mention_part(text, end + 1, b')'))
            .flatten()
    });
    let (Some((name, _)), Some((id, id_end))) = (name, id) else {
        return Some(CommentTextSegment::Text(
            text.get(at..open_end).unwrap_or_default().to_owned(),
        ));
    };
    let raw = text.get(at..id_end).unwrap_or_default().to_owned();
    if !is_kind(kind) || !is_mention_part(&name) || !is_mention_part(&id) {
        return Some(CommentTextSegment::Text(raw));
    }
    Some(CommentTextSegment::Mention {
        text: raw,
        id,
        name,
        kind: kind.to_owned(),
    })
}

/// The closing backtick runs of each length, in order, with the start of the paragraph each
/// stands in, so an unmatched backtick cannot quote past a blank line.
fn index_code_fences(text: &str) -> HashMap<usize, VecDeque<(usize, usize)>> {
    let bytes = text.as_bytes();
    let mut fences: HashMap<usize, VecDeque<(usize, usize)>> = HashMap::new();
    let mut paragraph = 0;
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        match byte {
            b'`' => {
                let start = at;
                while bytes.get(at) == Some(&b'`') {
                    at += 1;
                }
                fences
                    .entry(at - start)
                    .or_default()
                    .push_back((at, paragraph));
            }
            b'\r' | b'\n' => {
                // A line break, spaces or tabs, then another line break: a blank line.
                let mut end = at + 1;
                if byte == b'\r' && bytes.get(end) == Some(&b'\n') {
                    end += 1;
                }
                let mut gap = end;
                while matches!(bytes.get(gap), Some(b' ' | b'\t')) {
                    gap += 1;
                }
                if matches!(bytes.get(gap), Some(b'\r' | b'\n')) {
                    paragraph = gap + 1;
                    at = gap + 1;
                } else {
                    at = end;
                }
            }
            _ => at += 1,
        }
    }
    fences
}

/// A quoted span or a token of the text, in order.
struct Span {
    start: usize,
    end: usize,
    mention: Option<CommentTextSegment>,
}

/// Walks quoted spans (escapes and code spans) and complete tokens once.
fn scan_mentions(text: &str) -> Vec<Span> {
    let bytes = text.as_bytes();
    let mut spans = Vec::new();
    let mut fences = None;
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        match byte {
            b'\\' => {
                let next = text
                    .get(at + 1..)
                    .unwrap_or_default()
                    .chars()
                    .next()
                    .map_or(0, char::len_utf8);
                spans.push(Span {
                    start: at,
                    end: at + 1 + next,
                    mention: None,
                });
                at += 1 + next;
            }
            b'`' => {
                let mut run_end = at + 1;
                while bytes.get(run_end) == Some(&b'`') {
                    run_end += 1;
                }
                let ends = fences
                    .get_or_insert_with(|| index_code_fences(text))
                    .get_mut(&(run_end - at));
                let mut close = ends.as_ref().and_then(|ends| ends.front().copied());
                if let Some(ends) = ends {
                    ends.pop_front();
                    while close.is_some_and(|(end, _)| end <= run_end) {
                        close = ends.pop_front();
                    }
                }
                let end = match close {
                    Some((end, paragraph)) if paragraph <= at => end,
                    _ => run_end,
                };
                if end != run_end {
                    spans.push(Span {
                        start: at,
                        end,
                        mention: None,
                    });
                }
                at = end;
            }
            b'@' => match read_mention(text, at) {
                Some(mention) => {
                    let end = at + mention.text().len();
                    spans.push(Span {
                        start: at,
                        end,
                        mention: Some(mention),
                    });
                    at = end;
                }
                None => at += 1,
            },
            _ => at += 1,
        }
    }
    spans
}

/// Whether a mention may start at `offset`: not inside a code span or after a backslash
/// (`canMentionAt`, RC-COMMENT-COMPOSER-2.1).
pub fn can_mention_at(text: &str, offset: usize) -> bool {
    if !text.contains(['`', '\\']) {
        return true;
    }
    for span in scan_mentions(text) {
        if span.start > offset {
            break;
        }
        if offset < span.end {
            return false;
        }
    }
    true
}

/// Splits text into plain runs and the mentions [`serialize_mention`] writes; text inside a code
/// span and an escaped `@` stay plain, and the runs always join back into the text
/// (`parseMentions`, RC-COMMENT-COMPOSER-2.3).
pub fn parse_mentions(text: &str) -> Vec<CommentTextSegment> {
    let mut segments = Vec::new();
    let mut plain = 0;
    for span in scan_mentions(text) {
        let Some(mention @ CommentTextSegment::Mention { .. }) = span.mention else {
            continue;
        };
        if span.start > plain {
            segments.push(CommentTextSegment::Text(
                text.get(plain..span.start).unwrap_or_default().to_owned(),
            ));
        }
        segments.push(mention);
        plain = span.end;
    }
    if plain < text.len() {
        segments.push(CommentTextSegment::Text(
            text.get(plain..).unwrap_or_default().to_owned(),
        ));
    }
    segments
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mention(text: &str, id: &str, name: &str, kind: &str) -> CommentTextSegment {
        CommentTextSegment::Mention {
            text: text.to_owned(),
            id: id.to_owned(),
            name: name.to_owned(),
            kind: kind.to_owned(),
        }
    }

    #[test]
    fn serializes_and_parses_back() {
        let ana = MentionCandidate::new("a)1", "Ana ] Lo");
        let token = serialize_mention(&ana).unwrap();
        assert_eq!(token, r"@[Ana \] Lo](a\)1)");
        assert_eq!(
            parse_mentions(&format!("Hi {token}!")),
            vec![
                CommentTextSegment::Text("Hi ".into()),
                mention(&token, "a)1", "Ana ] Lo", "person"),
                CommentTextSegment::Text("!".into()),
            ]
        );
        let team = MentionCandidate::new("7", "Team").kind("group");
        assert_eq!(serialize_mention(&team).unwrap(), "@group[Team](7)");
        assert_eq!(
            serialize_mention(&MentionCandidate::new("1", "A").kind("Bad")),
            Err(MentionError::Kind("Bad".into()))
        );
        assert_eq!(
            serialize_mention(&MentionCandidate::new(" ", "A")),
            Err(MentionError::Part)
        );
    }

    // RC-COMMENT-COMPOSER-2.5: a quoted token and a bare `@Ana` stay text; a code span crosses one
    // line break and a blank line ends it.
    #[test]
    fn quoted_tokens_stay_text() {
        assert_eq!(
            parse_mentions("@Ana and @"),
            vec![CommentTextSegment::Text("@Ana and @".into())]
        );
        assert_eq!(
            parse_mentions("`one\n@[Ana](1)`").len(),
            1,
            "a span across one break"
        );
        assert_eq!(parse_mentions("`@[Ana](1)`").len(), 1);
        assert_eq!(parse_mentions(r"\@[Ana](1)").len(), 1);
        // A blank line ends the paragraph, so a stray backtick quotes nothing after it.
        let text = "` stray\n\n@[Ana](1)";
        assert!(
            parse_mentions(text)
                .iter()
                .any(|s| matches!(s, CommentTextSegment::Mention { .. }))
        );
        assert!(!can_mention_at("`code @ x`", 6));
        assert!(can_mention_at("plain @", 6));
    }

    // RC-COMMENT-COMPOSER-2.5: a fresh opener starts a new token; the runs join back.
    #[test]
    fn a_fresh_opener_starts_a_new_token() {
        let segments = parse_mentions("@[First](oops and @[Ana](a)");
        assert_eq!(segments.len(), 2);
        assert_eq!(segments[1], mention("@[Ana](a)", "a", "Ana", "person"));
        let joined: String = segments.iter().map(CommentTextSegment::text).collect();
        assert_eq!(joined, "@[First](oops and @[Ana](a)");
    }
}
