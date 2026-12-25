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

use super::support::Drive as _;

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
    harness.press(Key::Tab).run();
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
    assert!(harness.shows(Role::Group, "Preview"));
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
    harness.press_with(Modifiers::COMMAND, Key::Enter).run();
    assert_eq!(harness.state().submitted, ["x^2+1"]);
    assert_eq!(harness.state().source, "x^2+1");
    editor(&harness).type_text("y");
    harness.run();
    harness.press(Key::Escape).run();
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
    harness.press(Key::Enter).run();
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

/// The text runs math draws: their characters, color and place.
fn runs(harness: &Harness<'_, Shown>) -> Vec<(String, egui::Color32, egui::Pos2)> {
    let shapes = &harness.output().shapes;
    let runs = shapes.iter().filter_map(|clipped| {
        if let egui::Shape::Text(text) = &clipped.shape {
            let color = text.galley.job.sections.first()?.format.color;
            Some((text.galley.job.text.clone(), color, text.pos))
        } else {
            None
        }
    });
    runs.collect()
}

// RC-MATH-PREVIEW-1.7: text on a ground the source names draws in the ink that reads there, in
// light and dark, unless the source names its color too.
#[test]
#[expect(
    clippy::literal_string_with_formatting_args,
    reason = "LaTeX groups, not format arguments"
)]
fn text_reads_on_a_ground_the_source_names() {
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        let color_of = |source: &'static str| {
            let mut harness = preview(source, 10_000);
            rusty_theme::install(&harness.ctx, rusty_theme::Flavor::Reference);
            harness.ctx.set_theme(theme);
            harness.run();
            let ink = rusty_components::Theme::of_ctx(&harness.ctx);
            {
                let drawn = runs(&harness);
                assert_eq!(drawn[0].0, "c", "{source}");
                (drawn[0].1, ink)
            }
        };
        let (yellow, ink) = color_of(r"\colorbox{yellow}{c}");
        let (black, _) = color_of(r"\colorbox{black}{c}");
        let (dark, light) = if ink.dark {
            (ink.canvas(), ink.text())
        } else {
            (ink.text(), ink.canvas())
        };
        assert_eq!(yellow, dark, "{theme:?}: dark ink on yellow");
        assert_eq!(black, light, "{theme:?}: light ink on black");
        let red = egui::Color32::RED;
        let named = r"\textcolor{red}{\colorbox{yellow}{c}}";
        assert_eq!(color_of(named).0, red, "{theme:?}: named around");
    }
}

// RC-MATH-PREVIEW-1.7: on a named ground, a color named inside it stays, and only the rest takes
// the ink that reads there.
#[test]
fn a_color_named_on_a_ground_stays() {
    let mut harness = Harness::new_ui_state(
        |ui, _: &mut Shown| {
            let renderer = |_: &str, _: MathDisplay| {
                let marked =
                    "<mrow mathbackground=\"#ff0\"><mi mathcolor=\"#f00\">a</mi><mi>b</mi></mrow>";
                MathTypeset::Ready(format!("<math>{marked}</math>"))
            };
            let _ = MathPreview::new("x").renderer(&renderer).show(ui);
        },
        Shown::default(),
    );
    rusty_theme::install(&harness.ctx, rusty_theme::Flavor::Reference);
    harness.ctx.set_theme(egui::Theme::Dark);
    harness.run_steps(3);
    let dark = rusty_components::Theme::of_ctx(&harness.ctx).canvas();
    let drawn: Vec<_> = runs(&harness)
        .into_iter()
        .map(|run| (run.0, run.1))
        .collect();
    let red = egui::Color32::RED;
    assert_eq!(drawn, [("a".to_owned(), red), ("b".to_owned(), dark)]);
}

fn install_theme(harness: &mut Harness<'_, Shown>) {
    rusty_theme::install(&harness.ctx, rusty_theme::Flavor::Reference);
}

/// Installs the theme, then takes the family of math's own letters out again, as a host does that
/// replaces the fonts.
fn install_without_math_letters(harness: &mut Harness<'_, Shown>) {
    install_theme(harness);
    // The fonts are in use from the next pass.
    harness.step();
    let ctx = &harness.ctx;
    let mut fonts = ctx.fonts(|fonts| fonts.definitions().clone());
    if let Some(family) = rusty_theme::math_family(ctx) {
        fonts.families.remove(&family);
    }
    ctx.set_fonts(fonts);
}

