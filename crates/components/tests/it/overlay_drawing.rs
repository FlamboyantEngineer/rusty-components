//! What the overlays draw: tooltip, menu, hover card and popover panels and arrows, dialog
//! padding and scrolling, toasts, and the fades they open with.

use crate::drawing::{assert_draws_glyph, outline, painted_text, painted_texts};
use egui::{Color32, Event, Pos2, Rect, Role, Shape, vec2};
use egui_kittest::Harness;
use rusty_components::{
    Button, Dialog, DialogAction, Drawer, DropdownMenu, Glyph, HoverCard, Popover, ToastContent,
    ToastOptions, ToastQueue, ToastRegion, Tone, TooltipVariant, tooltip_with,
};
use rusty_theme::{Theme, Weight};

use super::support::Drive as _;

fn sized<S>(state: S, app: impl FnMut(&mut egui::Ui, &mut S) + 'static) -> Harness<'static, S> {
    let mut harness = Harness::builder()
        .with_size(vec2(900.0, 700.0))
        .with_step_dt(0.05)
        .build_ui_state(app, state);
    harness.run_steps(2);
    harness
}

/// The rectangles painted with `fill`, with their stroke, also inside a frame's shadow group.
fn frames_filled(
    shapes: &[egui::epaint::ClippedShape],
    fill: Color32,
) -> Vec<(Rect, egui::Stroke)> {
    fn walk(shape: &Shape, fill: Color32, found: &mut Vec<(Rect, egui::Stroke)>) {
        if let Shape::Vec(shapes) = shape {
            for shape in shapes {
                walk(shape, fill, found);
            }
        } else if let Shape::Rect(frame) = shape
            && frame.fill == fill
            && frame.blur_width <= 0.0
        {
            found.push((frame.rect, frame.stroke));
        }
    }
    let mut found = Vec::new();
    for clipped in shapes {
        walk(&clipped.shape, fill, &mut found);
    }
    found
}

/// The largest raised panel painted, and its stroke.
fn raised_panel<S>(harness: &Harness<'_, S>) -> (Rect, egui::Stroke) {
    let raised = Theme::of_ctx(&harness.ctx).raised();
    frames_filled(&harness.output().shapes, raised)
        .into_iter()
        .max_by(|(a, _), (b, _)| a.area().total_cmp(&b.area()))
        .unwrap_or((Rect::NOTHING, egui::Stroke::NONE))
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() <= 0.5
}

/// Within the panel's 1 px border: CSS counts padding inside the border, egui from the edge.
fn padded(a: f32, b: f32) -> bool {
    (a - b).abs() <= 1.0 + 0.01
}

// RC-TOOLTIP-1.2: the label tooltip draws medium canvas-colored text on the text color; the info
// variant is a raised bordered card in the text color.
#[test]
fn tooltip_variants_draw_their_colors() {
    for variant in [TooltipVariant::Label, TooltipVariant::Info] {
        let mut harness = sized((), move |ui, ()| {
            let save = ui.add(Button::new("Save"));
            let _tip = tooltip_with(save, "Saves the draft", variant);
        });
        rusty_theme::install_fonts(&harness.ctx);
        harness.press(egui::Key::Tab).run_steps(4);
        let theme = Theme::of_ctx(&harness.ctx);
        let text = painted_text(&harness, "Saves the draft");
        let shapes = &harness.output().shapes;
        match variant {
            TooltipVariant::Label => {
                assert_eq!(text.color, theme.canvas());
                assert_eq!(
                    text.format.font_id,
                    theme.font(theme.tokens.font_size_sm, Weight::Medium)
                );
                let panels = frames_filled(shapes, theme.text());
                assert!(
                    panels.iter().any(|(rect, _)| rect.contains_rect(text.rect)),
                    "on the text color: {panels:?}"
                );
            }
            TooltipVariant::Info => {
                assert_eq!(text.color, theme.text());
                let panels = frames_filled(shapes, theme.raised());
                assert!(
                    panels
                        .iter()
                        .any(|(rect, stroke)| rect.contains_rect(text.rect)
                            && stroke.color == theme.border()
                            && stroke.width > 0.0),
                    "a raised bordered card: {panels:?}"
                );
            }
        }
    }
}

// RC-MENU-1.1: a menu is a raised bordered frame with 4 px padding; its rows sit 1 px apart and
// take its width.
#[test]
fn menus_draw_a_padded_frame_of_full_rows() {
    let mut harness = sized((), |ui, ()| {
        let _menu = DropdownMenu::new("Edit").show(ui, |menu| {
            let _undo = menu.item("Undo");
            let _redo = menu.item("Redo the last change");
        });
    });
    harness.click(Role::Button, "Edit").run_steps(4);
    let theme = Theme::of_ctx(&harness.ctx);
    let (frame, stroke) = raised_panel(&harness);
    assert_eq!(stroke.color, theme.border());
    assert!((stroke.width - 1.0).abs() < 0.01);
    let undo = harness.rect_of(Role::MenuItem, "Undo");
    let redo = harness.rect_of(Role::MenuItem, "Redo the last change");
    assert!(
        near(redo.top() - undo.bottom(), 1.0),
        "1 px apart: {undo:?} {redo:?}"
    );
    assert!(near(undo.width(), redo.width()), "rows take one width");
    let inset = undo.left() - frame.left();
    assert!(
        (4.0..=5.0).contains(&inset) && near(frame.right() - undo.right(), inset),
        "4 px padding inside the border: {frame:?} {undo:?}"
    );
    assert!(near(undo.top() - frame.top(), inset), "{frame:?} {undo:?}");
}

fn hover_card(arrow: bool) -> Harness<'static, ()> {
    let mut harness = sized((), move |ui, ()| {
        ui.add_space(60.0);
        ui.horizontal(|ui| {
            ui.add_space(300.0);
            let trigger = ui.add(Button::new("Ana Lopez"));
            let _card = HoverCard::new("ana")
                .show_arrow(arrow)
                .show(&trigger, |ui| {
                    ui.label(
                        "Ana keeps the seed library, the tool shed rota and the long list of \
                     who borrowed which ladder.",
                    );
                });
        });
    });
    let at = harness.rect_of(Role::Button, "Ana Lopez").center();
    harness.event(Event::PointerMoved(at));
    harness.run_steps(20);
    harness
}

