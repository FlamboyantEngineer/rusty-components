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
            _ => None,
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
