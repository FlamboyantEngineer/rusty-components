//! Behaviour of the code block, driven by role and label as a user would.

use egui::{Key, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{CodeBlock, CodeBlockVariant};

use super::support::{Drive as _, copied_texts};

#[derive(Default)]
struct Host {
    applied: Vec<String>,
}

fn harness(build: fn(&str) -> CodeBlock<'_>, code: &'static str) -> Harness<'static, Host> {
    Harness::builder()
        .with_size(egui::vec2(420.0, 400.0))
        .build_ui_state(
            move |ui, host: &mut Host| {
                let response = build(code).show(ui);
                host.applied.extend(response.applied);
            },
            Host::default(),
        )
}

fn copied(harness: &mut Harness<'_, Host>, label: &str) -> Option<String> {
    harness.click(Role::Button, label).step();
    copied_texts(harness).into_iter().next()
}

// RC-CODE-BLOCK-1.1, 2.1, 2.2: a group named by its title, language or kind; Copy copies the
// code exactly; Apply reports it.
#[test]
fn named_groups_copy_and_apply() {
    let code = "let a = 1;\n  let b = 2;\n";
    let mut harness = harness(
        |code| CodeBlock::new(code).language("rust").apply(None),
        code,
    );
    harness.run();
    assert!(harness.shows(Role::Group, "rust"));
    assert_eq!(copied(&mut harness, "Copy code").as_deref(), Some(code));
    harness.run();
    harness.click(Role::Button, "Apply").run();
    assert_eq!(harness.state().applied, [code]);
    let mut plain = self::harness(|code| CodeBlock::new(code), "x");
    plain.run();
    assert!(plain.shows(Role::Group, "Code"));
}

// RC-CODE-BLOCK-3.1, 2.1: a terminal block copies its commands without prompts, continuation
// lines kept, and a block of output only copies its output.
#[test]
fn terminal_blocks_copy_commands() {
    let code = "$ cargo build \\\n  --release\nCompiling…\n$ ls\nsrc";
    let mut harness = harness(
        |code| CodeBlock::new(code).variant(CodeBlockVariant::Terminal),
        code,
    );
    harness.run();
    assert!(harness.shows(Role::Group, "Terminal"));
    assert_eq!(
        copied(&mut harness, "Copy commands").as_deref(),
        Some("cargo build \\\n  --release\nls")
    );
    let mut output = self::harness(
        |code| CodeBlock::new(code).variant(CodeBlockVariant::Terminal),
        "done\nok",
    );
    output.run();
    assert_eq!(
        copied(&mut output, "Copy output").as_deref(),
        Some("done\nok")
    );
}

// RC-CODE-BLOCK-1.3: code wider than its box joins the tab order; code that fits does not.
#[test]
fn overflowing_code_takes_focus() {
    let long = "let a_very_long_name_that_goes_on_and_on = another_very_long_function_name(with, many, arguments, here);";
    let mut harness = harness(|code| CodeBlock::new(code).line_numbers(true), long);
    harness.run();
    harness.press(Key::Tab).run();
    harness.press(Key::Tab).run();
    let code = harness.get_by_label(long);
    assert!(code.accesskit_node().is_focused());
    let mut short = self::harness(|code| CodeBlock::new(code).wrap(true), long);
    short.run();
    short.press(Key::Tab).run();
    short.press(Key::Tab).run();
    assert!(!short.get_by_label(long).accesskit_node().is_focused());
}

