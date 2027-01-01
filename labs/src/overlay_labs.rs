//! The overlay labs: disclosures, popovers, hover cards, dialogs, drawers, toasts, loading overlays
//! and tours.

use egui::{RichText, Ui};
use rusty_components::{
    Accordion, Badge, Button, Checkbox, ConfirmDialog, ConfirmOutcome, Dialog, DialogAction,
    DialogActionKind, DialogSize, Disclosure, Drawer, DrawerSize, Edge, Glyph, HoverCard,
    IndicatorPosition, LeaveCheck, LeaveDecision, Link, LoadingCard, LoadingPresentation,
    LoadingRegion, Placement, PlacementAlign, Popover, SegmentedChoice, Side, Size, Switch,
    TextField, Theme, ToastContent, ToastOptions, ToastQueue, ToastRegion, Tone, Tour, TourStep,
    TourTarget, UnsavedChangesGuard, UnsavedEditor, Variant, context_menu, theme::Weight,
};

use crate::section::{Later, caption, cycled, log, row, section};

/// What the overlay samples keep between frames.
#[derive(Debug)]
pub struct OverlayState {
    expanded: bool,
    accordion: Vec<String>,
    accordion_multiple: bool,
    notifications: bool,
    popover_open: bool,
    dialog_open: bool,
    dialog_size: usize,
    form_dialog: bool,
    profile_name: String,
    saving: Later<()>,
    sheet_open: bool,
    draft_open: bool,
    draft: String,
    non_modal_open: bool,
    confirm_open: bool,
    confirm_tone: Tone,
    news_open: bool,
    unsaved_dirty: [bool; 2],
    drawer_open: bool,
    drawer_side: usize,
    drawer_size: usize,
    queue: ToastQueue,
    pending_toast: Later<rusty_components::ToastKey>,
    loading: bool,
    loading_started: f64,
    scrim: bool,
    tour_open: bool,
    tour_step: usize,
    tour_non_modal: bool,
}

impl Default for OverlayState {
    fn default() -> Self {
        Self {
            expanded: true,
            accordion: vec!["shipping".to_owned()],
            accordion_multiple: false,
            notifications: true,
            popover_open: true,
            dialog_open: false,
            dialog_size: 1,
            form_dialog: false,
            draft_open: false,
            draft: String::new(),
            profile_name: "Ada Finch".to_owned(),
            saving: Later::default(),
            sheet_open: false,
            non_modal_open: false,
            confirm_open: false,
            confirm_tone: Tone::Danger,
            news_open: false,
            unsaved_dirty: [true, false],
            drawer_open: false,
            drawer_side: 1,
            drawer_size: 1,
            queue: ToastQueue::new().max_visible(4),
            pending_toast: Later::default(),
            loading: true,
            loading_started: 0.0,
            scrim: false,
            tour_open: false,
            tour_step: 0,
            tour_non_modal: false,
        }
    }
}

fn text(ui: &mut Ui, text: &str) {
    let theme = Theme::of(ui);
    ui.add(
        egui::Label::new(
            RichText::new(text)
                .font(theme.font(theme.tokens.font_size, Weight::Regular))
                .color(theme.text()),
        )
        .wrap(),
    );
}

