//! Behaviour of the text diff, driven by role and label as a user would.

use egui::{Key, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{
    InlineTextDiff, InlineTextDiffView, TextDiff, TextDiffLayout, TextDiffLine, inline_word_diff,
};

use super::support::{Drive as _, focused_label};

struct Host {
    old: String,
    new: String,
    layout: TextDiffLayout,
    widgets: bool,
    current: Option<usize>,
}

fn host(old: &str, new: &str, layout: TextDiffLayout) -> Host {
    Host {
        old: old.to_owned(),
        new: new.to_owned(),
        layout,
        widgets: false,
        current: None,
    }
}

fn harness(host: Host) -> Harness<'static, Host> {
    Harness::builder()
        .with_size(egui::vec2(640.0, 500.0))
        .build_ui_state(
            |ui, host: &mut Host| {
                let mut widget = |ui: &mut egui::Ui, line: &TextDiffLine| {
                    if line.id == "a2" {
                        ui.label("Note on the new line");
                    }
                };
                let mut diff = TextDiff::new(&host.old, &host.new)
                    .layout(host.layout)
                    .label("Changes");
                if host.widgets {
                    diff = diff.line_widget(&mut widget);
                }
                host.current = diff.show(ui).current;
            },
            host,
        )
}

fn numbered(lines: std::ops::Range<usize>) -> String {
    lines
        .flat_map(|n| ["line ".to_owned(), n.to_string(), "\n".to_owned()])
        .collect()
}

// RC-TEXT-DIFF-1.1, 1.3, 2.1, 3.1, 3.2: unified rows read their change and both numbers, under a
// summary, inside a named group with a "Lines" pane.
#[test]
fn unified_rows_read_their_changes() {
    let mut harness = harness(host(
        "one\nthe quick fox\nthree\n",
        "one\nthe slow fox\nthree\nfour\n",
        TextDiffLayout::Unified,
    ));
    harness.run();
    assert!(harness.shows(Role::Group, "Changes"));
    assert!(harness.shows(Role::Group, "Lines"));
    assert!(harness.shows(Role::Label, "2 lines added, 1 line removed"));
    let row = harness.get_by_role_and_label(Role::Row, "Removed, old line 2");
    assert_eq!(row.value().as_deref(), Some("the quick fox"));
    assert!(harness.shows(Role::Row, "Added, new line 2"));
    assert!(harness.shows(Role::Row, "Added, new line 4"));
    assert!(harness.shows(Role::Row, "Unchanged, old line 1, new line 1"));
}

// RC-TEXT-DIFF-1.4, 3.2: split panes are named Before and After and each reads its own numbers.
#[test]
fn split_panes_read_their_sides() {
    let mut harness = harness(host("a\nb\n", "a\nx\ny\n", TextDiffLayout::Split));
    harness.run();
    assert!(harness.shows(Role::Group, "Before"));
    assert!(harness.shows(Role::Group, "After"));
    assert!(harness.shows(Role::Row, "Removed, old line 2"));
    assert!(harness.shows(Role::Row, "Added, new line 3"));
    assert!(harness.shows(Role::Row, "Unchanged, old line 1"));
    assert!(harness.shows(Role::Row, "Unchanged, new line 1"));
}

// RC-TEXT-DIFF-2.2, 2.3: Next and Previous, and n and p, move between changes and focus the
// change's first added line; the buttons disable at the ends.
#[test]
fn moves_between_changes() {
    let old = numbered(0..12);
    let new = old
        .replace("line 2\n", "line two\n")
        .replace("line 9\n", "");
    let mut harness = harness(host(&old, &new, TextDiffLayout::Unified));
    harness.run();
    let previous = harness.get_by_role_and_label(Role::Button, "Previous change");
    assert!(previous.accesskit_node().is_disabled());
    harness.click(Role::Button, "Next change").run();
    assert_eq!(harness.state().current, Some(0));
    assert_eq!(
        focused_label(&harness).as_deref(),
        Some("Added, new line 3")
    );
    harness.press(Key::N).run();
    assert_eq!(harness.state().current, Some(1));
    assert_eq!(
        focused_label(&harness).as_deref(),
        Some("Removed, old line 10")
    );
    assert!(harness.is_disabled(Role::Button, "Next change"));
    harness.press(Key::P).run();
    assert_eq!(harness.state().current, Some(0));
    // RC-TEXT-DIFF-2.2: new texts reset the current change.
    harness.state_mut().new = old.replace("line 5\n", "line five\n");
    harness.run();
    assert_eq!(harness.state().current, None);
}

