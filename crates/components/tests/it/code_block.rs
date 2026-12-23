//! Behaviour of the code block, driven by role and label as a user would.

use egui::{Key, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{CodeBlock, CodeBlockVariant};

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
    harness.get_by_role_and_label(Role::Button, label).click();
    harness.step();
    harness
        .output()
        .platform_output
        .commands
        .iter()
        .find_map(|command| match command {
            egui::OutputCommand::CopyText(text) => Some(text.clone()),
            egui::OutputCommand::TextSelectionSettled(_)
            | egui::OutputCommand::CopyImage(_)
            | egui::OutputCommand::OpenUrl(_) => None,
        })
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
    assert!(
        harness
            .query_by_role_and_label(Role::Group, "rust")
            .is_some()
    );
    assert_eq!(copied(&mut harness, "Copy code").as_deref(), Some(code));
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Apply").click();
    harness.run();
    assert_eq!(harness.state().applied, [code]);
    let mut plain = self::harness(|code| CodeBlock::new(code), "x");
    plain.run();
    assert!(plain.query_by_role_and_label(Role::Group, "Code").is_some());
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
    assert!(
        harness
            .query_by_role_and_label(Role::Group, "Terminal")
            .is_some()
    );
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
    harness.key_press(Key::Tab);
    harness.run();
    harness.key_press(Key::Tab);
    harness.run();
    let code = harness.get_by_label(long);
    assert!(code.accesskit_node().is_focused());
    let mut short = self::harness(|code| CodeBlock::new(code).wrap(true), long);
    short.run();
    short.key_press(Key::Tab);
    short.run();
    short.key_press(Key::Tab);
    short.run();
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
        let at = harness
            .get_by_role_and_label(Role::Label, &"x".repeat(60))
            .rect()
            .center();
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
            let from = harness
                .get_by_role_and_label(Role::Label, &"x".repeat(90))
                .rect()
                .left_center()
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