// RC-HOVER-CARD-2.1: the card is a raised bordered panel at most 300 px wide with 12 px padding.
#[test]
fn hover_cards_are_narrow_padded_panels() {
    let harness = hover_card(false);
    let theme = Theme::of_ctx(&harness.ctx);
    let (panel, stroke) = raised_panel(&harness);
    assert!(panel.width() <= 300.0 + 0.5, "{panel:?}");
    assert_eq!(stroke.color, theme.border());
    let text = painted_texts(&harness)
        .into_iter()
        .find(|painted| painted.text.starts_with("Ana keeps"))
        .map_or(Rect::NOTHING, |painted| painted.rect);
    let inset = text.left() - panel.left();
    assert!((12.0..=13.0).contains(&inset), "12 px padding: {inset}");
    assert!(near(text.top() - panel.top(), inset), "{panel:?} {text:?}");
}

/// The lines painted in `color` meeting at a point: an arrow's two edges.
fn arrow_tip<S>(harness: &Harness<'_, S>, color: Color32) -> Option<(Pos2, [Pos2; 2])> {
    let edges: Vec<[Pos2; 2]> = harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| {
            if let Shape::LineSegment { points, stroke } = &clipped.shape
                && stroke.color == color
            {
                Some(*points)
            } else {
                None
            }
        })
        .collect();
    edges.windows(2).find_map(|pair| {
        let [[a, tip], [tip_again, b]] = [pair[0], pair[1]];
        (tip == tip_again).then_some((tip, [a, b]))
    })
}

