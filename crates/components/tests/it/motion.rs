//! Motion: the sliding tab bar and segmented thumb ease between their places over the theme's
//! duration, and jump under reduced motion (specs/MOTION.md).

use egui::{Color32, Rect, Role, Shape, epaint::ClippedShape};
use egui_kittest::{Harness, kittest::Queryable as _};
use rusty_components::{
    Button, Checkbox, ProgressBar, SegmentedChoice, Skeleton, Spinner, Switch, Tabs,
};
use rusty_theme::Theme;

use super::drawing::painted_rects;
use super::support::Drive as _;

/// Every filled rectangle drawn this frame, in `color`.
fn filled_rects(shapes: &[ClippedShape], color: Color32) -> Vec<Rect> {
    let filled = painted_rects(shapes).into_iter();
    filled
        .filter(|rect| rect.fill == color)
        .map(|rect| rect.rect)
        .collect()
}

fn tabs_harness(reduced: bool) -> Harness<'static, usize> {
    let mut harness = Harness::builder().with_step_dt(0.05).build_ui_state(
        |ui, current: &mut usize| {
            ui.add(Tabs::new(
                current,
                [(0, "Overview"), (1, "Activity"), (2, "Settings")],
            ));
        },
        0,
    );
    set_motion(&harness, !reduced);
    harness.step();
    harness
}

/// `egui_kittest` turns motion off (`animation_time` 0, as reduced motion asks); the theme's
/// `animation_time` turns it back on.
fn set_motion<S>(harness: &Harness<'_, S>, on: bool) {
    let time = if on {
        Theme::of_ctx(&harness.ctx).tokens.duration_fast
    } else {
        0.0
    };
    harness
        .ctx
        .all_styles_mut(|style| style.animation_time = time);
}

/// The accent bar under the selected tab.
fn tab_bar(harness: &Harness<'_, usize>) -> Rect {
    tab_bar_of(harness)
}

fn tab_rect(harness: &Harness<'_, usize>, label: &str) -> Rect {
    harness.rect_of(Role::Tab, label)
}

// RC-TABS-1.6, RC-MOTION-1.1: the bar slides from the tab selected before to the new one over
// `--ref-duration`, easing its position and width.
#[test]
fn tab_bar_slides_to_the_selected_tab() {
    let mut harness = tabs_harness(false);
    let from = tab_rect(&harness, "Overview");
    let to = tab_rect(&harness, "Settings");
    assert_eq!(tab_bar(&harness).x_range(), from.x_range());

    harness.click(Role::Tab, "Settings").step();
    harness.step();
    harness.step();
    let mid = tab_bar(&harness);
    assert!(
        mid.min.x > from.min.x && mid.min.x < to.min.x,
        "mid-way the bar is between the tabs: {mid:?} from {from:?} to {to:?}"
    );
    assert!(
        (mid.max.y - to.max.y).abs() < 0.01,
        "the bar stays on the border"
    );

    harness.run();
    let end = tab_bar(&harness);
    assert_eq!(end.x_range(), to.x_range());
    assert_eq!(*harness.state(), 2);
}

// RC-MOTION-1.3: under reduced motion the bar jumps to the selected tab.
#[test]
fn tab_bar_jumps_under_reduced_motion() {
    let mut harness = tabs_harness(true);
    harness.click(Role::Tab, "Activity").step();
    harness.step();
    let to = tab_rect(&harness, "Activity");
    assert_eq!(tab_bar(&harness).x_range(), to.x_range());
}