/// Disclosures and accordions.
pub fn disclosure(ui: &mut Ui, state: &mut OverlayState) {
    section(
        ui,
        "Disclosure",
        "A heading whose trigger shows or hides a panel. The indicator sits before the title or after it.",
        |ui| {
            ui.set_max_width(520.0);
            let response = Disclosure::new("details", "Release details")
                .expanded(&mut state.expanded)
                .show(ui, |ui| {
                    text(
                        ui,
                        "Version 2.4 adds offline drafts, faster search and a new export dialog.",
                    );
                });
            if response.changed {
                log(
                    ui,
                    format!("Release details expanded: {}", response.expanded),
                );
            }
            Disclosure::new("end", "Indicator at the end")
                .indicator_position(IndicatorPosition::End)
                .show(ui, |ui| {
                    text(
                        ui,
                        "An end indicator points down while collapsed and up while expanded.",
                    );
                });
            Disclosure::new("disabled", "Disabled disclosure")
                .enabled(false)
                .show(ui, |ui| text(ui, "Never shown."));
            Disclosure::new("actions", "With actions beside the trigger")
                .default_expanded(true)
                .actions(|ui| {
                    let _ = ui.add(Badge::new("3 new").tone(Tone::Info));
                    let _ = ui.add(
                        Button::icon(Glyph::EllipsisHorizontal, "More actions")
                            .variant(Variant::Ghost)
                            .size(Size::Sm),
                    );
                })
                .show(ui, |ui| {
                    text(
                        ui,
                        "The actions stay outside the trigger: pressing them never toggles it.",
                    );
                });
        },
    );
    section(
        ui,
        "Accordion",
        "One disclosure open at a time, or several. ArrowDown and ArrowUp move between the triggers.",
        |ui| {
            ui.set_max_width(520.0);
            let _ = ui.add(Switch::new(
                &mut state.accordion_multiple,
                "Several open at once",
            ));
            ui.add_space(8.0);
            let before = state.accordion.clone();
            Accordion::new("faq")
                .allows_multiple_expanded(state.accordion_multiple)
                .expanded_keys(&mut state.accordion)
                .show(ui, |group| {
                    group.item("shipping", "When does my order ship?", |ui| {
                        text(ui, "Orders placed before noon ship the same day.");
                    });
                    group.item("returns", "How do returns work?", |ui| {
                        text(ui, "Return any item within 30 days for a full refund.");
                    });
                    group.item_with(
                        "gift",
                        "Can I send a gift?",
                        |disclosure| disclosure.enabled(false),
                        |ui| text(ui, "Not yet."),
                    );
                    group.item("support", "How do I reach support?", |ui| {
                        text(
                            ui,
                            "Write to us from the help menu; we answer within a day.",
                        );
                    });
                });
            if before != state.accordion {
                let keys = state.accordion.join(", ");
                log(ui, format!("Accordion open: [{keys}]"));
            }
        },
    );
}

/// Popovers.
pub fn popover(ui: &mut Ui, state: &mut OverlayState) {
    section(
        ui,
        "Popover",
        "A dialog floating against its trigger. Escape or a press outside closes it and focus returns to the trigger.",
        |ui| {
            row(ui, |ui| {
                let trigger = ui.add(Button::new("Filters").start_glyph(Glyph::Funnel));
                let response = Popover::new("filters")
                    .title("Filters")
                    .show_close_button(true)
                    .show(&trigger, |ui, close| {
                        ui.set_min_width(240.0);
                        let _ = ui.add(Checkbox::new(&mut state.notifications, "Only unread"));
                        ui.add_space(8.0);
                        if ui
                            .add(
                                Button::new("Apply")
                                    .variant(Variant::Primary)
                                    .size(Size::Sm),
                            )
                            .clicked()
                        {
                            close.close();
                        }
                    });
                if let Some(reason) = response.closed {
                    log(ui, format!("Filters closed: {reason:?}"));
                }
                let trigger = ui.add(Button::new("With arrow"));
                let _ = Popover::new("arrow")
                    .show_arrow(true)
                    .label("Details")
                    .placement(Placement::TOP)
                    .show(&trigger, |ui, _| {
                        text(ui, "The arrow points at the trigger.");
                    });
                let trigger =
                    ui.add(Button::new("Matches the trigger width").variant(Variant::Outline));
                let _ = Popover::new("wide")
                    .match_trigger_width(true)
                    .label("Same width")
                    .show(&trigger, |ui, _| text(ui, "As wide as the trigger."));
            });
        },
    );
    section(
        ui,
        "Non-modal",
        "Leaves the page usable; it closes when focus leaves both it and its trigger. This one starts open.",
        |ui| {
            ui.add_space(4.0);
            row(ui, |ui| {
                let trigger = ui.add(
                    Button::new("Share")
                        .start_glyph(Glyph::Users)
                        .selected(state.popover_open),
                );
                let response = Popover::new("share")
                    .non_modal(true)
                    .title("Share this page")
                    .show_arrow(true)
                    .placement(Placement::new(Side::End).align(PlacementAlign::Start))
                    .show_open(
                        ui.ctx(),
                        &mut state.popover_open,
                        Some(&trigger),
                        trigger.rect,
                        |ui, _| {
                            ui.set_width(240.0);
                            caption(ui, "People with the link can view.");
                            ui.add_space(6.0);
                            let copy = ui.add(
                                Button::new("Copy link")
                                    .start_glyph(Glyph::Link)
                                    .size(Size::Sm),
                            );
                            // A press beside this menu closes it and leaves the popover.
                            context_menu(&copy, |menu| {
                                menu.item("Copy as Markdown");
                                menu.item("Copy as HTML");
                            });
                        },
                    );
                if let Some(reason) = response.closed {
                    log(ui, format!("Share closed: {reason:?}"));
                }
            });
            ui.add_space(120.0);
        },
    );
    crate::option_labs::popover(ui);
}

