//! Markdown: the parsed tree and the drawn document (specs/MARKDOWN.md).

use egui::{Key, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{
    Markdown, MarkdownAlign, MarkdownBlock, MarkdownInline, MarkupImagePolicy,
    list_markdown_headings, markdown_plain_text, parse_markdown,
};

use super::support::{Drive as _, copied_texts, drag, primary};

fn text(value: &str) -> MarkdownInline {
    MarkdownInline::Text(value.to_owned())
}

// RC-MARKDOWN-1.1, 1.2, 1.3: headings with unique slugs, paragraphs, soft and hard breaks.
#[test]
fn rc_markdown_1_parses_headings_and_paragraphs() {
    let document = parse_markdown("# Install\n\nFirst line\nsecond  \nthird\n\nInstall\n===\n");
    assert_eq!(
        document.children,
        [
            MarkdownBlock::Heading {
                level: 1,
                id: "install".to_owned(),
                children: vec![text("Install")],
            },
            MarkdownBlock::Paragraph(vec![
                text("First line\nsecond"),
                MarkdownInline::LineBreak,
                text("third"),
            ]),
            MarkdownBlock::Heading {
                level: 1,
                id: "install-2".to_owned(),
                children: vec![text("Install")],
            },
        ]
    );
    let headings = list_markdown_headings(&document, "doc-");
    assert_eq!(headings[1].id, "doc-install-2");
    assert_eq!(headings[1].label, "Install");
}

// RC-MARKDOWN-1.4, 1.6, 1.7, 1.9: code, lists (tight and loose), task items, breaks.
#[test]
fn rc_markdown_1_parses_code_lists_and_tasks() {
    let document = parse_markdown(
        "```rust extra\nfn main() {}\n```\n\n- [x] Done\n- [ ] To do\n\n3. one\n\n4. two\n\n---\n",
    );
    assert_eq!(
        document.children[0],
        MarkdownBlock::CodeBlock {
            language: Some("rust".to_owned()),
            text: "fn main() {}\n".to_owned(),
        }
    );
    let MarkdownBlock::List(tasks) = &document.children[1] else {
        panic!("a list");
    };
    assert!(tasks.tight);
    assert_eq!(tasks.items[0].checked, Some(true));
    assert_eq!(tasks.items[1].checked, Some(false));
    assert_eq!(
        tasks.items[1].children,
        [MarkdownBlock::Paragraph(vec![text("To do")])]
    );
    let MarkdownBlock::List(numbers) = &document.children[2] else {
        panic!("a list");
    };
    assert!(numbers.ordered && !numbers.tight);
    assert_eq!(numbers.start, 3);
    assert_eq!(document.children[3], MarkdownBlock::ThematicBreak);
}

// RC-MARKDOWN-1.5, 1.8, 1.10, 1.11: quotes, tables, inline formatting and links.
#[test]
fn rc_markdown_1_parses_quotes_tables_and_inlines() {
    let document = parse_markdown(
        "> *a* **b** ~~c~~ `d` [e](/guide \"Guide\")\n\n| Name | Size |\n| :--- | ---: |\n| x | 1 |\n",
    );
    let MarkdownBlock::Blockquote(quote) = &document.children[0] else {
        panic!("a quote");
    };
    assert_eq!(
        quote[0],
        MarkdownBlock::Paragraph(vec![
            MarkdownInline::Emphasis(vec![text("a")]),
            text(" "),
            MarkdownInline::Strong(vec![text("b")]),
            text(" "),
            MarkdownInline::Strikethrough(vec![text("c")]),
            text(" "),
            MarkdownInline::InlineCode("d".to_owned()),
            text(" "),
            MarkdownInline::Link {
                href: "/guide".to_owned(),
                title: Some("Guide".to_owned()),
                children: vec![text("e")],
            },
        ])
    );
    let MarkdownBlock::Table(table) = &document.children[1] else {
        panic!("a table");
    };
    assert_eq!(
        table.align,
        [Some(MarkdownAlign::Start), Some(MarkdownAlign::End)]
    );
    assert_eq!(table.header, [vec![text("Name")], vec![text("Size")]]);
    assert_eq!(table.rows, [vec![vec![text("x")], vec![text("1")]]]);
}

// RC-MARKDOWN-1.12: raw HTML stays text; unsafe links and images lose their destination.
#[test]
fn rc_markdown_1_12_keeps_content_safe() {
    let document = parse_markdown(
        "<b>bold</b> [run](javascript:alert(1)) ![pic](data:image/png;base64,AA) <a@b.example>\n",
    );
    let MarkdownBlock::Paragraph(children) = &document.children[0] else {
        panic!("a paragraph");
    };
    assert_eq!(children[0], text("<b>bold</b> run pic "));
    assert_eq!(
        children[1],
        MarkdownInline::Link {
            href: "mailto:a@b.example".to_owned(),
            title: None,
            children: vec![text("a@b.example")],
        }
    );
}

// RC-MARKDOWN-1.5: hostile nesting parses and draws without overflowing the stack.
#[test]
fn rc_markdown_1_5_deep_nesting_is_capped() {
    let source = format!("{}deep\n", "> ".repeat(5000));
    let document = parse_markdown(&source);
    let mut depth = 0;
    let mut blocks = &document.children;
    while let Some(MarkdownBlock::Blockquote(children)) = blocks.first() {
        depth += 1;
        blocks = children;
    }
    assert_eq!(depth, 32);
    assert_eq!(blocks[0], MarkdownBlock::Paragraph(vec![text("deep")]));
}

// RC-MARKDOWN-1.13: short rows under a wide heading are padded within bounds; the rows past them
// stay text.
#[test]
fn rc_markdown_1_13_bounds_table_padding() {
    let source = format!(
        "{}\n{}\n{}\nafter\n",
        "|a".repeat(300),
        "|-".repeat(300),
        "|b\n".repeat(300)
    );
    let document = parse_markdown(&source);
    let [
        MarkdownBlock::Table(table),
        MarkdownBlock::Paragraph(rest),
        MarkdownBlock::Paragraph(after),
    ] = document.children.as_slice()
    else {
        panic!(
            "a table, its other rows and a paragraph: {}",
            document.children.len()
        );
    };
    assert_eq!(table.rows.len(), 33, "10,000 cells pad 33 rows of 299");
    assert!(table.rows.iter().all(|row| row.len() == 300));
    let MarkdownInline::Text(rest) = &rest[0] else {
        panic!("text");
    };
    assert_eq!(rest.lines().count(), 300 - 33);
    assert_eq!(after, &[text("after")]);
    // Cells that are empty but written are not padding.
    let written = format!(
        "{}|\n{}|\n{}",
        "|a".repeat(10),
        "|-".repeat(10),
        "| | | | | | | | | | |\n".repeat(2_000)
    );
    let document = parse_markdown(&written);
    assert!(
        matches!(&document.children[..], [MarkdownBlock::Table(table)] if table.rows.len() == 2_000)
    );
}

const PAGE: &str = "# Guide\n\nRead the [setup](#setup) first.\n\n- [x] Water the beds\n- Plant beans\n\n## Setup\n\n![Seed tray](https://example.com/tray.png)\n";

fn harness(images: MarkupImagePolicy) -> Harness<'static, Option<String>> {
    Harness::builder()
        .with_size(egui::vec2(600.0, 700.0))
        .build_ui_state(
            move |ui, clicked: &mut Option<String>| {
                let response = Markdown::new("doc", PAGE).images(images).show(ui);
                if response.clicked_link.is_some() {
                    clicked.clone_from(&response.clicked_link);
                }
            },
            None,
        )
}