/// Every painted text section of the last frame: its text, colour and whether it is italic.
fn painted_sections(harness: &Harness<'_, Host>) -> Vec<(String, egui::Color32, bool)> {
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "an egui enum: only the named variants act here, and egui adds more"
    )]
    fn collect(shape: &egui::Shape, out: &mut Vec<(String, egui::Color32, bool)>) {
        match shape {
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| collect(shape, out)),
            egui::Shape::Text(text) => {
                let job = &text.galley.job;
                for section in &job.sections {
                    out.push((
                        job.text[section.byte_range.start.0..section.byte_range.end.0].to_owned(),
                        section.format.color,
                        section.format.italics,
                    ));
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for clipped in &harness.output().shapes {
        collect(&clipped.shape, &mut out);
    }
    out
}

// RC-CODE-BLOCK-1.4: code is coloured by its tokens' types, on every line a token reaches:
// keywords in the accent ink, strings in the success tone, numbers in the warning tone and
// comments muted and italic, also across a line break.
#[test]
fn colours_tokens_by_type() {
    let code = "const a = \"text\"; /* one\n two */ 42\nlet b = 7;\n";
    let mut harness = harness(|code| CodeBlock::new(code).language("javascript"), code);
    harness.run();
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let sections = painted_sections(&harness);
    let style = |text: &str| {
        sections
            .iter()
            .find(|(section, _, _)| section == text)
            .map(|(_, color, italics)| (*color, *italics))
    };
    let warning = theme.tokens.warning.color();
    assert_eq!(style("const"), Some((theme.accent_ink(), false)));
    assert_eq!(style("let"), Some((theme.accent_ink(), false)));
    assert_eq!(
        style("\"text\""),
        Some((theme.tokens.success.color(), false))
    );
    assert_eq!(style("/* one"), Some((theme.muted(), true)));
    assert_eq!(style(" two */"), Some((theme.muted(), true)));
    assert_eq!(style("42"), Some((warning, false)));
    assert_eq!(style("7"), Some((warning, false)));
}

// RC-LAYOUT-4.1
#[test]
fn stands_in_its_place_from_the_first_frame() {
    super::first_frame::assert_stands_from_its_first_frame(
        "CodeBlock",
        &mut harness(|code| CodeBlock::new(code).language("rust"), "fn a() {}"),
    );
}

// RC-CODE-BLOCK-1.4: tokens made for the code of a moment ago never end the application: a
// character they cut goes with the token that holds its start, and the code shows whole.
#[test]
fn tokens_of_earlier_code_show_the_code_whole() {
    let mut harness = Harness::new_ui(|ui| {
        let tokens = [(0..7, None), (7..14, Some("number".to_owned()))]
            .map(|(range, kind)| rusty_components::CodeToken { range, kind });
        CodeBlock::new("let naïve = 1;").tokens(&tokens).show(ui);
    });
    harness.run();
    let shown = harness.output().shapes.iter().any(|clipped| {
        matches!(&clipped.shape, egui::Shape::Text(text) if text.galley.text() == "let naïve = 1;")
    });
    assert!(shown);
}

// RC-CODE-BLOCK-1.3: a sideways wheel scrolls the code to its end, then the page around it.
#[test]
fn a_sideways_wheel_moves_the_code_before_the_page() {
    for shift in [false, true] {
        let code = "x".repeat(60);
        let mut harness = Harness::builder()
            .with_size(egui::vec2(420.0, 200.0))
            .build_ui_state(
                move |ui, scrolled: &mut egui::Vec2| {
                    let page = egui::ScrollArea::both().show(ui, |ui| {
                        ui.scope(|ui| {
                            ui.set_max_width(300.0);
                            CodeBlock::new(&code).show(ui);
                        });
                        ui.allocate_space(egui::vec2(1200.0, 900.0));
                    });
                    *scrolled = page.state.clamped_offset();
                },
                egui::Vec2::ZERO,
            );
        harness.run();
        let at = harness.rect_of(Role::Label, &"x".repeat(60)).center();
        harness.event(egui::Event::PointerMoved(at));
        let mut wheel = |by: f32| {
            let (delta, modifiers) = if shift {
                (egui::vec2(0.0, by), egui::Modifiers::SHIFT)
            } else {
                (egui::vec2(by, 0.0), egui::Modifiers::NONE)
            };
            harness.event(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta,
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers,
            });
            harness.run();
            *harness.state()
        };
        let page = wheel(-40.0);
        assert!(page.length() < 0.5, "the page stayed: {page}, {shift}");
        let page = wheel(-600.0);
        assert!(page.x > 100.0 && page.x < 600.0, "the rest: {page}");
        let after = wheel(-50.0);
        assert!((after.x - page.x - 50.0).abs() < 1.0, "then it all");
        assert!(after.y < 0.5, "never down: {after}");
    }
}

// RC-FOCUS-3.1, 3.2
#[test]
fn only_the_primary_button_drags_the_code_sideways() {
    super::drags::assert_only_the_primary_button_drags(
        "code",
        || {
            let code = "x".repeat(90);
            Harness::builder()
                .with_size(egui::vec2(320.0, 200.0))
                .build_ui_state(
                    move |ui, (): &mut ()| {
                        CodeBlock::new(&code).show(ui);
                    },
                    (),
                )
        },
        |harness| {
            let from = harness.rect_of(Role::Label, &"x".repeat(90)).left_center()
                + egui::vec2(120.0, 0.0);
            (from, from - egui::vec2(80.0, 0.0))
        },
        |harness| {
            let shapes = &harness.output().shapes;
            let left = shapes.iter().find_map(|clipped| {
                if let egui::Shape::Text(text) = &clipped.shape
                    && text.galley.text().starts_with("xxx")
                {
                    Some(text.pos.x)
                } else {
                    None
                }
            });
            format!("{left:?}")
        },
    );
}

/// One painted text of the last pass: where it starts, its font, line height, color and rows.
#[derive(Clone, Debug)]
struct Drawn {
    text: String,
    at: egui::Pos2,
    font: egui::FontId,
    line_height: Option<f32>,
    color: egui::Color32,
    rows: usize,
}

fn drawn(harness: &Harness<'_, Host>) -> Vec<Drawn> {
    harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| {
            let egui::Shape::Text(shape) = &clipped.shape else {
                return None;
            };
            let format = &shape.galley.job.sections.first()?.format;
            Some(Drawn {
                text: shape.galley.text().to_owned(),
                at: shape.pos,
                font: format.font_id.clone(),
                line_height: format.line_height,
                color: match format.color {
                    egui::Color32::PLACEHOLDER => shape.fallback_color,
                    color => color,
                },
                rows: shape.galley.rows.len(),
            })
        })
        .collect()
}

