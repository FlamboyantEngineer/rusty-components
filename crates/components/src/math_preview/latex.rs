//! The default renderer: LaTeX to MathML with `pulldown-latex` (RC-MATH-PREVIEW-1.4), standing in
//! for ui-components' KaTeX. It has no `\href`, `\url`, `\includegraphics` or HTML commands, so
//! untrusted source never typesets anything active. [`guard`] refuses what its parser cannot take.

use std::error::Error as _;

use pulldown_latex::{Parser, RenderConfig, Storage, config::DisplayMode, mathml::push_mathml};

use super::{MathDisplay, MathTypeset, guard};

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
    let mut mathml = String::new();
    match push_mathml(&mut mathml, events.into_iter(), config) {
        Ok(()) => MathTypeset::Ready(with_alignment(&mathml)),
        Err(error) => MathTypeset::Invalid(sentence(&error.to_string())),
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

/// `pulldown-latex` says how environments align through classes its stylesheet reads, which the
/// allow-list drops: says the same with `columnalign` and `columnspacing`.
fn with_alignment(mathml: &str) -> String {
    const ALIGNED: &str =
        " columnalign=\"right left\" columnspacing=\"0em 2em 0em 2em 0em 2em 0em\"";
    const CLASS: &str = " class=\"";
    let mut out = String::with_capacity(mathml.len());
    let mut rest = mathml;
    // Text escapes its `<`, so one always opens a tag; only a tag's own attributes are read.
    while let Some(open) = rest.find('<') {
        let end = rest
            .get(open..)
            .unwrap_or_default()
            .find('>')
            .map_or(rest.len(), |at| open + at);
        let tag = rest.get(open..end).unwrap_or_default();
        out.push_str(rest.get(..open).unwrap_or_default());
        rest = rest.get(end..).unwrap_or_default();
        let class = tag.split_once(CLASS).and_then(|(before, after)| {
            let (classes, after) = after.split_once('"')?;
            Some((before, classes, after))
        });
        let Some((before, classes, after)) = class else {
            out.push_str(tag);
            continue;
        };
        out.push_str(before);
        if classes.split_whitespace().any(|c| c == "menv-alignlike") {
            out.push_str(ALIGNED);
        } else if classes.split_whitespace().any(|c| c == "menv-cells-left") {
            out.push_str(" columnalign=\"left\"");
        }
        out.push_str(after);
    }
    out.push_str(rest);
    out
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
                    let start = source.get(..20).unwrap_or_default();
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
}