// RC-MARKDOWN-2.1, 2.3, 2.6, 3.1: headings, paragraphs, links, lists and read-only task boxes
// keep their roles.
#[test]
fn rc_markdown_2_draws_native_semantics() {
    let mut harness = harness(MarkupImagePolicy::Link);
    harness.run();
    let heading = harness.get_by_role_and_label(Role::Heading, "Setup");
    assert_eq!(heading.accesskit_node().level(), Some(1));
    assert!(harness.query_by_role(Role::List).is_some());
    let task = harness.get_by_label("Water the beds");
    assert!(task.accesskit_node().is_read_only());
    assert_eq!(harness.query_all_by_role(Role::ListItem).count(), 2);
    harness.click(Role::Link, "setup").run();
    assert_eq!(harness.state().as_deref(), Some("#setup"));
    // With the link policy the image is a link named by its text.
    assert!(harness.shows(Role::Link, "Seed tray"));
}

// RC-MARKDOWN-1.1: an unchanged text is parsed once and its tree reused while the widget is
// drawn; the frames without the widget free it, and the tree is read again when it returns.
#[test]
fn rc_markdown_1_parses_once_and_frees_when_hidden() {
    let ctx = egui::Context::default();
    let frame = |show: bool| {
        let mut document = None;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            if show {
                document = Some(
                    Markdown::new("notes", "# Notes\n\nSome *text*.")
                        .show(ui)
                        .document,
                );
            }
        });
        output.textures_delta.clear();
        document
    };
    let first = frame(true).expect("drawn");
    let second = frame(true).expect("drawn");
    assert!(std::sync::Arc::ptr_eq(&first, &second));
    for _ in 0..128 {
        assert_eq!(frame(false), None);
    }
    let returned = frame(true).expect("drawn");
    assert!(!std::sync::Arc::ptr_eq(&second, &returned));
    assert_eq!(returned.children, second.children);
}