// RC-SEGMENTED-1.6: one thumb slides from the segment selected before to the new one.
#[test]
fn segmented_thumb_slides_between_segments() {
    let mut harness = Harness::builder().with_step_dt(0.05).build_ui_state(
        |ui, current: &mut usize| {
            ui.add(SegmentedChoice::new(
                current,
                [(0, "Day"), (1, "Week"), (2, "Month")],
            ));
        },
        0,
    );
    set_motion(&harness, true);
    harness.step();
    let selected = Theme::of_ctx(&harness.ctx).selected();
    let thumb = |harness: &Harness<'_, usize>| {
        let thumbs = filled_rects(&harness.output().shapes, selected);
        assert_eq!(thumbs.len(), 1, "one thumb: {thumbs:?}");
        thumbs[0]
    };
    let day = harness.rect_of(Role::RadioButton, "Day");
    let month = harness.rect_of(Role::RadioButton, "Month");
    assert_eq!(thumb(&harness).x_range(), day.x_range());

    harness.click(Role::RadioButton, "Month").step();
    harness.step();
    harness.step();
    let mid = thumb(&harness);
    assert!(mid.min.x > day.min.x && mid.min.x < month.min.x, "{mid:?}");

    harness.run();
    assert_eq!(thumb(&harness).x_range(), month.x_range());
}

// RC-SEGMENTED-1.6, RC-MOTION-1.7: resizing a group of equal segments moves and sizes the thumb
// with its segment at once; it does not ease after the new layout.
#[test]
fn segmented_thumb_follows_a_resize_at_once() {
    let mut harness = Harness::builder().with_step_dt(0.05).build_ui_state(
        |ui, (width, current): &mut (f32, usize)| {
            ui.allocate_ui(egui::vec2(*width, 40.0), |ui| {
                ui.add(SegmentedChoice::new(
                    current,
                    [(0, "Day"), (1, "Week"), (2, "Month")],
                ));
            });
        },
        (300.0, 1),
    );
    set_motion(&harness, true);
    harness.step();
    harness.step();
    let selected = Theme::of_ctx(&harness.ctx).selected();
    let thumb = |harness: &Harness<'_, (f32, usize)>| {
        let thumbs = filled_rects(&harness.output().shapes, selected);
        assert_eq!(thumbs.len(), 1, "one thumb: {thumbs:?}");
        thumbs[0]
    };
    let week = harness.rect_of(Role::RadioButton, "Week");
    assert_eq!(thumb(&harness).x_range(), week.x_range());

    harness.state_mut().0 = 450.0;
    harness.step();
    let wider = harness.rect_of(Role::RadioButton, "Week");
    assert!(wider.width() > week.width() + 40.0, "{week:?} -> {wider:?}");
    assert_eq!(thumb(&harness).x_range(), wider.x_range());
}

// RC-BANNER-1.5, RC-MOTION-1.5: a banner that appears fades in, then draws at full strength.
#[test]
fn banner_fades_in_as_it_appears() {
    let mut harness = Harness::builder().with_step_dt(0.05).build_ui_state(
        |ui, shown: &mut bool| {
            if *shown {
                let _ = rusty_components::Banner::new("saved")
                    .title("Changes saved")
                    .show(ui);
            }
        },
        false,
    );
    set_motion(&harness, true);
    harness.step();
    let surface = Theme::of_ctx(&harness.ctx).surface();
    harness.state_mut().clone_from(&true);
    harness.step();
    assert!(
        filled_rects(&harness.output().shapes, surface).is_empty(),
        "the first frame draws the banner faded"
    );
    harness.run();
    assert_eq!(filled_rects(&harness.output().shapes, surface).len(), 1);
}

// RC-PROGRESS-2.3: a new value eases the fill's width.
#[test]
fn progress_fill_eases_to_a_new_value() {
    let mut harness = Harness::builder().with_step_dt(0.05).build_ui_state(
        |ui, value: &mut f32| {
            ui.add(
                rusty_components::ProgressBar::new(*value)
                    .label("Upload")
                    .width(200.0),
            );
        },
        0.0,
    );
    set_motion(&harness, true);
    harness.step();
    let accent = Theme::of_ctx(&harness.ctx).accent();
    *harness.state_mut() = 0.5;
    harness.step();
    harness.step();
    let mid = filled_rects(&harness.output().shapes, accent);
    assert_eq!(mid.len(), 1, "{mid:?}");
    assert!(mid[0].width() > 0.0 && mid[0].width() < 100.0, "{mid:?}");
    harness.run();
    let end = filled_rects(&harness.output().shapes, accent);
    assert!((end[0].width() - 100.0).abs() < 0.01, "{end:?}");
}

