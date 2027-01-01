//! The display labs: markers, skeletons, labels, meta lines, bubbles, messages, expand toggles,
//! copy buttons, save statuses, inline errors, banners, empty states and section headers.

use egui::Ui;
use rusty_components::{
    Badge, Banner, Bubble, BubbleVariant, Button, CopyButton, EmptyState, EmptyVariant,
    ExpandToggle, FeedbackAction, Glyph, InlineError, Label, LabelStyle, Marker, MarkerVariant,
    Message, MessageAlign, MetaItem, MetaLine, ReactionSide, SavePhase, SaveStatus, Section,
    SectionHeader, SegmentedChoice, Size, Skeleton, SkeletonShape, SkeletonText, Switch, Tone,
    Variant, bubble_group, format_meta_line, message_group,
};

use crate::section::{caption, log, row, section};

/// What the display samples keep between frames.
#[derive(Debug)]
pub struct DisplayState {
    loading: bool,
    animated: bool,
    rows: [bool; 3],
    pending_row: bool,
    phase: SavePhase,
    fade_saved: bool,
    banners: [bool; 5],
    empty_variant: u8,
}

impl Default for DisplayState {
    fn default() -> Self {
        Self {
            loading: true,
            animated: true,
            rows: [true, false, false],
            pending_row: false,
            phase: SavePhase::Saved,
            fade_saved: false,
            banners: [true; 5],
            empty_variant: 0,
        }
    }
}

/// Markers in each variant, with and without a glyph.
pub fn marker(ui: &mut Ui) {
    section(
        ui,
        "Variants",
        "A plain line, rules on both sides of a centred label, or a rule beneath.",
        |ui| {
            for variant in MarkerVariant::ALL {
                caption(ui, variant.name());
                ui.add(Marker::new("Yesterday").variant(variant));
                ui.add_space(8.0);
            }
        },
    );
    section(
        ui,
        "With a glyph",
        "A decorative glyph before the text.",
        |ui| {
            ui.add(Marker::new("New messages").glyph(Glyph::Bell));
            ui.add_space(8.0);
            ui.add(
                Marker::new("Pinned")
                    .glyph(Glyph::Star)
                    .variant(MarkerVariant::Separator),
            );
        },
    );
}

/// Placeholder blocks and text, and content behind a skeleton while it loads.
pub fn skeleton(ui: &mut Ui, state: &mut DisplayState) {
    row(ui, |ui| {
        ui.add(Switch::new(&mut state.loading, "Loading"));
        ui.add(Switch::new(&mut state.animated, "Animated"));
    });
    let animated = state.animated;
    section(
        ui,
        "Shapes",
        "A rectangle across its container, a line of text and a 40 pixel circle.",
        |ui| {
            ui.add(Skeleton::new().animated(animated));
            ui.add(
                Skeleton::new()
                    .shape(SkeletonShape::Text)
                    .animated(animated),
            );
            ui.add(
                Skeleton::new()
                    .shape(SkeletonShape::Circle)
                    .animated(animated),
            );
        },
    );
    section(
        ui,
        "Text",
        "Lines of text placeholders; the last of several is shortened.",
        |ui| {
            ui.add(SkeletonText::new(3).animated(animated));
        },
    );
    let loading = state.loading;
    section(
        ui,
        "Around content",
        "The content keeps its layout but is hidden and inert until it loads.",
        |ui| {
            row(ui, |ui| {
                Skeleton::new()
                    .shape(SkeletonShape::Circle)
                    .loading(loading)
                    .animated(animated)
                    .show(ui, |ui| {
                        ui.add(Badge::new("AL").tone(Tone::Info));
                    });
                Skeleton::new()
                    .loading(loading)
                    .animated(animated)
                    .show(ui, |ui| {
                        ui.label("Quarterly summary, updated an hour ago");
                    });
                Skeleton::new()
                    .loading(loading)
                    .animated(animated)
                    .show(ui, |ui| {
                        if ui.add(Button::new("Open report")).clicked() {
                            log(ui, "Clicked Open report");
                        }
                    });
            });
        },
    );
}

