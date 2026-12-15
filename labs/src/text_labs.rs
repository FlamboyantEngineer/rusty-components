//! Text and comparison labs: code blocks, math, attachments, media, diffs and markdown.

use egui::Ui;
use rusty_components::{CodeBlock, CodeBlockVariant, CodeLineMark};

use crate::section::{caption, section};

/// What the text samples keep between frames.
#[derive(Debug, Default)]
pub struct TextState {
    applied: Option<String>,
}

const TYPESCRIPT: &str = r"// Sum the hours logged against each bed.
export function totalHours(entries: Entry[]): Map<string, number> {
  const totals = new Map<string, number>();
  for (const entry of entries) {
    const hours = totals.get(entry.bed) ?? 0;
    totals.set(entry.bed, hours + entry.hours * 1.5);
  }
  return totals;
}
";

const TERMINAL: &str = "$ cargo run --release \\
    --bin harvest
   Compiling harvest v0.1.0
    Finished release in 4.2s
$ ls beds
north.toml  south.toml";

const YAML: &str = "# Planting plan
season: spring
beds:
  - name: north
    rows: 4
    covered: yes
  - name: south
    rows: 6
    covered: no";

const LONG: &str = r"SELECT bed, SUM(hours) AS total FROM entries WHERE season = 'spring' AND logged_at >= '2026-03-01' GROUP BY bed ORDER BY total DESC LIMIT 10;";

/// The code block lab.
pub fn code_block(ui: &mut Ui, state: &mut TextState) {
    section(
        ui,
        "Highlighted code",
        "The language picks the highlighting; line numbers stay put while the code scrolls. \
         Apply reports the code to the host.",
        |ui| {
            let response = CodeBlock::new(TYPESCRIPT)
                .id_salt("ts")
                .language("ts")
                .title("hours.ts")
                .line_numbers(true)
                .apply(None)
                .show(ui);
            if response.applied.is_some() {
                state.applied = Some("hours.ts".to_owned());
            }
            caption(
                ui,
                &match &state.applied {
                    Some(name) => format!("Applied {name}."),
                    None => "Nothing applied yet.".to_owned(),
                },
            );
        },
    );
    section(
        ui,
        "Terminal",
        "Commands after the prompt, output muted; Copy takes the commands without their prompts.",
        |ui| {
            let _ = CodeBlock::new(TERMINAL)
                .id_salt("terminal")
                .variant(CodeBlockVariant::Terminal)
                .show(ui);
        },
    );
    section(
        ui,
        "Marked lines, small, with a footer",
        "Added, removed and highlighted lines, numbered from 12.",
        |ui| {
            let _ = CodeBlock::new(YAML)
                .id_salt("yaml")
                .language("yaml")
                .small(true)
                .line_numbers(true)
                .first_line_number(12)
                .mark_line(5, CodeLineMark::Removed)
                .mark_line(6, CodeLineMark::Added)
                .mark_line(2, CodeLineMark::Highlighted)
                .footer("plan.yaml, two beds")
                .show(ui);
        },
    );
    section(
        ui,
        "A long line",
        "Scrolls sideways (Tab to it, then the arrows), or wraps.",
        |ui| {
            let _ = CodeBlock::new(LONG)
                .id_salt("long")
                .language("sql")
                .show(ui);
            ui.add_space(8.0);
            let _ = CodeBlock::new(LONG)
                .id_salt("long-wrapped")
                .language("sql")
                .title("Wrapped")
                .wrap(true)
                .show(ui);
        },
    );
}