// RC-MOTION-1.3: under reduced motion an indeterminate bar's fill rests at the start, 40% wide.
#[test]
fn indeterminate_fill_rests_under_reduced_motion() {
    let mut harness = Harness::new_ui(|ui| {
        ui.add(
            rusty_components::ProgressBar::indeterminate()
                .label("Loading")
                .width(200.0),
        );
    });
    harness.step();
    let accent = Theme::of_ctx(&harness.ctx).accent();
    let fills = filled_rects(&harness.output().shapes, accent);
    let track = harness.rect_of(Role::ProgressIndicator, "Loading");
    assert_eq!(fills.len(), 1, "{fills:?}");
    assert!((fills[0].min.x - track.min.x).abs() < 0.01);
    assert!((fills[0].width() - 80.0).abs() < 0.01);
}

// RC-MOTION-1.7, RC-TABS-1.6, RC-SEGMENTED-1.6: scrolling the page moves the tab bar and the
// segmented thumb with their lists at once; they do not trail behind.
#[test]
fn sliding_parts_move_with_their_parent_at_once() {
    let mut harness = Harness::builder().with_step_dt(0.05).build_ui_state(
        |ui, (top, tab, segment): &mut (f32, usize, usize)| {
            ui.add_space(*top);
            ui.add(Tabs::new(tab, [(0, "Overview"), (1, "Activity")]));
            ui.add(SegmentedChoice::new(segment, [(0, "Day"), (1, "Week")]));
        },
        (0.0, 0, 0),
    );
    set_motion(&harness, true);
    harness.step();
    harness.step();
    let theme = Theme::of_ctx(&harness.ctx);
    let thumb_color = theme.selected();
    let thumbs_before = filled_rects(&harness.output().shapes, thumb_color);
    let bar_before = tab_bar_of(&harness);

    harness.state_mut().0 = 40.0;
    harness.step();
    let bar_after = tab_bar_of(&harness);
    assert!(
        (bar_after.min.y - bar_before.min.y - 40.0).abs() < 0.01,
        "the bar moved with the list: {bar_before:?} -> {bar_after:?}"
    );
    let thumbs_after = filled_rects(&harness.output().shapes, thumb_color);
    assert_eq!(thumbs_before.len(), 1, "one thumb: {thumbs_before:?}");
    assert_eq!(thumbs_after.len(), 1);
    for (before, after) in thumbs_before.iter().zip(&thumbs_after) {
        assert!(
            (after.min.y - before.min.y - 40.0).abs() < 0.01,
            "the thumb moved with its frame: {before:?} -> {after:?}"
        );
    }
}

/// The accent bar under the selected tab (1 px: the 2 px CSS bar shows its top pixel above the
/// list's border, RC-TABS-1.1), in any harness.
fn tab_bar_of<S>(harness: &Harness<'_, S>) -> Rect {
    let accent = Theme::of_ctx(&harness.ctx).accent();
    let bars: Vec<Rect> = filled_rects(&harness.output().shapes, accent)
        .into_iter()
        .filter(|rect| (rect.height() - 1.0).abs() < 0.01)
        .collect();
    assert_eq!(bars.len(), 1, "one indicator bar: {bars:?}");
    bars[0]
}

/// The shapes one pass of `show` paints at `time`, in a context that allows motion.
fn painted_at(ctx: &egui::Context, time: f64, show: fn(&mut egui::Ui)) -> String {
    let input = egui::RawInput {
        time: Some(time),
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, show);
    output.textures_delta.clear();
    format!("{:?}", output.shapes)
}