/// Labels: glyph and text pairs at each size, cut and glyph-only labels.
pub fn label(ui: &mut Ui) {
    section(
        ui,
        "Sizes",
        "sm, md and lg: 12/4, 16/8 and 20/12 pixel glyph and gap pairs.",
        |ui| {
            row(ui, |ui| {
                for size in [Size::Sm, Size::Md, Size::Lg] {
                    ui.add(
                        Label::new(format!("Shared {}", size.name()))
                            .glyph(Glyph::Users)
                            .size(size),
                    );
                }
            });
        },
    );
    section(
        ui,
        "Truncated",
        "Cut with an ellipsis in a narrow column; the full text shows in a tooltip.",
        |ui| {
            ui.allocate_ui(egui::vec2(180.0, 24.0), |ui| {
                ui.add(
                    Label::new("Annual planning notes and decisions")
                        .glyph(Glyph::Document)
                        .truncate(true),
                );
            });
        },
    );
    section(
        ui,
        "With a spinner",
        "While work runs a spinner turns in the glyph's place; the label then reads as a busy status.",
        |ui| {
            row(ui, |ui| {
                for size in [Size::Sm, Size::Md, Size::Lg] {
                    ui.add(
                        Label::new(format!("Searching {}", size.name()))
                            .spinner(true)
                            .size(size),
                    );
                }
            });
        },
    );
    section(
        ui,
        "Styles, wrapped and selectable",
        "Body, muted, strong, code and overline text, then news in the color of its tone; the texts wrap in the column and can be selected and copied.",
        |ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(240.0, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    for style in LabelStyle::ALL {
                        let text =
                            format!("The {} style, over as many lines as it needs", style.name());
                        ui.add(Label::new(text).style(style).wrap(true).selectable(true));
                    }
                    for tone in Tone::ALL {
                        ui.add(Label::new(format!("News of the {} tone", tone.name())).tone(tone));
                    }
                    ui.add(
                        Label::new("A muted text stays beside its glyph on every line")
                            .style(LabelStyle::Muted)
                            .glyph(Glyph::InformationCircle)
                            .size(Size::Sm)
                            .wrap(true),
                    );
                },
            );
        },
    );
    section(
        ui,
        "Glyph only",
        "The text is hidden but still names the label.",
        |ui| {
            row(ui, |ui| {
                ui.add(Label::new("Starred").glyph(Glyph::Star).hide_label(true));
                ui.add(
                    Label::new("Locked")
                        .glyph(Glyph::LockClosed)
                        .hide_label(true),
                );
            });
        },
    );
}

/// Meta lines with text and label entries, and their text form.
pub fn meta_line(ui: &mut Ui) {
    section(
        ui,
        "Entries",
        "Joined by spaced middots; blank entries are skipped and zero is kept.",
        |ui| {
            ui.add(MetaLine::new([
                "Ada Lovelace",
                "",
                "3 min read",
                "0 comments",
            ]));
            ui.add_space(8.0);
            ui.add(
                MetaLine::new([
                    MetaItem::from(Label::new("Shared").glyph(Glyph::Users)),
                    MetaItem::from("Edited yesterday"),
                    MetaItem::from(Label::new("12").glyph(Glyph::ChatBubbleLeft)),
                ])
                .name("Document details"),
            );
        },
    );
    section(
        ui,
        "Text form",
        "format_meta_line joins the same way.",
        |ui| {
            caption(
                ui,
                &format_meta_line(["Draft", "", "Updated 2 h ago", "4 pages"]),
            );
        },
    );
}

/// Bubbles in each variant, aligned to either side, grouped and with reactions.
pub fn bubble(ui: &mut Ui) {
    section(
        ui,
        "Variants",
        "The message's own surface, quiet fills, a wash of the accent, an outline, none, and a failure.",
        |ui| {
            for variant in BubbleVariant::ALL {
                let align = if variant == BubbleVariant::Secondary {
                    MessageAlign::End
                } else {
                    MessageAlign::Start
                };
                Bubble::new().variant(variant).align(align).show(ui, |ui| {
                    ui.label(format!("A {} bubble.", variant.name()));
                });
            }
        },
    );
    section(
        ui,
        "Groups and reactions",
        "Consecutive bubbles of one message stack 4 pixels apart; reactions overlap an edge.",
        |ui| {
            bubble_group(ui, |ui| {
                Bubble::new().variant(BubbleVariant::Muted).show(ui, |ui| {
                    ui.label("The draft is ready for review.");
                });
                Bubble::new()
                    .variant(BubbleVariant::Muted)
                    .reactions_at(ReactionSide::Bottom, MessageAlign::End)
                    .show_with_reactions(
                        ui,
                        |ui| {
                            ui.label(
                                "I moved the open questions to the end, so the summary reads on its own.",
                            );
                        },
                        |ui| {
                            ui.add(Label::new("3").glyph(Glyph::HandThumbUp).size(Size::Sm));
                            ui.add(Label::new("1").glyph(Glyph::Star).size(Size::Sm));
                        },
                    );
            });
            ui.add_space(8.0);
            Bubble::new()
                .variant(BubbleVariant::Tinted)
                .align(MessageAlign::End)
                .reactions_at(ReactionSide::Top, MessageAlign::Start)
                .show_with_reactions(
                    ui,
                    |ui| {
                        ui.label("Thanks, reading it now.");
                    },
                    |ui| {
                        ui.add(Label::new("2").glyph(Glyph::FaceSmile).size(Size::Sm));
                    },
                );
        },
    );
}