/// Hover cards.
pub fn hover_card(ui: &mut Ui, state: &OverlayState) {
    let _ = state;
    section(
        ui,
        "Hover card",
        "Opens 600 ms after the pointer rests on the trigger or keyboard focus reaches it; the pointer may move into it.",
        |ui| {
            row(ui, |ui| {
                let trigger = ui.add(Link::new("Ada Lovelace"));
                let _ = HoverCard::new("person")
                    .label("Ada Lovelace")
                    .show(&trigger, |ui| {
                        let theme = Theme::of(ui);
                        ui.label(
                            RichText::new("Ada Lovelace")
                                .font(theme.font(theme.tokens.font_size, Weight::Strong))
                                .color(theme.text()),
                        );
                        caption(ui, "Analyst · joined in 2021");
                        ui.add_space(6.0);
                        let _ = ui.add(Button::new("Send a message").size(Size::Sm));
                    });
                let trigger = ui.add(Link::new("Release notes"));
                let _ = HoverCard::new("notes")
                    .show_arrow(true)
                    .label("Release notes")
                    .show(&trigger, |ui| {
                        text(
                            ui,
                            "Version 2.4: offline drafts, faster search and a new export dialog.",
                        );
                    });
                let trigger = ui.add(Button::new("Hover me, then my neighbour"));
                let _ = HoverCard::new("first")
                    .placement(Placement::TOP)
                    .show(&trigger, |ui| {
                        text(ui, "Moving to a neighbour opens its card at once.");
                    });
                let trigger = ui.add(Button::new("Neighbour"));
                let _ = HoverCard::new("second")
                    .placement(Placement::TOP)
                    .show(&trigger, |ui| text(ui, "Only one card is open at a time."));
            });
            ui.add_space(140.0);
        },
    );
    crate::option_labs::hover_card(ui);
}

