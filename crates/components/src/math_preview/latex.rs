//! The default renderer: LaTeX to MathML with `pulldown-latex` (RC-MATH-PREVIEW-1.4), standing in
//! for ui-components' KaTeX. It has no `\href`, `\url`, `\includegraphics` or HTML commands, so
//! untrusted source never typesets anything active. [`guard`] refuses what its parser cannot take.

use std::error::Error as _;

use pulldown_latex::{
    Parser, RenderConfig, Storage,
    config::DisplayMode,
    event::{Content, Event},
    mathml::push_mathml,
};

use super::{MathDisplay, MathTypeset, guard};
use crate::common::append;
use crate::common::part::str_part;

/// Typesets LaTeX to MathML with `pulldown-latex`: the source's first error, by its reason, when
/// it does not typeset.
pub fn render_latex_math(source: &str, display: MathDisplay) -> MathTypeset {
    if let Some(reason) = guard::refusal(source) {
        return MathTypeset::Invalid(sentence(reason));
    }
    let source = &guard::plain_spaces(source);
    // What the guard does not foresee fails alone: the parser's own faults must not end the
    // application. The web cannot unwind: there a panic still ends the page.
    std::panic::catch_unwind(|| parse(source, display))
        .unwrap_or_else(|_| MathTypeset::Invalid(sentence("the source could not be read")))
}

/// The most parts (letters, commands, the ends of groups) typeset: more than 10,000 characters
/// write without macros. The parser expands macros as it goes, so stopping bounds them too.
const MAX_EVENTS: usize = 12_000;

fn parse(source: &str, display: MathDisplay) -> MathTypeset {
    let storage = Storage::new();
    let events: Vec<_> = Parser::new(source, &storage).take(MAX_EVENTS + 1).collect();
    if events.len() > MAX_EVENTS {
        return MathTypeset::Invalid(sentence(
            "the math is too long once its macros are expanded",
        ));
    }
    if let Some(error) = events.iter().find_map(|event| event.as_ref().err()) {
        let reason = error
            .source()
            .map_or_else(|| error.to_string(), ToString::to_string);
        return MathTypeset::Invalid(sentence(&reason));
    }
    let config = RenderConfig {
        display_mode: match display {
            MathDisplay::Inline => DisplayMode::Inline,
            MathDisplay::Display => DisplayMode::Block,
        },
        ..RenderConfig::default()
    };
    let events = events.into_iter().map(|event| event.map(greek_mu));
    let mut mathml = String::new();
    match push_mathml(&mut mathml, events, config) {
        Ok(()) => MathTypeset::Ready(with_attributes(&mathml)),
        Err(error) => MathTypeset::Invalid(sentence(&error.to_string())),
    }
}

/// The parser reads `\mu` as the micro sign, which has no styled forms: the Greek letter has.
fn greek_mu(event: Event<'_>) -> Event<'_> {
    if let Event::Content(Content::Ordinary {
        content: '\u{b5}',
        stretchy,
    }) = event
    {
        Event::Content(Content::Ordinary {
            content: '\u{3bc}',
            stretchy,
        })
    } else {
        event
    }
}

/// The parser's reason as a sentence: capitalized, with a full stop.
fn sentence(reason: &str) -> String {
    let reason = reason.trim().trim_end_matches('.');
    let mut chars = reason.chars();
    let mut out: String = chars
        .next()
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_default();
    out.push_str(chars.as_str());
    out.push('.');
    out
}

/// `pulldown-latex` says colors through `style`, and how environments align and where their rules
/// stand through classes its stylesheet reads. The allow-list drops both: says the same with
/// `mathcolor`, `mathbackground` and the attributes of `mtable` (RC-MATH-PREVIEW-1.4).
fn with_attributes(mathml: &str) -> String {
    let mut out = String::with_capacity(mathml.len());
    let mut rest = mathml;
    // Text escapes its `<`, so one always opens a tag; only a tag's own attributes are read.
    while let Some(open) = rest.find('<') {
        let (text, tagged) = rest.split_at(open);
        let (tag, after) = tagged.split_at(tagged.find('>').unwrap_or(tagged.len()));
        out.push_str(text);
        rest = after;
        if let Some(row) = rule_row(tag, after) {
            // It only draws the rule, which its table says.
            rest = str_part(after, row..);
            continue;
        }
        let (before, style, after_style) = split_attribute(tag, "style");
        out.push_str(before);
        for declaration in style.split("; ") {
            let color = [
                ("color: ", "mathcolor"),
                ("background-color: ", "mathbackground"),
            ]
            .iter()
            .find_map(|(property, name)| {
                Some((name, hex_color(declaration.strip_prefix(property)?)?))
            });
            if let Some((name, color)) = color {
                append(&mut out, format_args!(" {name}=\"{color}\""));
            }
        }
        let (before, classes, after_classes) = split_attribute(after_style, "class");
        out.push_str(before);
        out.push_str(after_classes);
        if tag.starts_with("<mtable") {
            table_attributes(&mut out, classes, after);
        }
    }
    out.push_str(rest);
    out
}

/// A tag up to its attribute `name`, the attribute's value, and the rest of the tag, which is all
/// of it without the attribute.
fn split_attribute<'t>(tag: &'t str, name: &str) -> (&'t str, &'t str, &'t str) {
    tag.split_once(&format!(" {name}=\""))
        .and_then(|(before, after)| {
            let (value, after) = after.split_once('"')?;
            Some((before, value, after))
        })
        .unwrap_or(("", "", tag))
}