// RC-MATH-PREVIEW-1.1: a bold letter no bold font has is drawn twice, a little apart; one the bold
// face or the math letters have, and a plain one, once.
#[test]
fn bold_letters_without_a_bold_face_are_thickened() {
    let copies = |source: &'static str, install: fn(&mut Harness<'_, Shown>)| {
        let mut harness = preview(source, 10_000);
        install(&mut harness);
        harness.run_steps(3);
        let xs: Vec<f32> = runs(&harness).into_iter().map(|(_, _, at)| at.x).collect();
        let spread = xs.iter().fold(0.0, |most: f32, x| most.max(x - xs[0]));
        (xs.len(), spread)
    };
    for (count, spread) in [
        copies(r"\mathbf{\Sigma}", install_without_math_letters),
        copies(r"\boldsymbol{\alpha}", install_without_math_letters),
        copies(r"\mathbfsfup{\Sigma}", install_theme),
    ] {
        assert_eq!(count, 2);
        assert!((0.5..1.5).contains(&spread), "{spread}");
    }
    for source in [
        r"\Sigma",
        r"\mathbf{A}",
        r"\mathbf{\Sigma}",
        r"\boldsymbol{\alpha}",
    ] {
        assert_eq!(copies(source, install_theme).0, 1, "{source}");
    }
}

/// The letters math draws, and the family that draws each run of them.
fn faces(harness: &Harness<'_, Shown>) -> Vec<(String, egui::FontId)> {
    let shapes = &harness.output().shapes;
    let faces = shapes.iter().filter_map(|clipped| {
        if let egui::Shape::Text(text) = &clipped.shape {
            let font = text.galley.job.sections.first()?.format.font_id.clone();
            Some((text.galley.job.text.clone(), font))
        } else {
            None
        }
    });
    faces.collect()
}

// RC-MATH-PREVIEW-1.1: every script, Fraktur, double-struck and bold Greek letter, and every
// variant of a Greek one, draws as itself with the theme's fonts alone.
#[test]
fn styled_letters_draw_from_the_math_letters() {
    let latin: String = ('A'..='Z').chain('a'..='z').collect();
    let greek = r"\Gamma\Delta\Theta\Lambda\Xi\Pi\Sigma\Upsilon\Phi\Psi\Omega\nabla\alpha\beta\gamma\delta\zeta\eta\theta\iota\kappa\lambda\mu\nu\xi\pi\rho\sigma\tau\upsilon\chi\psi\omega\partial\epsilon\varepsilon\vartheta\varkappa\phi\varphi\varrho\varpi\varsigma";
    let variants = r"\epsilon\vartheta\varkappa\phi\varrho\varpi\wp\aleph\beth\gimel\daleth\Re\Im";
    for (command, letters, count) in [
        (r"\mathcal", latin.as_str(), 52),
        (r"\mathbfcal", &latin, 52),
        (r"\mathfrak", &latin, 52),
        (r"\mathbffrak", &latin, 52),
        (r"\mathbb", &latin, 52),
        (r"\mathbb", "0 1 2 3 4 5 6 7 8 9", 10),
        (r"\mathbbit", "Ddeij", 5),
        (r"\mathbf", greek, 43),
        (r"\boldsymbol", greek, 43),
        (r"\mathbf", "\u{3dc}\\digamma", 2),
        ("", variants, 13),
    ] {
        let source = if command.is_empty() {
            letters.to_owned()
        } else {
            format!("{command}{{{letters}}}")
        };
        let mut harness = Harness::new_ui_state(
            move |ui, _: &mut Shown| {
                // egui's own fonts, which draw until the theme is installed, lack some letters.
                if rusty_theme::math_family(ui.ctx()).is_some() {
                    let _ = MathPreview::new(&source).show(ui);
                }
            },
            Shown::default(),
        );
        rusty_theme::install(&harness.ctx, rusty_theme::Flavor::Reference);
        harness.run_steps(3);
        let family = rusty_theme::math_family(&harness.ctx).expect("the theme has math letters");
        let drawn = faces(&harness);
        let letters: usize = drawn.iter().map(|(run, _)| run.chars().count()).sum();
        assert_eq!(letters, count, "{command}: {drawn:?}");
        for (run, font) in drawn {
            assert_eq!(font.family, family, "{command}: {run}");
            let there = harness.ctx.fonts_mut(|fonts| fonts.has_glyphs(&font, &run));
            assert!(there, "{command}: {run}");
        }
    }
}