/// Messages with avatars, headers and footers, on both sides, one streaming.
pub fn message(ui: &mut Ui) {
    section(
        ui,
        "Conversation",
        "Articles named by the caller; the avatar sits at the content's end edge.",
        |ui| {
            message_group(ui, |ui| {
                Message::new("Message from Ada")
                    .avatar("AL")
                    .header("Ada · 09:12")
                    .show(ui, |ui| {
                        bubble_group(ui, |ui| {
                            Bubble::new().variant(BubbleVariant::Muted).show(ui, |ui| {
                                ui.label("Morning! The layout review is at ten.");
                            });
                            Bubble::new().variant(BubbleVariant::Muted).show(ui, |ui| {
                                ui.label("I left notes on the second page.");
                            });
                        });
                    });
                Message::new("Your message")
                    .align(MessageAlign::End)
                    .avatar("ME")
                    .header("You · 09:14")
                    .footer(|ui| {
                        caption(ui, "Read");
                    })
                    .show(ui, |ui| {
                        Bubble::new()
                            .variant(BubbleVariant::Tinted)
                            .align(MessageAlign::End)
                            .show(ui, |ui| {
                                ui.label("Great, I'll bring the printouts.");
                            });
                    });
                Message::new("Reply from the assistant")
                    .avatar("AI")
                    .streaming(true)
                    .footer(|ui| {
                        if CopyButton::new("Drafting the agenda…")
                            .size(Size::Sm)
                            .show(ui)
                            .copied
                        {
                            log(ui, "Copied the reply");
                        }
                    })
                    .show(ui, |ui| {
                        Bubble::new().variant(BubbleVariant::Ghost).show(ui, |ui| {
                            ui.label("Drafting the agenda…");
                        });
                    });
            });
        },
    );
}

/// Expand toggles at each size, for rows that can and cannot expand, pending and with a glyph.
pub fn expand_toggle(ui: &mut Ui, state: &mut DisplayState) {
    section(
        ui,
        "Rows",
        "Rows that cannot expand keep an empty box, so labels stay aligned.",
        |ui| {
            let names = ["Documents", "Notes.txt", "Pictures"];
            for (index, name) in names.into_iter().enumerate() {
                let Some(open) = state.rows.get_mut(index) else {
                    continue;
                };
                ui.horizontal(|ui| {
                    let expandable = index != 1;
                    let pending = index == 2 && state.pending_row;
                    ui.add(
                        ExpandToggle::new(&mut *open)
                            .expandable(expandable)
                            .pending(pending),
                    );
                    ui.label(name);
                });
                if *open && index != 1 {
                    ui.horizontal(|ui| {
                        ui.add_space(32.0);
                        caption(ui, "2 items");
                    });
                }
            }
            row(ui, |ui| {
                ui.add(Switch::new(&mut state.pending_row, "Pictures loading"));
            });
        },
    );
    section(
        ui,
        "Sizes and glyph",
        "xs, sm (the default), md and lg; a glyph can stand in for the chevron.",
        |ui| {
            row(ui, |ui| {
                for size in Size::ALL {
                    let mut expanded = false;
                    ui.add(ExpandToggle::new(&mut expanded).size(size));
                }
                let mut open = true;
                ui.add(
                    ExpandToggle::new(&mut open)
                        .glyph(Glyph::Bars3)
                        .label("Navigation"),
                );
            });
        },
    );
}

/// Copy buttons in two variants and sizes.
pub fn copy_button(ui: &mut Ui) {
    section(
        ui,
        "Copy",
        "Shows a check in the success color for two seconds and reads \"Copied\".",
        |ui| {
            row(ui, |ui| {
                ui.monospace("sk-test-4f9a-22b1");
                if CopyButton::new("sk-test-4f9a-22b1").show(ui).copied {
                    log(ui, "Copied the key");
                }
                if CopyButton::new("https://example.com/share/42")
                    .label("Copy link")
                    .variant(Variant::Secondary)
                    .size(Size::Sm)
                    .show(ui)
                    .copied
                {
                    log(ui, "Copied the link");
                }
                let _ = CopyButton::new("disabled").enabled(false).show(ui);
            });
        },
    );
}