fn find(harness: &Harness<'_, Host>, text: &str) -> Option<Drawn> {
    drawn(harness).into_iter().find(|found| found.text == text)
}

fn plain(code: &str) -> CodeBlock<'_> {
    CodeBlock::new(code)
}

fn small(code: &str) -> CodeBlock<'_> {
    CodeBlock::new(code).small(true)
}

// RC-CODE-BLOCK-1.2, RC-CODE-BLOCK-1.7: the code shows as given, in monospace at 0.9 of the body
// size with a 1.45 line height; small code at 0.8.
/// Builds one code block case from its source.
type CodeCase = fn(&str) -> CodeBlock<'_>;

#[test]
fn code_type_and_size() {
    let scales: [(CodeCase, f32); 2] = [(plain, 0.9), (small, 0.8)];
    for (build, scale) in scales {
        let mut harness = harness(build, "let  spaced = 1;\nnext();");
        harness.run();
        let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
        let size = theme.tokens.font_size_md * scale;
        for line in ["let  spaced = 1;", "next();"] {
            let found = find(&harness, line);
            assert!(
                found.as_ref().is_some_and(|found| found.font.family
                    == egui::FontFamily::Monospace
                    && (found.font.size - size).abs() < 0.01
                    && found
                        .line_height
                        .is_some_and(|height| (height - size * 1.45).abs() < 0.01)),
                "{scale}: {found:?}"
            );
        }
    }
}

fn numbered(code: &str) -> CodeBlock<'_> {
    CodeBlock::new(code).line_numbers(true).first_line_number(9)
}