// RC-MOTION-1.2: a loop moves on every frame however long the application has run, and with a clock
// that counts from 1970.
#[test]
fn loops_run_smoothly_with_a_large_clock() {
    let loops: [fn(&mut egui::Ui); 3] = [
        |ui| drop(ui.add(Spinner::new())),
        |ui| drop(ui.add(Skeleton::new())),
        |ui| drop(ui.add(ProgressBar::indeterminate())),
    ];
    for (index, show) in loops.into_iter().enumerate() {
        for start in [10.0, 30.0 * 86_400.0, 1.7e9] {
            let ctx = egui::Context::default();
            let mut frames: Vec<String> = (0..60)
                .map(|frame| painted_at(&ctx, start + f64::from(frame) / 60.0, show))
                .collect();
            frames.sort();
            frames.dedup();
            assert!(
                frames.len() > 30,
                "loop {index} from {start}: {} pictures",
                frames.len()
            );
        }
    }
}

// RC-MOTION-1.2: a spinner, an animated glyph and a shimmering line scrolled out of view ask for
// no frames; in view they do.
#[test]
fn loops_out_of_view_let_the_application_rest() {
    use rusty_components::{AnimatedGlyph, InlineError, Trace, TraceIcon, TraceLine};
    type Draw = fn(&mut egui::Ui);
    let loops: &[(&str, Draw)] = &[
        ("spinner", |ui| {
            let _ = InlineError::new("Trying again").pending(true).show(ui);
        }),
        ("trace spinner", |ui| {
            Trace::new().show(ui, |trace| {
                trace.line(TraceLine::new("Reading").icon(TraceIcon::Spinner));
            });
        }),
        ("glyph", |ui| {
            Trace::new().show(ui, |trace| {
                trace.line(
                    TraceLine::new("Reading").icon(TraceIcon::Animated(AnimatedGlyph::Search)),
                );
            });
        }),
        #[cfg(feature = "conversation")]
        ("shimmer", |ui| {
            let _ = rusty_components::ChatStatusLine::new("Thinking").show(ui);
        }),
    ];
    for &(name, draw) in loops {
        for (space, rests) in [(4000.0, true), (0.0, false)] {
            let mut harness = Harness::builder()
                .with_size(egui::vec2(400.0, 300.0))
                .build_ui(move |ui| {
                    egui::ScrollArea::vertical()
                        .auto_shrink(false)
                        .show(ui, |ui| {
                            ui.add_space(space);
                            draw(ui);
                        });
                });
            set_motion(&harness, true);
            harness.run_steps(30);
            let delay = harness.output().viewport_output[&egui::ViewportId::ROOT].repaint_delay;
            assert_eq!(
                delay > std::time::Duration::ZERO,
                rests,
                "{name} {space} px down"
            );
        }
    }
}

// RC-MOTION-1.8: what a transition keeps goes with the part it belongs to, so rows that come and go
// leave nothing behind.
#[test]
fn transitions_of_parts_gone_leave_nothing_behind() {
    let mut harness = Harness::new_ui_state(
        |ui, page: &mut usize| {
            for row in 0..4 {
                ui.push_id((*page, row), |ui| {
                    let _open = ui.add(Button::new("Open"));
                    let _ = ui.add(Checkbox::new(&mut true, "Keep"));
                    let _ = ui.add(Switch::new(&mut true, "Wrap"));
                });
            }
        },
        0_usize,
    );
    let kept = |harness: &mut Harness<'_, usize>, pages: usize| {
        for _ in 0..pages {
            *harness.state_mut() += 1;
            harness.step();
        }
        harness.ctx.data(egui::util::IdTypeMap::len)
    };
    let before = kept(&mut harness, 4);
    let after = kept(&mut harness, 24);
    // egui's own state of a row's scope is not the library's.
    assert!(after - before < 24 * 4, "{before} to {after}");
}

/// The lines the frame painted, with their points.
fn widgets_painted_lines<S>(harness: &Harness<'_, S>) -> Vec<Vec<egui::Pos2>> {
    harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| {
            if let egui::Shape::Path(path) = &clipped.shape {
                Some(path.points.clone())
            } else {
                None
            }
        })
        .collect()
}

