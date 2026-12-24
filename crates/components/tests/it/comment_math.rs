//! Math in comment text (RC-COMMENT-THREAD-3.7, RC-MARKDOWN-2.16), read by role and label as
//! assistive technology would.

use egui::Role;
use egui_kittest::{Harness, kittest::Queryable as _};

use rusty_components::{
    CommentAuthor, CommentFormat, CommentText, CommentThread, MathDisplay, MathTypeset,
    ThreadComment,
};

/// How a harness draws the comment text.
#[derive(Clone, Copy)]
struct Reading {
    format: CommentFormat,
    math: bool,
}

const MARKDOWN: Reading = Reading {
    format: CommentFormat::Markdown,
    math: true,
};

fn harness(text: &'static str, reading: Reading) -> Harness<'static> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(480.0, 320.0))
        .build_ui(move |ui| {
            ui.add(
                CommentText::new(text)
                    .format(reading.format)
                    .math(reading.math)
                    .id_salt("comment"),
            );
        });
    harness.run();
    harness
}

/// Whether some node reads `text` in its label or value.
fn reads(harness: &Harness<'_>, text: &str) -> bool {
    harness.query_by_label_contains(text).is_some()
}

// RC-COMMENT-THREAD-3.7: inline and display math typeset in Markdown comments, each named by its
// source; the text around them stays.
#[test]
fn typesets_inline_and_display_math() {
    let harness = harness(
        "Area is $\\pi r^2$ here. Then $$\\frac{a}{b}$$ after.",
        MARKDOWN,
    );
    harness.get_by_role_and_label(Role::Math, "\\pi r^2");
    harness.get_by_role_and_label(Role::Math, "\\frac{a}{b}");
    assert!(reads(&harness, "Area is"));
    assert!(reads(&harness, "after."));
}

// RC-COMMENT-THREAD-3.7: prices stay text; math that does not typeset shows its source as
// written.
#[test]
fn keeps_prices_and_shows_invalid_math_as_written() {
    let harness = harness("Costs $5 and $10, see $\\frac{a}$ there", MARKDOWN);
    assert!(harness.query_by_role(Role::Math).is_none());
    assert!(reads(&harness, "Costs $5 and $10, see $\\frac{a}$ there"));
}

// RC-COMMENT-THREAD-3.7: `math(false)` and plain text keep the dollars as text.
#[test]
fn reads_no_math_when_off_or_plain() {
    for reading in [
        Reading {
            format: CommentFormat::Markdown,
            math: false,
        },
        Reading {
            format: CommentFormat::Plain,
            math: true,
        },
    ] {
        let harness = harness("Area is $x^2$ here", reading);
        assert!(harness.query_by_role(Role::Math).is_none());
        assert!(reads(&harness, "Area is $x^2$ here"));
    }
}

// RC-COMMENT-THREAD-3.7: math in a code span stays code; a mention beside math stays a chip.
#[test]
fn leaves_code_and_mentions_alone() {
    let harness = harness("Run `$x$` for @[Ana Lopez](1) and $y$", MARKDOWN);
    harness.get_by_role_and_label(Role::Math, "y");
    assert!(harness.query_by_role_and_label(Role::Math, "x").is_none());
    assert!(reads(&harness, "$x$"));
    assert!(reads(&harness, "Ana Lopez"));
}

/// A renderer that refuses every source.
fn refuse(_: &str, _: MathDisplay) -> MathTypeset {
    MathTypeset::Invalid("No math here.".to_owned())
}

// RC-COMMENT-THREAD-3.7: the thread typesets Markdown comments with its renderer.
#[test]
fn thread_uses_its_renderer() {
    let comments = vec![
        ThreadComment::new("1", CommentAuthor::new("Ben Okafor"), "Use $x^2$ here")
            .format(CommentFormat::Markdown),
    ];
    let typeset = |renderer: bool| {
        let comments = comments.clone();
        let mut harness = Harness::builder()
            .with_size(egui::vec2(480.0, 400.0))
            .build_ui(move |ui| {
                let thread = CommentThread::new("thread", &comments).width(440.0);
                let thread = if renderer {
                    thread.math_renderer(&refuse)
                } else {
                    thread
                };
                let _ = thread.show(ui);
            });
        harness.run();
        harness.query_by_role_and_label(Role::Math, "x^2").is_some()
    };
    assert!(typeset(false));
    assert!(!typeset(true));
}

// RC-MARKDOWN-2.16: math longer than a preview typesets shows its source as written.
#[test]
fn keeps_overlong_math_as_written() {
    static LONG: std::sync::LazyLock<String> =
        std::sync::LazyLock::new(|| format!("Sum ${}x$ and $y$", "x+".repeat(5_000)));
    let harness = harness(&LONG, MARKDOWN);
    harness.get_by_role_and_label(Role::Math, "y");
    assert_eq!(harness.query_all_by_role(Role::Math).count(), 1);
}

// RC-COMMENT-THREAD-3.7: prices and stray dollars never swallow the Markdown around them.
#[test]
fn stray_dollars_leave_the_markdown_around_them() {
    let list = harness("- costs $5a\n- costs b$ more", MARKDOWN);
    assert!(list.query_by_role(Role::Math).is_none());
    assert_eq!(list.query_all_by_role(Role::ListItem).count(), 2);
    let heading = harness("# Price $a\nText b$ here", MARKDOWN);
    heading.get_by_role_and_label(Role::Heading, "Price $a");
    heading.get_by_role_and_label(Role::Paragraph, "Text b$ here");
    let currencies = harness("It is US$5 or **CA$** here, in **US$**", MARKDOWN);
    assert!(currencies.query_by_role(Role::Math).is_none());
    assert!(reads(&currencies, "It is US$5 or CA$ here, in US$"));
}