// RC-HOVER-CARD-2.2, RC-OVERLAY-1.2: the card sits 8 px under its trigger; its arrow is a 45°
// point of the panel's border on the facing edge, aimed at the trigger's centre.
#[test]
fn hover_cards_sit_under_their_trigger_with_an_arrow() {
    let plain = hover_card(false);
    let trigger = plain.rect_of(Role::Button, "Ana Lopez");
    let (panel, _) = raised_panel(&plain);
    assert!(
        near(panel.top() - trigger.bottom(), 8.0),
        "{panel:?} under {trigger:?}"
    );
    let harness = hover_card(true);
    let theme = Theme::of_ctx(&harness.ctx);
    let (panel, _) = raised_panel(&harness);
    // `POPOVER_ARROW_OFFSET`: with an arrow the panel sits 7 px away, the tip meeting the trigger.
    assert!(near(panel.top() - trigger.bottom(), 7.0), "{panel:?}");
    let Some((tip, [a, b])) = arrow_tip(&harness, theme.border()) else {
        panic!("an arrow");
    };
    assert!(
        near(tip.x, trigger.center().x),
        "aimed at the centre: {tip:?}"
    );
    assert!(tip.y < panel.top() && near(a.y, panel.top()) && near(b.y, panel.top()));
    let rise = panel.top() - tip.y;
    assert!(
        near((tip.x - a.x).abs(), rise) && near((b.x - tip.x).abs(), rise),
        "45°"
    );
}

// RC-POPOVER-1.4, RC-OVERLAY-1.2: a popover's arrow points at its trigger, filled with the panel's
// color, and stays clear of the rounded corners.
#[test]
fn popover_arrows_point_at_the_trigger_clear_of_corners() {
    let mut harness = sized((), |ui, ()| {
        let trigger = ui.add(Button::new("F"));
        let _popover = Popover::new("filters")
            .title("Filter results")
            .placement(
                rusty_components::Placement::BOTTOM.align(rusty_components::PlacementAlign::Start),
            )
            .show_arrow(true)
            .show(&trigger, |ui, _| {
                ui.label("Pick the columns to show in the table below.");
            });
    });
    harness.click(Role::Button, "F").run_steps(6);
    let theme = Theme::of_ctx(&harness.ctx);
    let (panel, _) = raised_panel(&harness);
    let trigger = harness.rect_of(Role::Button, "F");
    let Some((tip, [a, _])) = arrow_tip(&harness, theme.border()) else {
        panic!("an arrow");
    };
    let rise = panel.top() - tip.y;
    let clear = panel.left() + theme.tokens.radius_lg + rise;
    assert!(
        near(tip.x, trigger.center().x.max(clear)),
        "{tip:?}, trigger {trigger:?}, panel {panel:?}"
    );
    assert!(
        a.x >= panel.left() + theme.tokens.radius_lg - 0.5,
        "clear of the corner"
    );
    let filled = harness.output().shapes.iter().any(|clipped| {
        if let Shape::Path(path) = &clipped.shape {
            path.fill == theme.raised() && path.points.contains(&tip)
        } else {
            false
        }
    });
    assert!(filled, "the arrow takes the panel's fill");
}

#[derive(Default)]
struct Invite {
    open: bool,
    rows: usize,
    column: bool,
}

fn invite_harness(rows: usize, column: bool) -> Harness<'static, Invite> {
    let mut harness = sized(
        Invite {
            open: true,
            rows,
            column,
        },
        |ui, invite: &mut Invite| {
            let rows = invite.rows;
            let mut dialog = Dialog::new("invite")
                .title("Invite people")
                .primary_action(DialogAction::new("Send invites"));
            if invite.column {
                dialog = dialog.body_layout(rusty_components::BodyLayout::Column);
            }
            let _shown = dialog.show(ui.ctx(), &mut invite.open, move |ui, _| {
                let _note = ui.add(Button::new("Add a note"));
                for row in 0..rows {
                    ui.label(format!("Guest {row}"));
                }
            });
        },
    );
    harness.run_steps(6);
    harness
}