/// Save statuses in every phase, and one that follows the picked phase.
pub fn save_status(ui: &mut Ui, state: &mut DisplayState) {
    section(
        ui,
        "Phases",
        "Unsaved changes, saving, saved, failed with Retry, and offline; idle shows nothing.",
        |ui| {
            for phase in SavePhase::ALL {
                ui.horizontal(|ui| {
                    ui.set_min_height(24.0);
                    ui.add_sized([72.0, 20.0], egui::Label::new(phase.name()));
                    let response = SaveStatus::new(phase.name(), phase).retry(true).show(ui);
                    if response.retry {
                        log(ui, "Retry");
                    }
                });
            }
        },
    );
    section(
        ui,
        "Live",
        "Pick a phase; with fading on, the saved label leaves after two seconds.",
        |ui| {
            row(ui, |ui| {
                ui.add(
                    SegmentedChoice::new(
                        &mut state.phase,
                        SavePhase::ALL.map(|phase| (phase, phase.name())),
                    )
                    .size(Size::Sm),
                );
                ui.add(Switch::new(&mut state.fade_saved, "Fade saved"));
            });
            ui.add_space(8.0);
            let mut status = SaveStatus::new("live", state.phase)
                .retry(true)
                .label(SavePhase::Error, "Not saved: the server did not answer");
            if state.fade_saved {
                status = status.hide_saved_after(2.0);
            }
            if status.show(ui).retry {
                log(ui, "Retry");
                state.phase = SavePhase::Saving;
            }
        },
    );
}

/// Inline errors in each tone, pending, with Retry and suggested actions.
pub fn inline_error(ui: &mut Ui) {
    section(
        ui,
        "Tones",
        "A failure is an assertive alert; a warning, a passed check and a running check are polite.",
        |ui| {
            let _ = InlineError::new("The name is already taken.").show(ui);
            ui.add_space(6.0);
            let _ = InlineError::new("Names over 40 characters are cut in lists.")
                .tone(Tone::Warning)
                .show(ui);
            ui.add_space(6.0);
            let _ = InlineError::new("The name is available.")
                .tone(Tone::Success)
                .show(ui);
            ui.add_space(6.0);
            let _ = InlineError::new("Checking the name…")
                .pending(true)
                .show(ui);
        },
    );
    section(
        ui,
        "Recovery",
        "Retry and suggested actions follow the message as links and wrap with it.",
        |ui| {
            let response = InlineError::new("Could not load the comments.")
                .retry()
                .action(FeedbackAction::new("details", "Show details"))
                .show(ui);
            if response.retry {
                log(ui, "Retry");
            }
            if let Some(action) = response.action {
                log(ui, format!("Action: {action}"));
            }
            ui.add_space(6.0);
            ui.allocate_ui(egui::vec2(280.0, 60.0), |ui| {
                let _ = InlineError::new("The upload stopped because the connection dropped.")
                    .retry_with(FeedbackAction::new("retry", "Try again").pending(true))
                    .show(ui);
            });
        },
    );
}

/// Banners in each tone, with actions, dismissible, pending and inline.
pub fn banner(ui: &mut Ui, state: &mut DisplayState) {
    section(
        ui,
        "Tones",
        "A tone glyph and wash; danger is an alert, the others are statuses.",
        |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            let copy = [
                ("Heads up", "Sharing settings moved to the file menu."),
                ("New version", "Reload to get the latest changes."),
                ("Published", "Everyone with the link can now read it."),
                ("Storage almost full", "Remove old files to keep uploading."),
                ("Could not sync", "Your changes are kept on this device."),
            ];
            for (index, tone) in Tone::ALL.into_iter().enumerate() {
                if !state.banners.get(index).copied().unwrap_or(false) {
                    continue;
                }
                let Some(&(title, description)) = copy.get(index) else {
                    continue;
                };
                let mut banner = Banner::new(tone.name())
                    .tone(tone)
                    .title(title)
                    .description(description)
                    .dismissible(true);
                if tone == Tone::Danger {
                    banner = banner.action(FeedbackAction::new("retry", "Retry"));
                }
                if tone == Tone::Info {
                    banner = banner.action(FeedbackAction::new("reload", "Reload"));
                }
                let response = banner.show(ui);
                if response.dismissed {
                    if let Some(shown) = state.banners.get_mut(index) {
                        *shown = false;
                    }
                    log(ui, format!("Dismissed {}", tone.name()));
                }
                if let Some(action) = response.action {
                    log(ui, format!("Action: {action}"));
                }
            }
            if state.banners.iter().any(|shown| !shown) && ui.add(Button::new("Show all")).clicked()
            {
                state.banners = [true; 5];
            }
        },
    );
    section(
        ui,
        "Pending and inline",
        "A spinner in place of the glyph while busy; inline banners have no chrome.",
        |ui| {
            let _ = Banner::new("pending")
                .tone(Tone::Info)
                .description("Importing 120 rows…")
                .pending(true)
                .show(ui);
            ui.add_space(8.0);
            let _ = Banner::new("inline")
                .tone(Tone::Warning)
                .description("Read only: another person is editing.")
                .inline(true)
                .show(ui);
        },
    );
}

