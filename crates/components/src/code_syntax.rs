//! Code highlighting as ui-components' code editor presets read it: ordered syntax rules tried at
//! each offset, the first match a typed token, everything else plain (`specs/CODE-BLOCK.md`,
//! RC-CODE-BLOCK-1.4).

use std::{ops::Range, sync::OnceLock};

use egui::{Color32, FontId, Stroke, text::TextFormat};
use regex_automata::{Anchored, Input, meta::Regex};
use rusty_theme::Theme;

/// A piece of code: its byte range and, for highlighted text, its type (`keyword`, `string`,
/// `key`, `number`, `literal`, `comment`, `punctuation`, `link` or a custom rule's).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodeToken {
    /// Byte offsets into the code.
    pub range: Range<usize>,
    /// The token's type; `None` for plain text.
    pub kind: Option<String>,
}

/// The colours of the token types, which differ between the two style sheets
/// (`labs/reference/code-block.css` and `code-editor.css`).
#[derive(Clone, Copy)]
pub(crate) struct TokenColors {
    text: Color32,
    keyword: Color32,
    key: Color32,
    link: Color32,
    string: Color32,
    number: Color32,
    muted: Color32,
    /// Invalid text, underlined; only an editor marks it.
    invalid: Option<Color32>,
}

impl TokenColors {
    /// A code block's: keys as green as strings.
    pub(crate) fn in_block(theme: &Theme) -> Self {
        let tokens = theme.tokens;
        Self {
            text: theme.text(),
            keyword: theme.accent_ink(),
            key: tokens.success.color(),
            link: theme.text(),
            string: tokens.success.color(),
            number: tokens.warning.color(),
            muted: theme.muted(),
            invalid: None,
        }
    }

    /// An editor's, whose plain text is `text`: keys and links in the accent ink.
    pub(crate) fn in_editor(theme: &Theme, text: Color32) -> Self {
        Self {
            text,
            key: theme.accent_ink(),
            link: theme.accent_ink(),
            invalid: Some(theme.tokens.danger.color()),
            ..Self::in_block(theme)
        }
    }

    /// The format of a token of type `kind`, `line` tall: numbers and literals in the warning
    /// tone, comments (italic) and punctuation muted.
    pub(crate) fn format(&self, kind: Option<&str>, font: &FontId, line: f32) -> TextFormat {
        let invalid = self.invalid.filter(|_| kind == Some("invalid"));
        let color = match kind {
            Some("keyword") => self.keyword,
            Some("key") => self.key,
            Some("link") => self.link,
            Some("string") => self.string,
            Some("number" | "literal") => self.number,
            Some("comment" | "punctuation") => self.muted,
            _ => invalid.unwrap_or(self.text),
        };
        TextFormat {
            font_id: font.clone(),
            color,
            line_height: Some(line),
            italics: kind == Some("comment"),
            underline: invalid.map_or(Stroke::NONE, |color| Stroke::new(1.0, color)),
            ..TextFormat::default()
        }
    }
}

/// What must hold just before a rule's match.
#[derive(Clone, Copy, Debug)]
enum Before {
    Any,
    /// The start of the text or of a line, or whitespace (`(?:^|(?<=\s))`).
    StartOrSpace,
    /// Not a word character (`(?<!\w)`).
    NotWord,
}

/// What must hold just after a rule's match.
#[derive(Clone, Copy, Debug)]
enum After {
    Any,
    /// Spaces or tabs, then `mark` (`(?=[ \t]*:)`).
    SpacesThen(char),
    /// A colon, then whitespace or the end (`(?=:(?:\s|$))`).
    ColonSpace,
    /// The end of the line, a Windows one included.
    LineEnd,
}

/// What a rule matches. Only a search for a closing mark reads past the line it starts on, so
/// reading code takes time in proportion to its length (RC-CODE-BLOCK-1.4).
#[derive(Debug)]
enum Pattern {
    /// A pattern that ends on its line, or on the next one after a backslash.
    Line(Regex),
    /// A pattern that may take in the line after its own.
    TwoLines(Regex),
    /// A caller's pattern, which may match over lines.
    Custom(Regex),
    /// Everything from one mark up to the next `close`, or to the end of the code.
    Block {
        open: &'static str,
        close: &'static str,
    },
    /// Everything between two of one quote mark, or to the end of the code; with `escapes`, a
    /// backslash keeps the character after it inside.
    Quoted { quote: char, escapes: bool },
    /// An HTML tag with its attributes: its start as a pattern, then everything up to `>`, the
    /// next `<` or the end of the code.
    Tag(Regex),
    /// `<!DOCTYPE …>`.
    Doctype,
}

/// How far a pattern may read past its start before the line it is on ends: a caller's pattern,
/// lines joined by backslashes and a document type.
const MAX_READ: usize = 10_000;