// RC-CODE-BLOCK-1.5: numbered lines count from `first_line_number` in a muted gutter `digits *
// 1ch + 20px` wide; the empty line after a final break gets no number, and the copied text has
// none.
#[test]
fn line_numbers_sit_in_a_muted_gutter() {
    let code = "alpha();\nbeta();\n";
    let mut harness = harness(numbered, code);
    harness.run();
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let nine = find(&harness, "9");
    let ten = find(&harness, "10");
    assert!(
        nine.as_ref()
            .is_some_and(|found| found.color == theme.muted()),
        "{nine:?}"
    );
    assert!(ten.is_some(), "the second line is numbered 10");
    assert!(
        find(&harness, "11").is_none(),
        "the empty last line got a number"
    );
    let alpha = find(&harness, "alpha();").map(|found| found.at.x);
    let beta = find(&harness, "beta();").map(|found| found.at.x);
    let char_width = harness
        .ctx
        .fonts_mut(|fonts| fonts.glyph_width(&theme.mono(theme.tokens.font_size_md * 0.9), '0'));
    let unnumbered = {
        let mut harness = self::harness(plain, code);
        harness.run();
        find(&harness, "alpha();").map(|found| found.at.x)
    };
    // Two digits make the gutter `2ch + 20px` where unnumbered code starts 12 px in.
    let moved = alpha.zip(unnumbered).map(|(alpha, plain)| alpha - plain);
    assert!(
        moved.is_some_and(|moved| (moved - (2.0 * char_width + 20.0 - 12.0)).abs() < 0.01),
        "{moved:?}"
    );
    assert_eq!(alpha, beta);
    assert_eq!(copied(&mut harness, "Copy code").as_deref(), Some(code));
}

fn wrapped_and_numbered(code: &str) -> CodeBlock<'_> {
    CodeBlock::new(code).wrap(true).line_numbers(true)
}

// RC-CODE-BLOCK-1.6: a wrapped long line takes several rows and keeps one number.
#[test]
fn wrapped_lines_keep_one_number() {
    let long = "let a_very_long_name_that_goes_on_and_on = another_very_long_function_name(with, many, arguments, here);";
    let mut harness = harness(wrapped_and_numbered, long);
    harness.run();
    let line = find(&harness, long);
    assert!(
        line.is_some_and(|found| found.rows > 1),
        "the line did not wrap"
    );
    assert!(find(&harness, "1").is_some());
    assert!(
        find(&harness, "2").is_none(),
        "a wrapped row got its own number"
    );
}

fn marked(code: &str) -> CodeBlock<'_> {
    use rusty_components::CodeLineMark;
    CodeBlock::new(code)
        .mark_line(0, CodeLineMark::Added)
        .mark_line(1, CodeLineMark::Removed)
        .mark_line(2, CodeLineMark::Highlighted)
        .footer("Three lines")
}

// RC-CODE-BLOCK-1.8: marked lines are tinted across the block, added in the success tone, removed
// in the danger tone and highlighted in the accent with a 2 px accent bar at the start; a footer
// adds muted small text under a rule.
#[test]
fn marked_lines_and_footer() {
    let mut harness = harness(marked, "added();\nremoved();\nlooked_at();");
    harness.run();
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let tokens = theme.tokens;
    let tint = |tone: egui::Color32, amount: f32| {
        rusty_theme::Theme::mix(egui::Color32::TRANSPARENT, tone, amount)
    };
    let fills: Vec<(egui::Rect, egui::Color32)> = harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| {
            if let egui::Shape::Rect(rect) = &clipped.shape {
                Some((rect.rect, rect.fill))
            } else {
                None
            }
        })
        .collect();
    let row_of = |text: &str| find(&harness, text).map(|found| found.at.y);
    for (text, fill) in [
        ("added();", tint(tokens.success.color(), tokens.tint)),
        ("removed();", tint(tokens.danger.color(), tokens.tint)),
        ("looked_at();", tint(theme.accent(), tokens.tint_subtle)),
    ] {
        let y = row_of(text);
        let tinted = fills.iter().any(|(rect, color)| {
            *color == fill
                && y.is_some_and(|y| (rect.top() - y).abs() < 0.5)
                && rect.width() > 300.0
        });
        assert!(tinted, "{text} is not tinted across the block");
    }
    let bar = fills.iter().any(|(rect, color)| {
        *color == theme.accent()
            && (rect.width() - 2.0).abs() < 0.01
            && row_of("looked_at();").is_some_and(|y| (rect.top() - y).abs() < 0.5)
    });
    assert!(bar, "no accent bar before the highlighted line");
    let footer = find(&harness, "Three lines");
    assert!(
        footer
            .as_ref()
            .is_some_and(|found| found.color == theme.muted()
                && (found.font.size - tokens.font_size_sm).abs() < 0.01),
        "{footer:?}"
    );
    let rule = harness.output().shapes.iter().any(|clipped| {
        if let egui::Shape::LineSegment { points, stroke } = &clipped.shape {
            stroke.color == theme.border()
                && footer.as_ref().is_some_and(|found| {
                    points[0].y < found.at.y && found.at.y - points[0].y < 12.0
                })
        } else {
            false
        }
    });
    assert!(rule, "no rule over the footer");
}

