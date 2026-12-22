//! The default renderer: LaTeX to MathML with `pulldown-latex` (RC-MATH-PREVIEW-1.4), standing in
//! for ui-components' KaTeX. It has no `\href`, `\url`, `\includegraphics` or HTML commands, so
//! untrusted source never typesets anything active; its macro expansion is bounded.

use std::error::Error as _;

use pulldown_latex::{Parser, RenderConfig, Storage, config::DisplayMode, mathml::push_mathml};

use super::{MathDisplay, MathTypeset};

/// Typesets LaTeX to MathML with `pulldown-latex`: the source's first error, by its reason, when
/// it does not typeset.
pub fn render_latex_math(source: &str, display: MathDisplay) -> MathTypeset {
    let storage = Storage::new();
    let events: Vec<_> = Parser::new(source, &storage).collect();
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
        let end = rest[open..].find('>').map_or(rest.len(), |at| open + at);
        let tag = &rest[open..end];
        out.push_str(&rest[..open]);
        rest = &rest[end..];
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
    // RC-MATH-PREVIEW-1.4: environments say how they align, and text that reads like a class
    // stays text.
    #[test]
    fn classes_become_alignment_only_inside_tags() {
        let ready = |source: &str| match render_latex_math(source, MathDisplay::Display) {
            MathTypeset::Ready(mathml) => mathml,
            other => panic!("{source}: {other:?}"),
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