// RC-MARKDOWN-2.2: the response's document carries the prefixed ids, and the document's own
// `#slug` links, or a link to the prefixed id, scroll to the heading rather than open; one that
// names no heading does nothing outside a web page (RC-MARKDOWN-2.3).
#[test]
fn rc_markdown_2_2_prefixes_heading_ids() {
    const LINKED: &str = "# Guide\n\n[plain](#setup) [prefixed](#doc-setup) \
                          [missing](#nowhere)\n\n> ## Setup\n\n- # Steps\n";
    let mut harness = Harness::builder()
        .with_size(egui::vec2(600.0, 400.0))
        .build_ui_state(
            |ui, state: &mut (Vec<String>, usize)| {
                let response = Markdown::new("doc", LINKED)
                    .heading_id_prefix("doc-")
                    .show(ui);
                state.0 = list_markdown_headings(&response.document, "")
                    .into_iter()
                    .map(|heading| heading.id)
                    .collect();
                state.1 += ui.output(|output| {
                    let opens = |command: &&egui::OutputCommand| {
                        matches!(command, egui::OutputCommand::OpenUrl(_))
                    };
                    output.commands.iter().filter(opens).count()
                });
            },
            (Vec::new(), 0),
        );
    harness.run();
    assert_eq!(harness.state().0, ["doc-guide", "doc-setup", "doc-steps"]);
    for (link, opened) in [("plain", 0), ("prefixed", 0), ("missing", 0)] {
        harness.click(Role::Link, link).run();
        assert_eq!(harness.state().1, opened, "{link}");
    }
}

// RC-MARKDOWN-2.1: a shared document is drawn as it is, without a copy.
#[test]
fn rc_markdown_2_1_draws_a_shared_document() {
    let document = std::sync::Arc::new(parse_markdown("# Guide"));
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        let shown = Markdown::new("doc", &document).show(ui).document;
        assert!(std::sync::Arc::ptr_eq(&shown, &document));
        let prefixed = Markdown::new("other", &document)
            .heading_id_prefix("p-")
            .show(ui)
            .document;
        assert_eq!(list_markdown_headings(&prefixed, "")[0].id, "p-guide");
    });
    output.textures_delta.clear();
}

/// `source` in a scroll area at the state's offset, under an animation-free context.
fn scrolled(source: String) -> Harness<'static, f32> {
    Harness::builder()
        .with_size(egui::vec2(500.0, 300.0))
        .build_ui_state(
            move |ui, offset: &mut f32| {
                let area = egui::ScrollArea::vertical().vertical_scroll_offset(*offset);
                area.show(ui, |ui| {
                    let _ = Markdown::new("doc", &source).show(ui);
                    ui.label("after");
                });
            },
            0.0,
        )
}

// RC-MARKDOWN-2.17: a long document draws what is near the view, each part at its own place.
#[test]
fn rc_markdown_2_17_draws_long_documents_by_view() {
    let headings = (0..1_000)
        .map(|n| format!("# part {n}\n\n"))
        .collect::<Vec<_>>()
        .concat();
    let items = (0..1_000)
        .map(|n| format!("- part {n}\n"))
        .collect::<Vec<_>>()
        .concat();
    for (source, role) in [(headings, Role::Heading), (items, Role::Label)] {
        let mut harness = scrolled(source);
        harness.run();
        let drawn = harness.query_all_by_role(role).count();
        assert!((3..100).contains(&drawn), "{drawn} parts");
        let end = harness.rect_of_label("after").top();
        let first = harness.rect_of(role, "part 0");
        let step = harness.rect_of(role, "part 1").top() - first.top();
        *harness.state_mut() = step * 500.0;
        harness.run();
        let shown = harness.rect_of(role, "part 500");
        assert!(
            (shown.top() - first.top()).abs() < 2.0,
            "{shown:?} {first:?}"
        );
        assert!(!harness.shows(role, "part 0"));
        let moved = harness.rect_of_label("after").top() + step * 500.0;
        assert!((moved - end).abs() < 2.0, "the length stays: {moved} {end}");
    }
}

// RC-MARKDOWN-2.17: Tab reaches the links of a long document one after the other, also those
// far out of view, and those of a long text.
#[test]
fn rc_markdown_2_17_tab_reaches_links_out_of_view() {
    let sparse: String = (0..900)
        .map(|n| {
            if n % 300 == 0 {
                format!("[link {}](https://example.com)\n\n", n / 300)
            } else {
                format!("part {n}\n\n")
            }
        })
        .collect();
    let dense = (0..2_000)
        .map(|n| format!("[link {n}](https://example.com) "))
        .collect::<Vec<_>>()
        .concat();
    for source in [sparse, dense] {
        let mut harness = scrolled(source);
        harness.run();
        assert!(harness.query_all_by_role(Role::Link).count() < 1_000);
        for n in 0..3 {
            harness.press(egui::Key::Tab).run();
            let name = format!("link {n}");
            let link = harness.get_by_role_and_label(Role::Link, &name);
            assert!(link.is_focused(), "link {n}");
        }
    }
}