/// Dialogs, confirmations and the unsaved-changes guard.
pub fn dialog(ui: &mut Ui, state: &mut OverlayState) {
    let ctx = ui.ctx().clone();
    section(
        ui,
        "Dialog",
        "A blocking dialog: header, body and an action bar. Control+Enter runs the primary action.",
        |ui| {
            let names = DialogSize::ALL
                .iter()
                .enumerate()
                .map(|(index, size)| (index, size.name()));
            let _ = ui.add(SegmentedChoice::new(&mut state.dialog_size, names).size(Size::Sm));
            ui.add_space(8.0);
            row(ui, |ui| {
                if ui
                    .add(Button::new("Open dialog").variant(Variant::Primary))
                    .clicked()
                {
                    state.dialog_open = true;
                }
                if ui.add(Button::new("Edit profile")).clicked() {
                    state.form_dialog = true;
                }
                if ui.add(Button::new("Write a note")).clicked() {
                    state.draft_open = true;
                }
                if ui.add(Button::new("Open sheet")).clicked() {
                    state.sheet_open = true;
                }
                if ui.add(Button::new("Non-modal dialog")).clicked() {
                    state.non_modal_open = true;
                }
            });
        },
    );
    let size = *cycled(&DialogSize::ALL, state.dialog_size);
    let response = Dialog::new("invite")
        .title("Invite people")
        .description("They get an email with a link to this workspace.")
        .size(size)
        .show_close_button(true)
        .primary_action(DialogAction::new("Send invites"))
        .show(&ctx, &mut state.dialog_open, |ui, _| {
            text(
                ui,
                "Invitations expire after seven days. You can resend them from the members page.",
            );
            ui.add_space(8.0);
            let _ = ui.add(Checkbox::new(
                &mut state.notifications,
                "Notify me when they join",
            ));
        });
    if response.action == Some(DialogActionKind::Primary) {
        state.dialog_open = false;
        log(ui, "Invites sent");
    }
    if let Some(reason) = response.closed {
        log(ui, format!("Invite dialog closed: {reason:?}"));
    }
    if state.saving.take(ui).is_some() {
        state.form_dialog = false;
        log(ui, "Profile saved");
    }
    let response = Dialog::new("profile")
        .title("Edit profile")
        .size(DialogSize::Sm)
        .outside_dismiss_disabled(true)
        .status("Changes apply to every workspace.")
        .submit_on_enter(true)
        .primary_action(DialogAction::new("Save").pending(state.saving.is_waiting()))
        .secondary_action(DialogAction::new("Preview"))
        .show(&ctx, &mut state.form_dialog, |ui, _| {
            TextField::new("Name", &mut state.profile_name).show(ui);
            ui.add_space(4.0);
            let _ = ui.add(Switch::new(
                &mut state.notifications,
                "Show my email to members",
            ));
            ui.add_space(4.0);
            caption(
                ui,
                "Enter in the name saves. Outside presses leave a form open; Save stays pending for a second.",
            );
        });
    match response.action {
        Some(DialogActionKind::Primary) => state.saving = Later::due_in(ui, 1.0, ()),
        Some(DialogActionKind::Secondary) => log(ui, "Preview"),
        _ => {}
    }
    let draft = Dialog::new("note")
        .title("Write a note")
        .size(DialogSize::Sm)
        .show_close_button(true)
        .draft(!state.draft.trim().is_empty())
        .primary_action(DialogAction::new("Add note").enabled(!state.draft.trim().is_empty()))
        .show(&ctx, &mut state.draft_open, |ui, _| {
            TextField::new("Note", &mut state.draft).show(ui);
            caption(
                ui,
                "With a text in it, Escape, Cancel and the close button ask before they discard it.",
            );
        });
    if draft.action == Some(DialogActionKind::Primary) {
        state.draft_open = false;
        log(ui, "Note added");
    }
    if !state.draft_open {
        state.draft.clear();
    }
    let _ = Dialog::new("sheet")
        .title("Filters")
        .sheet(Edge::End)
        .size(DialogSize::Sm)
        .show_close_button(true)
        .primary_action(DialogAction::new("Apply"))
        .show(&ctx, &mut state.sheet_open, |ui, _| {
            let _ = ui.add(Checkbox::new(&mut state.notifications, "Only unread"));
        });
    let _ = Dialog::new("non-modal")
        .title("Keyboard shortcuts")
        .non_modal(true)
        .show_close_button(true)
        .show(&ctx, &mut state.non_modal_open, |ui, _| {
            text(ui, "This dialog floats over a page it leaves usable.");
        });
    section(
        ui,
        "Confirmation",
        "A decision: focus starts on Cancel, the safe choice. Danger makes the confirm action destructive.",
        |ui| {
            row(ui, |ui| {
                if ui
                    .add(Button::new("Delete project").variant(Variant::Destructive))
                    .clicked()
                {
                    state.confirm_tone = Tone::Danger;
                    state.confirm_open = true;
                }
                if ui.add(Button::new("Archive project")).clicked() {
                    state.confirm_tone = Tone::Neutral;
                    state.confirm_open = true;
                }
                if ui.add(Button::new("Show news")).clicked() {
                    state.news_open = true;
                }
            });
        },
    );
    let (title, message, label) = if state.confirm_tone == Tone::Danger {
        (
            "Delete this project?",
            "Its files and history are removed. This cannot be undone.",
            "Delete",
        )
    } else {
        (
            "Archive this project?",
            "Archived projects are read-only until restored.",
            "Archive",
        )
    };
    if let Some(outcome) = ConfirmDialog::new("confirm", title)
        .message(message)
        .tone(state.confirm_tone)
        .confirm_label(label)
        .show(&ctx, &mut state.confirm_open)
    {
        if outcome == ConfirmOutcome::Confirm {
            state.confirm_open = false;
        }
        log(ui, format!("Confirmation: {outcome:?}"));
    }
    if let Some(outcome) = ConfirmDialog::new("news", "Backups are on")
        .message("Your workspace is backed up every night.")
        .tone(Tone::Success)
        .confirm_label("Got it")
        .cancel_label(None::<String>)
        .show(&ctx, &mut state.news_open)
        && outcome == ConfirmOutcome::Confirm
    {
        state.news_open = false;
    }
    let guard = UnsavedChangesGuard::new("lab-guard");
    guard.register(
        &ctx,
        "notes",
        UnsavedEditor::new(state.unsaved_dirty[0], "Meeting notes"),
    );
    guard.register(
        &ctx,
        "budget",
        UnsavedEditor::new(state.unsaved_dirty[1], "Budget sheet").can_save(false),
    );
    section(
        ui,
        "Unsaved changes",
        "Leaving asks once: save, discard or stay. Save is offered only when every dirty editor can save.",
        |ui| {
            row(ui, |ui| {
                let _ = ui.add(Checkbox::new(
                    &mut state.unsaved_dirty[0],
                    "Meeting notes have changes",
                ));
                let _ = ui.add(Checkbox::new(
                    &mut state.unsaved_dirty[1],
                    "Budget sheet has changes (cannot save)",
                ));
            });
            ui.add_space(6.0);
            if ui.add(Button::new("Leave this page")).clicked()
                && guard.confirm_leave(ui.ctx()) == LeaveCheck::Clean
            {
                log(ui, "Left: nothing was dirty");
            }
        },
    );
    if let Some(decision) = guard.show(&ctx) {
        match &decision {
            LeaveDecision::Save(_) => {
                state.unsaved_dirty = [false, false];
                guard.finish_save(&ctx, Ok(()));
            }
            LeaveDecision::Discard(_) => state.unsaved_dirty = [false, false],
            LeaveDecision::Stay | LeaveDecision::Leave => {}
        }
        log(ui, format!("Leave: {decision:?}"));
    }
    crate::option_labs::dialog(ui);
}