/// The painted lines of a numbered block of `count` lines in a page 400 points tall, scrolled
/// down by `scrolled`.
fn lines_on_screen(count: usize, scrolled: f32) -> Vec<Drawn> {
    let code = (0..count)
        .map(|index| format!("line_{index};"))
        .collect::<Vec<_>>()
        .join("\n");
    let mut harness = Harness::builder()
        .with_size(egui::vec2(420.0, 400.0))
        .build_ui_state(
            move |ui, _: &mut Host| {
                egui::ScrollArea::vertical()
                    .vertical_scroll_offset(scrolled)
                    .show(ui, |ui| CodeBlock::new(&code).line_numbers(true).show(ui));
            },
            Host::default(),
        );
    harness.run();
    drawn(&harness)
        .into_iter()
        .filter(|found| found.text.starts_with("line_"))
        .collect()
}

// RC-CODE-BLOCK-1.9: only the lines on screen are laid out and drawn, each at its own place.
#[test]
fn only_the_lines_on_screen_are_drawn() {
    let short = lines_on_screen(20, 0.0);
    let long = lines_on_screen(1000, 0.0);
    assert!((15..60).contains(&long.len()), "{} lines drawn", long.len());
    for (short, long) in short.iter().zip(&long) {
        assert_eq!((&short.text, short.at.y), (&long.text, long.at.y));
    }
    let below = lines_on_screen(1000, 1000.0);
    let height = long[1].at.y - long[0].at.y;
    let found = below.iter().find(|found| found.text == "line_60;");
    let at = found.map(|found| found.at.y);
    let expected = long[0].at.y + 60.0 * height - 1000.0;
    assert!(
        at.is_some_and(|at| (at - expected).abs() < 1.0),
        "{at:?} instead of {expected}"
    );
}

// RC-CODE-BLOCK-1.3, 1.9: a long line out of sight still makes the code scroll sideways, also one
// that grew since the block was first shown.
#[test]
fn a_long_line_out_of_sight_counts_for_the_width() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(420.0, 200.0))
        .build_ui_state(
            |ui, code: &mut String| {
                egui::ScrollArea::vertical().show(ui, |ui| CodeBlock::new(code).show(ui));
            },
            "short;\n".repeat(100) + "wide",
        );
    harness.run();
    let takes_focus = |harness: &mut Harness<'_, String>| {
        (0..3).any(|_| {
            harness.press(Key::Tab).run();
            harness
                .get_by_label_contains("short;")
                .accesskit_node()
                .is_focused()
        })
    };
    assert!(!takes_focus(&mut harness));
    harness.state_mut().push_str(&"r".repeat(100));
    harness.run();
    assert!(takes_focus(&mut harness));
}

// RC-CODE-BLOCK-1.6: wrapped code breaks at a space, and inside a word only when the word alone is
// wider than the block.
#[test]
fn wrapped_code_breaks_at_spaces() {
    let rows = |harness: &Harness<'_, Host>, start: &str| -> Vec<String> {
        let shapes = &harness.output().shapes;
        let galley = shapes.iter().find_map(|clipped| {
            if let egui::Shape::Text(text) = &clipped.shape
                && text.galley.text().starts_with(start)
            {
                Some(text.galley.clone())
            } else {
                None
            }
        });
        let galley = galley.map(|galley| galley.rows.iter().map(|row| row.text()).collect());
        galley.unwrap_or_default()
    };
    // Started at four places of a word, a line cannot end at a space each time by chance.
    for code in [
        "plant the brassicas in the northern bed and the beans in the southern one for next year",
        "I plant the brassicas in the northern bed and the beans in the southern one for next year",
        "We plant the brassicas in the northern bed and the beans in the southern one for next year",
        "You plant the brassicas in the northern bed and the beans in the southern one for next year",
    ] {
        let mut shown = harness(|code| CodeBlock::new(code).wrap(true), code);
        shown.run();
        let words = rows(&shown, code);
        assert!(words.len() > 1, "{words:?}");
        for word in words.iter().flat_map(|row| row.split_whitespace()) {
            assert!(
                code.split(' ').any(|whole| whole == word),
                "{word} in {words:?}"
            );
        }
    }
    let long = "abcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghij";
    let mut shown = harness(|code| CodeBlock::new(code).wrap(true), long);
    shown.run();
    assert!(rows(&shown, "abc").len() > 1);
}

