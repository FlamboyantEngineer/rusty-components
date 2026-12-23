//! The expression field lab: its result states, sizes, a mock host that evaluates each draft after
//! a delay, and exact decimal source.

use egui::Ui;
use rusty_components::{
    Button, CodeDiagnostic, CodeToken, Completion, ExpressionField, ExpressionResult, Issue, Size,
    ValidationMode, Variant,
};

use crate::section::{caption, cycled, section};

/// The mock host's named constants.
const CONSTANTS: [(&str, f64); 3] = [("width", 12.5), ("height", 3.0), ("rate", 0.07)];

const EXACT: &str = "9007199254740993.0000000000000001";

const LONG: &str = "width * height * 3 + rate * (width + height + 3) / 3 - 0.0000001";

/// How long the mock host takes to answer, in seconds.
const DELAY: f64 = 0.6;

/// What the expression field lab keeps between frames.
#[derive(Debug)]
pub struct ExpressionState {
    states: Vec<String>,
    sizes: Vec<String>,
    corners: Vec<String>,
    live: String,
    live_result: ExpressionResult,
    asked: Option<(String, f64)>,
    live_commits: Vec<String>,
    tolerance: String,
    exact: String,
    exact_saved: String,
    exact_commits: Vec<String>,
    names: Vec<Completion>,
    problems: Vec<CodeDiagnostic>,
}

impl Default for ExpressionState {
    fn default() -> Self {
        let states = [
            "",
            "2 * width",
            "width / 3",
            "width *",
            "depth + 1",
            "width + 2",
            "width",
            "width",
        ];
        Self {
            states: states.map(str::to_owned).to_vec(),
            sizes: vec!["2 * width".to_owned(); 3],
            corners: [LONG, "width * depth", "width / 2", "", "width / 0"]
                .map(str::to_owned)
                .to_vec(),
            live: "width * height + 1".to_owned(),
            live_result: evaluate("width * height + 1"),
            asked: None,
            live_commits: Vec::new(),
            tolerance: "1e-100".to_owned(),
            exact: EXACT.to_owned(),
            exact_saved: EXACT.to_owned(),
            exact_commits: Vec::new(),
            names: CONSTANTS
                .iter()
                .map(|(name, value)| {
                    Completion::new(*name)
                        .kind("constant")
                        .description(value.to_string())
                })
                .collect(),
            problems: vec![CodeDiagnostic::error(1, "Unknown name depth.").column(9)],
        }
    }
}

/// The mock host's tokens: numbers, known names as variables, unknown names and stray characters
/// as invalid, and operators.
fn tokenize(source: &str) -> Vec<CodeToken> {
    let mut tokens = Vec::new();
    let mut chars = source.char_indices().peekable();
    while let Some((start, c)) = chars.next() {
        let run = |chars: &mut std::iter::Peekable<std::str::CharIndices<'_>>,
                   keep: fn(char) -> bool| {
            while chars.next_if(|(_, c)| keep(*c)).is_some() {}
            chars.peek().map_or(source.len(), |(at, _)| *at)
        };
        let (end, kind) = if c.is_whitespace() {
            (run(&mut chars, char::is_whitespace), None)
        } else if c.is_ascii_digit() {
            (
                run(&mut chars, |c| c.is_ascii_alphanumeric() || c == '.'),
                Some("number"),
            )
        } else if c.is_alphabetic() || c == '_' {
            let end = run(&mut chars, |c| c.is_alphanumeric() || c == '_');
            let known = CONSTANTS
                .iter()
                .any(|(name, _)| *name == source.get(start..end).unwrap_or_default());
            (end, Some(if known { "variable" } else { "invalid" }))
        } else {
            let end = start + c.len_utf8();
            (
                end,
                Some(if "+-*/()".contains(c) {
                    "operator"
                } else {
                    "invalid"
                }),
            )
        };
        tokens.push(CodeToken {
            range: start..end,
            kind: kind.map(str::to_owned),
        });
    }
    tokens
}

/// The mock host's evaluator: + - * / and brackets over numbers and the constants, read with
/// floats as a host's own engine might; the field itself never evaluates.
struct Reader<'s> {
    tokens: Vec<&'s str>,
    at: usize,
}