/// Drawers.
pub fn drawer(ui: &mut Ui, state: &mut OverlayState) {
    let ctx = ui.ctx().clone();
    let sides = [Edge::Start, Edge::End, Edge::Top, Edge::Bottom];
    section(
        ui,
        "Drawer",
        "Slides in from an edge over a page it blocks. Drag it toward its edge to dismiss it.",
        |ui| {
            let names = sides
                .iter()
                .enumerate()
                .map(|(index, side)| (index, side.name()));
            let _ = ui.add(SegmentedChoice::new(&mut state.drawer_side, names).size(Size::Sm));
            ui.add_space(6.0);
            let extents = DrawerSize::ALL
                .iter()
                .enumerate()
                .map(|(index, size)| (index, size.name()));
            let _ = ui.add(SegmentedChoice::new(&mut state.drawer_size, extents).size(Size::Sm));
            ui.add_space(8.0);
            if ui
                .add(Button::new("Open drawer").variant(Variant::Primary))
                .clicked()
            {
                state.drawer_open = true;
            }
        },
    );
    let response = Drawer::new("details")
        .title("Order details")
        .side(*cycled(&sides, state.drawer_side))
        .size(*cycled(&DrawerSize::ALL, state.drawer_size))
        .show_close_button(true)
        .footer(|ui, close| {
            if ui
                .add(Button::new("Done").variant(Variant::Primary))
                .clicked()
            {
                close.close();
            }
            let _ = ui.add(Button::new("Print"));
        })
        .show(&ctx, &mut state.drawer_open, |ui, _| {
            for (label, value) in [
                ("Order", "#2041"),
                ("Placed", "12 March"),
                ("Items", "3"),
                ("Total", "84.20"),
            ] {
                ui.horizontal(|ui| {
                    caption(ui, label);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        text(ui, value);
                    });
                });
            }
            ui.add_space(8.0);
            let _ = ui.add(Checkbox::new(
                &mut state.notifications,
                "Email me when it ships",
            ));
        });
    if let Some(reason) = response.closed {
        log(ui, format!("Drawer closed: {reason:?}"));
    }
    crate::option_labs::drawer(ui);
}

