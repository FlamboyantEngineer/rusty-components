//! Behaviour of the math preview and math field, driven by role and label as a user would.

use std::cell::Cell;

use egui::{Key, Modifiers, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{
    MathDisplay, MathField, MathPreview, MathStatus, MathTypeset, math_markup, sanitize_math_markup,
};

#[derive(Default)]
struct Shown {
    status: MathStatus,
    stale: bool,
}

fn preview(source: &'static str, max_length: usize) -> Harness<'static, Shown> {
    Harness::builder()
        .with_size(egui::vec2(420.0, 300.0))
        .build_ui_state(
            move |ui, shown: &mut Shown| {
                let response = MathPreview::new(source)
                    .display(MathDisplay::Display)
                    .max_length(max_length)
                    .show(ui);
                shown.status = response.status;
                shown.stale = response.stale;
            },
            Shown::default(),
        )
}

// RC-MATH-PREVIEW-1.1: typeset math is drawn and named by its source.
#[test]
fn typesets_math_named_by_its_source() {
    let mut harness = preview(r"\frac{a+b}{2} = x^2", 10_000);
    harness.run();
    assert_eq!(harness.state().status, MathStatus::Ready);
    let math = harness.get_by_role(Role::Math);
    assert_eq!(
        math.accesskit_node().label().as_deref(),
        Some(r"\frac{a+b}{2} = x^2")
    );
    let mut blank = preview("  ", 10_000);
    blank.run();
    assert_eq!(blank.state().status, MathStatus::Empty);
    assert!(blank.query_by_role(Role::Math).is_none());
}

// RC-MATH-PREVIEW-1.2: invalid source says so, then the reason, then the source; too long a
// source is not typeset and shows no reason.
#[test]
fn says_why_math_does_not_typeset() {
    let mut harness = preview(r"\frac{a}{", 10_000);
    harness.run();
    assert_eq!(harness.state().status, MathStatus::Invalid);
    harness.get_by_label("Invalid math");
    harness.get_by_label("Unbalanced group found, expected it to be closed with `}`.");
    harness.get_by_label(r"\frac{a}{");
    let mut long = preview("a + b + c", 5);
    long.run();
    assert_eq!(long.state().status, MathStatus::Invalid);
    long.get_by_label("Longer than 5 characters, so not previewed.");
    assert!(long.query_by_label_contains("Unbalanced").is_none());
}

// RC-MATH-PREVIEW-1.3: while newer source typesets, the last math stays shown, marked stale.
#[test]
fn keeps_the_last_math_while_newer_source_typesets() {
    struct Host {
        source: &'static str,
        ready: Cell<bool>,
        shown: Shown,
    }
    let mut harness = Harness::builder()
        .with_size(egui::vec2(420.0, 300.0))
        .build_ui_state(
            |ui, host: &mut Host| {
                let ready = &host.ready;
                let renderer = |source: &str, _display: MathDisplay| {
                    if ready.get() {
                        MathTypeset::Ready(format!("<math><mi>{source}</mi></math>"))
                    } else {
                        MathTypeset::Pending
                    }
                };
                let response = MathPreview::new(host.source).renderer(&renderer).show(ui);
                host.shown.status = response.status;
                host.shown.stale = response.stale;
            },
            Host {
                source: "a",
                ready: Cell::new(true),
                shown: Shown::default(),
            },
        );
    harness.run_steps(2);
    assert_eq!(harness.state().shown.status, MathStatus::Ready);
    harness.state_mut().source = "b";
    harness.state_mut().ready.set(false);
    harness.run_steps(2);
    assert_eq!(harness.state().shown.status, MathStatus::Pending);
    assert!(harness.state().shown.stale);
    assert!(harness.query_by_role(Role::Math).is_some());
    harness.state_mut().ready.set(true);
    harness.run_steps(2);
    assert_eq!(harness.state().shown.status, MathStatus::Ready);
    assert!(!harness.state().shown.stale);
}

// RC-MATH-PREVIEW-1.4, 3.1, 3.2: a host renderer's markup draws only through the allow-list.
#[test]
fn draws_host_markup_through_the_allow_list() {
    let renderer = |_: &str, _: MathDisplay| {
        MathTypeset::Ready(
            "<math><mi>x</mi><script>alert(1)</script><mtext href=\"u\">ok</mtext></math>"
                .to_owned(),
        )
    };
    let mut harness = Harness::builder()
        .with_size(egui::vec2(420.0, 200.0))
        .build_ui(move |ui| {
            let _ = MathPreview::new("x").renderer(&renderer).show(ui);
        });
    harness.run();
    assert!(harness.query_by_role(Role::Math).is_some());
    let math =
        sanitize_math_markup("<math><mi>x</mi><script>alert(1)</script></math>").expect("math");
    assert_eq!(
        math_markup(&math, None),
        "<math xmlns=\"http://www.w3.org/1998/Math/MathML\"><mi>x</mi></math>"
    );
}

// RC-MATH-PREVIEW-1.1: math wider than its room takes keyboard focus so it can scroll.
#[test]
fn wide_math_takes_focus() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(160.0, 120.0))
        .build_ui(|ui| {
            let _ = MathPreview::new("a + b + c + d + e + f + g + h + i + j + k").show(ui);
        });
    harness.run();
    harness.key_press(Key::Tab);
    harness.run();
    assert!(harness.get_by_role(Role::Math).is_focused());
}