// RC-DIALOG-1.2: the header pads 16 px over a large strong title; the body starts 4 px under the
// header; the footer pads 12 px 16 px under a border, actions 72 px wide or more, 8 px apart, at
// the end.
#[test]
fn dialogs_pad_their_header_body_and_footer() {
    let harness = invite_harness(0, false);
    let theme = Theme::of_ctx(&harness.ctx);
    let tokens = theme.tokens;
    let (panel, _) = raised_panel(&harness);
    let title = painted_text(&harness, "Invite people");
    assert!(
        padded(title.rect.left() - panel.left(), 16.5),
        "{panel:?} {:?}",
        title.rect
    );
    assert!(
        padded(title.rect.top() - panel.top(), 16.5),
        "{panel:?} {:?}",
        title.rect
    );
    assert_eq!(
        title.format.font_id,
        theme.font(tokens.font_size_lg, Weight::Strong)
    );
    let note = harness.rect_of(Role::Button, "Add a note");
    assert!(
        near(note.top() - title.rect.bottom(), 8.0 + 4.0),
        "the body under the header: {note:?}"
    );
    assert!(near(note.left() - panel.left(), 16.0));
    let send = harness.rect_of(Role::Button, "Send invites");
    let cancel = harness.rect_of(Role::Button, "Cancel");
    assert!(
        near(panel.right() - send.right(), 16.0),
        "at the end: {send:?}"
    );
    assert!(near(send.left() - cancel.right(), 8.0), "8 px apart");
    assert!(cancel.width() >= 72.0 - 0.01 && send.width() >= 72.0 - 0.01);
    assert!(
        near(panel.bottom() - send.bottom(), 12.0),
        "{panel:?} {send:?}"
    );
    let border = theme.border();
    let rule = harness.output().shapes.iter().find_map(|clipped| {
        if let Shape::LineSegment { points, stroke } = &clipped.shape
            && stroke.color == border
            && near(points[0].y, points[1].y)
            && points[0].y > note.bottom()
        {
            Some(points[0].y)
        } else {
            None
        }
    });
    assert!(
        rule.is_some_and(|y| near(send.top() - y, 12.0)),
        "a border 12 px over the actions: {rule:?} {send:?}"
    );
}

// RC-DIALOG-1.3: a body too tall for the screen scrolls while the header and footer stay; the
// column layout spaces its fields 12 px apart.
#[test]
fn tall_dialog_bodies_scroll_between_header_and_footer() {
    let harness = invite_harness(80, false);
    let (panel, _) = raised_panel(&harness);
    assert!(panel.height() <= 700.0 - 32.0 + 0.5, "{panel:?}");
    let title = painted_text(&harness, "Invite people").rect;
    let send = harness.rect_of(Role::Button, "Send invites");
    assert!(
        panel.contains_rect(title) && panel.contains_rect(send),
        "both in view"
    );
    let last = painted_texts(&harness)
        .into_iter()
        .any(|painted| painted.text == "Guest 79");
    assert!(!last, "the end of the body is scrolled away");
    let column = invite_harness(2, true);
    let first = column.rect_of_label("Guest 0");
    let second = column.rect_of_label("Guest 1");
    assert!(
        near(second.top() - first.bottom(), 12.0),
        "{first:?} {second:?}"
    );
}

/// The alpha of the painted `text`, if it is painted.
fn alpha_of<S>(harness: &Harness<'_, S>, text: &str) -> Option<u8> {
    painted_texts(harness)
        .into_iter()
        .find(|painted| painted.text == text)
        .map(|painted| painted.color.a())
}