impl Pattern {
    /// Where the pattern may read up to from `offset`.
    fn reach(&self, source: &str, offset: usize) -> usize {
        let line_end = |from: usize| {
            source
                .get(from..)
                .unwrap_or_default()
                .find('\n')
                .map_or(source.len(), |at| from + at)
        };
        match self {
            Self::Line(_) | Self::Tag(_) => {
                let mut end = line_end(offset);
                while end < source.len()
                    && end - offset < MAX_READ
                    && source
                        .as_bytes()
                        .get(..end)
                        .unwrap_or_default()
                        .ends_with(b"\\")
                {
                    end = line_end(end + 1);
                }
                end
            }
            Self::TwoLines(_) => line_end((line_end(offset) + 1).min(source.len())),
            Self::Custom(_) | Self::Doctype => source.floor_char_boundary(offset + MAX_READ),
            Self::Block { .. } | Self::Quoted { .. } => source.len(),
        }
    }

    /// The end of the match that starts at `offset`.
    fn match_end(&self, source: &str, offset: usize) -> Option<usize> {
        let rest = source.get(offset..).unwrap_or_default();
        let find = |regex: &Regex| {
            let input = Input::new(source)
                .range(offset..self.reach(source, offset))
                .anchored(Anchored::Yes);
            regex.find(input).map(|found| found.end())
        };
        match self {
            Self::Line(regex) | Self::TwoLines(regex) | Self::Custom(regex) => find(regex),
            Self::Block { open, close } => {
                let inside = rest.strip_prefix(open)?;
                Some(
                    inside
                        .find(close)
                        .map_or(source.len(), |at| offset + open.len() + at + close.len()),
                )
            }
            Self::Quoted { quote, escapes } => {
                let inside = rest.strip_prefix(*quote)?;
                let mut escaped = false;
                let end = inside.char_indices().find_map(|(at, c)| {
                    if std::mem::take(&mut escaped) {
                        return None;
                    }
                    escaped = *escapes && c == '\\';
                    (c == *quote).then_some(at + c.len_utf8())
                });
                Some(end.map_or(source.len(), |end| offset + quote.len_utf8() + end))
            }
            Self::Tag(regex) => {
                if !rest.starts_with('<') {
                    return None;
                }
                let mut end = find(regex)?;
                let rest = source.get(end..).unwrap_or_default();
                if rest.starts_with(char::is_whitespace) {
                    end += rest.find(['<', '>']).unwrap_or(rest.len());
                }
                let rest = source.get(end..).unwrap_or_default();
                if let Some(close) = ["/>", ">"].iter().find(|close| rest.starts_with(**close)) {
                    return Some(end + close.len());
                }
                (rest.is_empty() || rest.starts_with('<')).then_some(end)
            }
            Self::Doctype => {
                let mark = "<!doctype";
                let head = rest.get(..mark.len())?;
                if !head.eq_ignore_ascii_case(mark) {
                    return None;
                }
                let within = source
                    .get(offset..self.reach(source, offset))
                    .unwrap_or_default();
                within.find('>').map(|at| offset + at + 1)
            }
        }
    }
}

#[derive(Debug)]
struct Rule {
    kind: String,
    pattern: Pattern,
    before: Before,
    after: After,
}

/// Lines longer than this stay plain, so a pasted minified file cannot stall highlighting.
const MAX_HIGHLIGHTED_LINE: usize = 5000;

/// A set of ordered syntax rules: at each offset the first rule that matches there gives a typed
/// token, and text no rule matches stays plain (`CodeSyntax` in ui-components).
#[derive(Debug)]
pub struct CodeSyntax {
    rules: Vec<Rule>,
    /// Rules are tried at the start of each word only (the presets).
    word_starts: bool,
}