// RC-PROGRESS-1.1: a still spinner is a quarter of its ring from the top; a turning one changes
// its arc from frame to frame.
#[test]
fn spinner_arc_turns_unless_still() {
    let spinner = |still: bool| {
        Harness::builder().with_step_dt(0.05).build_ui(move |ui| {
            ui.add(rusty_components::Spinner::new().size(32.0).still(still));
        })
    };
    let mut harness = spinner(true);
    harness.run();
    let lines = widgets_painted_lines(&harness);
    let rect = harness.rect_of(Role::ProgressIndicator, "Loading");
    let points = lines.first().cloned().unwrap_or_default();
    let first = points.first().copied().unwrap_or_default();
    let last = points.last().copied().unwrap_or_default();
    assert!(
        (first - (rect.center() - egui::vec2(0.0, 13.0))).length() < 0.1,
        "{first:?}"
    );
    assert!(
        (last - (rect.center() + egui::vec2(13.0, 0.0))).length() < 0.1,
        "{last:?}"
    );
    let mut harness = spinner(false);
    set_motion(&harness, true);
    harness.step();
    let before = widgets_painted_lines(&harness);
    for _ in 0..10 {
        harness.step();
    }
    assert_ne!(before, widgets_painted_lines(&harness), "the arc moved");
}

/// The last filled rectangle the frame painted: a bar's fill.
fn last_fill<S>(harness: &Harness<'_, S>) -> Option<egui::Rect> {
    harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| {
            if let egui::Shape::Rect(rect) = &clipped.shape {
                Some(rect.rect)
            } else {
                None
            }
        })
        .next_back()
}

// RC-PROGRESS-2.2: an indeterminate bar slides a fill of 40% of the track across it.
#[test]
fn indeterminate_bar_slides_its_fill() {
    let mut harness = Harness::builder().with_step_dt(0.05).build_ui(|ui| {
        ui.add(rusty_components::ProgressBar::indeterminate().width(200.0));
    });
    set_motion(&harness, true);
    let mut lefts = Vec::new();
    let mut widest = 0.0_f32;
    for _ in 0..40 {
        harness.step();
        if let Some(fill) = last_fill(&harness) {
            assert!(fill.width() <= 80.0 + 0.01, "{fill:?}");
            widest = widest.max(fill.width());
            lefts.push(fill.left());
        }
    }
    assert!(
        lefts.windows(2).any(|pair| pair[1] > pair[0] + 1.0),
        "{lefts:?}"
    );
    // 1.2 s later it stands where it stood: 24 passes.
    for (now, later) in lefts.iter().zip(lefts.iter().skip(24)) {
        assert!((now - later).abs() < 0.5, "{lefts:?}");
    }
    assert!((widest - 80.0).abs() < 0.01, "40 % of the track: {widest}");
}