/// Turns motion back on: the theme's durations.
fn with_motion<S>(harness: &Harness<'_, S>) {
    let fast = Theme::of_ctx(&harness.ctx).tokens.duration_fast;
    harness
        .ctx
        .all_styles_mut(|style| style.animation_time = fast);
}

// RC-OVERLAY-1.3: an opening popover and dialog fade in over the fast duration.
#[test]
fn opening_overlays_fade_in() {
    let mut harness = Harness::builder()
        .with_size(vec2(900.0, 700.0))
        .with_step_dt(0.02)
        .build_ui_state(
            |ui, open: &mut bool| {
                let trigger = ui.add(Button::new("Filters"));
                let _popover =
                    Popover::new("filters")
                        .title("Filter results")
                        .show(&trigger, |ui, _| {
                            ui.label("Columns");
                        });
                let _dialog =
                    Dialog::new("invite")
                        .title("Invite people")
                        .show(ui.ctx(), open, |ui, _| {
                            ui.label("Guests");
                        });
            },
            false,
        );
    with_motion(&harness);
    harness.run_steps(2);
    for (open, text) in [(true, "Filter results"), (false, "Invite people")] {
        if open {
            harness.click(Role::Button, "Filters");
        } else {
            harness.press(egui::Key::Escape).run_steps(10);
            *harness.state_mut() = true;
        }
        let mut alphas = Vec::new();
        for _ in 0..20 {
            harness.step();
            alphas.extend(alpha_of(&harness, text));
        }
        assert!(
            alphas.first().is_some_and(|alpha| *alpha < 255),
            "{text} starts faded: {alphas:?}"
        );
        // Opaque once the fast duration, 100 ms or five passes, is over.
        assert_eq!(alphas.get(6), Some(&255), "{text}: {alphas:?}");
    }
}

fn toast_harness(queue: &ToastQueue) -> Harness<'static, ()> {
    let shown = queue.clone();
    let mut harness = Harness::builder()
        .with_size(vec2(900.0, 700.0))
        .with_step_dt(0.02)
        .build_ui_state(
            move |ui, ()| {
                let _toasts = ToastRegion::new(&shown).show(ui.ctx());
            },
            (),
        );
    harness.run_steps(2);
    harness
}

// RC-TOAST-3.1: a toast is a card tinted by its tone with the tone's glyph, title, description, a
// tertiary action and a ghost dismiss button, padded 10 px 10 px 10 px 12 px with 8 px gaps.
#[test]
fn toasts_draw_a_tinted_card() {
    let queue = ToastQueue::new();
    let _key = queue.add(
        ToastContent::new("Saved")
            .description("The draft is safe.")
            .tone(Tone::Success)
            .action("Undo"),
        ToastOptions::default(),
    );
    let mut harness = toast_harness(&queue);
    harness.run_steps(20);
    let theme = Theme::of_ctx(&harness.ctx);
    let tokens = theme.tokens;
    let tone = Tone::Success.color(&theme);
    let fill = Theme::mix(theme.raised(), tone, tokens.tint_subtle);
    let border = Theme::mix(theme.border(), tone, tokens.tint_border);
    let cards = frames_filled(&harness.output().shapes, fill);
    let [(card, stroke)] = cards.as_slice() else {
        panic!("one tinted card: {cards:?}");
    };
    assert_eq!(stroke.color, border);
    let icon = tokens.icon_size_lg;
    let inside: Vec<egui::epaint::ClippedShape> = harness
        .output()
        .shapes
        .iter()
        .filter(|clipped| card.contains_rect(clipped.shape.visual_bounding_rect()))
        .cloned()
        .collect();
    assert_draws_glyph(
        &outline(&inside, tone),
        Glyph::CheckCircle,
        icon,
        tone,
        "toast",
    );
    let title = painted_text(&harness, "Saved").rect;
    assert!(
        near(title.left() - card.left(), 1.0 + 12.0 + icon + 8.0),
        "{card:?} {title:?}"
    );
    let dismiss = harness.rect_of(Role::Button, "Dismiss");
    let undo = harness.rect_of(Role::Button, "Undo");
    assert!(
        near(card.right() - dismiss.right(), 1.0 + 10.0),
        "{card:?} {dismiss:?}"
    );
    assert!(near(dismiss.left() - undo.right(), 8.0), "8 px apart");
    let description = painted_text(&harness, "The draft is safe.").rect;
    let text_middle = f32::midpoint(title.top(), description.bottom());
    assert!(
        near(dismiss.center().y, text_middle) && near(undo.center().y, text_middle),
        "centred on the text: {dismiss:?} by {title:?} {description:?}"
    );
    assert!(
        near(title.top() - card.top(), 1.0 + 10.0),
        "{card:?} {title:?}"
    );
    assert_eq!(
        painted_text(&harness, "Undo").color,
        theme.accent_ink(),
        "tertiary"
    );
}