// RC-TEXT-DIFF-1.6: unchanged runs fold to their context; showing them focuses the first line.
#[test]
fn folds_and_shows_unchanged_lines() {
    let old = numbered(0..20);
    let new = old.replace("line 10\n", "line ten\n");
    let mut harness = harness(host(&old, &new, TextDiffLayout::Unified));
    harness.run();
    assert!(!harness.shows(Role::Row, "Unchanged, old line 1, new line 1"));
    harness.click(Role::Button, "Show 7 more lines").run();
    assert!(!harness.shows(Role::Button, "Show 7 more lines"));
    assert_eq!(
        focused_label(&harness).as_deref(),
        Some("Unchanged, old line 1, new line 1")
    );
    assert!(harness.shows(Role::Button, "Show 6 more lines"));
}

// RC-TEXT-DIFF-1.7: a line widget draws under its line only.
#[test]
fn draws_line_widgets() {
    let mut state = host("one\ntwo\n", "one\nzwei\n", TextDiffLayout::Split);
    state.widgets = true;
    let mut harness = harness(state);
    harness.run();
    assert!(harness.shows_label("Note on the new line"));
}

// RC-TEXT-DIFF-4.3, 5.1, 5.2: the inline diff reads its changes in words, or only the final text.
#[test]
fn inline_diff_reads_changes() {
    let mut harness = Harness::new_ui(|ui| {
        let segments = inline_word_diff("the quick fox", "the slow fox");
        let _ = InlineTextDiff::new(&segments).show(ui);
        let _ = InlineTextDiff::new(&segments)
            .view(InlineTextDiffView::Final)
            .show(ui);
    });
    harness.run();
    assert!(harness.shows_label("the  [deleted: quick]  [inserted: slow]  fox"));
    assert!(harness.shows_label("the slow fox"));
}

// RC-TEXT-DIFF-1.7, 2.2: in a long diff, stepping to a change far below the view focuses its
// line, and the rows in view still read their changes.
#[test]
fn steps_to_changes_far_below_the_view() {
    let old = numbered(0..900);
    let new: String = (0..900)
        .map(|n| {
            if n % 3 == 0 {
                format!("changed {n}\n")
            } else {
                format!("line {n}\n")
            }
        })
        .collect();
    let mut harness = harness(host(&old, &new, TextDiffLayout::Unified));
    harness.run();
    assert!(harness.shows(Role::Row, "Added, new line 1"));
    harness.click(Role::Button, "Next change").run();
    for _ in 0..39 {
        harness.press(Key::N).run();
    }
    assert_eq!(harness.state().current, Some(39));
    assert_eq!(
        focused_label(&harness).as_deref(),
        Some("Added, new line 118")
    );
    harness.press(Key::P).run();
    assert_eq!(
        focused_label(&harness).as_deref(),
        Some("Added, new line 115")
    );
}

// RC-TEXT-DIFF-1.6: the largest context, the plain way to ask for every line, folds nothing.
#[test]
fn the_largest_context_shows_every_line() {
    for context in [usize::MAX, usize::MAX / 2 + 2] {
        let mut harness = Harness::builder()
            .with_size(egui::vec2(640.0, 500.0))
            .build_ui(move |ui| {
                let _ = TextDiff::new("a\nsame\nb\n", "x\nsame\ny\n")
                    .context(context)
                    .show(ui);
            });
        harness.run();
        assert!(harness.shows(Role::Row, "Unchanged, old line 2, new line 2"));
    }
}

/// Where `text` paints in each pane, left to right.
fn runs_of(harness: &Harness<'_, Host>, text: &str) -> Vec<egui::Pos2> {
    let mut runs: Vec<egui::Pos2> = harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| {
            if let egui::Shape::Text(shape) = &clipped.shape
                && shape.galley.text() == text
            {
                Some(shape.pos)
            } else {
                None
            }
        })
        .collect();
    runs.sort_by(|a, b| a.x.total_cmp(&b.x));
    runs
}

fn wheel(harness: &mut Harness<'_, Host>, at: egui::Pos2, delta: egui::Vec2, shift: bool) {
    harness.hover_at(at);
    let modifiers = if shift {
        egui::Modifiers::SHIFT
    } else {
        egui::Modifiers::NONE
    };
    harness.event(egui::Event::ModifiersChanged(modifiers));
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta,
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers,
    });
    harness.run();
    harness.event(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
}