impl<'s> Reader<'s> {
    fn next(&mut self) -> Option<&'s str> {
        let token = self.tokens.get(self.at).copied();
        self.at += 1;
        token
    }

    fn peek(&self) -> Option<&'s str> {
        self.tokens.get(self.at).copied()
    }

    fn primary(&mut self) -> Result<f64, String> {
        match self.next() {
            None => Err("The expression ends early.".to_owned()),
            Some("(") => {
                let value = self.sum()?;
                if self.next() == Some(")") {
                    Ok(value)
                } else {
                    Err("A bracket is not closed.".to_owned())
                }
            }
            Some("-") => Ok(-self.primary()?),
            Some(token) if token.starts_with(|c: char| c.is_ascii_digit()) => token
                .parse()
                .map_err(|_not_a_number| format!("Unexpected \u{201c}{token}\u{201d}.")),
            Some(token) => CONSTANTS
                .iter()
                .find(|(name, _)| *name == token)
                .map(|(_, value)| *value)
                .ok_or_else(|| format!("Unknown name \u{201c}{token}\u{201d}.")),
        }
    }

    fn product(&mut self) -> Result<f64, String> {
        let mut value = self.primary()?;
        while let Some(op @ ("*" | "/")) = self.peek() {
            self.at += 1;
            let right = self.primary()?;
            value = if op == "*" {
                value * right
            } else {
                value / right
            };
        }
        Ok(value)
    }

    fn sum(&mut self) -> Result<f64, String> {
        let mut value = self.product()?;
        while let Some(op @ ("+" | "-")) = self.peek() {
            self.at += 1;
            let right = self.product()?;
            value = if op == "+" {
                value + right
            } else {
                value - right
            };
        }
        Ok(value)
    }
}

fn evaluate(source: &str) -> ExpressionResult {
    if source.trim().is_empty() {
        return ExpressionResult::Unavailable {
            message: Some("Type an expression.".to_owned()),
        };
    }
    let tokens = tokenize(source);
    let mut reader = Reader {
        tokens: tokens
            .iter()
            .filter(|token| token.kind.is_some())
            .map(|token| source.get(token.range.clone()).unwrap_or_default())
            .collect(),
        at: 0,
    };
    let read = reader.sum().and_then(|value| match reader.peek() {
        Some(extra) => Err(format!("Unexpected \u{201c}{extra}\u{201d}.")),
        None => Ok(value),
    });
    match read {
        Ok(value) => ExpressionResult::Ready {
            source: source.to_owned(),
            value: value.to_string(),
        },
        Err(message) => ExpressionResult::Invalid {
            source: source.to_owned(),
            message,
        },
    }
}

/// The sample results of the States section, by row.
fn state_result(index: usize, source: &str) -> Option<ExpressionResult> {
    let source = source.to_owned();
    match index {
        1 => Some(ExpressionResult::Ready {
            source,
            value: "25".to_owned(),
        }),
        2 => Some(ExpressionResult::Pending { source }),
        3 => Some(ExpressionResult::Invalid {
            source,
            message: "The expression ends early.".to_owned(),
        }),
        4 => Some(ExpressionResult::Unavailable { message: None }),
        5 => Some(ExpressionResult::Ready {
            source: "width + 1".to_owned(),
            value: "13.5".to_owned(),
        }),
        6 | 7 => Some(ExpressionResult::Ready {
            source,
            value: "12.5".to_owned(),
        }),
        _ => None,
    }
}

const STATE_NAMES: [&str; 8] = [
    "empty",
    "ready",
    "pending",
    "invalid",
    "unavailable",
    "stale",
    "read-only",
    "disabled",
];