/// Clicks the only link of `source`: the reported destination and what the platform opens.
fn follow(source: &'static str) -> (Option<String>, Option<egui::OpenUrl>) {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(500.0, 300.0))
        .build_ui_state(
            move |ui, state: &mut (Option<String>, Option<egui::OpenUrl>)| {
                let shown = Markdown::new("doc", source).show(ui);
                if shown.clicked_link.is_some() {
                    state.0 = shown.clicked_link;
                }
                ui.output(|output| {
                    for command in &output.commands {
                        if let egui::OutputCommand::OpenUrl(open) = command {
                            state.1 = Some(open.clone());
                        }
                    }
                });
            },
            (None, None),
        );
    harness.run();
    harness.click(Role::Link, "Report").run();
    harness.state().clone()
}

// RC-MARKDOWN-2.3: an address that only a web page resolves is reported, never handed to the
// platform, which would open a file or a network share.
#[test]
fn rc_markdown_2_3_never_opens_files_or_shares() {
    for (source, href) in [
        (
            "[Report](\\\\\\\\host\\\\share\\\\x.html)",
            r"\\host\share\x.html",
        ),
        (
            "[Report](//files.example/share/x)",
            "//files.example/share/x",
        ),
        ("[Report](/etc/hosts)", "/etc/hosts"),
        ("[Report](setup.html)", "setup.html"),
    ] {
        let (clicked, opened) = follow(source);
        assert_eq!(clicked.as_deref(), Some(href));
        assert_eq!(opened, None, "{href}");
    }
}

// RC-MARKDOWN-2.3: a link to another site opens in a new tab, however its scheme is written.
#[test]
fn rc_markdown_2_3_other_sites_open_in_a_new_tab() {
    for source in [
        "[Report](https://example.com)",
        "[Report](HTTPS://example.com)",
        "[Report](https:example.com)",
    ] {
        let (_, opened) = follow(source);
        assert!(opened.is_some_and(|open| open.new_tab), "{source}");
    }
}

// RC-MARKDOWN-2.18: hovering or focusing a link shows its title and where it goes, and its node
// carries the address.
#[test]
fn rc_markdown_2_18_links_say_where_they_go() {
    let source =
        "[https://bank.example](https://other.example/x \"A title\") <https://plain.example>";
    let mut harness = Harness::builder()
        .with_size(egui::vec2(500.0, 300.0))
        .build_ui(move |ui| {
            Markdown::new("doc", source).show(ui);
        });
    harness.run();
    let hint = "A title\nhttps://other.example/x";
    let link = harness.get_by_role_and_label(Role::Link, "https://bank.example");
    assert_eq!(
        link.accesskit_node().data().url(),
        Some("https://other.example/x")
    );
    link.hover();
    harness.run_steps(60);
    harness.get_by_label(hint);
    // An address the link shows is not repeated.
    harness
        .get_by_role_and_label(Role::Link, "https://plain.example")
        .hover();
    harness.run_steps(60);
    assert_eq!(harness.query_all_by_label_contains("example").count(), 3);
    harness.hover_at(egui::pos2(400.0, 280.0));
    harness.run_steps(5);
    harness.press(egui::Key::Tab).run_steps(5);
    harness.get_by_label(hint);
}

// RC-MARKDOWN-2.3: a link over two lines is one link and one Tab stop, pressed on either line.
#[test]
fn a_wrapped_link_is_one_link() {
    let text = "Before the [long name of a page about seed trays](https://a.example/trays) and [after](https://a.example/after)";
    let mut harness = Harness::builder()
        .with_size(egui::vec2(220.0, 300.0))
        .build_ui_state(
            move |ui, clicked: &mut Vec<String>| {
                clicked.extend(Markdown::new("wrap", text).show(ui).clicked_link);
            },
            Vec::new(),
        );
    harness.run();
    let name = "long name of a page about seed trays";
    let first = harness.rect_of(Role::Link, name);
    let after = harness.rect_of(Role::Link, "after");
    assert!(after.top() > first.top() + 1.0, "the link wraps");
    harness.click(Role::Link, name).run();
    // The start of the line below holds the rest of the link.
    let below = egui::pos2(12.0, first.center().y + first.height());
    harness.event(egui::Event::PointerMoved(below));
    harness.run();
    for pressed in [true, false] {
        harness.event(primary(below, pressed));
        harness.run();
    }
    assert_eq!(harness.state().len(), 2, "{:?}", harness.state());
    harness.press(Key::Tab).run();
    assert!(harness.has_focus(Role::Link, name));
    harness.press(Key::Tab).run();
    assert!(harness.has_focus(Role::Link, "after"));
}

