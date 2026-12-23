//! Math in chat messages (RC-CHAT-PARTS-2.5), read by role and label as assistive technology
//! would.

use egui::accesskit::Role;
use egui_kittest::{Harness, kittest::Queryable as _};

use rusty_components::{
    ChatPart, ChatParts, ChatTextFormat, ChatTextPart, MathDisplay, MathTypeset, MessageToken,
    TokenKind,
};

/// How the parts draw.
#[derive(Clone, Copy, Default)]
struct Options {
    math_off: bool,
    refuses: bool,
}

/// A renderer that refuses every source.
fn refuse(_: &str, _: MathDisplay) -> MathTypeset {
    MathTypeset::Invalid("No math here.".to_owned())
}

fn harness(parts: Vec<ChatPart>, options: Options) -> Harness<'static> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(640.0, 600.0))
        .build_ui(move |ui| {
            let mut view = ChatParts::new("m1", &parts).math(!options.math_off);
            if options.refuses {
                view = view.math_renderer(&refuse);
            }
            let _ = view.show(ui);
        });
    harness.run_steps(3);
    harness
}

fn text(text: &str) -> ChatPart {
    ChatPart::Text(ChatTextPart {
        text: text.to_owned(),
        ..ChatTextPart::default()
    })
}

/// Whether some node reads `text` in its label or value.
fn reads(harness: &Harness<'_>, text: &str) -> bool {
    harness.query_by_label_contains(text).is_some()
}

// RC-CHAT-PARTS-2.5: a Markdown message typesets inline and display math, each named by its
// source, and keeps prices as text.
#[test]
fn typesets_math_in_markdown_messages() {
    let harness = harness(
        vec![text(
            "The area is $\\pi r^2$, about $3 a tile.\n\n$$\\int_0^1 x\\,dx = \\frac{1}{2}$$",
        )],
        Options::default(),
    );
    harness.get_by_role_and_label(Role::Math, "\\pi r^2");
    harness.get_by_role_and_label(Role::Math, "\\int_0^1 x\\,dx = \\frac{1}{2}");
    assert!(reads(&harness, "about $3 a tile."));
}

// RC-CHAT-PARTS-2.5: math off, plain text and code keep the dollars as written.
#[test]
fn keeps_dollars_when_off_plain_or_code() {
    let off = harness(
        vec![text("Area $x^2$ here")],
        Options {
            math_off: true,
            ..Options::default()
        },
    );
    assert!(off.query_by_role(Role::Math).is_none());
    assert!(reads(&off, "Area $x^2$ here"));
    let plain = harness(
        vec![ChatPart::Text(ChatTextPart {
            text: "Area $x^2$ here".to_owned(),
            format: Some(ChatTextFormat::Plain),
            ..ChatTextPart::default()
        })],
        Options::default(),
    );
    assert!(plain.query_by_role(Role::Math).is_none());
    let code = harness(vec![text("Run `$x$` then $y$")], Options::default());
    code.get_by_role_and_label(Role::Math, "y");
    assert!(code.query_by_role_and_label(Role::Math, "x").is_none());
    assert!(reads(&code, "$x$"));
}

// RC-CHAT-PARTS-2.5: a host's token keeps its text; math beside it still typesets.
#[test]
fn reads_math_between_tokens() {
    let mut token = MessageToken::new(TokenKind::Mention, "ana", "Ana $a$");
    token.range = 4..11;
    let harness = harness(
        vec![ChatPart::Text(ChatTextPart {
            text: "Ask Ana $a$ about $b$".to_owned(),
            tokens: vec![token],
            ..ChatTextPart::default()
        })],
        Options::default(),
    );
    harness.get_by_role_and_label(Role::Math, "b");
    assert!(harness.query_by_role_and_label(Role::Math, "a").is_none());
}

// RC-CHAT-PARTS-2.5: math the renderer refuses shows its source as written.
#[test]
fn shows_refused_math_as_written() {
    let harness = harness(
        vec![text("Area $x^2$ here")],
        Options {
            refuses: true,
            ..Options::default()
        },
    );
    assert!(harness.query_by_role(Role::Math).is_none());
    assert!(reads(&harness, "Area $x^2$ here"));
}

// RC-CHAT-PARTS-2.5, RC-MARKDOWN-2.3: math in a link is part of the link: it is named with the
// source and pressed anywhere on it.
#[test]
fn math_in_a_link_belongs_to_the_link() {
    for (source, name) in [
        ("[$x^2$](https://example.com/a)", "x^2"),
        ("[$x^2$ text](https://example.com/a)", "x^2 text"),
        ("[the $x^2$](https://example.com/a)", "the x^2"),
    ] {
        let mut harness = harness(vec![text(source)], Options::default());
        let link = harness.get_by_role_and_label(Role::Link, name);
        let math = harness.get_by_role_and_label(Role::Math, "x^2").rect();
        assert!(link.rect().contains_rect(math.shrink(1.0)), "{source}");
        harness.hover_at(math.center());
        harness.run_steps(2);
        assert_eq!(
            harness.output().platform_output.cursor_icon,
            egui::CursorIcon::PointingHand,
            "{source}"
        );
    }
}