// RC-TOAST-1.6: a new toast fades in from 12 px below; a closing one fades out.
#[test]
fn toasts_fade_in_from_below_and_out() {
    let queue = ToastQueue::new();
    let mut harness = toast_harness(&queue);
    with_motion(&harness);
    let theme = Theme::of_ctx(&harness.ctx);
    let key = queue.add(ToastContent::new("Saved"), ToastOptions::default());
    let mut seen: Vec<(u8, f32)> = Vec::new();
    for _ in 0..20 {
        harness.step();
        if let Some(painted) = painted_texts(&harness)
            .into_iter()
            .find(|painted| painted.text == "Saved")
        {
            seen.push((painted.color.a(), painted.rect.top()));
        }
    }
    let (Some(first), Some(last)) = (seen.first().copied(), seen.last().copied()) else {
        panic!("the toast painted: {seen:?}");
    };
    assert!(first.0 < 255, "faded at first: {seen:?}");
    assert!(
        first.1 > last.1 && first.1 - last.1 <= 12.0 + 0.5,
        "rises: {seen:?}"
    );
    assert_eq!(last.0, 255, "{seen:?}");
    let steps = (theme.tokens.duration / 0.02).ceil() as usize;
    assert!(
        seen.get(steps + 1).is_some_and(|(alpha, _)| *alpha == 255),
        "in over the theme's duration: {seen:?}"
    );
    queue.close(key);
    harness.step();
    harness.step();
    let closing = alpha_of(&harness, "Saved");
    assert!(
        closing.is_some_and(|alpha| alpha < 255),
        "a closing toast fades: {closing:?}"
    );
    harness.run_steps(30);
    assert_eq!(alpha_of(&harness, "Saved"), None, "and leaves");
}

// RC-DRAWER-1.4: the panel's inner side has a border; the header pads 16 px 16 px 8 px, the body
// 8 px 16 px 16 px, the footer 12 px 16 px under a border.
#[test]
fn drawers_pad_their_header_body_and_footer() {
    let mut harness = sized(true, |ui, open: &mut bool| {
        let _shown = Drawer::new("details")
            .title("Details")
            .show_close_button(true)
            .footer(|ui, _| drop(ui.add(Button::new("Save"))))
            .show(ui.ctx(), open, |ui, _| drop(ui.add(Button::new("Inside"))));
    });
    harness.run_steps(20);
    let theme = Theme::of_ctx(&harness.ctx);
    let (panel, _) = raised_panel(&harness);
    let border = theme.border();
    let lines: Vec<[Pos2; 2]> = harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| {
            if let Shape::LineSegment { points, stroke } = &clipped.shape
                && stroke.color == border
            {
                Some(*points)
            } else {
                None
            }
        })
        .collect();
    assert!(
        lines
            .iter()
            .any(|[a, b]| near(a.x, panel.left()) && near(b.x, panel.left())),
        "the inner (start) side has a border: {lines:?} {panel:?}"
    );
    let title = painted_text(&harness, "Details").rect;
    let close = harness.rect_of(Role::Button, "Close");
    assert!(
        near(title.left() - panel.left(), 16.0),
        "{title:?} {panel:?}"
    );
    assert!(near(panel.right() - close.right(), 16.0), "{close:?}");
    assert!(near(close.top() - panel.top(), 16.0), "{close:?}");
    let inside = harness.rect_of(Role::Button, "Inside");
    assert!(near(inside.left() - panel.left(), 16.0), "{inside:?}");
    let header = title.bottom().max(close.bottom());
    assert!(
        near(inside.top() - header, 8.0 + 8.0),
        "the header's 8 and the body's 8: {inside:?} {title:?} {close:?}"
    );
    let save = harness.rect_of(Role::Button, "Save");
    assert!(near(panel.right() - save.right(), 16.0), "{save:?}");
    assert!(near(panel.bottom() - save.bottom(), 12.0), "{save:?}");
    assert!(
        lines.iter().any(|[a, b]| near(a.y, b.y)
            && near(save.top() - a.y, 12.0)
            && near(a.x.min(b.x), panel.left())),
        "a border 12 px over the footer: {lines:?} {save:?}"
    );
}