/// Each painted text of the last pass, with where it is, its first section's font and whether
/// it is italic.
fn painted_text<S>(harness: &Harness<'_, S>) -> Vec<(String, egui::Rect, egui::FontId, bool)> {
    harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| {
            let egui::Shape::Text(shape) = &clipped.shape else {
                return None;
            };
            let format = &shape.galley.job.sections.first()?.format;
            Some((
                shape.galley.text().to_owned(),
                shape.galley.rect.translate(shape.pos.to_vec2()),
                format.font_id.clone(),
                format.italics,
            ))
        })
        .collect()
}

fn document(source: &'static str) -> Harness<'static> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(600.0, 500.0))
        .build_ui(move |ui| {
            let _ = Markdown::new("doc", source).show(ui);
        });
    harness.run();
    harness
}

// RC-MARKDOWN-2.4: a code block draws its code in monospace at 0.9 of the body size, in a framed
// box on the surface.
#[test]
fn rc_markdown_2_4_code_blocks_are_framed_monospace() {
    let harness = document("Before.\n\n```\nlet seeds = 12;\n```\n");
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let code = painted_text(&harness)
        .into_iter()
        .find(|(text, ..)| text == "let seeds = 12;");
    let (_, rect, font, _) = code.unwrap_or_else(|| panic!("the code is not painted"));
    assert_eq!(font.family, egui::FontFamily::Monospace);
    assert!(
        (font.size - theme.tokens.font_size * 0.9).abs() < 0.01,
        "{font:?}"
    );
    let framed = harness.output().shapes.iter().any(|clipped| {
        if let egui::Shape::Rect(frame) = &clipped.shape {
            frame.fill == theme.surface()
                && frame.stroke.color == theme.border()
                && frame.rect.contains_rect(rect)
        } else {
            false
        }
    });
    assert!(framed, "the code has no frame on the surface");
}

// RC-MARKDOWN-2.5: a table draws as a prose table aligned as its divider row says: start, centre
// and end.
#[test]
fn rc_markdown_2_5_tables_follow_their_divider_alignment() {
    let harness = document(
        "| Crop | Rows | Yield |\n| :--- | :---: | ---: |\n| Beans | 4 | 120 |\n| Peas and carrots | 12 | 8 |\n",
    );
    assert!(harness.query_by_role(Role::Table).is_some());
    let texts = painted_text(&harness);
    let at = |text: &str| {
        texts
            .iter()
            .find(|(found, ..)| found == text)
            .map_or_else(|| panic!("{text} is not painted"), |(_, rect, ..)| *rect)
    };
    let near = |a: f32, b: f32| (a - b).abs() < 0.5;
    assert!(
        near(at("Beans").left(), at("Peas and carrots").left()),
        "start"
    );
    assert!(near(at("4").center().x, at("12").center().x), "centre");
    assert!(near(at("120").right(), at("8").right()), "end");
}

// RC-MARKDOWN-2.8: `render_block` is asked about every block before it is drawn, and a block it
// answers `true` for is its own: the document does not draw it again.
#[test]
fn rc_markdown_2_8_render_block_draws_the_blocks_it_takes() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(600.0, 500.0))
        .build_ui_state(
            |ui, asked: &mut Vec<&'static str>| {
                asked.clear();
                let mut render = |ui: &mut egui::Ui, block: &MarkdownBlock| {
                    asked.push(match block {
                        MarkdownBlock::Heading { .. } => "heading",
                        MarkdownBlock::Paragraph(_) => "paragraph",
                        MarkdownBlock::CodeBlock { .. } => "code",
                        MarkdownBlock::Blockquote(_)
                        | MarkdownBlock::List(_)
                        | MarkdownBlock::Table(_)
                        | MarkdownBlock::ThematicBreak => "other",
                    });
                    let code = matches!(block, MarkdownBlock::CodeBlock { .. });
                    if code {
                        ui.label("Drawn by the host");
                    }
                    code
                };
                let _ = Markdown::new(
                    "doc",
                    "# Notes\n\nSome text.\n\n```\nlet seeds = 12;\n```\n",
                )
                .render_block(&mut render)
                .show(ui);
            },
            Vec::new(),
        );
    harness.run();
    assert_eq!(harness.state(), &["heading", "paragraph", "code"]);
    assert!(harness.shows_label("Drawn by the host"));
    assert!(
        harness.query_by_role(Role::Code).is_none(),
        "the document drew the block the host took"
    );
}