impl CodeSyntax {
    /// Custom rules, each a type and a pattern in the `regex` crate's syntax, tried in order. A
    /// match may be at most 10,000 bytes long.
    ///
    /// # Errors
    ///
    /// The first pattern that does not compile, with its error.
    pub fn new<'r>(rules: impl IntoIterator<Item = (&'r str, &'r str)>) -> Result<Self, String> {
        let rules = rules
            .into_iter()
            .map(|(kind, pattern)| {
                Ok(Rule {
                    kind: kind.to_owned(),
                    pattern: Pattern::Custom(
                        Regex::new(pattern).map_err(|error| format!("{pattern}: {error}"))?,
                    ),
                    before: Before::Any,
                    after: After::Any,
                })
            })
            .collect::<Result<_, String>>()?;
        Ok(Self {
            rules,
            word_starts: false,
        })
    }

    fn match_at(&self, source: &str, offset: usize) -> Option<(usize, &str)> {
        let previous = source.get(..offset).unwrap_or_default().chars().next_back();
        for rule in &self.rules {
            let before = match rule.before {
                Before::Any => true,
                Before::StartOrSpace => previous.is_none_or(char::is_whitespace),
                Before::NotWord => !previous.is_some_and(is_word),
            };
            if !before {
                continue;
            }
            let Some(end) = rule.pattern.match_end(source, offset) else {
                continue;
            };
            if end == offset {
                continue;
            }
            let rest = source.get(end..).unwrap_or_default();
            let after = match rule.after {
                After::Any => true,
                After::SpacesThen(mark) => rest.trim_start_matches([' ', '\t']).starts_with(mark),
                After::ColonSpace => rest
                    .strip_prefix(':')
                    .is_some_and(|rest| rest.chars().next().is_none_or(char::is_whitespace)),
                After::LineEnd => rest.is_empty() || rest.starts_with(['\n', '\r']),
            };
            if after {
                return Some((end, &rule.kind));
            }
        }
        None
    }

    /// The tokens of `source`, covering it exactly in order, neighbouring plain runs joined.
    pub fn tokenize(&self, source: &str) -> Vec<CodeToken> {
        tokenize_with(Reader::Syntax(self), source)
    }

    /// The token at `offset`: its end and its type, `None` for plain text. `line` is the end of the
    /// line an earlier token was on.
    fn step(&self, source: &str, offset: usize, line: &mut LineEnd) -> (usize, Option<&str>) {
        // At a line's start, or past a comment or string that ended on it: no line break near.
        let end = line.after(source, offset);
        if end - offset > MAX_HIGHLIGHTED_LINE {
            return (end, None);
        }
        if let Some((end, kind)) = self.match_at(source, offset) {
            return (end, Some(kind));
        }
        let first = source
            .get(offset..)
            .unwrap_or_default()
            .chars()
            .next()
            .map_or(1, char::len_utf8);
        let end = if self.word_starts
            && source
                .get(offset..)
                .unwrap_or_default()
                .chars()
                .next()
                .is_some_and(is_word)
        {
            offset
                + source
                    .get(offset..)
                    .unwrap_or_default()
                    .char_indices()
                    .find(|(_, c)| !is_word(*c))
                    .map_or(source.len() - offset, |(at, _)| at)
        } else {
            offset + first
        };
        (end, None)
    }
}

/// The end of the line that was read last, so that the tokens of one line search for it once.
#[derive(Default)]
struct LineEnd(Option<usize>);

impl LineEnd {
    /// The next line break at or after `offset`, or the end of `source`; offsets only grow.
    fn after(&mut self, source: &str, offset: usize) -> usize {
        if let Some(end) = self.0.filter(|end| *end >= offset) {
            return end;
        }
        let rest = source.get(offset..).unwrap_or_default();
        let end = rest.find('\n').map_or(source.len(), |at| offset + at);
        self.0 = Some(end);
        end
    }
}

/// What reads code one token at a time: a set of syntax rules, or JSON's reader.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Reader<'a> {
    Syntax(&'a CodeSyntax),
    Json,
}

impl<'a> Reader<'a> {
    /// The reader of the preset `language` names; `None` for plain text or an unknown name.
    pub(crate) fn for_language(language: &str) -> Option<Reader<'static>> {
        let language = code_language(language)?;
        if language == "json" {
            return Some(Reader::Json);
        }
        preset_syntax(language).map(Reader::Syntax)
    }

    fn step(self, source: &str, offset: usize, line: &mut LineEnd) -> (usize, Option<&'a str>) {
        match self {
            Reader::Syntax(syntax) => syntax.step(source, offset, line),
            Reader::Json => json_step(source, offset),
        }
    }

    /// How far before a line a pattern may start that reads into it without taking it in: what
    /// was plain there may match once more text follows.
    fn looks_ahead(self) -> usize {
        match self {
            Reader::Syntax(syntax)
                if (syntax.rules.iter())
                    .any(|rule| matches!(rule.pattern, Pattern::Custom(_) | Pattern::Doctype)) =>
            {
                MAX_READ
            }
            Reader::Syntax(_) | Reader::Json => 0,
        }
    }

    /// Whether neighbouring plain runs join into one token.
    fn joins_plain(self) -> bool {
        matches!(self, Reader::Syntax(_))
    }
}

/// Appends a token, joining it to a plain run before it when `join` and it is plain too.
fn push(tokens: &mut Vec<CodeToken>, range: Range<usize>, kind: Option<&str>, join: bool) {
    if join
        && kind.is_none()
        && let Some(last) = tokens.last_mut()
        && last.kind.is_none()
        && last.range.end == range.start
    {
        last.range.end = range.end;
        return;
    }
    tokens.push(CodeToken {
        range,
        kind: kind.map(str::to_owned),
    });
}

/// The tokens of `source` as `reader` reads it, covering it exactly in order.
pub(crate) fn tokenize_with(reader: Reader<'_>, source: &str) -> Vec<CodeToken> {
    let mut tokens = Vec::new();
    let mut offset = 0;
    let mut line = LineEnd::default();
    while offset < source.len() {
        let (end, kind) = reader.step(source, offset, &mut line);
        let end = end.max(offset + 1).min(source.len());
        push(&mut tokens, offset..end, kind, reader.joins_plain());
        offset = end;
    }
    tokens
}