// RC-TEXT-DIFF-1.5: the panes scroll vertically together, at most 360 tall, and each scrolls
// sideways on its own: the arrows and End while it has focus, Shift and the wheel over it.
#[test]
fn split_panes_scroll_together_and_sideways_alone() {
    let long = |n: usize, word: &str| -> String {
        (0..n)
            .map(|line| format!("line {line:02} {}\n", word.repeat(12)))
            .collect::<Vec<_>>()
            .concat()
    };
    // A change every fourth line keeps every unchanged line in view, none folded away.
    let old = long(60, "same words ");
    let new: String = old
        .lines()
        .enumerate()
        .map(|(at, line)| {
            if at % 4 == 0 {
                format!("{line} changed\n")
            } else {
                format!("{line}\n")
            }
        })
        .collect();
    let mut harness = harness(host(&old, &new, TextDiffLayout::Split));
    harness.run();
    let before = harness.rect_of(Role::Group, "Before");
    let after = harness.rect_of(Role::Group, "After");
    assert!(
        (before.height() - 360.0).abs() < 2.5 && (after.height() - 360.0).abs() < 2.5,
        "{before:?}"
    );
    let line = format!("line 09 {}", "same words ".repeat(12));
    let start = runs_of(&harness, &line);
    assert_eq!(start.len(), 2, "one in each pane");
    wheel(&mut harness, before.center(), egui::vec2(0.0, -80.0), false);
    let down = runs_of(&harness, &line);
    assert!(
        down.iter()
            .all(|pos| (pos.y - (start[0].y - 80.0)).abs() < 0.5),
        "together: {start:?} {down:?}"
    );
    // Shift and the wheel over the After pane move it alone.
    wheel(&mut harness, after.center(), egui::vec2(0.0, -60.0), true);
    let shifted = runs_of(&harness, &line);
    assert!(
        (shifted[0].x - down[0].x).abs() < 0.5,
        "Before stays: {down:?} {shifted:?}"
    );
    assert!(
        shifted[1].x < down[1].x - 10.0,
        "After moves: {down:?} {shifted:?}"
    );
    // End on the focused Before pane moves it alone.
    harness.focus(Role::Group, "Before").run();
    harness.press(Key::End).run();
    let ended = runs_of(&harness, &line);
    assert!(
        ended[0].x < shifted[0].x - 10.0,
        "Before moves: {shifted:?} {ended:?}"
    );
    assert!(
        (ended[1].x - shifted[1].x).abs() < 0.5,
        "After stays: {shifted:?} {ended:?}"
    );
    harness.press(Key::ArrowLeft).run();
    let left = runs_of(&harness, &line);
    assert!(
        left[0].x > ended[0].x,
        "the arrows move it back: {ended:?} {left:?}"
    );
}

// RC-TEXT-DIFF-1.6: Tab reaches the next fold also when it is out of view, scrolls to it, and goes
// back to the one above.
#[test]
fn tab_reaches_the_folds_out_of_view() {
    let old = numbered(0..400);
    let new = old
        .replace("line 100\n", "line one hundred\n")
        .replace("line 300\n", "line three hundred\n");
    let mut harness = Harness::builder()
        .with_size(egui::vec2(640.0, 500.0))
        .build_ui(move |ui| {
            let _ = TextDiff::new(&old, &new)
                .context(20)
                .max_height(300.0)
                .show(ui);
            ui.add(egui::Button::new("after"));
        });
    harness.run();
    let step = |harness: &mut Harness<'_>, modifiers| {
        harness.press_with(modifiers, Key::Tab).run_steps(60);
        let node = harness.get_by(|node| node.is_focused() && node.label().is_some());
        let inside = node.rect().bottom() <= 345.0 && node.rect().top() >= 0.0;
        (node.accesskit_node().label().unwrap_or_default(), inside)
    };
    let folds = [
        "Show 80 more lines",
        "Show 159 more lines",
        "Show 79 more lines",
    ];
    let mut seen = Vec::new();
    while seen.last().is_none_or(|last| last != "after") && seen.len() < 12 {
        let (label, inside) = step(&mut harness, egui::Modifiers::NONE);
        assert!(inside || label == "after", "{label} is out of view");
        seen.push(label);
    }
    let reached: Vec<&String> = seen
        .iter()
        .filter(|label| label.starts_with("Show"))
        .collect();
    assert_eq!(reached, folds, "{seen:?}");
    for fold in folds.iter().rev() {
        assert_eq!(
            step(&mut harness, egui::Modifiers::SHIFT),
            ((*fold).to_owned(), true)
        );
    }
}