// RC-MARKDOWN-2.14: images show through Image by default, named by their alt text; the link
// policy draws each as an italic link named by its text, or its source without one.
#[test]
fn rc_markdown_2_14_images_show_or_become_links() {
    let mut shown = harness(MarkupImagePolicy::Show);
    shown.run();
    assert!(shown.shows(Role::Image, "Seed tray"));
    assert!(!shown.shows(Role::Link, "Seed tray"));
    let mut linked = Harness::builder()
        .with_size(egui::vec2(600.0, 500.0))
        .build_ui(|ui| {
            let _ = Markdown::new(
                "doc",
                "![Seed tray](https://example.com/tray.png)\n\n![](https://example.com/bare.png)\n",
            )
            .images(MarkupImagePolicy::Link)
            .show(ui);
        });
    linked.run();
    assert!(linked.shows(Role::Link, "Seed tray"));
    assert!(linked.shows(Role::Link, "https://example.com/bare.png"));
    assert!(linked.query_by_role(Role::Image).is_none());
    let italic = painted_text(&linked)
        .into_iter()
        .any(|(text, _, _, italics)| text.contains("Seed tray") && italics);
    assert!(italic, "the image link is not italic");
}

// RC-FOCUS-1.4: a held Enter follows a link in text once; the next press follows it again.
#[test]
fn a_held_enter_follows_a_link_in_text_once() {
    let mut harness = Harness::new_ui(|ui| {
        Markdown::new("text", "See [the guide](https://example.com/a).").show(ui);
    });
    harness.focus(Role::Link, "the guide").run();
    let mut opened = 0;
    for step in 0..8 {
        harness.input_mut().events.push(egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: step != 6,
            repeat: (1..6).contains(&step),
            modifiers: egui::Modifiers::NONE,
        });
        harness.step();
        opened += harness
            .output()
            .platform_output
            .commands
            .iter()
            .filter(|command| matches!(command, egui::OutputCommand::OpenUrl(_)))
            .count();
    }
    assert_eq!(opened, 2);
}

/// A long document in a scrolling view that counts the blocks it draws.
struct Counted {
    source: String,
    width: f32,
    drawn: usize,
}

fn counted(source: String) -> Harness<'static, Counted> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(600.0, 400.0))
        .build_ui_state(
            |ui, state: &mut Counted| {
                state.drawn = 0;
                let drawn = &mut state.drawn;
                let mut count = |_: &mut egui::Ui, _: &MarkdownBlock| {
                    *drawn += 1;
                    false
                };
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.set_max_width(state.width);
                    let _ = Markdown::new("doc", state.source.as_str())
                        .render_block(&mut count)
                        .show(ui);
                    ui.label("after");
                });
            },
            Counted {
                source,
                width: 500.0,
                drawn: 0,
            },
        );
    harness.run();
    harness
}

/// `count` numbered paragraphs, each ending in `words`.
fn parts(count: usize, words: &str) -> String {
    let parts: Vec<String> = (0..count)
        .map(|n| format!("part {n} {words}\n\n"))
        .collect();
    parts.concat()
}

/// Where the text after the document starts.
fn length(harness: &Harness<'_, Counted>) -> f32 {
    harness.rect_of_label("after").top()
}

// RC-MARKDOWN-2.17: text added at the end of a long document draws the blocks near the view and
// the new ones; the others keep their height.
#[test]
fn a_growing_document_keeps_the_heights_of_what_stays() {
    let source = parts(1_000, "");
    let mut harness = counted(source.clone());
    let near = harness.state().drawn;
    assert!((3..100).contains(&near), "{near} blocks near the view");
    let before = length(&harness);
    for text in ["one", "one more", "one more\n\nand another"] {
        harness.state_mut().source = format!("{source}{text}");
        harness.step();
        let drawn = harness.state().drawn;
        assert!(drawn <= near + 2, "{drawn} blocks drawn for {text:?}");
        harness.run();
    }
    let fresh = counted(harness.state().source.clone());
    assert!(length(&harness) > before);
    assert!((length(&harness) - length(&fresh)).abs() < 1.0);
}

// RC-MARKDOWN-2.17: a change at the start of a long document, or of its width, measures the
// blocks again.
#[test]
fn a_document_changed_at_its_start_is_measured_again() {
    let words = "several words that fill more than one line of a narrow column ".repeat(3);
    let source = parts(300, &words);
    let mut harness = counted(source.clone());
    harness.state_mut().source = format!("# Title\n\n{source}");
    harness.run();
    let fresh = counted(harness.state().source.clone());
    assert!((length(&harness) - length(&fresh)).abs() < 1.0);
    let wide = length(&harness);
    harness.state_mut().width = 250.0;
    harness.run();
    assert!(length(&harness) > wide * 1.5, "narrow text is longer");
}