/// The tokens of `source` after an edit, read again only from the line above the edit up to the
/// first token past it that starts where an old one started (RC-CODE-EDITOR-1.2): one that starts
/// right at the edit's end is read again, since a rule may ask for the character before it. `old` are the
/// tokens before the edit; the edit replaced old bytes `changed.start..old_end` by new bytes
/// `changed.start..changed.end`. Every preset rule reads only to its token's or its line's end, so
/// this gives exactly the tokens a whole reading gives.
pub(crate) fn retokenize(
    reader: Reader<'_>,
    old: &[CodeToken],
    old_end: usize,
    source: &str,
    changed: Range<usize>,
) -> Vec<CodeToken> {
    // An old offset past the edit moves by the change in length.
    let shift = |at: usize| at - old_end + changed.end;
    let line_above = source
        .get(..changed.start)
        .unwrap_or_default()
        .rfind('\n')
        .map_or(0, |at| {
            source
                .get(..at)
                .unwrap_or_default()
                .rfind('\n')
                .map_or(0, |above| above + 1)
        });
    let line_above = source.floor_char_boundary(line_above - reader.looks_ahead().min(line_above));
    // Restart at the start of the old token holding the line above's start.
    let first = old.partition_point(|token| token.range.end <= line_above);
    let restart = old
        .get(first)
        .map_or(line_above, |token| token.range.start.min(line_above));
    let mut tokens: Vec<CodeToken> = old.get(..first).unwrap_or_default().to_vec();
    if let Some(last) = tokens.last_mut() {
        last.range.end = last.range.end.min(restart);
    }
    tokens.retain(|token| !token.range.is_empty());
    let join = reader.joins_plain();
    let mut offset = restart;
    let mut line = LineEnd::default();
    while offset < source.len() {
        if offset > changed.end {
            let old_at = offset - changed.end + old_end;
            let index = old.partition_point(|token| token.range.start < old_at);
            if let Some(token) = old.get(index)
                && token.range.start == old_at
            {
                for token in old.get(index..).unwrap_or_default() {
                    push(
                        &mut tokens,
                        shift(token.range.start)..shift(token.range.end),
                        token.kind.as_deref(),
                        join,
                    );
                }
                return tokens;
            }
        }
        let (end, kind) = reader.step(source, offset, &mut line);
        let end = end.max(offset + 1).min(source.len());
        push(&mut tokens, offset..end, kind, join);
        offset = end;
    }
    tokens
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// A string in `quote` marks that ends at its line's end when it is not closed.
fn line_string(quote: char) -> String {
    format!(r"{quote}(?:\\[\s\S]?|[^{quote}\\\n])*(?:{quote}|(?m:$))")
}

fn line_quoted() -> String {
    format!("{}|{}", line_string('"'), line_string('\''))
}

#[expect(
    clippy::expect_used,
    reason = "the preset patterns are constants; a pattern that does not compile fails every code syntax test"
)]
fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("preset patterns compile")
}

/// A rule whose match ends on its line.
fn rule(kind: &str, pattern: &str) -> Rule {
    typed(kind, Pattern::Line(regex(pattern)))
}

/// A rule from `open` to the next `close`, over lines.
fn block(kind: &str, open: &'static str, close: &'static str) -> Rule {
    typed(kind, Pattern::Block { open, close })
}

/// A string between two `quote` marks, over lines.
fn long_string(quote: char, escapes: bool) -> Rule {
    typed("string", Pattern::Quoted { quote, escapes })
}

fn typed(kind: &str, pattern: Pattern) -> Rule {
    Rule {
        kind: kind.to_owned(),
        pattern,
        before: Before::Any,
        after: After::Any,
    }
}

fn quoted() -> [Rule; 2] {
    [rule("string", &line_quoted()), long_string('`', true)]
}

fn numeric() -> Rule {
    rule(
        "number",
        r"(?i)\b(?:0[xob][\da-f]+|\d+(?:\.\d+)?(?:e[+-]?\d+)?)\b",
    )
}

/// `/* … */`.
fn block_comment() -> Rule {
    block("comment", "/*", "*/")
}

fn comment() -> [Rule; 2] {
    [block_comment(), rule("comment", r"//[^\n]*")]
}

/// The rules of several groups in order.
fn rules<const N: usize>(groups: [Vec<Rule>; N]) -> Vec<Rule> {
    groups.into_iter().flatten().collect()
}

fn js() -> Vec<Rule> {
    let keyword = rule(
        "keyword",
        r"\b(?:async|await|break|case|catch|class|const|continue|debugger|default|delete|do|else|export|extends|false|finally|for|from|function|if|import|in|instanceof|let|new|null|of|return|static|super|switch|this|throw|true|try|typeof|undefined|var|void|while|yield)\b",
    );
    rules([comment().into(), quoted().into(), vec![numeric(), keyword]])
}