// RC-TOUR-1.4: moving to a step with another target glides the spotlight there over the normal
// duration instead of jumping.
#[test]
fn tour_spotlight_glides_between_targets() {
    use rusty_components::{Tour, TourStep, TourTarget};
    let first = Rect::from_min_size(egui::pos2(100.0, 100.0), egui::vec2(80.0, 40.0));
    let second = Rect::from_min_size(egui::pos2(500.0, 400.0), egui::vec2(80.0, 40.0));
    let mut harness = Harness::builder()
        .with_size(egui::vec2(900.0, 700.0))
        .with_step_dt(0.05)
        .build_ui_state(
            move |ui, step: &mut usize| {
                let steps = [
                    TourStep::new("First", "Here.").target(TourTarget::Rect(first)),
                    TourStep::new("Second", "There.").target(TourTarget::Rect(second)),
                ];
                let mut open = true;
                let _ = Tour::new("tour", &steps).show(ui.ctx(), &mut open, step);
            },
            0_usize,
        );
    harness.run_steps(4);
    set_motion(&harness, true);
    let ink = Theme::of_ctx(&harness.ctx).accent_ink();
    let ring = |harness: &Harness<'_, usize>| {
        harness.output().shapes.iter().find_map(|clipped| {
            if let Shape::Rect(rect) = &clipped.shape
                && (rect.stroke.width - 4.0).abs() < f32::EPSILON
                && rect.stroke.color == ink
            {
                Some(rect.rect)
            } else {
                None
            }
        })
    };
    assert_eq!(ring(&harness), Some(first.expand(2.0)));
    *harness.state_mut() = 1;
    harness.step();
    harness.step();
    let between = ring(&harness).map_or(egui::Pos2::ZERO, |rect| rect.center());
    assert!(
        between.x > first.center().x + 1.0 && between.x < second.center().x - 1.0,
        "the spotlight jumped: {between:?}"
    );
    let duration = Theme::of_ctx(&harness.ctx).tokens.duration;
    harness.run_steps((duration / 0.05).ceil() as usize + 4);
    assert_eq!(ring(&harness), Some(second.expand(2.0)));
}

// RC-LOADING-2.2: the loading cover fades in over the normal duration, not at once.
#[test]
fn loading_cover_fades_in() {
    use rusty_components::LoadingRegion;
    let mut harness = Harness::builder()
        .with_size(egui::vec2(600.0, 400.0))
        .with_step_dt(0.05)
        .build_ui_state(
            |ui, loading: &mut bool| {
                let _ = LoadingRegion::new("cover")
                    .loading(*loading)
                    .show(ui, |ui| ui.label("Rows"));
            },
            false,
        );
    harness.run_steps(2);
    set_motion(&harness, true);
    let theme = Theme::of_ctx(&harness.ctx);
    let full = theme.canvas().gamma_multiply(theme.tokens.tint_solid);
    let cover_alpha = |harness: &Harness<'_, bool>| {
        let mut alphas = Vec::new();
        for clipped in &harness.output().shapes {
            for rect in filled_rects_where(&clipped.shape, &|rect| {
                rect.rect.width() > 300.0 && rect.fill.a() > 0 && rect.fill.a() <= full.a()
            }) {
                alphas.push(rect.fill.a());
            }
        }
        alphas.into_iter().max()
    };
    *harness.state_mut() = true;
    harness.step();
    harness.step();
    let early = cover_alpha(&harness);
    assert!(
        early.is_some_and(|alpha| alpha < full.a()),
        "the cover did not fade in: {early:?} of {}",
        full.a()
    );
    let duration = theme.tokens.duration;
    harness.run_steps((duration / 0.05).ceil() as usize + 4);
    assert_eq!(cover_alpha(&harness), Some(full.a()));
    // And out again once the work is done.
    *harness.state_mut() = false;
    harness.step();
    harness.step();
    let leaving = cover_alpha(&harness);
    assert!(
        leaving.is_some_and(|alpha| alpha > 0 && alpha < full.a()),
        "the cover did not fade out: {leaving:?} of {}",
        full.a()
    );
    harness.run_steps((duration / 0.05).ceil() as usize + 4);
    assert_eq!(cover_alpha(&harness), None);
}

/// The filled rectangles in `shape`, nested ones included, that `keep` keeps.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "egui's shapes: only the named ones hold rectangles, and epaint adds more"
)]
fn filled_rects_where(
    shape: &Shape,
    keep: &dyn Fn(&egui::epaint::RectShape) -> bool,
) -> Vec<egui::epaint::RectShape> {
    match shape {
        Shape::Vec(shapes) => shapes
            .iter()
            .flat_map(|shape| filled_rects_where(shape, keep))
            .collect(),
        Shape::Rect(rect) if keep(rect) => vec![rect.clone()],
        _ => Vec::new(),
    }
}