/// `rgb(255 0 0)` as `#ff0000`.
fn hex_color(value: &str) -> Option<String> {
    let channels = value.strip_prefix("rgb(")?.strip_suffix(')')?;
    let mut color = String::from("#");
    for channel in channels.split(' ') {
        append(
            &mut color,
            format_args!("{:02x}", channel.parse::<u8>().ok()?),
        );
    }
    Some(color)
}

/// The rule a class draws on the side its name starts with (`menv-left-`): `solid` or `dashed`.
fn rule_of<'c>(classes: &'c str, side: &str) -> Option<&'c str> {
    classes
        .split_whitespace()
        .find_map(|class| class.strip_prefix(side))
        .filter(|line| matches!(*line, "solid" | "dashed"))
}

/// The rule above a row: `menv-hline` or `menv-hdashline`.
fn rule_above(row: &str) -> Option<&'static str> {
    match split_attribute(row, "class").1 {
        "menv-hline" => Some("solid"),
        "menv-hdashline" => Some("dashed"),
        _ => None,
    }
}

/// How far a row that only draws the rule above it reaches in `after`, which starts at the `>` of
/// its tag `row`: the row of each rule but the last of several in one place, and the empty row
/// under a table's last rule. `None` for any other tag.
fn rule_row(row: &str, after: &str) -> Option<usize> {
    if !row.starts_with("<mtr") || rule_above(row).is_none() {
        return None;
    }
    let mut rest = after.strip_prefix('>')?;
    let mut numbered = true;
    while let Some(cell) = rest.strip_prefix("<mtd") {
        let (tag, after) = cell.split_once('>')?;
        numbered &= tag == " class=\"menv-nonumber\"";
        rest = after.strip_prefix("</mtd>")?;
    }
    let rest = rest.strip_prefix("</mtr>")?;
    (numbered || rest.starts_with("</mtable>")).then(|| after.len() - rest.len())
}

/// Writes the attributes of an `mtable` with `classes`, whose rows and cells follow in `content`.
fn table_attributes(out: &mut String, classes: &str, content: &str) {
    let has = |class: &str| classes.split_whitespace().any(|c| c == class);
    let table = TableRules::read(content);
    if has("menv-alignlike") {
        out.push_str(" columnalign=\"right left\" columnspacing=\"0em 2em 0em 2em 0em 2em 0em\"");
    } else if has("menv-cells-left") {
        out.push_str(" columnalign=\"left\"");
    } else if has("menv-cells-right") {
        out.push_str(" columnalign=\"right\"");
    } else {
        write_list(out, "columnalign", &table.aligns, "center");
    }
    write_list(out, "columnlines", &table.column_lines, "none");
    write_list(out, "rowlines", &table.row_lines, "none");
    write_list(out, "frame", &table.frame, "");
}

/// Writes a list attribute, unless every entry is the `default`.
fn write_list(out: &mut String, name: &str, values: &[&str], default: &str) {
    if values.iter().any(|value| *value != default) {
        append(out, format_args!(" {name}=\"{}\"", values.join(" ")));
    }
}