const C_KEYWORDS: &str = "auto|break|case|char|const|continue|default|do|double|else|enum|extern|float|for|goto|if|inline|int|long|register|restrict|return|short|signed|sizeof|static|struct|switch|typedef|union|unsigned|void|volatile|while|NULL|true|false|bool";
const CPP_KEYWORDS: &str = "alignas|alignof|catch|class|constexpr|consteval|decltype|delete|explicit|friend|mutable|namespace|new|noexcept|nullptr|operator|override|private|protected|public|template|this|throw|try|typename|using|virtual";
const JAVA_KEYWORDS: &str = "abstract|assert|boolean|break|byte|case|catch|char|class|const|continue|default|do|double|else|enum|extends|false|final|finally|float|for|goto|if|implements|import|instanceof|int|interface|long|native|new|null|package|private|protected|public|record|return|sealed|short|static|strictfp|super|switch|synchronized|this|throw|throws|transient|true|try|var|void|volatile|while|yield";

fn c() -> Vec<Rule> {
    rules([
        comment().into(),
        vec![rule("keyword", r"(?m)^[ \t]*#[ \t]*\w+")],
        quoted().into(),
        vec![
            numeric(),
            rule("keyword", &format!(r"\b(?:{C_KEYWORDS})\b")),
        ],
    ])
}