// RC-SAVE-STATUS-1.5: each new phase fades in over the theme's duration, easing out.
#[test]
fn save_status_fades_each_new_phase_in() {
    let mut harness = Harness::builder().with_step_dt(0.02).build_ui_state(
        |ui, phase: &mut rusty_components::SavePhase| {
            let _status = rusty_components::SaveStatus::new("status", *phase).show(ui);
        },
        rusty_components::SavePhase::Saving,
    );
    set_motion(&harness, true);
    harness.run_steps(20);
    *harness.state_mut() = rusty_components::SavePhase::Error;
    let duration = Theme::of_ctx(&harness.ctx).tokens.duration;
    let steps = (duration / 0.02).ceil() as usize;
    let alphas: Vec<u8> = (0..=steps + 1)
        .map(|_| {
            harness.step();
            harness
                .output()
                .shapes
                .iter()
                .find_map(|clipped| {
                    if let Shape::Text(text) = &clipped.shape
                        && text.galley.text() == "Not saved"
                    {
                        text.galley.job.sections.first().map(|s| s.format.color.a())
                    } else {
                        None
                    }
                })
                .unwrap_or(0)
        })
        .collect();
    assert!(
        alphas.first().is_some_and(|alpha| *alpha < 128),
        "{alphas:?}"
    );
    assert!(
        alphas.windows(2).all(|pair| pair[0] <= pair[1]),
        "{alphas:?}"
    );
    assert_eq!(alphas.last(), Some(&255), "{alphas:?}");
    let half = alphas.get(steps / 2).copied().unwrap_or(0);
    assert!(
        half > 128,
        "easing out: past half way at half time: {alphas:?}"
    );
}

/// The alpha of the skeleton's fill at `time`, drawn alone in `ctx`.
fn skeleton_alpha_at(ctx: &egui::Context, time: f64, animated: bool) -> u8 {
    let input = egui::RawInput {
        time: Some(time),
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| {
        ui.add(Skeleton::new().animated(animated));
    });
    output.textures_delta.clear();
    output
        .shapes
        .iter()
        .find_map(|clipped| {
            if let Shape::Rect(rect) = &clipped.shape {
                Some(rect.fill.a())
            } else {
                None
            }
        })
        .unwrap_or_default()
}

// RC-SKELETON-1.3: a skeleton pulses to 45% opacity and back over the loop duration, unless
// `animated(false)`.
#[test]
fn skeleton_pulses_to_45_percent_and_back() {
    let ctx = egui::Context::default();
    let tokens = Theme::of_ctx(&ctx).tokens;
    let full = Theme::of_ctx(&ctx).border().a();
    let period = f64::from(tokens.duration_loop);
    let start = 3.0 * period;
    let pulse: Vec<u8> = (0..=20)
        .map(|step| skeleton_alpha_at(&ctx, start + period * f64::from(step) / 20.0, true))
        .collect();
    assert_eq!(pulse[0], full, "{pulse:?}");
    assert_eq!(pulse[20], full, "{pulse:?}");
    let lowest = (f32::from(full) * 0.45).round() as i32;
    assert!(
        (i32::from(pulse[10]) - lowest).abs() <= 1,
        "half way it is at 45%: {pulse:?}"
    );
    assert!(
        pulse[..=10].windows(2).all(|pair| pair[1] <= pair[0]),
        "{pulse:?}"
    );
    assert!(
        pulse[10..].windows(2).all(|pair| pair[1] >= pair[0]),
        "{pulse:?}"
    );
    let still: Vec<u8> = (0..=20)
        .map(|step| skeleton_alpha_at(&ctx, start + period * f64::from(step) / 20.0, false))
        .collect();
    assert_eq!(
        still,
        vec![full; 21],
        "animated(false) holds the border color"
    );
}