/// How a table's cells align and where its rules stand, as the attributes of `mtable` say it.
#[derive(Default)]
struct TableRules<'m> {
    aligns: Vec<&'static str>,
    /// Between each two columns.
    column_lines: Vec<&'m str>,
    /// Between each two rows.
    row_lines: Vec<&'m str>,
    /// The rules around the table, by side: MathML's `frame` knows only all four.
    frame: Vec<&'static str>,
}

impl<'m> TableRules<'m> {
    /// Reads the rows and cells of a table's own, not those of a table in a cell.
    fn read(content: &'m str) -> Self {
        let mut table = Self::default();
        let mut rows = 0;
        // The classes of a row's cells, and those of the longest row: each row repeats the
        // columns' as far as it goes.
        let mut cells: Vec<&str> = Vec::new();
        let mut columns: Vec<&str> = Vec::new();
        let mut depth = 0;
        let mut rest = content;
        while let Some((_, tagged)) = rest.split_once('<') {
            let (tag, after) = tagged.split_at(tagged.find('>').unwrap_or(tagged.len()));
            rest = after;
            match tag.split(' ').next().unwrap_or_default() {
                "mtable" => depth += 1,
                "/mtable" if depth == 0 => break,
                "/mtable" => depth -= 1,
                "mtr" if depth == 0 => {
                    let above = rule_above(tag);
                    if let Some(row) = rule_row(&format!("<{tag}"), after) {
                        rest = str_part(after, row..);
                        if rest.starts_with("</mtable>") {
                            table.frame.push("below");
                        }
                        continue;
                    }
                    if rows > 0 {
                        table.row_lines.push(above.unwrap_or("none"));
                    } else if above.is_some() {
                        table.frame.push("above");
                    }
                    rows += 1;
                    cells.clear();
                }
                "mtd" if depth == 0 => {
                    cells.push(split_attribute(tag, "class").1);
                    if cells.len() > columns.len() {
                        columns.clone_from(&cells);
                    }
                }
                _ => {}
            }
        }
        table.read_columns(&columns);
        table
    }

    fn read_columns(&mut self, columns: &[&'m str]) {
        for classes in columns {
            let has = |class: &str| classes.split_whitespace().any(|c| c == class);
            self.aligns.push(if has("cell-left") {
                "left"
            } else if has("cell-right") {
                "right"
            } else {
                "center"
            });
        }
        for &[left, right] in columns.array_windows() {
            let line = rule_of(left, "menv-right-").or_else(|| rule_of(right, "menv-left-"));
            self.column_lines.push(line.unwrap_or("none"));
        }
        let edge = |cell: Option<&&'m str>, side| cell.and_then(|c| rule_of(c, side)).is_some();
        if edge(columns.first(), "menv-left-") {
            self.frame.push("lhs");
        }
        if edge(columns.last(), "menv-right-") {
            self.frame.push("rhs");
        }
    }
}

#[cfg(test)]
mod tests {

    use super::*;

    #[test]
    fn typesets_or_says_why_not() {
        let MathTypeset::Ready(mathml) = render_latex_math("x^2", MathDisplay::Display) else {
            panic!("x^2 typesets");
        };
        assert_eq!(
            mathml,
            "<math display=\"block\"><msup><mi>x</mi><mn>2</mn></msup></math>"
        );
        assert_eq!(
            render_latex_math("\\frac{a}{", MathDisplay::Inline),
            MathTypeset::Invalid(
                "Unbalanced group found, expected it to be closed with `}`.".to_owned()
            )
        );
        assert!(matches!(
            render_latex_math("\\href{x}{y}", MathDisplay::Inline),
            MathTypeset::Invalid(_)
        ));
    }

    // RC-MATH-PREVIEW-1.4: a macro that doubles its argument again and again is stopped.
    #[test]
    fn macros_that_grow_are_stopped() {
        let doubled = |calls: usize| {
            format!(
                "\\def\\a#1{{{{#1#1}}}}{}x{}",
                "\\a{".repeat(calls),
                "}".repeat(calls)
            )
        };
        assert_eq!(
            render_latex_math(&doubled(16), MathDisplay::Inline),
            MathTypeset::Invalid("The math is too long once its macros are expanded.".to_owned())
        );
        assert!(matches!(
            render_latex_math(&doubled(8), MathDisplay::Inline),
            MathTypeset::Ready(_)
        ));
        // As long a source as a preview typesets still does.
        assert!(matches!(
            render_latex_math(&"x".repeat(10_000), MathDisplay::Inline),
            MathTypeset::Ready(_)
        ));
    }