// RC-CODE-BLOCK-1.2: the header is as tall as its line of buttons and its padding.
#[test]
fn the_header_is_a_line_of_small_buttons() {
    let mut harness = harness(|code| CodeBlock::new(code).language("rust"), "let a = 1;");
    rusty_theme::install(&harness.ctx, rusty_theme::Flavor::Reference);
    harness.run();
    let block = harness.get_by_role(Role::Group).rect();
    let button = harness.get_by_role(Role::Button).rect();
    assert!(
        (button.top() - block.top() - 3.0).abs() < 1.0,
        "{block:?} {button:?}"
    );
}

// RC-CODE-BLOCK-1.4: the largest first line number neither overflows nor wraps.
#[test]
fn a_line_number_stops_at_the_largest() {
    let mut harness = harness(
        |code| {
            CodeBlock::new(code)
                .line_numbers(true)
                .first_line_number(usize::MAX)
        },
        "a\nb",
    );
    harness.run();
    assert!(harness.shows(Role::Button, "Copy code"));
    let largest = usize::MAX.to_string();
    let shown = super::drawing::painted_texts(&harness);
    assert_eq!(shown.iter().filter(|text| text.text == largest).count(), 2);
}

/// A typed token as its start, end and type.
type Typed = (usize, usize, String);

/// The recorded readings: each a preset, its code and its typed tokens.
fn recorded_readings() -> Vec<(String, String, Vec<Typed>)> {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/code_tokens.jsonl");
    let text = std::fs::read_to_string(path).expect("the recorded readings");
    text.lines()
        .map(|line| {
            let reading: serde_json::Value = serde_json::from_str(line).expect("a JSON line");
            let tokens = reading["tokens"]
                .as_array()
                .expect("tokens")
                .iter()
                .map(|token| {
                    (
                        usize::try_from(token[0].as_u64().expect("start")).expect("an offset"),
                        usize::try_from(token[1].as_u64().expect("end")).expect("an offset"),
                        token[2].as_str().expect("type").to_owned(),
                    )
                })
                .collect();
            (
                reading["language"].as_str().expect("language").to_owned(),
                reading["code"].as_str().expect("code").to_owned(),
                tokens,
            )
        })
        .collect()
}

// RC-CODE-BLOCK-1.4: each preset reads the labs' code, and code made of its trickiest pieces
// (escapes, numbers with exponents and suffixes, Unicode letters, digits and spaces, `ſ` and the
// Kelvin sign under ignored case, unclosed forms), into exactly the tokens ui-components' regular
// expressions give: `tests/fixtures/code_tokens.jsonl` recorded them with a regular expression
// engine (regex-automata, Unicode classes) before the presets were matched by hand.
#[test]
fn presets_read_as_their_regular_expressions_did() {
    let readings = recorded_readings();
    assert_eq!(readings.len(), 13 * 41);
    for (language, code, expected) in readings {
        let tokens = rusty_components::tokenize_code(&language, &code).expect("a preset");
        let joined: String = tokens
            .iter()
            .map(|token| &code[token.range.clone()])
            .collect();
        assert_eq!(joined, code, "{language}: the tokens cover the code");
        let typed: Vec<Typed> = tokens
            .into_iter()
            .filter_map(|token| Some((token.range.start, token.range.end, token.kind?)))
            .collect();
        assert_eq!(typed, expected, "{language}: {code:?}");
    }
}