/// Empty states in each variant and size.
pub fn empty_state(ui: &mut Ui, state: &mut DisplayState) {
    row(ui, |ui| {
        ui.add(
            SegmentedChoice::new(
                &mut state.empty_variant,
                [(0, "empty"), (1, "loading"), (2, "error")],
            )
            .size(Size::Sm),
        );
    });
    let variant = match state.empty_variant {
        1 => EmptyVariant::Loading,
        2 => EmptyVariant::Error,
        _ => EmptyVariant::Empty,
    };
    let (title, description, glyph) = match variant {
        EmptyVariant::Empty => (
            "No files yet",
            "Upload a file or drop one here to start.",
            Glyph::Folder,
        ),
        EmptyVariant::Loading => ("Loading files", "", Glyph::Folder),
        EmptyVariant::Error => (
            "Could not load the files",
            "Check the connection and try again.",
            Glyph::ExclamationCircle,
        ),
    };
    section(
        ui,
        "Medium",
        "Centred with generous padding, for a whole panel.",
        |ui| {
            EmptyState::new(title)
                .description(description)
                .variant(variant)
                .glyph(glyph)
                .show(ui, |ui| {
                    if variant != EmptyVariant::Loading {
                        let label = if variant == EmptyVariant::Error {
                            "Try again"
                        } else {
                            "Upload a file"
                        };
                        if ui
                            .add(Button::new(label).variant(Variant::Primary))
                            .clicked()
                        {
                            log(ui, label);
                        }
                    }
                });
        },
    );
    section(
        ui,
        "Small",
        "Start-aligned with little padding, for dense panels and tables.",
        |ui| {
            EmptyState::new(title)
                .description(description)
                .variant(variant)
                .glyph(glyph)
                .size(Size::Sm)
                .show(ui, |ui| {
                    if variant == EmptyVariant::Empty {
                        let _ = ui.add(Button::new("Upload").size(Size::Sm));
                    }
                });
        },
    );
}

/// Section headers and sections, nested and collapsible.
pub fn section_header(ui: &mut Ui) {
    section(
        ui,
        "Header",
        "A heading, a muted description and actions that wrap below in a narrow container.",
        |ui| {
            SectionHeader::new("Members")
                .description("People who can open and edit this workspace.")
                .show(ui, |ui| {
                    if ui
                        .add(
                            Button::new("Invite")
                                .variant(Variant::Primary)
                                .start_glyph(Glyph::Plus),
                        )
                        .clicked()
                    {
                        log(ui, "Invite");
                    }
                    let _ = ui.add(
                        Button::icon(Glyph::EllipsisHorizontal, "More").variant(Variant::Ghost),
                    );
                });
            ui.add_space(16.0);
            ui.allocate_ui(egui::vec2(260.0, 120.0), |ui| {
                SectionHeader::new("Narrow")
                    .description("The actions drop below the text.")
                    .show(ui, |ui| {
                        let _ = ui.add(Button::new("Edit").size(Size::Sm));
                        let _ = ui.add(Button::new("Share").size(Size::Sm));
                    });
            });
        },
    );
    section(
        ui,
        "Sections",
        "Regions named by their title; nested headings take the next level; a title can toggle.",
        |ui| {
            let _ = Section::new("Settings")
                .description("Level 3 outside any section.")
                .space(rusty_components::Space::Lg)
                .show(
                    ui,
                    |_| {},
                    |ui| {
                        let _ = Section::new("Display")
                            .description("Level 4 inside it.")
                            .space(rusty_components::Space::Md)
                            .show(
                                ui,
                                |_| {},
                                |ui| {
                                    ui.label("Theme, density and font size.");
                                },
                            );
                        let _ = Section::new("Advanced")
                            .collapsible(true)
                            .default_expanded(false)
                            .space(rusty_components::Space::Md)
                            .show(
                                ui,
                                |_| {},
                                |ui| {
                                    ui.label("Developer options and logs.");
                                },
                            );
                    },
                );
        },
    );
}