    // RC-MATH-PREVIEW-1.5: characters the parser would cut are refused or read as white space.
    #[test]
    fn characters_outside_ascii_never_end_the_application() {
        for source in [
            "\\charé",
            "\\char 日",
            "\\def\\c{\\char}\\cé",
            "\\def\\c{\\cha}\\c ré",
            "\\begin{alignat}{é}a\\end{alignat}",
            "\\color{#aé123}x",
            "\\fcolorbox{#fff000}{#aé123}{x}",
        ] {
            assert!(
                matches!(
                    render_latex_math(source, MathDisplay::Inline),
                    MathTypeset::Invalid(_)
                ),
                "{source}"
            );
        }
        for source in ["\\char65\u{3000}é", "a\\kern1em\u{a0}é", "\\text{é}"] {
            assert!(
                matches!(
                    render_latex_math(source, MathDisplay::Inline),
                    MathTypeset::Ready(_)
                ),
                "{source}"
            );
        }
    }

    // RC-MATH-PREVIEW-1.5: commands that stand as each other's arguments, however they come
    // together, never overflow the stack, here that of a small thread.
    #[test]
    fn nested_commands_never_overflow_the_stack() {
        let chain = |names: &str| {
            let mut source = String::from("\\def\\a{\\sqrt}");
            for &[first, second] in names.as_bytes().array_windows() {
                let (from, to) = (char::from(first), char::from(second));
                crate::common::append(
                    &mut source,
                    format_args!("\\def\\{to}{{\\{from}{}}}", "\\sqrt".repeat(30)),
                );
            }
            source + "\\z x"
        };
        let sources = [
            format!("{}x", "\\sqrt".repeat(1_600)),
            format!("{}x", "\\hat ".repeat(1_600)),
            format!("{}x", "\\frac1".repeat(1_400)),
            format!("{}x", "\\sqrt[3]".repeat(1_200)),
            format!("x^{}x", "\\sqrt[\\sqrt2]".repeat(800)),
            format!("\\def\\a#1{{{}x}}\\a\\sqrt", "#1".repeat(3_000)),
            "\\def\\a#1.{\\a\\sqrt#1.}\\a x.".to_owned(),
            chain("abcdefghijklmnopqrstuvwxyz"),
            // A parameter alone in a replacement text hands its command on.
            {
                let mut source = String::new();
                for first in 'a'..='z' {
                    for second in 'a'..='h' {
                        crate::common::append(
                            &mut source,
                            format_args!("\\newcommand{{\\m{first}{second}}}[1]{{{{#1}}}}"),
                        );
                    }
                }
                source + &"\\maa\\sqrt".repeat(200) + "x"
            },
            "\\relax".repeat(1_600),
            "\\def\\a{}".repeat(1_200),
            format!("\\def\\a{{{}}}{}", "\\relax".repeat(100), "\\a".repeat(60)),
        ];
        std::thread::Builder::new()
            .stack_size(2 * 1024 * 1024)
            .spawn(move || {
                for source in &sources {
                    let _ = render_latex_math(source, MathDisplay::Inline);
                }
                for source in &sources {
                    let typeset = render_latex_math(source, MathDisplay::Inline);
                    let start = str_part(source, ..20);
                    assert!(matches!(typeset, MathTypeset::Invalid(_)), "{start}");
                }
            })
            .expect("a thread starts")
            .join()
            .expect("no source overflows");
        let nested = format!("{}x{}", "\\sqrt{".repeat(30), "}".repeat(30));
        for source in [nested.as_str(), "\\sqrt\\hat x", "\\frac\\pi2"] {
            assert!(matches!(
                render_latex_math(source, MathDisplay::Inline),
                MathTypeset::Ready(_)
            ));
        }
    }