// RC-DIALOG-1.2: the header's actions keep the control height the page has: a separator between
// two of them shows, and egui's own buttons are as tall as in the body.
#[test]
fn a_dialog_header_keeps_the_height_of_its_actions() {
    let mut harness = sized(true, |ui, open| {
        let _ = Dialog::new("Report")
            .header_actions(|ui| {
                ui.add(egui::Button::new("Print"));
                ui.add(rusty_components::Separator::vertical());
                ui.add(egui::Button::new("Share"));
            })
            .show(ui.ctx(), open, |ui, _| {
                ui.add(egui::Button::new("Inside"));
            });
    });
    harness.run_steps(12);
    let theme = Theme::of_ctx(&harness.ctx);
    let print = harness.rect_of(Role::Button, "Print");
    let share = harness.rect_of(Role::Button, "Share");
    let inside = harness.rect_of(Role::Button, "Inside");
    assert!(
        near(print.height(), inside.height()),
        "{print:?} {inside:?}"
    );
    let between = share.right()..print.left();
    let shapes = &harness.output().shapes;
    let lines: Vec<Rect> = crate::drawing::painted_rects(shapes)
        .into_iter()
        .filter(|rect| rect.fill == theme.border())
        .map(|rect| rect.rect)
        .chain(shapes.iter().filter_map(|clipped| {
            if let Shape::LineSegment { points, stroke } = &clipped.shape
                && stroke.color == theme.border()
            {
                Some(Rect::from_two_pos(points[0], points[1]))
            } else {
                None
            }
        }))
        .filter(|line| between.contains(&line.center().x) && line.width() < 2.0)
        .collect();
    assert_eq!(lines.len(), 1, "{lines:?} between {share:?} and {print:?}");
    assert!(lines[0].height() > 10.0, "{lines:?}");
}

// RC-DRAWER-1.4: a body scrolled to its end keeps 16 px under what it holds.
#[test]
fn a_scrolled_drawer_keeps_its_foot() {
    let mut harness = sized(true, |ui, open: &mut bool| {
        let _shown = Drawer::new("long")
            .title("Long")
            .show(ui.ctx(), open, |ui, _| {
                for row in 0..60 {
                    ui.label(format!("Row {row}"));
                }
                drop(ui.add(Button::new("Last")));
            });
    });
    harness.run_steps(10);
    let (panel, _) = raised_panel(&harness);
    harness.hover_at(panel.center());
    for _ in 0..6 {
        harness.event(super::support::wheel_event(vec2(0.0, -2000.0)));
        harness.run_steps(10);
    }
    let last = harness.rect_of(Role::Button, "Last");
    let foot = panel.bottom() - last.bottom();
    assert!((foot - 16.0).abs() < 1.5, "{foot}: {last:?} {panel:?}");
}