/// Toasts.
pub fn toast(ui: &mut Ui, state: &mut OverlayState) {
    let ctx = ui.ctx().clone();
    if let Some(key) = state.pending_toast.take(ui) {
        state.queue.update(
            key,
            ToastContent::new("Upload finished")
                .description("3 files are ready.")
                .tone(Tone::Success),
            None,
        );
    }
    section(
        ui,
        "Toast region",
        "Toasts pile at the bottom end; hovering or focusing the pile spreads it and pauses every timer.",
        |ui| {
            row(ui, |ui| {
                for (label, tone) in [
                    ("Info", Tone::Info),
                    ("Success", Tone::Success),
                    ("Warning", Tone::Warning),
                    ("Danger", Tone::Danger),
                ] {
                    if ui.add(Button::new(label)).clicked() {
                        let content = ToastContent::new(format!("{label} toast"))
                            .description("Closes itself after five seconds.")
                            .tone(tone);
                        let content = if tone == Tone::Danger {
                            content.action("Retry")
                        } else {
                            content
                        };
                        state.queue.add(content, ToastOptions::default());
                    }
                }
                if ui
                    .add(Button::new("Pending, then done").variant(Variant::Primary))
                    .clicked()
                {
                    let key = state.queue.add(
                        ToastContent::new("Uploading 3 files").pending(true),
                        ToastOptions::default(),
                    );
                    state.pending_toast = Later::due_in(ui, 2.0, key);
                }
                if ui
                    .add(Button::new("Clear").variant(Variant::Ghost))
                    .clicked()
                {
                    state.queue.clear();
                }
            });
        },
    );
    let inset = crate::option_labs::toast(ui, &state.queue);
    let response = ToastRegion::new(&state.queue).end_inset(inset).show(&ctx);
    for key in response.actions {
        log(ui, format!("Toast action: {key:?}"));
    }
    for key in state.queue.take_closed() {
        log(ui, format!("Toast closed: {key:?}"));
    }
}

/// Loading cards, overlays and regions.
pub fn loading_overlay(ui: &mut Ui, state: &mut OverlayState) {
    let now = ui.input(|input| input.time);
    section(
        ui,
        "Loading card",
        "What is loading, how far it got and what it is doing now.",
        |ui| {
            ui.columns_const(|[left, right]| {
                let _ = left.add(LoadingCard::new().label("Loading the workspace"));
                let _ = right.add(
                    LoadingCard::new()
                        .label("Importing contacts")
                        .progress(0.64)
                        .description("Matching duplicates")
                        .hint("contacts-2024-final-export-with-notes.csv")
                        .step(2, 3),
                );
            });
        },
    );
    section(
        ui,
        "Loading region",
        "Blocks its content while loading: the content is disabled and busy, and the overlay covers it and blurs it.",
        |ui| {
            row(ui, |ui| {
                if ui.add(Switch::new(&mut state.loading, "Loading")).changed() && state.loading {
                    state.loading_started = now;
                }
                let _ = ui.add(Switch::new(&mut state.scrim, "Scrim only"));
            });
            ui.add_space(8.0);
            let presentation = if state.scrim {
                LoadingPresentation::Scrim
            } else {
                LoadingPresentation::Card
            };
            let ((), blocking) = LoadingRegion::new("report")
                .loading(state.loading)
                .presentation(presentation)
                .card(
                    LoadingCard::new()
                        .label("Refreshing the report")
                        .progress(((now - state.loading_started) as f32 / 8.0).fract())
                        .step(1, 4),
                )
                .show(ui, |ui| {
                    ui.set_min_height(220.0);
                    ui.set_width(ui.available_width());
                    text(ui, "Quarterly report");
                    ui.add_space(6.0);
                    for line in [
                        "Revenue grew 12% over the quarter.",
                        "Costs held steady.",
                        "Three new regions opened.",
                    ] {
                        caption(ui, line);
                    }
                    ui.add_space(8.0);
                    let _ = ui.add(Button::new("Download"));
                });
            if blocking {
                ui.ctx().request_repaint();
            }
        },
    );
    section(
        ui,
        "Loading region over busy content",
        "Up to 50 covered shapes are each blurred with 64 faint copies; more of them share 3,200, and each keeps at least 16, as the 240 texts here do.",
        |ui| {
            let _ = LoadingRegion::new("stock")
                .loading(state.loading)
                .presentation(LoadingPresentation::Card)
                .card(LoadingCard::new().label("Refreshing the stock list"))
                .show(ui, stock_list);
        },
    );
    crate::option_labs::loading_region(ui);
}