fn xml() -> Vec<Rule> {
    vec![
        block("comment", "<!--", "-->"),
        block("string", "<![CDATA[", "]]>"),
        rule("keyword", r"<[?!/]?[\w:.-]*|\??/?>"),
        // Quotes after a word character are apostrophes in text (`it's`), not attribute values.
        Rule {
            before: Before::NotWord,
            ..rule("string", r#""[^"\n]*(?:"|(?m:$))|'[^'\n]*(?:'|(?m:$))"#)
        },
        Rule {
            after: After::SpacesThen('='),
            ..rule("key", r"[\w:.-]+")
        },
    ]
}

fn preset(language: &str) -> Option<Vec<Rule>> {
    Some(match language {
        "javascript" => js(),
        "typescript" => {
            let mut rules = vec![rule(
                "keyword",
                r"\b(?:abstract|any|as|boolean|declare|enum|implements|interface|keyof|never|number|private|protected|public|readonly|satisfies|string|type|unknown)\b",
            )];
            rules.extend(js());
            rules
        }
        "html" => vec![
            block("comment", "<!--", "-->"),
            // A tag, its quoted attribute values included, is one token.
            typed("keyword", Pattern::Tag(regex(r"</?[A-Za-z][\w:-]*"))),
            typed("keyword", Pattern::Doctype),
        ],
        "css" => rules([
            vec![block_comment()],
            quoted().into(),
            vec![
                rule(
                    "number",
                    r"(?i)#[\da-f]{3,8}\b|\b\d+(?:\.\d+)?(?:px|em|rem|vh|vw|s|ms|%)?",
                ),
                rule("keyword", r"--?[\w-]+"),
                Rule {
                    after: After::SpacesThen(':'),
                    ..rule("keyword", r"[\w-]+")
                },
            ],
        ]),
        "sql" => rules([
            vec![rule("comment", r"--[^\n]*"), block_comment()],
            quoted().into(),
            vec![
                numeric(),
                rule(
                    "keyword",
                    r"(?i)\b(?:select|from|where|join|left|right|inner|outer|on|as|and|or|not|null|is|in|order|by|group|having|limit|offset|insert|into|values|update|set|delete|create|table|drop|alter|distinct|asc|desc|true|false|count|sum|avg)\b",
                ),
            ],
        ]),
        "python" => rules([
            vec![
                rule("comment", r"#[^\n]*"),
                block("string", "\"\"\"", "\"\"\""),
                block("string", "'''", "'''"),
            ],
            quoted().into(),
            vec![
                numeric(),
                rule(
                    "keyword",
                    r"\b(?:and|as|assert|async|await|break|class|continue|def|del|elif|else|except|False|finally|for|from|global|if|import|in|is|lambda|None|nonlocal|not|or|pass|raise|return|True|try|while|with|yield)\b",
                ),
            ],
        ]),
        "java" => rules([
            comment().into(),
            vec![
                block("string", "\"\"\"", "\"\"\""),
                rule("string", &line_quoted()),
                rule("keyword", r"@\w+"),
                rule(
                    "number",
                    r"(?i)\b(?:0[xb][\da-f_]+|\d[\d_]*(?:\.\d+)?(?:e[+-]?\d+)?)[dfl]?\b",
                ),
                rule("keyword", &format!(r"\b(?:{JAVA_KEYWORDS})\b")),
            ],
        ]),
        "c" => c(),
        "cpp" => {
            let mut rules = vec![rule("keyword", &format!(r"\b(?:{CPP_KEYWORDS})\b"))];
            rules.extend(c());
            rules
        }
        "yaml" => vec![
            Rule {
                before: Before::StartOrSpace,
                ..rule("comment", r"#[^\n]*")
            },
            Rule {
                after: After::LineEnd,
                ..rule("keyword", r"(?m)^(?:---|\.\.\.)")
            },
            Rule {
                after: After::ColonSpace,
                ..rule("key", r#"[^\s#:'"\[\]{},-][^\n#:]*"#)
            },
            // A quote after a word character is an apostrophe in a plain value (`it's`).
            Rule {
                before: Before::NotWord,
                ..rule("string", &line_quoted())
            },
            numeric(),
            rule("keyword", r"(?i)\b(?:true|false|null|yes|no|on|off)\b|~"),
        ],
        "xml" => xml(),
        "shell" => vec![
            Rule {
                before: Before::StartOrSpace,
                ..rule("comment", r"#[^\n]*")
            },
            long_string('"', true),
            long_string('\'', false),
            rule("literal", r"\$(?:\{[^}\n]*\}|\w+|[?#$!@*-])"),
            numeric(),
            rule(
                "keyword",
                r"\b(?:if|then|else|elif|fi|for|while|until|do|done|case|esac|in|function|return|exit|export|local|readonly|set|unset|echo|cd|source)\b",
            ),
            rule("punctuation", r"&&|\|\||[|&;<>]"),
        ],
        "markdown" => vec![
            block("string", "```", "```"),
            rule("string", r"`[^`\n]*`"),
            // The space after the marks may be a line break.
            typed("keyword", Pattern::TwoLines(regex(r"(?m)^#{1,6}\s[^\n]*"))),
            rule("keyword", r"\*\*[^*\n]+\*\*|__[^_\n]+__"),
            rule("link", r"\[[^\[\]\n]+\]\([^)\n]+\)"),
        ],
        _ => return None,
    })
}

/// The preset a language name stands for, ignoring case: the presets' names and their common
/// short names (RC-CODE-BLOCK-1.4).
pub fn code_language(name: &str) -> Option<&'static str> {
    const NAMES: &[(&str, &[&str])] = &[
        ("json", &["json", "jsonc", "json5"]),
        ("javascript", &["javascript", "js", "jsx", "mjs", "cjs"]),
        ("typescript", &["typescript", "ts", "tsx", "mts", "cts"]),
        ("html", &["html", "htm", "xhtml"]),
        ("css", &["css"]),
        ("sql", &["sql"]),
        ("python", &["python", "py"]),
        ("java", &["java"]),
        ("markdown", &["markdown", "md"]),
        ("c", &["c", "h"]),
        ("cpp", &["cpp", "c++", "cc", "cxx", "hpp", "hh"]),
        ("yaml", &["yaml", "yml"]),
        ("xml", &["xml", "svg", "xsl", "plist"]),
        ("shell", &["shell", "sh", "bash", "zsh", "ksh"]),
    ];
    let name = name.to_lowercase();
    NAMES
        .iter()
        .find(|(_, names)| names.contains(&name.as_str()))
        .map(|(language, _)| *language)
}

/// Whether a language name, ignoring case, names plain text (`text`, `txt`, `plain`,
/// `plaintext`).
pub fn is_plain_text_language(name: &str) -> bool {
    matches!(
        name.to_lowercase().as_str(),
        "text" | "txt" | "plain" | "plaintext"
    )
}

/// The languages with a preset, in the order of their compiled rules below.
const PRESET_LANGUAGES: [&str; 13] = [
    "javascript",
    "typescript",
    "html",
    "css",
    "sql",
    "python",
    "java",
    "c",
    "cpp",
    "yaml",
    "xml",
    "shell",
    "markdown",
];

/// The compiled preset for `language`, made the first time that language is read, so showing
/// one language never compiles the others' rules.
fn preset_syntax(language: &str) -> Option<&'static CodeSyntax> {
    static PRESETS: [OnceLock<Option<CodeSyntax>>; PRESET_LANGUAGES.len()] =
        [const { OnceLock::new() }; PRESET_LANGUAGES.len()];
    let at = PRESET_LANGUAGES.iter().position(|name| *name == language)?;
    PRESETS
        .get(at)?
        .get_or_init(|| {
            preset(language).map(|rules| CodeSyntax {
                rules,
                word_starts: true,
            })
        })
        .as_ref()
}

/// The tokens of `code` in the preset `language` names, or `None` for plain text or an unknown
/// name (RC-CODE-BLOCK-1.4).
pub fn tokenize_code(language: &str, code: &str) -> Option<Vec<CodeToken>> {
    Reader::for_language(language).map(|reader| tokenize_with(reader, code))
}

