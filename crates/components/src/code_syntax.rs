//! Code highlighting as ui-components' code editor presets read it: ordered syntax rules tried at
//! each offset, the first match a typed token, everything else plain (`specs/CODE-BLOCK.md`,
//! RC-CODE-BLOCK-1.4).

use std::{ops::Range, sync::OnceLock};

use regex_automata::{Anchored, Input, meta::Regex};

/// A piece of code: its byte range and, for highlighted text, its type (`keyword`, `string`,
/// `key`, `number`, `literal`, `comment`, `punctuation`, `link` or a custom rule's).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodeToken {
    /// Byte offsets into the code.
    pub range: Range<usize>,
    /// The token's type; `None` for plain text.
    pub kind: Option<String>,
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
}

#[derive(Debug)]
struct Rule {
    kind: String,
    pattern: Regex,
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
    /// Custom rules, each a type and a pattern in the `regex` crate's syntax, tried in order.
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
                    pattern: Regex::new(pattern).map_err(|error| format!("{pattern}: {error}"))?,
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
        let previous = source[..offset].chars().next_back();
        for rule in &self.rules {
            let before = match rule.before {
                Before::Any => true,
                Before::StartOrSpace => previous.is_none_or(char::is_whitespace),
                Before::NotWord => !previous.is_some_and(is_word),
            };
            if !before {
                continue;
            }
            let input = Input::new(source).range(offset..).anchored(Anchored::Yes);
            let Some(found) = rule.pattern.find(input) else {
                continue;
            };
            if found.is_empty() {
                continue;
            }
            let rest = &source[found.end()..];
            let after = match rule.after {
                After::Any => true,
                After::SpacesThen(mark) => rest.trim_start_matches([' ', '\t']).starts_with(mark),
                After::ColonSpace => rest
                    .strip_prefix(':')
                    .is_some_and(|rest| rest.chars().next().is_none_or(char::is_whitespace)),
            };
            if after {
                return Some((found.end(), &rule.kind));
            }
        }
        None
    }

    /// The tokens of `source`, covering it exactly in order, neighbouring plain runs joined.
    pub fn tokenize(&self, source: &str) -> Vec<CodeToken> {
        tokenize_with(Reader::Syntax(self), source)
    }

    /// The token at `offset`: its end and its type, `None` for plain text.
    fn step(&self, source: &str, offset: usize) -> (usize, Option<&str>) {
        let line_start = offset == 0 || source.as_bytes()[offset - 1] == b'\n';
        if line_start {
            let end = source[offset..]
                .find('\n')
                .map_or(source.len(), |at| offset + at);
            if end - offset > MAX_HIGHLIGHTED_LINE {
                return (end, None);
            }
        }
        if let Some((end, kind)) = self.match_at(source, offset) {
            return (end, Some(kind));
        }
        let first = source[offset..].chars().next().map_or(1, char::len_utf8);
        let end = if self.word_starts && source[offset..].chars().next().is_some_and(is_word) {
            offset
                + source[offset..]
                    .char_indices()
                    .find(|(_, c)| !is_word(*c))
                    .map_or(source.len() - offset, |(at, _)| at)
        } else {
            offset + first
        };
        (end, None)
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
        presets()
            .iter()
            .find(|(name, _)| *name == language)
            .map(|(_, syntax)| Reader::Syntax(syntax))
    }

    fn step(self, source: &str, offset: usize) -> (usize, Option<&'a str>) {
        match self {
            Reader::Syntax(syntax) => syntax.step(source, offset),
            Reader::Json => json_step(source, offset),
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
    while offset < source.len() {
        let (end, kind) = reader.step(source, offset);
        let end = end.max(offset + 1).min(source.len());
        push(&mut tokens, offset..end, kind, reader.joins_plain());
        offset = end;
    }
    tokens
}

/// The tokens of `source` after an edit, read again only from the line above the edit up to the
/// first token past it that starts where an old one started (RC-CODE-EDITOR-1.2). `old` are the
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
    let line_above = source[..changed.start].rfind('\n').map_or(0, |at| {
        source[..at].rfind('\n').map_or(0, |above| above + 1)
    });
    // Restart at the start of the old token holding the line above's start.
    let first = old.partition_point(|token| token.range.end <= line_above);
    let restart = old
        .get(first)
        .map_or(line_above, |token| token.range.start.min(line_above));
    let mut tokens: Vec<CodeToken> = old[..first].to_vec();
    if let Some(last) = tokens.last_mut() {
        last.range.end = last.range.end.min(restart);
    }
    tokens.retain(|token| !token.range.is_empty());
    let join = reader.joins_plain();
    let mut offset = restart;
    while offset < source.len() {
        if offset >= changed.end {
            let old_at = offset - changed.end + old_end;
            let index = old.partition_point(|token| token.range.start < old_at);
            if let Some(token) = old.get(index)
                && token.range.start == old_at
                && old_at >= old_end
            {
                for token in &old[index..] {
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
        let (end, kind) = reader.step(source, offset);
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

fn rule(kind: &str, pattern: &str) -> Rule {
    Rule {
        kind: kind.to_owned(),
        #[allow(clippy::expect_used)]
        pattern: Regex::new(pattern).expect("preset patterns compile"),
        before: Before::Any,
        after: After::Any,
    }
}

fn quoted() -> Rule {
    rule(
        "string",
        &format!(r"{}|`(?:\\[\s\S]?|[^`\\])*(?:`|$)", line_quoted()),
    )
}

fn numeric() -> Rule {
    rule(
        "number",
        r"(?i)\b(?:0[xob][\da-f]+|\d+(?:\.\d+)?(?:e[+-]?\d+)?)\b",
    )
}

fn comment() -> Rule {
    rule("comment", r"/\*[\s\S]*?(?:\*/|$)|//[^\n]*")
}

fn js() -> Vec<Rule> {
    vec![
        comment(),
        quoted(),
        numeric(),
        rule(
            "keyword",
            r"\b(?:async|await|break|case|catch|class|const|continue|debugger|default|delete|do|else|export|extends|false|finally|for|from|function|if|import|in|instanceof|let|new|null|of|return|static|super|switch|this|throw|true|try|typeof|undefined|var|void|while|yield)\b",
        ),
    ]
}

const C_KEYWORDS: &str = "auto|break|case|char|const|continue|default|do|double|else|enum|extern|float|for|goto|if|inline|int|long|register|restrict|return|short|signed|sizeof|static|struct|switch|typedef|union|unsigned|void|volatile|while|NULL|true|false|bool";
const CPP_KEYWORDS: &str = "alignas|alignof|catch|class|constexpr|consteval|decltype|delete|explicit|friend|mutable|namespace|new|noexcept|nullptr|operator|override|private|protected|public|template|this|throw|try|typename|using|virtual";
const JAVA_KEYWORDS: &str = "abstract|assert|boolean|break|byte|case|catch|char|class|const|continue|default|do|double|else|enum|extends|false|final|finally|float|for|goto|if|implements|import|instanceof|int|interface|long|native|new|null|package|private|protected|public|record|return|sealed|short|static|strictfp|super|switch|synchronized|this|throw|throws|transient|true|try|var|void|volatile|while|yield";

fn c() -> Vec<Rule> {
    vec![
        comment(),
        rule("keyword", r"(?m)^[ \t]*#[ \t]*\w+"),
        quoted(),
        numeric(),
        rule("keyword", &format!(r"\b(?:{C_KEYWORDS})\b")),
    ]
}

fn xml() -> Vec<Rule> {
    vec![
        rule("comment", r"<!--[\s\S]*?(?:-->|$)"),
        rule("string", r"<!\[CDATA\[[\s\S]*?(?:\]\]>|$)"),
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
            rule("comment", r"<!--[\s\S]*?(?:-->|$)"),
            // A tag, its quoted attribute values included, is one token.
            rule(
                "keyword",
                r"(?i)</?[\w:-]+(?:\s[^<>]*)?(?:/?>|$)|</?[\w:-]+(?:\s[^<>]*)?|<!DOCTYPE[^>]*>",
            ),
        ],
        "css" => vec![
            rule("comment", r"/\*[\s\S]*?(?:\*/|$)"),
            quoted(),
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
        "sql" => vec![
            rule("comment", r"--[^\n]*|/\*[\s\S]*?(?:\*/|$)"),
            quoted(),
            numeric(),
            rule(
                "keyword",
                r"(?i)\b(?:select|from|where|join|left|right|inner|outer|on|as|and|or|not|null|is|in|order|by|group|having|limit|offset|insert|into|values|update|set|delete|create|table|drop|alter|distinct|asc|desc|true|false|count|sum|avg)\b",
            ),
        ],
        "python" => vec![
            rule("comment", r"#[^\n]*"),
            rule("string", r#""""[\s\S]*?(?:"""|$)|'''[\s\S]*?(?:'''|$)"#),
            quoted(),
            numeric(),
            rule(
                "keyword",
                r"\b(?:and|as|assert|async|await|break|class|continue|def|del|elif|else|except|False|finally|for|from|global|if|import|in|is|lambda|None|nonlocal|not|or|pass|raise|return|True|try|while|with|yield)\b",
            ),
        ],
        "java" => vec![
            comment(),
            rule("string", r#""""[\s\S]*?(?:"""|$)"#),
            rule("string", &line_quoted()),
            rule("keyword", r"@\w+"),
            rule(
                "number",
                r"(?i)\b(?:0[xb][\da-f_]+|\d[\d_]*(?:\.\d+)?(?:e[+-]?\d+)?)[dfl]?\b",
            ),
            rule("keyword", &format!(r"\b(?:{JAVA_KEYWORDS})\b")),
        ],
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
            rule("keyword", r"(?m)^(?:---|\.\.\.)$"),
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
            rule("string", r#""(?:\\[\s\S]?|[^"\\])*(?:"|$)|'[^']*(?:'|$)"#),
            rule("literal", r"\$(?:\{[^}\n]*\}|\w+|[?#$!@*-])"),
            numeric(),
            rule(
                "keyword",
                r"\b(?:if|then|else|elif|fi|for|while|until|do|done|case|esac|in|function|return|exit|export|local|readonly|set|unset|echo|cd|source)\b",
            ),
            rule("punctuation", r"&&|\|\||[|&;<>]"),
        ],
        "markdown" => vec![
            rule("string", r"```[\s\S]*?(?:```|$)|`[^`\n]*`"),
            rule(
                "keyword",
                r"(?m)^#{1,6}\s[^\n]*|\*\*[^*\n]+\*\*|__[^_\n]+__",
            ),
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

/// The compiled presets, made once.
fn presets() -> &'static [(&'static str, CodeSyntax)] {
    static PRESETS: OnceLock<Vec<(&'static str, CodeSyntax)>> = OnceLock::new();
    PRESETS.get_or_init(|| {
        [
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
        ]
        .into_iter()
        .filter_map(|language| {
            preset(language).map(|rules| {
                (
                    language,
                    CodeSyntax {
                        rules,
                        word_starts: true,
                    },
                )
            })
        })
        .collect()
    })
}

/// The tokens of `code` in the preset `language` names, or `None` for plain text or an unknown
/// name (RC-CODE-BLOCK-1.4).
pub fn tokenize_code(language: &str, code: &str) -> Option<Vec<CodeToken>> {
    Reader::for_language(language).map(|reader| tokenize_with(reader, code))
}

/// The JSON token at `at`: its end and its type, `None` for white space.
fn json_step(source: &str, at: usize) -> (usize, Option<&'static str>) {
    let bytes = source.as_bytes();
    let rest = &source[at..];
    let c = rest.chars().next().unwrap_or(' ');
    if c.is_whitespace() {
        let len = rest
            .find(|c: char| !c.is_whitespace())
            .unwrap_or(rest.len());
        (at + len, None)
    } else if c == '"' {
        let mut end = at + 1;
        while end < bytes.len() && bytes[end] != b'"' && bytes[end] != b'\n' {
            end += if bytes[end] == b'\\' { 2 } else { 1 };
        }
        let end = (end + usize::from(end < bytes.len() && bytes[end] == b'"')).min(bytes.len());
        // An escape before a multi-byte character ends on its first byte: step to its end.
        let end = (end..=bytes.len())
            .find(|&end| source.is_char_boundary(end))
            .unwrap_or(bytes.len());
        let key = source[end..].trim_start().starts_with(':');
        (end, Some(if key { "key" } else { "string" }))
    } else if c == '-' || c.is_ascii_digit() {
        let len = rest
            .char_indices()
            .skip(1)
            .find(|(_, c)| !(c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E' | '+' | '-')))
            .map_or(rest.len(), |(at, _)| at);
        (at + len, Some("number"))
    } else if let Some(word) = ["true", "false", "null"]
        .into_iter()
        .find(|word| rest.starts_with(word))
    {
        (at + word.len(), Some("literal"))
    } else {
        let kind = if "{}[]:,".contains(c) {
            "punctuation"
        } else {
            "invalid"
        };
        (at + c.len_utf8(), Some(kind))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-CODE-EDITOR-1.2: reading again around an edit gives exactly the tokens a whole reading
    // gives, for presets, custom syntax and JSON, across lines and multi-line forms.
    #[test]
    fn reading_around_an_edit_matches_a_whole_reading() {
        let custom = CodeSyntax::new([("string", r#""[^"]*""#), ("number", r"\d+")]).unwrap();
        let cases: [(Reader<'_>, &str); 4] = [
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
                        let new = format!("{}{insert}{}", &source[..start], &source[end..]);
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

    fn typed(code: &str, tokens: &[CodeToken]) -> Vec<(String, String)> {
        tokens
            .iter()
            .filter_map(|token| {
                token
                    .kind
                    .as_ref()
                    .map(|kind| (code[token.range.clone()].to_owned(), kind.clone()))
            })
            .collect()
    }

    fn covers(code: &str, tokens: &[CodeToken]) -> bool {
        tokens
            .iter()
            .map(|token| &code[token.range.clone()])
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
            typed(code, &tokens),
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
            typed(yaml, &tokens),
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
            typed(json, &tokens)[1],
            ("\"a\"".to_owned(), "key".to_owned())
        );
        assert_eq!(tokenize_code("text", "x"), None);
        assert!(is_plain_text_language("TXT"));
    }

    // RC-CODE-BLOCK-1.4: custom rules, and an unclosed quote ends at its line.
    #[test]
    fn custom_rules_and_open_quotes() {
        let syntax = CodeSyntax::new([("keyword", r"\bplot\b")]).expect("compiles");
        let tokens = syntax.tokenize("a plot b");
        assert_eq!(
            typed("a plot b", &tokens),
            [("plot".to_owned(), "keyword".to_owned())]
        );
        let code = "x = \"open\ny = 1";
        let tokens = tokenize_code("python", code).expect("python");
        assert_eq!(typed(code, &tokens)[0].0, "\"open");
        assert!(CodeSyntax::new([("bad", "(")]).is_err());
    }
}