#[derive(Default)]
struct FieldHost {
    source: String,
    submitted: Vec<String>,
    cancelled: usize,
    status: MathStatus,
}

fn field(display: MathDisplay) -> Harness<'static, FieldHost> {
    Harness::builder()
        .with_size(egui::vec2(420.0, 400.0))
        .build_ui_state(
            move |ui, host: &mut FieldHost| {
                let response = MathField::new("Equation", &mut host.source)
                    .display(display)
                    .submits(true)
                    .cancels(true)
                    .show(ui);
                host.submitted.extend(response.submitted);
                host.cancelled += usize::from(response.cancelled);
                host.status = response.status;
            },
            FieldHost {
                source: "x^2".to_owned(),
                ..FieldHost::default()
            },
        )
}

/// The field's source editor: several lines, or one for inline math that submits.
fn editor<'h>(harness: &'h Harness<'_, FieldHost>) -> egui_kittest::Node<'h> {
    harness
        .query_by_role_and_label(Role::MultilineTextInput, "Equation")
        .unwrap_or_else(|| harness.get_by_role_and_label(Role::TextInput, "Equation"))
}

// RC-MATH-PREVIEW-2.1, 2.2: the preview group follows the editor, and a source that does not
// typeset is announced.
#[test]
fn field_previews_its_source() {
    let mut harness = field(MathDisplay::Display);
    harness.run();
    assert!(
        harness
            .query_by_role_and_label(Role::Group, "Preview")
            .is_some()
    );
    assert_eq!(harness.state().status, MathStatus::Ready);
    editor(&harness).focus();
    harness.run();
    editor(&harness).type_text(r"\frac{");
    harness.run();
    assert_eq!(harness.state().status, MathStatus::Invalid);
    let status = harness.get_by_role(Role::Status);
    assert!(
        status
            .accesskit_node()
            .label()
            .is_some_and(|label| label.starts_with("Invalid math: "))
    );
}

// RC-MATH-PREVIEW-2.3: Ctrl+Enter submits display math; Escape restores and cancels.
#[test]
fn field_submits_and_cancels() {
    let mut harness = field(MathDisplay::Display);
    harness.run();
    editor(&harness).focus();
    harness.run();
    editor(&harness).type_text("+1");
    harness.run();
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Enter);
    harness.run();
    assert_eq!(harness.state().submitted, ["x^2+1"]);
    assert_eq!(harness.state().source, "x^2+1");
    editor(&harness).type_text("y");
    harness.run();
    harness.key_press(Key::Escape);
    harness.run();
    assert_eq!(harness.state().cancelled, 1);
    assert_eq!(harness.state().source, "x^2+1");
    assert!(editor(&harness).is_focused());
}

// RC-MATH-PREVIEW-2.3: inline math with a submit is one line, and Enter submits it.
#[test]
fn inline_field_submits_on_enter() {
    let mut harness = field(MathDisplay::Inline);
    harness.run();
    editor(&harness).focus();
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().submitted, ["x^2"]);
    assert_eq!(harness.state().source, "x^2");
}

// RC-MATH-PREVIEW-1.5: source the parser cannot take shows as invalid math.
#[test]
fn hostile_source_shows_as_invalid() {
    for source in [r"\charé", r"\begin{alignat}{é}x\end{alignat}"] {
        let mut harness = preview(source, 10_000);
        harness.run();
        assert_eq!(harness.state().status, MathStatus::Invalid, "{source}");
        harness.get_by_label("Expected a number after the command.");
        harness.get_by_label(source);
    }
    let deep: &'static str = Box::leak(format!("{}x", r"\sqrt".repeat(800)).into_boxed_str());
    let mut harness = preview(deep, 10_000);
    harness.run();
    assert_eq!(harness.state().status, MathStatus::Invalid);
    harness.get_by_label("Commands are nested too deep without braces.");
}

// RC-MATH-PREVIEW-1.6: lengths written in the source never make math as tall or as wide as they
// say, nor end the application.
#[test]
fn lengths_in_the_source_are_bounded() {
    for (source, most) in [
        (r"\Space{1em}{100000em}{0em}", 200.0),
        (r"\genfrac{}{}{100000pt}{}{a}{b}", 250.0),
        (r"\begin{matrix}a\\[99999em]b\end{matrix}", 300.0),
        (r"a\hspace{99999999999em}b", 60.0),
    ] {
        let mut harness = preview(source, 10_000);
        harness.run();
        assert_eq!(harness.state().status, MathStatus::Ready, "{source}");
        let height = harness.get_by_role(Role::Math).rect().height();
        assert!(height < most, "{source}: {height}");
    }
}