// RC-MARKDOWN-2.9: the headings list in order as outline headings with the prefixed id, plain
// text and level; `markdown_plain_text` gives inline nodes' text.
#[test]
fn rc_markdown_2_9_headings_list_as_an_outline() {
    let document =
        parse_markdown("# Set **up**\n\ntext\n\n## Run `it` [now](https://example.com)\n");
    let headings = list_markdown_headings(&document, "doc-");
    let listed: Vec<(&str, &str, u8)> = headings
        .iter()
        .map(|heading| (heading.id.as_str(), heading.label.as_str(), heading.level))
        .collect();
    assert_eq!(
        listed,
        [
            ("doc-set-up", "Set up", 1),
            ("doc-run-it-now", "Run it now", 2)
        ]
    );
    let Some(MarkdownBlock::Heading { children, .. }) = document.children.first() else {
        panic!("a heading first: {:?}", document.children);
    };
    assert_eq!(markdown_plain_text(children), "Set up");
}

// RC-MARKDOWN-2.19: the cells of a table read at the size of the text around it.
#[test]
fn a_table_reads_at_the_size_of_the_text() {
    let harness = document("Before.\n\n| Fruit | Crates |\n| --- | --- |\n| Apple | 12 |\n");
    let sizes: Vec<f32> = ["Before.", "Fruit", "Apple", "12"]
        .into_iter()
        .map(|text| {
            crate::drawing::painted_text(&harness, text)
                .format
                .font_id
                .size
        })
        .collect();
    let size = rusty_theme::Theme::of_ctx(&harness.ctx).tokens.font_size;
    assert_eq!(sizes, [size; 4]);
}

/// Every node of the tree, in order.
fn nodes<'h, S>(harness: &'h Harness<'_, S>) -> Vec<egui_kittest::Node<'h>> {
    let mut found = vec![harness.root()];
    let mut at = 0;
    while let Some(node) = found.get(at).copied() {
        found.extend(node.children());
        at += 1;
    }
    found
}

const EVERY_BLOCK: &str = "# Garden club\n\nWelcome to the **club**.\n\n- Beans\n\n| Crop |\n| --- |\n| Peas |\n\nBefore ![tray](https://example.com/tray.png) after\n";

// RC-MARKDOWN-3.1: a text is told once, by a node that says what it is, and a paragraph of
// nothing but text reads letter by letter.
#[test]
fn a_text_has_one_node_with_a_role() {
    let harness = document(EVERY_BLOCK);
    for node in nodes(&harness) {
        let access = node.accesskit_node();
        assert!(
            access.role() != Role::Unknown || access.is_hidden(),
            "{:?} says nothing",
            access.id()
        );
    }
    let paragraph = harness.get_by_role_and_label(Role::Label, "Welcome to the club.");
    assert!(paragraph.accesskit_node().supports_text_ranges());
    // A paragraph broken by a picture keeps its whole text on one node.
    assert!(harness.shows(Role::Paragraph, "Before tray after"));
}

// RC-MARKDOWN-2.4, 2.20: a code span copies as it is written, in a rounded box on the surface
// that no line break leaves behind.
#[test]
fn a_code_span_copies_without_its_padding() {
    let mut harness = document("Run `cargo test` now.");
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let shape = harness.output().shapes.iter().find_map(|clipped| {
        if let egui::Shape::Text(shape) = &clipped.shape {
            Some(shape.clone())
        } else {
            None
        }
    });
    let shape = shape.unwrap_or_else(|| panic!("no text"));
    let code = shape
        .galley
        .job
        .sections
        .iter()
        .find(|section| section.format.background == theme.surface())
        .unwrap_or_else(|| panic!("no code"));
    assert!(code.format.background_margin.left > 0);
    assert_eq!(
        code.format.background_corner_radius,
        rusty_theme::radius(theme.tokens.radius)
    );
    let rect = shape.galley.rect.translate(shape.pos.to_vec2());
    let (from, to) = (rect.left_center(), rect.right_center());
    drag(&mut harness, from, to, 4);
    harness.event(egui::Event::Copy);
    harness.step();
    assert_eq!(copied_texts(&harness), ["Run cargo test now."]);
}

// RC-MARKDOWN-2.14, 2.19: a cell shows an image as a link to it, in its line of text.
#[test]
fn a_cell_shows_an_image_as_its_link() {
    let harness = document(
        "| a | b |\n|---|---|\n| before ![pic](https://example.com/a.png) after | z |\n| ![bed](https://example.com/b.png) | y |\n",
    );
    let texts: Vec<String> = painted_text(&harness).into_iter().map(|t| t.0).collect();
    assert!(
        texts.iter().any(|text| text == "before pic after"),
        "{texts:?}"
    );
    assert!(texts.iter().any(|text| text == "bed"), "{texts:?}");
    assert!(harness.shows(Role::Link, "pic"));
    assert!(harness.shows(Role::Link, "bed"));
}