/// The expression field lab.
pub fn expression_field(ui: &mut Ui, state: &mut ExpressionState) {
    let tokenizer: &dyn Fn(&str) -> Vec<CodeToken> = &tokenize;
    section(
        ui,
        "States",
        "The host passes each result with the source it was evaluated from; a result for other \
         source shows as stale.",
        |ui| {
            for (index, source) in state.states.iter_mut().enumerate() {
                let result = state_result(index, source);
                let mut field = ExpressionField::new(
                    format!("Expression, {}", cycled(&STATE_NAMES, index)),
                    source,
                )
                .tokenize(tokenizer)
                .placeholder("2 * width")
                .read_only(index == 6)
                .enabled(index != 7)
                .width(360.0);
                if let Some(result) = &result {
                    field = field.result(result);
                }
                let _ = field.show(ui);
                ui.add_space(8.0);
            }
        },
    );
    section(
        ui,
        "Sizes",
        "The source box takes each size's control height; the unit, actions and result follow.",
        |ui| {
            for (size, source) in [Size::Sm, Size::Md, Size::Lg]
                .into_iter()
                .zip(&mut state.sizes)
            {
                let result = ExpressionResult::Pending {
                    source: source.clone(),
                };
                let _ = ExpressionField::new(format!("Expression, {}", size.name()), source)
                    .size(size)
                    .tokenize(tokenizer)
                    .unit("m²")
                    .actions(|ui| {
                        let _ =
                            ui.add(Button::new("Insert").variant(Variant::Ghost).size(Size::Xs));
                    })
                    .result(&result)
                    .width(360.0)
                    .show(ui);
                ui.add_space(8.0);
            }
        },
    );
    section(
        ui,
        "Corners",
        "Long source in a narrow field, a long message, host diagnostics, a required empty field \
         and a host check.",
        |ui| {
            let [long, unknown, half, empty, zero] = &mut state.corners[..] else {
                return;
            };
            let long_result = ExpressionResult::Ready {
                source: long.clone(),
                value: "98765432109876543210.123".to_owned(),
            };
            let _ = ExpressionField::new("Expression, narrow and long", long)
                .tokenize(tokenizer)
                .unit("m³")
                .result(&long_result)
                .width(220.0)
                .show(ui);
            ui.add_space(8.0);
            let unknown_result = ExpressionResult::Invalid {
                source: unknown.clone(),
                message: "The name depth is not defined in this sheet. Define it, or pick one of \
                          width, height or rate."
                    .to_owned(),
            };
            let _ = ExpressionField::new("Expression, diagnostics", unknown)
                .tokenize(tokenizer)
                .diagnostics(&state.problems)
                .result(&unknown_result)
                .width(360.0)
                .show(ui);
            ui.add_space(8.0);
            let half_result = ExpressionResult::Ready {
                source: half.clone(),
                value: "6.25".to_owned(),
            };
            let _ = ExpressionField::new("Expression, label beside", half)
                .label_layout(rusty_components::LabelLayout::LabelColonControl)
                .result(&half_result)
                .width(360.0)
                .show(ui);
            ui.add_space(8.0);
            let _ = ExpressionField::new("Expression, required and empty", empty)
                .required(true)
                .validation_mode(ValidationMode::Immediate)
                .placeholder("Required")
                .description("An empty required source shows the field's own message.")
                .width(360.0)
                .show(ui);
            ui.add_space(8.0);
            let zero_result = ExpressionResult::Invalid {
                source: zero.clone(),
                message: "Division by zero.".to_owned(),
            };
            let _ = ExpressionField::new("Expression, host error", zero)
                .validation_mode(ValidationMode::Immediate)
                .validate(|_| vec![Issue::error("Division by zero is not allowed here.")])
                .result(&zero_result)
                .width(360.0)
                .show(ui);
        },
    );
    section(
        ui,
        "Mock host evaluator",
        "Each edit asks the mock host to evaluate after 600 ms. Until it answers, the previous \
         result is marked out of date; the answer never changes the source.",
        |ui| live(ui, state, tokenizer),
    );
    section(
        ui,
        "Exact decimals",
        "Source is kept as typed: 1e-100 and a decimal with more digits than a float holds come \
         back unchanged.",
        |ui| {
            let response = ExpressionField::new("Tolerance", &mut state.tolerance)
                .width(360.0)
                .show(ui);
            state.exact_commits.extend(response.committed);
            ui.add_space(8.0);
            let response = ExpressionField::new("Exact decimal", &mut state.exact)
                .committed(&state.exact_saved)
                .width(360.0)
                .show(ui);
            if let Some(committed) = response.committed {
                state.exact_saved.clone_from(&committed);
                state.exact_commits.push(committed);
            }
            ui.add_space(8.0);
            if ui.add(Button::new("Replace saved decimal")).clicked() {
                "0.10".clone_into(&mut state.exact_saved);
            }
            caption(ui, &format!("Exact commits: {:?}", state.exact_commits));
        },
    );
}

/// The live demo: the mock host answers for the source it was asked about, after a delay.
fn live(ui: &mut Ui, state: &mut ExpressionState, tokenizer: &dyn Fn(&str) -> Vec<CodeToken>) {
    let now = ui.input(|input| input.time);
    let mut apply = false;
    let result = state.live_result.clone();
    let response = ExpressionField::new("Area", &mut state.live)
        .description("Names: width, height, rate. Enter or leaving commits; Escape restores.")
        .tokenize(tokenizer)
        .completions(&state.names)
        .unit("m²")
        .actions(|ui| {
            apply = ui
                .add(
                    Button::new("Apply rate")
                        .variant(Variant::Ghost)
                        .size(Size::Xs),
                )
                .clicked();
        })
        .result(&result)
        .width(360.0)
        .show(ui);
    state.live_commits.extend(response.committed);
    if apply {
        state.live.push_str(" * rate");
    }
    if state
        .asked
        .as_ref()
        .is_none_or(|(source, _)| *source != state.live)
    {
        state.asked = Some((state.live.clone(), now));
    }
    if let Some((source, at)) = &state.asked {
        let answered = matches!(&state.live_result, ExpressionResult::Ready { source: done, .. }
            | ExpressionResult::Invalid { source: done, .. } if done == source)
            || (source.trim().is_empty()
                && matches!(state.live_result, ExpressionResult::Unavailable { .. }));
        if !answered {
            if now >= at + DELAY {
                state.live_result = evaluate(source);
            } else {
                ui.ctx()
                    .request_repaint_after_secs((at + DELAY - now) as f32);
            }
        }
    }
    caption(ui, &format!("Source: {:?}", state.live));
    caption(ui, &format!("Commits: {:?}", state.live_commits));
}