/// The straight lines drawn: their two ends and color.
fn drawn_lines(harness: &Harness<'_, Shown>) -> Vec<([egui::Pos2; 2], egui::Color32)> {
    fn collect(shape: &egui::Shape, out: &mut Vec<([egui::Pos2; 2], egui::Color32)>) {
        #[expect(
            clippy::wildcard_enum_match_arm,
            reason = "egui's shapes: this reads only the ones math draws rules with"
        )]
        match shape {
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| collect(shape, out)),
            egui::Shape::LineSegment { points, stroke } => out.push((*points, stroke.color)),
            egui::Shape::Path(path) => {
                if let (&[from, to], egui::epaint::ColorMode::Solid(color)) =
                    (path.points.as_slice(), &path.stroke.color)
                {
                    out.push(([from, to], *color));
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

// RC-MATH-PREVIEW-1.4: an array draws its rules between its cells and around them, and a dashed
// one in dashes.
#[test]
#[expect(
    clippy::literal_string_with_formatting_args,
    reason = "LaTeX groups, not format arguments"
)]
fn arrays_draw_their_rules() {
    let drawn = |source| {
        let mut harness = preview(source, 10_000);
        harness.run();
        assert_eq!(harness.state().status, MathStatus::Ready);
        let math = harness.get_by_role(Role::Math).rect();
        let lines = drawn_lines(&harness);
        for (points, _) in &lines {
            for point in points {
                assert!(math.expand(2.0).contains(*point), "{source}: {point}");
            }
        }
        let upright = lines.iter().filter(|([a, b], _)| (a.x - b.x).abs() < 0.1);
        (upright.count(), lines.len())
    };
    assert_eq!(drawn(r"\begin{array}{cc}a & b\end{array}"), (0, 0));
    assert_eq!(drawn(r"\begin{array}{c|c}a & b\end{array}"), (1, 1));
    // The bottom rule leaves no empty row to be ruled.
    let grid = r"\begin{array}{|c|c|}\hline a & b \\ \hline c & d \\ \hline\end{array}";
    assert_eq!(drawn(grid), (3, 6));
    let (dashes, _) = drawn(r"\begin{array}{c:c}a & b \\ c & d\end{array}");
    assert!(dashes > 3, "{dashes}");
}

// RC-MATH-PREVIEW-1.4: the colors of a source draw, those of operators included.
#[test]
#[expect(
    clippy::literal_string_with_formatting_args,
    reason = "LaTeX groups, not format arguments"
)]
fn colors_in_the_source_draw() {
    let mut harness = preview(r"\color{red}a + b = c", 10_000);
    harness.run();
    let mut red = String::new();
    for clipped in &harness.output().shapes {
        if let egui::Shape::Text(text) = &clipped.shape {
            for section in &text.galley.job.sections {
                if section.format.color == egui::Color32::RED {
                    red += &text.galley.job.text;
                }
            }
        }
    }
    assert_eq!(red.replace(' ', ""), "a+b=c");
}

// RC-MATH-PREVIEW-1.1: every styled letter draws as one the fonts have, never a missing glyph.
#[test]
fn styled_letters_have_glyphs() {
    for source in [
        r"\mathbf{\Sigma} + \mathbf{\nabla} + \mathbf{\Theta}",
        r"\boldsymbol{\alpha} + \boldsymbol{\partial} + \boldsymbol{\epsilon}",
        r"\mathit{\Gamma} + \mathit{\varpi}",
        r"\mathfrak{CHIRZ} + \mathfrak{ax}",
        r"\hbar + \imath + \jmath + \nabla + \ell",
        r"\epsilon + \vartheta + \phi + \varrho + \varpi + \varkappa",
        r"\mathbb{CHNPQRZ} + \mathbb{EAF1}",
        r"\mathcal{BEFHILMR}",
    ] {
        let mut harness = preview(source, 10_000);
        harness.run();
        assert_eq!(harness.state().status, MathStatus::Ready, "{source}");
        let mut letters = 0;
        for clipped in &harness.output().shapes {
            let egui::Shape::Text(text) = &clipped.shape else {
                continue;
            };
            let job = &text.galley.job;
            for section in &job.sections {
                letters += 1;
                assert!(
                    harness
                        .ctx
                        .fonts_mut(|fonts| fonts.has_glyphs(&section.format.font_id, &job.text)),
                    "{source}: {:?}",
                    job.text
                );
            }
        }
        assert!(letters > 2, "{source}");
    }
}