    // RC-MATH-PREVIEW-1.4: environments say how they align, and text that reads like a class
    // stays text.
    #[test]
    #[expect(
        clippy::literal_string_with_formatting_args,
        reason = "LaTeX groups, not format arguments"
    )]
    fn classes_become_alignment_only_inside_tags() {
        let ready = |source: &str| match render_latex_math(source, MathDisplay::Display) {
            MathTypeset::Ready(mathml) => mathml,
            other @ (MathTypeset::Invalid(_) | MathTypeset::Pending) => {
                panic!("{source}: {other:?}")
            }
        };
        let text = ready("\\text{set class=\"big\" here}");
        assert!(text.contains(">set class=\"big\" here</mtext>"), "{text}");
        let text = ready("\\text{a class=\"menv-alignlike\" b}");
        assert!(!text.contains("columnalign"), "{text}");
        let aligned = ready("\\begin{aligned}a &= b\\end{aligned}");
        assert!(
            aligned.contains("<mtable columnalign=\"right left\""),
            "{aligned}"
        );
        assert!(!aligned.contains("class="), "{aligned}");
    }

    fn ready(source: &str) -> String {
        match render_latex_math(source, MathDisplay::Display) {
            MathTypeset::Ready(mathml) => mathml,
            MathTypeset::Invalid(reason) => reason,
            MathTypeset::Pending => String::new(),
        }
    }

    // RC-MATH-PREVIEW-1.4: the colors of a source reach the markup as attributes.
    #[test]
    fn colors_become_attributes() {
        for (source, expected) in [
            (r"\color{red}x", "<mi mathcolor=\"#ff0000\">x</mi>"),
            (r"\textcolor{#0af0c1}{x}", "mathcolor=\"#0af0c1\""),
            (r"\colorbox{yellow}{x}", "mathbackground=\"#ffff00\""),
            (r"\fcolorbox{red}{yellow}{x}", "mathbackground=\"#ffff00\""),
        ] {
            let mathml = ready(source);
            assert!(mathml.contains(expected), "{source}: {mathml}");
            assert!(!mathml.contains("style="), "{source}: {mathml}");
        }
    }

    // RC-MATH-PREVIEW-1.4: an array says its alignment and rules, each kind of them, and keeps
    // no row or class that only drew one.
    #[test]
    fn arrays_say_their_alignment_and_rules() {
        for (columns, body, expected) in [
            ("lr", r"a & b", "columnalign=\"left right\""),
            ("cc", r"a & b", ""),
            ("c|c", r"a & b", "columnlines=\"solid\""),
            ("c:c", r"a & b", "columnlines=\"dashed\""),
            ("c||c", r"a & b", "columnlines=\"solid solid\""),
            (
                "r|cl",
                r"a & b & c",
                "columnalign=\"right center left\" columnlines=\"solid none\"",
            ),
            ("|c|c|", r"a & b", "columnlines=\"solid\" frame=\"lhs rhs\""),
            ("c", r"a \\ \hline b", "rowlines=\"solid\""),
            ("c", r"a \\ \hdashline b \\ c", "rowlines=\"dashed none\""),
            ("c", r"a \\ \hline\hline b", "rowlines=\"solid\""),
            (
                "c",
                r"\hline a \\ \hline b \\ \hline",
                "rowlines=\"solid\" frame=\"above below\"",
            ),
            ("c|c", r"a \\ b & c", "columnlines=\"solid\""),
        ] {
            let mathml = ready(&format!(
                "\\begin{{array}}{{{columns}}}{body}\\end{{array}}"
            ));
            let table = mathml.split_once("<mtable").map_or("", |(_, table)| table);
            let attributes = table
                .split_once('>')
                .map_or("", |(attributes, _)| attributes);
            assert_eq!(attributes.trim(), expected, "{columns} {body}: {mathml}");
            assert!(!mathml.contains("class="), "{mathml}");
            assert_eq!(
                mathml.matches("<mtr").count(),
                body.matches(r"\\").count() + usize::from(!body.ends_with("hline")),
                "{mathml}"
            );
        }
        let right = ready(r"\begin{matrix*}[r]a & b\end{matrix*}");
        assert!(right.contains("<mtable columnalign=\"right\""), "{right}");
        // A table in a cell keeps its rules to itself.
        let nested = ready(r"\begin{array}{cc}\begin{array}{c|c}a & b\end{array} & c\end{array}");
        assert!(nested.contains("<mtable><mtr>"), "{nested}");
        assert!(
            nested.contains("<mtable columnlines=\"solid\">"),
            "{nested}"
        );
    }
}