/// A dense list of captions: 240 painted texts, enough that each is blurred with the
/// fewest copies (RC-LOADING-2.4).
fn stock_list(ui: &mut Ui) {
    const NAMES: [&str; 6] = ["Basil", "Fennel", "Lavender", "Rosemary", "Sorrel", "Thyme"];
    const BEDS: [&str; 5] = [
        "South wall",
        "Greenhouse",
        "Cold frame",
        "Row four",
        "Orchard",
    ];
    let _ = egui::Grid::new("stock-list").num_columns(8).show(ui, |ui| {
        for line in 0..30_usize {
            caption(ui, cycled::<&str, _>(&NAMES, line * 5 + 1));
            caption(ui, cycled::<&str, _>(&BEDS, line * 3 + 2));
            caption(ui, &format!("Lot {}", 1204 + line * 13));
            caption(ui, &format!("{} trays", 17 * (line + 3)));
            caption(ui, &format!("{}.{} kg", line + 4, line % 10));
            caption(ui, &format!("{} %", (line * 37) % 100));
            caption(ui, &format!("Week {}", line % 52 + 1));
            caption(ui, &format!("{} plants", 12 * (line + 2)));
            ui.end_row();
        }
    });
}

/// Tours.
pub fn tour(ui: &mut Ui, state: &mut OverlayState) {
    let ctx = ui.ctx().clone();
    let mut targets = [egui::Id::NULL; 3];
    section(
        ui,
        "Tour",
        "Steps against elements of the page with a spotlight; Next, Back, Skip, and Finish on the last.",
        |ui| {
            row(ui, |ui| {
                if ui
                    .add(Button::new("Start the tour").variant(Variant::Primary))
                    .clicked()
                {
                    state.tour_open = true;
                    state.tour_step = 0;
                }
                let _ = ui.add(Switch::new(&mut state.tour_non_modal, "Non-modal"));
            });
            ui.add_space(16.0);
            row(ui, |ui| {
                targets[0] = ui
                    .add(Button::new("New document").start_glyph(Glyph::Plus))
                    .id;
                targets[1] = ui.add(Button::icon(Glyph::MagnifyingGlass, "Search")).id;
                targets[2] = ui.add(Button::new("Share").start_glyph(Glyph::Users)).id;
            });
            ui.add_space(160.0);
        },
    );
    let steps = [
        TourStep::new(
            "Create",
            "Start a new document from a blank page or a template.",
        )
        .target(TourTarget::Widget(targets[0])),
        TourStep::new("Search", "Find any document by its title or its text.")
            .target(TourTarget::Widget(targets[1]))
            .placement(Placement::new(Side::Bottom).align(PlacementAlign::Start)),
        TourStep::new("Share", "Invite people to view or edit.")
            .target(TourTarget::Widget(targets[2])),
        TourStep::new(
            "You are ready",
            "That is everything. Press Finish to start working.",
        ),
    ];
    let response = Tour::new("welcome", &steps)
        .non_modal(state.tour_non_modal)
        .show(&ctx, &mut state.tour_open, &mut state.tour_step);
    if let Some(step) = response.step_changed {
        log(ui, format!("Tour step {}", step + 1));
    }
    if response.finished {
        log(ui, "Tour finished");
    }
    if let Some(step) = response.skipped {
        log(ui, format!("Tour skipped at step {}", step + 1));
    }
}