/// The text of each section painted, with its format, in the last frame.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "egui's shapes: only text is read"
)]
fn sections<S>(harness: &Harness<'_, S>) -> Vec<(String, egui::TextFormat, usize)> {
    harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) => Some(text.galley.clone()),
            _ => None,
        })
        .flat_map(|galley| {
            let rows = galley.rows.len();
            galley
                .job
                .sections
                .iter()
                .map(|section| {
                    let range = section.byte_range.start.0..section.byte_range.end.0;
                    (
                        galley.job.text.get(range).unwrap_or_default().to_owned(),
                        section.format.clone(),
                        rows,
                    )
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

// RC-TEXT-DIFF-5.1: removed runs in the danger tone, struck through, added ones in the success
// tone, each over its tone's subtle tint, as wrapping text (`inline_diff_reads_changes` reads it).
#[test]
fn rc_text_diff_5_1_inline_changes_in_their_tones() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(140.0, 300.0))
        .build_ui(|ui| {
            let segments = inline_word_diff(
                "the quick brown fox jumps over the dog",
                "the slow brown fox jumps over the dog",
            );
            let _ = InlineTextDiff::new(&segments).show(ui);
        });
    harness.run();
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let danger = theme.tokens.danger.color();
    let success = theme.tokens.success.color();
    let found = sections(&harness);
    let of = |text: &str| found.iter().find(|(run, _, _)| run.trim() == text);
    let removed = of("quick")
        .map(|(_, format, _)| format.clone())
        .unwrap_or_default();
    assert_eq!(removed.color, danger);
    assert_eq!(
        removed.background,
        theme.tint(danger, theme.tokens.tint_subtle)
    );
    assert!(
        removed.strikethrough.width > 0.0 && removed.strikethrough.color == danger,
        "struck through"
    );
    let added = of("slow")
        .map(|(_, format, _)| format.clone())
        .unwrap_or_default();
    assert_eq!(added.color, success);
    assert_eq!(
        added.background,
        theme.tint(success, theme.tokens.tint_subtle)
    );
    assert!(added.strikethrough.width <= 0.0, "not struck through");
    let plain = of("the").map(|(_, format, rows)| (format.clone(), *rows));
    assert!(
        plain
            .as_ref()
            .is_some_and(|(format, _)| format.color == theme.text())
    );
    assert!(
        plain.is_some_and(|(_, rows)| rows > 1),
        "wraps in a narrow column"
    );
}

// RC-TEXT-DIFF-5.2: the final view draws only the final text: `final_text`, else the unchanged
// and added segments.
#[test]
fn rc_text_diff_5_2_the_final_view() {
    let mut harness = Harness::new_ui(|ui| {
        let segments = inline_word_diff("the quick fox", "the slow fox");
        let _ = InlineTextDiff::new(&segments)
            .view(InlineTextDiffView::Final)
            .show(ui);
        let _ = InlineTextDiff::new(&segments)
            .view(InlineTextDiffView::Final)
            .final_text("a fox, as written")
            .show(ui);
    });
    harness.run();
    let painted: Vec<String> = sections(&harness)
        .into_iter()
        .map(|(text, _, _)| text)
        .collect();
    assert_eq!(painted, ["the slow fox", "a fox, as written"]);
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    assert!(
        sections(&harness)
            .iter()
            .all(|(_, format, _)| format.color == theme.text() && format.strikethrough.width <= 0.0)
    );
}

// RC-REDLINE-COMPARE-2.5: the hatch of an empty cell draws the lines in view, however tall the cell is.
#[test]
fn a_tall_empty_cell_draws_only_what_shows() {
    let lines = |length: usize| {
        let before = [rusty_components::DocumentBlock::paragraph("Start")];
        let after = [
            rusty_components::DocumentBlock::paragraph("Start"),
            rusty_components::DocumentBlock::paragraph("word ".repeat(length)),
        ];
        let mut harness = Harness::builder()
            .with_size(egui::vec2(700.0, 400.0))
            .build_ui(move |ui| {
                let _ = rusty_components::RedlineCompare::new("r", &before, &after)
                    .layout(rusty_components::RedlineCompareLayout::Split)
                    .show(ui);
            });
        harness.run();
        harness
            .output()
            .shapes
            .iter()
            .filter(|clipped| matches!(clipped.shape, egui::Shape::LineSegment { .. }))
            .count()
    };
    let (short, tall) = (lines(20), lines(20_000));
    assert!(
        tall < 400,
        "{tall} lines for a tall cell, {short} for a short one"
    );
}

// RC-TEXT-DIFF-2.3: a dialog over the diff is not in it: N in the dialog's list is typed there and
// steps no change.
#[test]
fn keys_in_a_dialog_over_the_diff_are_the_dialogs() {
    let old = numbered(0..40);
    // Every line differs, so none is folded away and the diff lies under the whole dialog.
    let new = old.replace("line", "row");
    let mut harness = Harness::builder()
        .with_size(egui::vec2(640.0, 500.0))
        .build_ui_state(
            move |ui, current: &mut Option<usize>| {
                *current = TextDiff::new(&old, &new).label("Changes").show(ui).current;
                egui::Modal::new(egui::Id::unique("dialog")).show(ui.ctx(), |ui| {
                    ui.set_width(200.0);
                    let fruit = ["Apple", "Nectarine", "Pear"]
                        .map(|name| rusty_components::ListViewItem::new(name, name).into());
                    let mut picked = std::collections::BTreeSet::new();
                    let _ = rusty_components::ListView::new("fruit")
                        .label("Fruit")
                        .show(ui, &fruit, &mut picked, |_, _| {});
                });
            },
            None,
        );
    harness.run();
    harness.focus(Role::Row, "Apple").run();
    harness.press(Key::N);
    harness.event(egui::Event::Text("n".to_owned()));
    harness.run();
    assert_eq!(*harness.state(), None);
    assert!(harness.has_focus(Role::Row, "Nectarine"));
}

// RC-TEXT-DIFF-1.1, 1.3, 1.4, 2.2: a removed and an added line take their tone's faint tint, an unchanged one
// none, and the current change the selected color over it; the unified layout shows both numbers of a
// line, the split one its own side's.
#[test]
fn changed_and_current_lines_are_tinted() {
    let mut harness = harness(host(
        "one\ntwo\nthree\n",
        "one\n2nd\nthree\n",
        TextDiffLayout::Unified,
    ));
    harness.run();
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let tokens = theme.tokens;
    let tint = |tone: egui::Color32| theme.tint(tone, tokens.tint_subtle);
    let fills = |harness: &Harness<'_, Host>, name: &str| {
        let row = harness.rect_of(Role::Row, name);
        let rects = crate::drawing::painted_rects(&harness.output().shapes);
        rects
            .iter()
            .filter(|rect| (rect.rect.top() - row.top()).abs() < 0.5)
            .filter(|rect| (rect.rect.height() - row.height()).abs() < 0.5)
            .map(|rect| rect.fill)
            .collect::<Vec<_>>()
    };
    let (removed, added) = ("Removed, old line 2", "Added, new line 2");
    assert_eq!(fills(&harness, removed), [tint(tokens.danger.color())]);
    assert_eq!(fills(&harness, added), [tint(tokens.success.color())]);
    assert_eq!(fills(&harness, "Unchanged, old line 1, new line 1"), []);
    harness.click(Role::Button, "Next change").run();
    assert_eq!(harness.state().current, Some(0));
    assert_eq!(
        fills(&harness, removed),
        [tint(tokens.danger.color()), theme.selected()]
    );

    let numbers = |harness: &Harness<'_, Host>| {
        let texts = crate::drawing::painted_texts(harness);
        texts.iter().filter(|text| text.text == "3").count()
    };
    assert_eq!(
        numbers(&harness),
        2,
        "the unchanged line's old and new number"
    );
    // How far the first pane's code starts after its last number.
    let gap = |harness: &Harness<'_, Host>, shown: usize| {
        let texts = crate::drawing::painted_texts(harness);
        let number = texts.iter().filter(|text| text.text == "3").nth(shown - 1);
        let code = texts.iter().find(|text| text.text.contains("three"));
        code.zip(number)
            .map(|(code, number)| code.rect.left() - number.rect.right())
    };
    let unified = gap(&harness, 2).expect("code beside its numbers");
    assert!(unified > 0.0, "{unified}");
    harness.state_mut().layout = TextDiffLayout::Split;
    harness.run();
    assert_eq!(numbers(&harness), 2, "one number on each side");
    let split = gap(&harness, 1).expect("code beside its number");
    assert!((split - unified).abs() < 1.0, "{split} for {unified}");
}