// RC-MATH-PREVIEW-1.1: the math letters draw math's styled letters alone: its other letters, and
// the ones beside a styled letter in a text, keep the theme's type.
#[test]
fn other_letters_keep_the_type_of_the_theme() {
    let mut harness = preview(r"x + \mathbf{A} + \text{in ℝ too} + 2", 10_000);
    rusty_theme::install(&harness.ctx, rusty_theme::Flavor::Reference);
    harness.run_steps(3);
    let family = rusty_theme::math_family(&harness.ctx).expect("the theme has math letters");
    let from_math: Vec<String> = faces(&harness)
        .into_iter()
        .filter(|(_, font)| font.family == family)
        .map(|(run, _)| run)
        .collect();
    assert_eq!(from_math, ["\u{211d}"]);
    let all: String = runs(&harness).into_iter().map(|(run, _, _)| run).collect();
    assert_eq!(all, "x+A+in \u{211d} too+2");
}

// RC-MATH-PREVIEW-1.1: without the math letters, script, Fraktur and double-struck letters, and
// the variants of Greek ones, draw as themselves where the host draws the glyphs its fonts lack,
// as a browser does.
#[test]
fn ornate_letters_draw_where_the_host_has_them() {
    use egui::{GlyphBitmap, GlyphRasterizer, RasterizedGlyph};
    let source = r"\mathfrak{C} \mathcal{B} \mathbb{E} \phi \mathfrak{x}";
    let letters = |harness: &Harness<'_, Shown>| -> String {
        let runs = runs(harness).into_iter();
        runs.map(|(text, _, _)| text).collect()
    };
    let mut plain = preview(source, 10_000);
    install_without_math_letters(&mut plain);
    plain.run_steps(3);
    assert_eq!(letters(&plain), "CBE\u{3c6}x");

    let mut harness = preview(source, 10_000);
    install_without_math_letters(&mut harness);
    // Draws every letter but the Fraktur x, which it lacks too.
    harness
        .ctx
        .add_glyph_rasterizer(GlyphRasterizer::new("test", |request| {
            let known = "\u{212d}\u{212c}\u{1d53c}\u{3d5}".contains(request.cluster);
            known.then(|| RasterizedGlyph {
                bitmap: GlyphBitmap {
                    image: egui::ColorImage::filled([8, 8], egui::Color32::WHITE),
                    offset_px: egui::vec2(0.0, -8.0),
                    is_color: false,
                },
                advance_px: 9.0,
            })
        }));
    harness
        .ctx
        .set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
    harness.run_steps(3);
    assert_eq!(letters(&harness), "\u{212d}\u{212c}\u{1d53c}\u{3d5}x");
}

// RC-MATH-PREVIEW-2.1: the source is set as code, in an editor of 120 px at first.
#[test]
fn the_source_is_set_as_code() {
    let mut harness = field(MathDisplay::Display);
    harness.run();
    let text = editor(&harness).rect();
    assert!((80.0..=124.0).contains(&text.height()), "{text:?}");
    let shapes = &harness.output().shapes;
    let face = shapes.iter().find_map(|clipped| {
        let egui::Shape::Text(text) = &clipped.shape else {
            return None;
        };
        let section = text.galley.job.sections.first()?;
        (text.galley.text() == "x^2").then(|| section.format.font_id.family.clone())
    });
    assert_eq!(face, Some(egui::FontFamily::Monospace));
}

// RC-MATH-PREVIEW-1.7: `mathbackground` fills the part it stands on, behind its letters.
#[test]
fn a_formulas_ground_is_filled() {
    let mut harness = Harness::new_ui_state(
        |ui, _: &mut Shown| {
            let renderer = |_: &str, _: MathDisplay| {
                MathTypeset::Ready(
                    "<math><mi>a</mi><mi mathbackground=\"#ff0\">b</mi></math>".to_owned(),
                )
            };
            let _ = MathPreview::new("x").renderer(&renderer).show(ui);
        },
        Shown::default(),
    );
    install_theme(&mut harness);
    harness.run_steps(3);
    let grounds = crate::drawing::fills_in(&harness, egui::Color32::YELLOW);
    let letter = |name: &str| crate::drawing::painted_text(&harness, name).rect;
    assert!(
        matches!(grounds[..], [ground] if ground.contains(letter("b").center())
            && !ground.contains(letter("a").center())),
        "{grounds:?}"
    );
}