/// The JSON token at `at`: its end and its type, `None` for white space.
fn json_step(source: &str, at: usize) -> (usize, Option<&'static str>) {
    let (end, kind) = crate::json::read_token(source, at);
    (end, kind.token_type())
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-CODE-BLOCK-1.4: every preset compiles on its own, and a name without one has none.
    #[test]
    fn compiles_each_preset_on_its_own() {
        for language in PRESET_LANGUAGES {
            assert!(preset_syntax(language).is_some(), "{language}");
        }
        assert!(preset_syntax("klingon").is_none());
    }

    // RC-CODE-EDITOR-1.2: reading again around an edit gives exactly the tokens a whole reading
    // gives, for presets, custom syntax and JSON, across lines and multi-line forms.
    #[test]
    fn reading_around_an_edit_matches_a_whole_reading() {
        let custom = CodeSyntax::new([("string", r#""[^"]*""#), ("number", r"\d+")]).unwrap();
        let cases: [(Reader<'_>, &str); 9] = [
            (
                Reader::for_language("js").unwrap(),
                "const a = 1; /* note\n still */ let b = `x\ny`;\nfoo(\"s\")\n",
            ),
            (
                Reader::for_language("python").unwrap(),
                "def f():\n    s = \"\"\"doc\n\"\"\"\n    return 2\n",
            ),
            (
                Reader::for_language("json").unwrap(),
                "{\n  \"a\": [1, true],\n  \"b\": \"x\"\n}\n",
            ),
            (Reader::Syntax(&custom), "a \"b\nc\" 12 d\n34\n"),
            (
                Reader::for_language("yaml").unwrap(),
                "k: a #b\ns: it 's'\n---\nn: 'x' # c\n",
            ),
            (
                Reader::for_language("sh").unwrap(),
                "echo a #b\nx 'y\nz' $a\n",
            ),
            (
                Reader::for_language("xml").unwrap(),
                "<a b='c'>it 's'</a>\n<!-- d\n -->\n",
            ),
            (Reader::for_language("md").unwrap(), "x\n# T\n**b** `c`\n"),
            (
                Reader::for_language("html").unwrap(),
                "<!DOCTYPE a\n\n\n b>i <n;\n<a b\n c><br/>x</a>\n",
            ),
        ];
        let inserts = ["/*", "*/", "\"", "\n", "x", "`", "", "12"];
        for (reader, source) in cases {
            let old = tokenize_with(reader, source);
            let boundaries: Vec<usize> = (0..=source.len())
                .filter(|&at| source.is_char_boundary(at))
                .collect();
            for &start in &boundaries {
                for &end in boundaries.iter().filter(|&&end| end >= start).take(3) {
                    for insert in inserts {
                        let new = format!(
                            "{}{insert}{}",
                            source.get(..start).unwrap_or_default(),
                            source.get(end..).unwrap_or_default()
                        );
                        let incremental =
                            retokenize(reader, &old, end, &new, start..start + insert.len());
                        assert_eq!(
                            incremental,
                            tokenize_with(reader, &new),
                            "{source:?} -> {new:?}"
                        );
                    }
                }
            }
        }
    }

    fn kinds(code: &str, tokens: &[CodeToken]) -> Vec<(String, String)> {
        tokens
            .iter()
            .filter_map(|token| {
                token.kind.as_ref().map(|kind| {
                    (
                        code.get(token.range.clone()).unwrap_or_default().to_owned(),
                        kind.clone(),
                    )
                })
            })
            .collect()
    }

    fn covers(code: &str, tokens: &[CodeToken]) -> bool {
        tokens
            .iter()
            .map(|token| code.get(token.range.clone()).unwrap_or_default())
            .collect::<String>()
            == code
    }

    // RC-CODE-BLOCK-1.4: the presets type keywords, strings, numbers and comments, and the tokens
    // cover the code exactly.
    #[test]
    fn presets_highlight() {
        let code = "const total = 42; // sum\nlet name = \"it's\";";
        let tokens = tokenize_code("JS", code).expect("javascript");
        assert!(covers(code, &tokens));
        assert_eq!(
            kinds(code, &tokens),
            [
                ("const", "keyword"),
                ("42", "number"),
                ("// sum", "comment"),
                ("let", "keyword"),
                ("\"it's\"", "string"),
            ]
            .map(|(a, b)| (a.to_owned(), b.to_owned()))
        );
        let yaml = "name: plot # note\nopen: yes";
        let tokens = tokenize_code("yml", yaml).expect("yaml");
        assert_eq!(
            kinds(yaml, &tokens),
            [
                ("name", "key"),
                ("# note", "comment"),
                ("open", "key"),
                ("yes", "keyword"),
            ]
            .map(|(a, b)| (a.to_owned(), b.to_owned()))
        );
        let json = r#"{"a": [1, true]}"#;
        let tokens = tokenize_code("json", json).expect("json");
        assert!(covers(json, &tokens));
        assert_eq!(
            kinds(json, &tokens)[1],
            ("\"a\"".to_owned(), "key".to_owned())
        );
        assert_eq!(tokenize_code("text", "x"), None);
        assert!(is_plain_text_language("TXT"));
    }

    // RC-CODE-BLOCK-1.4: a tag ends with `>` or before the next `<`; a `<` in code starts none.
    #[test]
    fn a_less_than_sign_is_no_tag() {
        for plain in ["i<n;", "a<b&&c", "a <1", "<my.tag>"] {
            let tokens = tokenize_code("html", plain).unwrap();
            assert_eq!(kinds(plain, &tokens), [], "{plain}");
        }
        let tags = "<!DOCTYPE html\n \"x\"><p class=\"a\"\n id=b>x</p><br/><i<b";
        let tokens = tokenize_code("html", tags).unwrap();
        let found: Vec<String> = kinds(tags, &tokens)
            .into_iter()
            .map(|(text, _)| text)
            .collect();
        assert_eq!(
            found,
            [
                "<!DOCTYPE html\n \"x\">",
                "<p class=\"a\"\n id=b>",
                "</p>",
                "<br/>",
                "<i",
                "<b"
            ]
        );
    }

    // RC-CODE-BLOCK-1.4: YAML's document markers keep their colour before Windows line ends.
    #[test]
    fn document_markers_end_at_windows_line_ends() {
        let code = "---\r\na: 1\r\n...\n---";
        let tokens = tokenize_code("yaml", code).unwrap();
        let markers = kinds(code, &tokens)
            .into_iter()
            .filter(|(_, kind)| kind == "keyword");
        assert_eq!(
            markers.map(|(text, _)| text).collect::<Vec<_>>(),
            ["---", "...", "---"]
        );
    }

    // RC-CODE-BLOCK-1.4: strings and comments over lines, escapes and lines joined by a backslash.
    #[test]
    fn forms_over_lines_read_to_their_end() {
        for (language, code, first) in [
            ("js", "`a\\`\nb` c", "`a\\`\nb`"),
            ("js", "\"a\\\nb\" c", "\"a\\\nb\""),
            ("css", "/*/ a\n*/ b", "/*/ a\n*/"),
            ("python", "'''a\n'' b", "'''a\n'' b"),
            ("sh", "'a\\' b", "'a\\'"),
            ("sh", "\"a\\\"\nb\" c", "\"a\\\"\nb\""),
            ("md", "```a\nb``` c", "```a\nb```"),
        ] {
            let tokens = tokenize_code(language, code).unwrap();
            assert_eq!(kinds(code, &tokens)[0].0, first, "{language}");
        }
    }

    // RC-CODE-BLOCK-1.4: reading code takes time in proportion to its length: from each token
    // the patterns may read about a line ahead, however much code follows, and marks that never
    // close cost no more.
    #[test]
    fn reading_costs_in_proportion_to_the_code() {
        let line = "a: b(\"c\") # d <!DOCTYPE e /* f\n";
        for language in PRESET_LANGUAGES {
            let syntax = preset_syntax(language).unwrap();
            let read = |lines: usize| {
                let code = line.repeat(lines);
                let mut read = 0;
                for token in tokenize_code(language, &code).unwrap() {
                    let start = token.range.start;
                    for rule in &syntax.rules {
                        read += match rule.pattern {
                            Pattern::Line(_) | Pattern::TwoLines(_) | Pattern::Tag(_) => {
                                rule.pattern.reach(&code, start) - start
                            }
                            Pattern::Doctype => MAX_READ,
                            Pattern::Custom(_) | Pattern::Block { .. } | Pattern::Quoted { .. } => {
                                0
                            }
                        };
                    }
                }
                read
            };
            let (short, long) = (read(100), read(800));
            assert!(long <= 9 * short + MAX_READ, "{language}: {short}, {long}");
        }
    }

    // RC-CODE-BLOCK-1.4: a long line stays plain also after a comment that ends on it.
    #[test]
    fn a_long_line_after_a_comment_stays_plain() {
        let code = format!("/* a\n*/{}", " if".repeat(3000));
        let tokens = tokenize_code("js", &code).unwrap();
        assert_eq!(kinds(&code, &tokens).len(), 1);
    }

    // RC-CODE-BLOCK-1.4: custom rules, and an unclosed quote ends at its line.
    #[test]
    fn custom_rules_and_open_quotes() {
        let syntax = CodeSyntax::new([("keyword", r"\bplot\b")]).expect("compiles");
        let tokens = syntax.tokenize("a plot b");
        assert_eq!(
            kinds("a plot b", &tokens),
            [("plot".to_owned(), "keyword".to_owned())]
        );
        let code = "x = \"open\ny = 1";
        let tokens = tokenize_code("python", code).expect("python");
        assert_eq!(kinds(code, &tokens)[0].0, "\"open");
        CodeSyntax::new([("bad", "(")]).expect_err("an unclosed group is refused");
    }

    // RC-CODE-BLOCK-1.4: the tokens of a line look for its end once.
    #[test]
    fn a_line_s_end_is_searched_once() {
        let mut line = LineEnd::default();
        assert_eq!(line.after("one two\nthree", 0), 7);
        // Another text shows that nothing is read until the line is over.
        assert_eq!(line.after("", 4), 7);
        assert_eq!(line.after("", 7), 7);
        assert_eq!(line.after("one two\nthree", 8), 13);
    }
}