// RC-DRAWER-2.3: a drawer released past a third of its size leaves from where it was let go, and
// opens in its place again.
#[test]
fn a_swiped_drawer_leaves_from_where_it_was_released() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(800.0, 600.0))
        .with_step_dt(0.02)
        .build_ui_state(
            |ui, open: &mut bool| {
                rusty_components::Drawer::new("d").title("Details").show(
                    ui.ctx(),
                    open,
                    |ui, _| {
                        ui.label("Body");
                    },
                );
            },
            true,
        );
    set_motion(&harness, true);
    harness.run_steps(60);
    let left = |harness: &Harness<'_, bool>| {
        harness
            .query_by_label("Body")
            .map(|body| body.rect().left())
    };
    let rest = left(&harness).expect("the drawer is open");
    for _ in 0..2 {
        let start = egui::pos2(rest + 40.0, 500.0);
        harness.drag_at(start);
        harness.run_steps(2);
        for step in 1..=4 {
            harness.hover_at(start + egui::vec2(45.0 * step as f32, 0.0));
            harness.run_steps(2);
        }
        let mut last = left(&harness).expect("it follows the pointer");
        assert!(last > rest + 120.0, "{last} from {rest}");
        harness.drop_at(start + egui::vec2(180.0, 0.0));
        for _ in 0..60 {
            harness.step();
            let Some(now) = left(&harness) else {
                break;
            };
            assert!(now >= last - 0.5, "it jumped back from {last} to {now}");
            last = now;
        }
        assert!(!*harness.state(), "it closed");
        assert_eq!(left(&harness), None);
        *harness.state_mut() = true;
        harness.run_steps(60);
        assert_eq!(left(&harness), Some(rest), "it opens in its place");
    }
}

// RC-MOTION-1.8: a popover that stands open in a window at rest does not fade in again after
// another window of the application drew for a while.
#[test]
fn an_open_popover_outlasts_another_windows_frames() {
    use egui::{Context, RawInput, ViewportBuilder, ViewportId};
    use rusty_components::Popover;

    let ctx = Context::default();
    ctx.set_embed_viewports(false);
    let resting = ViewportId::from_hash_of("resting");
    let time = std::cell::Cell::new(0.0);
    let frame = |viewport_id: ViewportId| {
        time.set(time.get() + 1.0 / 60.0);
        let viewports = [ViewportId::ROOT, resting].map(|id| (id, egui::ViewportInfo::default()));
        let input = RawInput {
            viewport_id,
            viewports: viewports.into_iter().collect(),
            time: Some(time.get()),
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(400.0, 300.0),
            )),
            ..RawInput::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            if viewport_id == ViewportId::ROOT {
                ui.ctx()
                    .show_viewport_deferred(resting, ViewportBuilder::default(), |_, _| {});
            } else {
                let trigger = ui.add(Button::new("Open"));
                let popover = Popover::new("Details");
                popover.show_open(
                    ui.ctx(),
                    &mut true,
                    Some(&trigger),
                    trigger.rect,
                    |ui, _| {
                        ui.label("Inside");
                    },
                );
            }
        });
        output.textures_delta.clear();
        opacity_of(&output.shapes, "Inside")
    };
    frame(ViewportId::ROOT);
    for _ in 0..60 {
        frame(resting);
    }
    assert_eq!(frame(resting), Some(1.0), "open and settled");
    for _ in 0..200 {
        frame(ViewportId::ROOT);
    }
    for _ in 0..4 {
        assert_eq!(frame(resting), Some(1.0), "it did not appear anew");
    }
}

/// How opaque the text `words` is painted, or `None` where it is not.
fn opacity_of(shapes: &[ClippedShape], words: &str) -> Option<f32> {
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "egui's shapes: only the named ones hold text, and epaint adds more"
    )]
    fn walk(shape: &Shape, words: &str) -> Option<f32> {
        match shape {
            Shape::Text(text) if text.galley.text() == words => Some(text.opacity_factor),
            Shape::Vec(shapes) => shapes.iter().find_map(|shape| walk(shape, words)),
            _ => None,
        }
    }
    shapes
        .iter()
        .find_map(|clipped| walk(&clipped.shape, words))
}