/// Tabs to the one scroller of `source` in a narrow window and scrolls it by the keys.
fn check_scrolls_by_key(source: &'static str, painted: &str) {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(300.0, 300.0))
        .build_ui(move |ui| {
            let _ = Markdown::new("doc", source).show(ui);
        });
    harness.run();
    let left = |harness: &Harness<'_>| {
        painted_text(harness)
            .into_iter()
            .find(|(text, ..)| text.contains(painted))
            .map(|(_, rect, ..)| rect.left())
    };
    let start = left(&harness).unwrap_or_default();
    harness.press(Key::Tab).run();
    let focused = harness.ctx.memory(egui::Memory::focused);
    assert!(focused.is_some(), "nothing takes the focus");
    harness.press(Key::ArrowRight).run();
    let moved = left(&harness).unwrap_or_default();
    assert!((start - moved - 40.0).abs() < 1.0, "{start} {moved}");
    harness.press(Key::Home).run();
    assert!(
        (left(&harness).unwrap_or_default() - start).abs() < 1.0,
        "Home"
    );
    harness.press(Key::End).run();
    // Out of view by then, unless it goes on to the end.
    let end = left(&harness).unwrap_or(f32::NEG_INFINITY);
    assert!(end < moved, "{end} after {moved} of {painted}");
    assert_eq!(
        harness.ctx.memory(egui::Memory::focused),
        focused,
        "the focus stays"
    );
}

// RC-MARKDOWN-2.4, 2.5: code and a table wider than the document join the tab order and scroll
// with the arrows, Home and End; one that fits is no Tab stop.
#[test]
fn wide_code_and_tables_scroll_by_key() {
    check_scrolls_by_key(
        "```\nwater the tomatoes and the beans and the peas and the cucumbers every single morning\n```\n",
        "water",
    );
    check_scrolls_by_key(
        "| Watering-the-tomatoes | Watering-the-cucumbers | Watering-the-strawberries |\n|---|---|---|\n| a | b | c |\n",
        "tomatoes",
    );
    let mut fits = document("```\nshort\n```\n\n| a |\n|---|\n| b |\n");
    fits.press(Key::Tab).run();
    assert_eq!(fits.ctx.memory(egui::Memory::focused), None);
}

// RC-MARKDOWN-2.1: the bullets of a list are drawn in the text's own color, 0.35 em across, a
// ring in a list inside a list and a square below that; its numbers have the text's color.
#[test]
fn list_markers_have_the_texts_color() {
    let harness = document("- one\n  - two\n    - three\n\n1. four\n");
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let radius = 0.175 * theme.tokens.font_size;
    let (mut disc, mut ring, mut square) = (0, 0, 0);
    for clipped in &harness.output().shapes {
        if let egui::Shape::Circle(circle) = &clipped.shape {
            // egui strokes a circle outside its radius.
            let across = circle.radius + circle.stroke.width;
            assert!((across - radius).abs() < 0.1, "{circle:?}");
            disc += usize::from(circle.fill == theme.text());
            ring += usize::from(circle.stroke.color == theme.text() && circle.stroke.width > 0.0);
        }
        if let egui::Shape::Rect(rect) = &clipped.shape {
            square += usize::from(rect.fill == theme.text() && rect.rect.width() < 8.0);
        }
    }
    assert_eq!((disc, ring, square), (1, 1, 1));
    let number = harness.output().shapes.iter().find_map(|clipped| {
        if let egui::Shape::Text(shape) = &clipped.shape {
            (shape.galley.text() == "1.").then_some(shape.fallback_color)
        } else {
            None
        }
    });
    assert_eq!(number, Some(theme.text()));
}

// RC-MARKDOWN-2.14: an image inside a link is the link's text, its alt text in italics.
#[test]
fn an_image_in_a_link_is_italic_text() {
    let harness = document(
        "[![Seed tray](https://example.com/tray.png)](https://example.com/seeds)\n\nPlain words.\n",
    );
    assert!(harness.shows(Role::Link, "Seed tray"));
    let italic = |word: &str| {
        let texts = painted_text(&harness);
        let mut found = texts.iter().filter(|(text, _, _, _)| text.contains(word));
        found.next().map(|(_, _, _, italics)| *italics)
    };
    assert_eq!(italic("Seed tray"), Some(true));
    assert_eq!(italic("Plain words"), Some(false));
}
