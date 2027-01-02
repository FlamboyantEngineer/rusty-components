//! Every lab: what it shows and the state its samples keep between frames.

use egui::{RichText, Ui};
use rusty_components::{
    Badge, BadgeVariant, Button, ButtonGroup, Checkbox, CheckboxMatrix, ContextMenu, DropPosition,
    DropdownMenu, Glyph, Link, Menu, MenuItem, Menubar, Pagination, ProgressBar, Radio,
    SegmentedChoice, Select, Separator, Shortcut, Size, Spinner, StatusDot, Switch, Tabs, Theme,
    ToggleButton, Tone, TooltipExt as _, TooltipVariant, Underline, Variant, context_menu,
    theme::Weight, tooltip_with,
};

use crate::arrange_labs::ArrangeState;
use crate::asset_lab;
use crate::attribution_lab::AttributionState;
use crate::canvas_labs::CanvasState;
use crate::card_labs::CardState;
use crate::character_labs::CharacterState;
use crate::chart_labs::ChartState;
use crate::code_editor_labs;
use crate::code_labs::CodeState;
use crate::collection_labs::CollectionState;
use crate::conversation_labs::ConversationState;
use crate::data_view_labs;
use crate::display_labs::DisplayState;
use crate::editing_labs::EditingState;
use crate::emoji_labs::EmojiState;
use crate::expression_labs;
use crate::field_labs::FieldState;
use crate::file_labs::FileState;
use crate::form_labs::FormState;
use crate::layout_labs::LayoutState;
use crate::list_labs::ListState;
use crate::measured_list_lab::MeasuredState;
use crate::navigation_labs::NavigationState;
use crate::number_field_lab::NumberFieldState;
use crate::overlay_labs::OverlayState;
use crate::pdf_labs::PdfState;
use crate::people_labs::PeopleState;
use crate::picker_labs::PickerState;
use crate::registry::Lab;
use crate::rich_text_labs::RichTextState;
use crate::scroll_labs::ScrollState;
use crate::section::{Later, caption, log, open_event_log, row, section, show_events};
use crate::settings_labs;
use crate::simple_field_labs::SimpleFieldState;
use crate::text_labs::TextState;

impl Lab {
    /// Draws the lab, then what its samples reported.
    pub fn show(self, ui: &mut Ui, state: &mut State) {
        open_event_log(ui, self);
        self.draw(ui, state);
        show_events(ui);
    }
}

/// What the samples keep between frames.
#[derive(Debug, Default)]
pub struct State {
    pub basic: BasicState,
    pub layout: LayoutState,
    pub fields: FieldState,
    pub simple_fields: SimpleFieldState,
    pub editing: EditingState,
    pub forms: FormState,
    pub settings: settings_labs::SettingsState,
    pub pickers: PickerState,
    pub files: FileState,
    pub assets: asset_lab::AssetState,
    pub data_views: data_view_labs::DataViewState,
    pub canvas: CanvasState,
    pub number_field: NumberFieldState,
    pub navigation: NavigationState,
    pub list: ListState,
    pub measured: MeasuredState,
    pub card: CardState,
    pub attribution: AttributionState,
    pub chart: ChartState,
    pub display: DisplayState,
    pub people: PeopleState,
    pub collection: CollectionState,
    pub scroll: ScrollState,
    pub arrange: ArrangeState,
    pub codes: CodeState,
    pub text: TextState,
    pub pdf: PdfState,
    pub code_editor: code_editor_labs::CodeEditorState,
    pub expression: expression_labs::ExpressionState,
    pub rich_text: RichTextState,
    pub conversation: ConversationState,
    pub characters: CharacterState,
    pub motion: crate::motion_lab::MotionState,
    pub emoji: EmojiState,
    pub overlay: OverlayState,
    pub git_graph: crate::git_graph_lab::GitGraphState,
    pub view_overlay: crate::view_overlay_lab::ViewOverlayLab,
    pub voice_orb: crate::voice_orb_lab::VoiceOrbLab,
}

/// What this file's samples keep between frames.
#[derive(Debug)]
pub struct BasicState {
    pending: Later<()>,
    toggles: [bool; 4],
    checks: [bool; 6],
    notices: [[bool; 2]; 3],
    radio: u8,
    switches: [bool; 4],
    view: u8,
    align: u8,
    density: u8,
    tab: u8,
    tab_small: u8,
    open_tabs: Vec<&'static str>,
    many_tab: usize,
    open_tab: &'static str,
    tab_note: String,
    word_wrap: bool,
    minimap: bool,
    sort: u8,
    fruit: Option<&'static str>,
    zoom: u8,
    progress: f32,
    seek: crate::seek_bar_lab::SeekState,
}

impl Default for BasicState {
    fn default() -> Self {
        Self {
            pending: Later::default(),
            toggles: [true, false, false, true],
            checks: [false, true, false, true, false, true],
            notices: [[true, false], [true, true], [false, false]],
            radio: 1,
            switches: [true, false, true, false],
            view: 0,
            align: 1,
            density: 1,
            tab: 0,
            tab_small: 1,
            open_tabs: OPEN_TABS.to_vec(),
            many_tab: 0,
            open_tab: "Drafts",
            tab_note: String::from("Every tab is open."),
            word_wrap: true,
            minimap: false,
            sort: 0,
            fruit: Some("Pear"),
            zoom: 2,
            progress: 0.62,
            seek: crate::seek_bar_lab::SeekState::default(),
        }
    }
}

pub fn button(ui: &mut Ui, state: &mut BasicState) {
    section(
        ui,
        "Variants",
        "Secondary is the default; primary marks the one main action of a view.",
        |ui| {
            row(ui, |ui| {
                for variant in Variant::ALL {
                    if ui
                        .add(Button::new(variant.name()).variant(variant))
                        .clicked()
                    {
                        log(ui, format!("Clicked {}", variant.name()));
                    }
                }
            });
        },
    );
    section(
        ui,
        "Sizes",
        "xs, sm, md and lg: 20 to 32 pixels tall in the reference stylesheet.",
        |ui| {
            for variant in [Variant::Secondary, Variant::Primary, Variant::Ghost] {
                row(ui, |ui| {
                    for size in Size::ALL {
                        let _ = ui.add(
                            Button::new(format!("{} {}", variant.name(), size.name()))
                                .variant(variant)
                                .size(size)
                                .start_glyph(Glyph::Plus),
                        );
                    }
                });
            }
        },
    );
    section(
        ui,
        "Glyphs",
        "A glyph before or after the label, or an icon-only button named by its tooltip.",
        |ui| {
            row(ui, |ui| {
                let _ = ui.add(Button::new("New file").start_glyph(Glyph::Plus));
                let _ = ui.add(
                    Button::new("Download")
                        .start_glyph(Glyph::ArrowDownTray)
                        .variant(Variant::Primary),
                );
                let _ = ui.add(
                    Button::new("Next")
                        .end_glyph(Glyph::ArrowRight)
                        .variant(Variant::Outline),
                );
                let _ = ui.add(
                    Button::new("Delete")
                        .start_glyph(Glyph::Trash)
                        .variant(Variant::Destructive),
                );
            });
            row(ui, |ui| {
                let key = ui.scope_id().with("disclosure");
                let open = ui.data(|data| data.get_temp::<bool>(key)).unwrap_or(false);
                let details = Button::new("Details").disclosure(open);
                if ui.add(details.variant(Variant::Ghost)).clicked() {
                    ui.data_mut(|data| data.insert_temp(key, !open));
                }
                if open {
                    let _ = ui.label("The chevron turns down while this is shown.");
                }
            });
            row(ui, |ui| {
                for size in Size::ALL {
                    let _ =
                        ui.add(Button::icon(Glyph::AdjustmentsHorizontal, "Settings").size(size));
                }
                for size in Size::ALL {
                    let _ = ui.add(
                        Button::icon(Glyph::EllipsisHorizontal, "More actions")
                            .variant(Variant::Ghost)
                            .size(size),
                    );
                }
            });
        },
    );
    section(
        ui,
        "Pending and disabled",
        "Pending keeps the button's size and focus and ignores clicks; click Save to see it.",
        |ui| {
            state.pending.take(ui);
            row(ui, |ui| {
                if ui
                    .add(
                        Button::new("Save")
                            .variant(Variant::Primary)
                            .pending(state.pending.is_waiting()),
                    )
                    .clicked()
                {
                    state.pending = Later::due_in(ui, 1.5, ());
                    log(ui, "Saving for 1.5 s");
                }
                let _ = ui.add(Button::new("Pending").pending(true));
                let _ = ui.add(Button::icon(Glyph::ArrowPath, "Refresh").pending(true));
                let _ = ui.add(Button::new("Disabled").enabled(false));
                let _ = ui.add(
                    Button::new("Disabled primary")
                        .variant(Variant::Primary)
                        .enabled(false),
                );
            });
            // The marks of a disabled area fade once, whatever fill they lie on.
            row(ui, |ui| {
                ui.disable();
                let _ = ui.add(
                    ToggleButton::new(&mut true, "Recording")
                        .button(|button| button.variant(Variant::Destructive)),
                );
                let _ = Pagination::new(&mut 2, 3).show(ui);
            });
        },
    );
    section(
        ui,
        "Toggle buttons",
        "A button that stays pressed while on.",
        |ui| {
            row(ui, |ui| {
                let [bold, italic, underline, pin] = &mut state.toggles;
                let _ = ui.add(ToggleButton::icon(bold, Glyph::Bold, "Bold"));
                let _ = ui.add(ToggleButton::icon(italic, Glyph::Italic, "Italic"));
                let _ = ui.add(ToggleButton::icon(underline, Glyph::Underline, "Underline"));
                let _ = ui.add(
                    ToggleButton::new(pin, "Pinned")
                        .button(|button| button.start_glyph(Glyph::Star)),
                );
            });
        },
    );
    section(
        ui,
        "Groups",
        "Spaced apart, or attached into one strip.",
        |ui| {
            let clicked = ButtonGroup::new()
                .button(Button::new("Cancel"))
                .button(Button::new("Save draft"))
                .button(Button::new("Publish").variant(Variant::Primary))
                .show(ui);
            for (response, name) in clicked.iter().zip(["Cancel", "Save draft", "Publish"]) {
                if response.clicked() {
                    log(ui, format!("Clicked {name}"));
                }
            }
            ui.add_space(8.0);
            let _ = ButtonGroup::new()
                .attached(true)
                .button(Button::new("Day"))
                .button(Button::new("Week"))
                .button(Button::new("Month"))
                .show(ui);
            ui.add_space(8.0);
            let _ = ButtonGroup::new()
                .attached(true)
                .button(Button::icon(Glyph::ChevronLeft, "Previous"))
                .button(Button::new("Today"))
                .button(Button::icon(Glyph::ChevronRight, "Next"))
                .show(ui);
        },
    );
    section(ui, "Full width", "", |ui| {
        let _ = ui.add(
            Button::new("Continue")
                .variant(Variant::Primary)
                .full_width(true),
        );
    });
}

pub fn link(ui: &mut Ui) {
    section(
        ui,
        "Underline",
        "Hover underlines on hover and focus; none and hover keep a medium weight.",
        |ui| {
            row(ui, |ui| {
                for (underline, name) in [
                    (Underline::Hover, "Underlined on hover"),
                    (Underline::Always, "Always underlined"),
                    (Underline::None, "Never underlined"),
                ] {
                    if ui.add(Link::new(name).underline(underline)).clicked() {
                        log(ui, format!("Followed {name}"));
                    }
                }
            });
        },
    );
    section(ui, "Kinds", "", |ui| {
        row(ui, |ui| {
            let _ = ui.add(Link::new("Secondary").secondary(true));
            let _ = ui.add(Link::new("Standalone").standalone(true));
            let _ = ui.add(
                Link::new("Documentation")
                    .external(true)
                    .url("https://www.egui.rs"),
            );
            ui.add_enabled(false, Link::new("Disabled"));
        });
    });
    section(ui, "In running text", "", |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.label("Read the ");
            let _ = ui.add(Link::new("release notes"));
            ui.label(" before you update, or ");
            let _ = ui.add(Link::new("ask for help").underline(Underline::Always));
            ui.label(".");
        });
    });
    section(
        ui,
        "In a narrow place",
        "A link that wraps goes on over more lines.",
        |ui| {
            ui.scope(|ui| {
                ui.set_max_width(200.0);
                let name = "Measured values of the second trial, with the notes of both readers";
                let _ = ui.add(Link::new(name).wrap(true));
            });
        },
    );
}

pub fn badge(ui: &mut Ui) {
    section(ui, "Tones and variants", "", |ui| {
        egui::Grid::new("badges")
            .spacing([12.0, 10.0])
            .show(ui, |ui| {
                ui.label("");
                for tone in Tone::ALL {
                    caption(ui, tone.name());
                }
                ui.end_row();
                for variant in BadgeVariant::ALL {
                    caption(ui, variant.name());
                    for tone in Tone::ALL {
                        let _ = ui.add(Badge::new(tone.name()).tone(tone).variant(variant));
                    }
                    ui.end_row();
                }
            });
    });
    section(ui, "Sizes and glyphs", "", |ui| {
        row(ui, |ui| {
            for size in [Size::Sm, Size::Md, Size::Lg] {
                let _ = ui.add(
                    Badge::new(format!("Size {}", size.name()))
                        .size(size)
                        .tone(Tone::Info),
                );
            }
            let _ = ui.add(Badge::new("Passed").glyph(Glyph::Check).tone(Tone::Success));
            let _ = ui.add(
                Badge::new("3 warnings")
                    .glyph(Glyph::WarningTriangle)
                    .tone(Tone::Warning)
                    .variant(BadgeVariant::Solid),
            );
            let _ = ui.add(Badge::new("12").variant(BadgeVariant::Solid));
        });
    });
    section(
        ui,
        "Counts",
        "Count badges: subtle by default, capped with max, n+ with more, and zero shown unless show_zero(false).",
        |ui| {
            row(ui, |ui| {
                for size in [Size::Sm, Size::Md, Size::Lg] {
                    let _ = ui.add(Badge::count(3).size(size));
                }
                let _ = ui.add(Badge::count(7).tone(Tone::Info));
                let _ = ui.add(
                    Badge::count(12)
                        .variant(BadgeVariant::Solid)
                        .tone(Tone::Danger),
                );
                let _ = ui.add(Badge::count(1_250));
                let _ = ui.add(Badge::count(240).max(99));
                let _ = ui.add(Badge::count(40).more(true));
                let _ = ui.add(Badge::count(0));
                caption(ui, "zero hidden:");
                let _ = ui.add(Badge::count(0).show_zero(false));
            });
        },
    );
}

pub fn checkbox(ui: &mut Ui, state: &mut BasicState) {
    section(ui, "States", "", |ui| {
        row(ui, |ui| {
            let [unchecked, checked, mixed, invalid, disabled, _] = &mut state.checks;
            let _ = ui.add(Checkbox::new(unchecked, "Unchecked"));
            let _ = ui.add(Checkbox::new(checked, "Checked"));
            let _ = ui.add(Checkbox::new(mixed, "Mixed").indeterminate(true));
            let _ = ui.add(Checkbox::new(invalid, "Invalid").invalid(true));
            ui.add_enabled(false, Checkbox::new(disabled, "Disabled"));
        });
    });
    section(ui, "Sizes", "", |ui| {
        row(ui, |ui| {
            for size in Size::ALL {
                let checked = &mut state.checks[5];
                let _ = ui.add(Checkbox::new(checked, format!("Size {}", size.name())).size(size));
            }
        });
    });
    section(
        ui,
        "Radios",
        "Picks one value; a column or a row makes the group.",
        |ui| {
            for (value, label) in [(0, "Every change"), (1, "Daily digest"), (2, "Never")] {
                if ui.add(Radio::new(&mut state.radio, value, label)).changed() {
                    log(ui, format!("Picked {label}"));
                }
            }
            ui.add_space(6.0);
            row(ui, |ui| {
                for size in Size::ALL {
                    let _ = ui.add(
                        Radio::new(&mut state.radio, 1, format!("Size {}", size.name())).size(size),
                    );
                }
                ui.add_enabled(false, Radio::new(&mut state.radio, 9, "Disabled"));
            });
        },
    );
    section(
        ui,
        "Matrix",
        "The same questions for several cases. Where the names have too little room, the rows stack.",
        |ui| {
            for (key, width) in [("wide", 420.0), ("narrow", 240.0)] {
                ui.allocate_ui(egui::vec2(width, 0.0), |ui| {
                    ui.push_id(key, |ui| {
                        let shown = CheckboxMatrix::new("Notifications", ["Work", "Home"]).show(
                            ui,
                            |rows| {
                                for (label, values) in [
                                    "Send a mail",
                                    "Show a message on every device that is signed in",
                                    "Play a sound",
                                ]
                                .into_iter()
                                .zip(&mut state.notices)
                                {
                                    rows.row(label, values);
                                }
                            },
                        );
                        if shown.response.changed() {
                            log(ui, "Notifications changed");
                        }
                    });
                });
                ui.add_space(12.0);
            }
        },
    );
}

pub fn switch(ui: &mut Ui, state: &mut BasicState) {
    section(
        ui,
        "Sizes",
        "The size scales the track and thumb too.",
        |ui| {
            row(ui, |ui| {
                for (size, on) in Size::ALL.into_iter().zip(state.switches.iter_mut()) {
                    let _ = ui.add(Switch::new(on, format!("Size {}", size.name())).size(size));
                }
            });
        },
    );
    section(ui, "Settings", "", |ui| {
        if ui
            .add(Switch::new(&mut state.word_wrap, "Wrap long lines"))
            .changed()
        {
            log(ui, format!("Wrap long lines: {}", state.word_wrap));
        }
        let _ = ui.add(Switch::new(&mut state.minimap, "Show the minimap"));
        ui.add_enabled(false, Switch::new(&mut state.word_wrap, "Disabled"));
    });
}

pub fn segmented(ui: &mut Ui, state: &mut BasicState) {
    section(ui, "Sizes", "", |ui| {
        for size in Size::ALL {
            let _ = ui.add(
                SegmentedChoice::new(
                    &mut state.view,
                    [(0, "List"), (1, "Board"), (2, "Calendar")],
                )
                .size(size),
            );
        }
    });
    section(ui, "Equal segments and disabled", "", |ui| {
        let _ = ui.add(
            SegmentedChoice::new(
                &mut state.align,
                [(0, "Left"), (1, "Center"), (2, "Right"), (3, "Justify")],
            )
            .equal(true),
        );
        ui.add_space(6.0);
        ui.add_enabled(
            false,
            SegmentedChoice::new(&mut state.density, [(0, "Compact"), (1, "Comfortable")]),
        );
    });
    crate::option_labs::segmented(ui);
}

/// The tabs of the reorder and close sample.
const OPEN_TABS: [&str; 6] = [
    "Start",
    "Drafts",
    "Ideas",
    "Later",
    "Archive",
    "Letters to the members of the garden club, spring",
];

pub fn tabs(ui: &mut Ui, state: &mut BasicState) {
    section(ui, "With a panel", "", |ui| {
        let _ = ui.add(
            Tabs::new(
                &mut state.tab,
                [
                    (0, "Overview"),
                    (1, "Activity"),
                    (2, "Settings"),
                    (3, "Members"),
                ],
            )
            .counts(vec![0, 3, 0, 8])
            .count_tones(vec![Tone::Neutral, Tone::Warning]),
        );
        ui.add_space(8.0);
        let text = [
            "A summary of the project.",
            "Recent changes, newest first.",
            "Names, access and notifications.",
            "Who can see and edit.",
        ];
        ui.label(
            text.get(usize::from(state.tab))
                .copied()
                .unwrap_or_default(),
        );
    });
    section(
        ui,
        "Reorder, close and tab menu",
        "Drag a tab, or Alt+Left and Alt+Right. Close with its mark, a middle click or Delete; the dot marks a tab with unsaved changes; right-click or Shift+F10 for Close, Close others and Close all. Start is pinned.",
        |ui| {
            let tabs: Vec<_> = state.open_tabs.iter().map(|tab| (*tab, *tab)).collect();
            let pinned = state.open_tabs.iter().map(|tab| *tab == "Start").collect();
            let edited = (state.open_tabs.iter().enumerate())
                .map(|(place, _)| {
                    (place == 1).then(|| StatusDot::new(Tone::Warning, "Unsaved changes"))
                })
                .collect();
            let note = &mut state.tab_note;
            let out = Tabs::new(&mut state.open_tab, tabs)
                .reorder(true)
                .closable(true)
                .pinned(pinned)
                .statuses(edited)
                .menu(|menu, tab| {
                    if menu.item("Duplicate").clicked() {
                        *note = format!("Duplicate asked for {tab}.");
                    }
                })
                .show(ui);
            if let Some(tab_move) = out.moved {
                let tabs = &mut state.open_tabs;
                if let Some(from) = tabs.iter().position(|tab| *tab == tab_move.key) {
                    let tab = tabs.remove(from);
                    let target = tabs
                        .iter()
                        .position(|other| *other == tab_move.target)
                        .unwrap_or(tabs.len());
                    let at = match tab_move.position {
                        DropPosition::Before => target,
                        DropPosition::After => (target + 1).min(tabs.len()),
                    };
                    tabs.insert(at, tab);
                    state.tab_note = format!(
                        "Moved {} {} {}.",
                        tab_move.key,
                        match tab_move.position {
                            DropPosition::Before => "before",
                            DropPosition::After => "after",
                        },
                        tab_move.target
                    );
                }
            }
            if let Some(removal) = out.removal {
                state.open_tabs.retain(|tab| !removal.keys.contains(tab));
                state.tab_note = format!("{:?}: {}.", removal.kind, removal.keys.join(", "));
            }
            ui.add_space(8.0);
            ui.label(format!("{} is open.", state.open_tab));
            caption(ui, &state.tab_note);
            if ui.add(Button::new("Reopen all")).clicked() {
                state.open_tabs = OPEN_TABS.to_vec();
                state.tab_note = String::from("Every tab is open.");
            }
        },
    );
    section(
        ui,
        "Too many to fit",
        "The tabs scroll sideways by wheel or trackpad; End, Home or a click brings the selected tab into view.",
        |ui| {
            ui.allocate_ui(egui::vec2(320.0, 40.0), |ui| {
                let _ = ui.add(Tabs::new(
                    &mut state.many_tab,
                    (1..=12).map(|index| (index - 1, format!("Chapter {index}"))),
                ));
            });
        },
    );
    section(ui, "Sizes", "", |ui| {
        for size in [Size::Sm, Size::Md, Size::Lg] {
            let _ = ui.add(
                Tabs::new(
                    &mut state.tab_small,
                    [(0, "Code"), (1, "Issues"), (2, "Pull requests")],
                )
                .size(size),
            );
            ui.add_space(4.0);
        }
    });
    crate::option_labs::tabs(ui);
}

pub fn tooltips(ui: &mut Ui) {
    section(
        ui,
        "Label and info",
        "Hover a button, or Tab to it.",
        |ui| {
            row(ui, |ui| {
                let _ = ui.add(Button::icon(Glyph::DocumentDuplicate, "Copy"));
                let _hover_me = ui.add(Button::new("Hover me")).tooltip("A short label");
                let info = ui.add(Button::new("Info tooltip"));
                let _ = tooltip_with(
                    info,
                    "Info tooltips are raised cards for longer explanations that wrap over several lines.",
                    TooltipVariant::Info,
                );
            });
        },
    );
}

fn menu_rows(menu: &mut Menu<'_>, state: &mut BasicState) {
    menu.section("Edit");
    let _ = menu.add(
        MenuItem::new("Cut")
            .glyph(Glyph::Scissors)
            .shortcut("Ctrl+X"),
    );
    let _ = menu.add(
        MenuItem::new("Copy")
            .glyph(Glyph::DocumentDuplicate)
            .shortcut("Ctrl+C"),
    );
    let _ = menu.add(
        MenuItem::new("Paste")
            .glyph(Glyph::Clipboard)
            .shortcut("Ctrl+V")
            .enabled(false),
    );
    menu.separator();
    menu.section("View");
    let _ = menu.checkbox(&mut state.word_wrap, "Word wrap");
    let _ = menu.checkbox(&mut state.minimap, "Minimap");
    menu.separator();
    let _ = menu.add(
        MenuItem::new("Share")
            .glyph(Glyph::Link)
            .description("Anyone with the link can view"),
    );
    let _ = menu.add(
        MenuItem::new("Delete")
            .glyph(Glyph::Trash)
            .tone(Tone::Danger)
            .shortcut("Del"),
    );
}

pub fn menu(ui: &mut Ui, state: &mut BasicState) {
    section(
        ui,
        "Rows",
        "A menu drawn in place: sections, glyphs, shortcuts, checks, a description and a danger row.",
        |ui| {
            row(ui, |ui| {
                Menu::show_inline(ui, Size::Md, |menu| menu_rows(menu, state));
                Menu::show_inline(ui, Size::Sm, |menu| {
                    menu.section("Sort by");
                    for (value, label) in [(0, "Name"), (1, "Date modified"), (2, "Size")] {
                        let _ = menu.radio(&mut state.sort, value, label);
                    }
                    menu.separator();
                    let _ = menu.add(MenuItem::new("Inset row").inset(true).trailing("12"));
                });
            });
        },
    );
}

pub fn dropdown(ui: &mut Ui, state: &mut BasicState) {
    section(
        ui,
        "Triggers",
        "Click a trigger; the menu closes on a choice, a click outside or Escape.",
        |ui| {
            row(ui, |ui| {
                let (_, picked) = DropdownMenu::new("Edit").show(ui, |menu| {
                    let mut picked = None;
                    for (label, glyph, keys) in [
                        ("Undo", Glyph::ArrowUturnLeft, "Ctrl+Z"),
                        ("Redo", Glyph::ArrowUturnRight, "Ctrl+Y"),
                    ] {
                        if menu
                            .add(MenuItem::new(label).glyph(glyph).shortcut(keys))
                            .clicked()
                        {
                            picked = Some(label);
                        }
                    }
                    menu.separator();
                    if menu
                        .add(MenuItem::new("Select all").inset(true).shortcut("Ctrl+A"))
                        .clicked()
                    {
                        picked = Some("Select all");
                    }
                    picked
                });
                if let Some(Some(label)) = picked {
                    log(ui, format!("Chose {label}"));
                }
                let _ = DropdownMenu::from_button(Button::new("Options").variant(Variant::Primary))
                    .show(ui, |menu| menu_rows(menu, state));
                let _ = DropdownMenu::from_button(
                    Button::icon(Glyph::EllipsisHorizontal, "More actions").variant(Variant::Ghost),
                )
                .show(ui, |menu| {
                    let _ = menu.item("Rename");
                    let _ = menu.item("Duplicate");
                    let _ = menu.add(MenuItem::new("Archive").glyph(Glyph::Folder));
                });
            });
        },
    );
    section(
        ui,
        "Submenus and choices",
        "Hover a row with an arrow to open its submenu.",
        |ui| {
            row(ui, |ui| {
                let mut chosen = None;
                let _ = DropdownMenu::new("View").show(ui, |menu| {
                    let _ = menu.checkbox(&mut state.word_wrap, "Word wrap");
                    let _ = menu.checkbox(&mut state.minimap, "Minimap");
                    menu.separator();
                    let _ = menu.submenu(MenuItem::new("Zoom").inset(true), |menu| {
                        for (value, label) in [(0, "50%"), (1, "75%"), (2, "100%"), (3, "150%")] {
                            let _ = menu.radio(&mut state.zoom, value, label);
                        }
                    });
                    let _ = menu.submenu(MenuItem::new("Go to page").inset(true), |menu| {
                        for page in 1..=60 {
                            if menu.item(format!("Page {page}")).clicked() {
                                chosen = Some(page);
                            }
                        }
                    });
                    let _ = menu.submenu(MenuItem::new("Sort by").inset(true), |menu| {
                        for (value, label) in [(0, "Name"), (1, "Date modified"), (2, "Size")] {
                            let _ = menu.radio(&mut state.sort, value, label);
                        }
                    });
                });
                if let Some(page) = chosen {
                    log(ui, format!("Chose page {page}"));
                }
                for size in [Size::Sm, Size::Lg] {
                    let _ = DropdownMenu::from_button(
                        Button::new(format!("Rows {}", size.name())).size(size),
                    )
                    .size(size)
                    .show(ui, |menu| {
                        let _ = menu.item("First");
                        let _ = menu.item("Second");
                        let _ = menu.item("Third");
                    });
                }
            });
        },
    );
}

pub fn context(ui: &mut Ui, state: &mut BasicState) {
    section(ui, "Right-click the area", "", |ui| {
        let theme = Theme::of(ui);
        let (rect, response) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), 140.0),
            egui::Sense::click(),
        );
        ui.painter().rect(
            rect,
            rusty_components::theme::radius(theme.tokens.radius),
            theme.surface(),
            egui::Stroke::new(1.0, theme.border()),
            egui::StrokeKind::Inside,
        );
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "Right-click here",
            theme.font(theme.tokens.font_size_md, Weight::Regular),
            theme.muted(),
        );
        if let Some(Some(label)) = context_menu(&response, |menu| {
            let mut picked = None;
            for (label, glyph) in [("Back", Glyph::ArrowLeft), ("Reload", Glyph::ArrowPath)] {
                if menu.add(MenuItem::new(label).glyph(glyph)).clicked() {
                    picked = Some(label);
                }
            }
            menu.separator();
            let _ = menu.checkbox(&mut state.minimap, "Show the minimap");
            let _ = menu.submenu(MenuItem::new("Share").glyph(Glyph::Link), |menu| {
                let _ = menu.item("Copy link");
                let _ = menu.item("Email");
            });
            menu.separator();
            if menu
                .add(MenuItem::new("Inspect").inset(true).shortcut("F12"))
                .clicked()
            {
                picked = Some("Inspect");
            }
            picked
        }) {
            log(ui, format!("Chose {label}"));
        }
    });
    surface_menu(ui);
}

/// The shapes of the surface menu's drawing: a name, a place and a size.
const SHAPES: [(&str, egui::Vec2, egui::Vec2); 3] = [
    ("Kite", egui::vec2(24.0, 24.0), egui::vec2(96.0, 56.0)),
    ("Raft", egui::vec2(160.0, 56.0), egui::vec2(120.0, 40.0)),
    ("Tent", egui::vec2(320.0, 32.0), egui::vec2(72.0, 72.0)),
];

/// One menu for a drawing of several shapes.
fn surface_menu(ui: &mut Ui) {
    section(
        ui,
        "One menu for a whole surface",
        "Right-click a shape or the paper around it: the menu keeps the shape it was opened for, outlined while it is open. Press the drawing, then Shift+F10 or the Menu key for the menu of the pressed shape, below it.",
        |ui| {
            let theme = Theme::of(ui);
            let (rect, surface) = ui.allocate_exact_size(
                egui::vec2(ui.available_width(), 128.0),
                egui::Sense::click(),
            );
            surface.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Canvas, true, "Drawing of shapes")
            });
            let picked_id = surface.id.with("picked");
            let mut picked: usize = ui.data(|data| data.get_temp(picked_id)).unwrap_or(0);
            let place = |index: usize| {
                SHAPES
                    .get(index)
                    .map(|(_, at, size)| egui::Rect::from_min_size(rect.min + *at, *size))
            };
            let shape_at = |at: egui::Pos2| {
                (0..SHAPES.len())
                    .find(|index| place(*index).is_some_and(|shape| shape.contains(at)))
            };
            if surface.clicked() {
                surface.request_focus();
                if let Some(index) = surface.interact_pointer_pos().and_then(shape_at) {
                    picked = index;
                    ui.data_mut(|data| data.insert_temp(picked_id, picked));
                }
            }
            let mut menu = ContextMenu::new(surface.id.with("menu")).label("Shape actions");
            if let Some(anchor) = place(picked) {
                menu = menu.anchor(anchor);
            }
            let chosen = menu.show(
                &surface,
                |asked| {
                    Some(if asked.keyboard {
                        Some(picked)
                    } else {
                        shape_at(asked.position)
                    })
                },
                |menu, shape: &Option<usize>| {
                    let name = shape
                        .and_then(|index| SHAPES.get(index))
                        .map(|shape| shape.0);
                    menu.section(name.unwrap_or("Paper"));
                    let entries: &[&str] = if name.is_some() {
                        &["Bring to front", "Delete"]
                    } else {
                        &["Paste", "Select all"]
                    };
                    let mut chosen = None;
                    for entry in entries {
                        if menu.item(*entry).clicked() {
                            chosen = Some(format!("{entry}: {}", name.unwrap_or("paper")));
                        }
                    }
                    chosen
                },
            );
            if let Some(Some(chosen)) = chosen {
                log(ui, chosen);
            }
            let open_for: Option<Option<usize>> = menu.target(ui.ctx());
            let corner = rusty_components::theme::radius(theme.tokens.radius);
            let line = egui::Stroke::new(1.0, theme.border());
            let edge = if surface.has_focus() {
                egui::Stroke::new(1.0, theme.accent())
            } else {
                line
            };
            ui.painter().rect(
                rect,
                corner,
                theme.surface(),
                edge,
                egui::StrokeKind::Inside,
            );
            for (index, (name, _, _)) in SHAPES.iter().enumerate() {
                let Some(shape) = place(index) else {
                    continue;
                };
                let fill = if index == picked {
                    theme.selected()
                } else {
                    theme.raised()
                };
                let line = if open_for == Some(Some(index)) {
                    egui::Stroke::new(2.0, theme.accent())
                } else {
                    line
                };
                ui.painter()
                    .rect(shape, corner, fill, line, egui::StrokeKind::Inside);
                ui.painter().text(
                    shape.center(),
                    egui::Align2::CENTER_CENTER,
                    *name,
                    theme.font(theme.tokens.font_size_sm, Weight::Regular),
                    theme.text(),
                );
            }
        },
    );
}

pub fn menubar(ui: &mut Ui, state: &mut BasicState) {
    section(
        ui,
        "Application menus",
        "Open one, then hover the others.",
        |ui| {
            let _ = Menubar::new().show(ui, |bar| {
                let _ = bar.menu("File", |menu| {
                    let _ = menu.add(
                        MenuItem::new("New")
                            .glyph(Glyph::Document)
                            .shortcut("Ctrl+N"),
                    );
                    let _ = menu.add(
                        MenuItem::new("Open…")
                            .glyph(Glyph::Folder)
                            .shortcut("Ctrl+O"),
                    );
                    let _ = menu.submenu(MenuItem::new("Open recent").inset(true), |menu| {
                        let _ = menu.item("notes.md");
                        let _ = menu.item("budget.csv");
                    });
                    menu.separator();
                    let _ = menu.add(MenuItem::new("Quit").inset(true).shortcut("Ctrl+Q"));
                });
                let _ = bar.menu("Edit", |menu| {
                    let _ = menu.add(
                        MenuItem::new("Undo")
                            .glyph(Glyph::ArrowUturnLeft)
                            .shortcut("Ctrl+Z"),
                    );
                    let _ = menu.add(
                        MenuItem::new("Redo")
                            .glyph(Glyph::ArrowUturnRight)
                            .shortcut("Ctrl+Y"),
                    );
                });
                let _ = bar.menu("View", |menu| {
                    let _ = menu.checkbox(&mut state.word_wrap, "Word wrap");
                    let _ = menu.checkbox(&mut state.minimap, "Minimap");
                });
                let _ = bar.menu("Help", |menu| {
                    let _ = menu.item("Documentation");
                    let _ = menu.item("About");
                });
            });
        },
    );
}

pub fn select(ui: &mut Ui, state: &mut BasicState) {
    let fruits = ["Apple", "Banana", "Cherry", "Pear", "Watermelon"];
    section(
        ui,
        "Sizes",
        "The button keeps the widest option's width.",
        |ui| {
            row(ui, |ui| {
                for size in Size::ALL {
                    if ui
                        .add(
                            Select::new(&mut state.fruit, fruits.map(|fruit| (Some(fruit), fruit)))
                                .size(size),
                        )
                        .changed()
                    {
                        log(ui, format!("Picked {}", state.fruit.unwrap_or("none")));
                    }
                }
            });
        },
    );
    section(
        ui,
        "A name too long for the button",
        "It ends in an ellipsis before the arrow; hover the button to read it whole.",
        |ui| {
            let mut pick = 0;
            let long = [(0, "Early apple from the south orchard, second harvest")];
            let _ = ui.add(Select::new(&mut pick, long).width(200.0));
        },
    );
    section(ui, "Placeholder and disabled", "", |ui| {
        row(ui, |ui| {
            let mut none: Option<&str> = None;
            let _ = ui.add(
                Select::new(&mut none, fruits.map(|fruit| (Some(fruit), fruit)))
                    .placeholder("Pick a fruit"),
            );
            ui.add_enabled(
                false,
                Select::new(&mut state.fruit, fruits.map(|fruit| (Some(fruit), fruit))),
            );
        });
    });
}

pub fn progress(ui: &mut Ui, state: &mut BasicState) {
    section(
        ui,
        "Spinner",
        "Two eased turns per cycle while the arc grows and shrinks; the last one is still.",
        |ui| {
            row(ui, |ui| {
                let theme = Theme::of(ui);
                for size in [12.0, 14.0, 16.0, 20.0, 32.0] {
                    ui.add(Spinner::new().size(size));
                }
                ui.add(Spinner::new().size(20.0).color(theme.accent_ink()));
                ui.add(Spinner::new().size(20.0).still(true));
            });
        },
    );
    section(ui, "Progress bars", "", |ui| {
        ui.add(egui::Slider::new(&mut state.progress, 0.0..=1.0).text("Value"));
        ui.add_space(6.0);
        ui.add(ProgressBar::new(state.progress).label("Uploading"));
        ui.add_space(8.0);
        ui.add(ProgressBar::new(1.0).label("Complete"));
        ui.add_space(8.0);
        ui.add(
            ProgressBar::new(0.6)
                .label("Percentage hidden")
                .show_value(false),
        );
        ui.add_space(8.0);
        ui.add(ProgressBar::indeterminate().label("Preparing"));
        ui.add_space(8.0);
        for (tone, size) in [(Tone::Warning, Size::Sm), (Tone::Danger, Size::Lg)] {
            ui.add(ProgressBar::new(0.4).tone(tone).size(size));
            ui.add_space(8.0);
        }
    });
    crate::seek_bar_lab::show(ui, &mut state.seek);
}

pub fn shortcut(ui: &mut Ui) {
    section(ui, "Keycaps and text", "", |ui| {
        row(ui, |ui| {
            ui.add(Shortcut::new(["Ctrl", "K"]).keycaps(true));
            ui.add(Shortcut::new(["Ctrl", "Shift", "P"]).keycaps(true));
            ui.add(Shortcut::new(["Esc"]).keycaps(true));
            ui.add(Shortcut::new(["Ctrl", "S"]));
        });
    });
}

pub fn separator(ui: &mut Ui) {
    section(ui, "Horizontal and vertical", "", |ui| {
        ui.label("Above");
        ui.add(Separator::horizontal());
        ui.label("Below");
        ui.add(Separator::horizontal().label("or"));
        ui.horizontal(|ui| {
            ui.label("Left");
            ui.add(Separator::vertical());
            ui.label("Middle");
            ui.add(Separator::vertical());
            ui.label("Right");
        });
    });
}

fn swatch(ui: &mut Ui, name: &str, color: egui::Color32) {
    let theme = Theme::of(ui);
    ui.vertical(|ui| {
        ui.set_width(96.0);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(96.0, 40.0), egui::Sense::hover());
        ui.painter().rect(
            rect,
            rusty_components::theme::radius(theme.tokens.radius),
            color,
            egui::Stroke::new(1.0, theme.border()),
            egui::StrokeKind::Inside,
        );
        caption(ui, name);
    });
}

/// Swatches in rows of eight, which fit the stage at the labs' width.
fn swatches(ui: &mut Ui, colors: &[(&str, egui::Color32)]) {
    for chunk in colors.chunks(8) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            for (name, color) in chunk {
                swatch(ui, name, *color);
            }
        });
        ui.add_space(6.0);
    }
}

pub fn tokens(ui: &mut Ui) {
    let theme = Theme::of(ui);
    let t = theme.tokens;
    let source = format!(
        "From ui-components@{}.",
        rusty_components::theme::SOURCE_COMMIT
            .get(..7)
            .unwrap_or_default()
    );
    section(ui, "Surfaces and text", &source, |ui| {
        swatches(
            ui,
            &[
                ("text", t.text),
                ("muted", t.muted),
                ("canvas", t.canvas),
                ("surface", t.surface),
                ("raised", t.raised),
                ("border", t.border),
                ("border-strong", t.border_strong),
                ("hover", t.hover),
                ("pressed", t.pressed),
                ("selected", t.selected),
            ]
            .map(|(name, color)| (name, color.color())),
        );
    });
    section(ui, "Accent and tones", "", |ui| {
        swatches(
            ui,
            &[
                ("accent", t.accent),
                ("accent-ink", t.accent_ink),
                ("on-fill", t.on_fill),
                ("focus", t.focus),
                ("info", t.info),
                ("success", t.success),
                ("success-fill", t.success_fill),
                ("warning", t.warning),
                ("warning-fill", t.warning_fill),
                ("danger", t.danger),
                ("danger-fill", t.danger_fill),
            ]
            .map(|(name, color)| (name, color.color())),
        );
    });
    section(ui, "Categories", "", |ui| {
        let names: Vec<String> = (0..12)
            .map(|index| format!("category-{index}-fill"))
            .collect();
        let colors = [
            t.category_0_fill,
            t.category_1_fill,
            t.category_2_fill,
            t.category_3_fill,
            t.category_4_fill,
            t.category_5_fill,
            t.category_6_fill,
            t.category_7_fill,
            t.category_8_fill,
            t.category_9_fill,
            t.category_10_fill,
            t.category_11_fill,
        ];
        let pairs: Vec<(&str, egui::Color32)> = names
            .iter()
            .map(String::as_str)
            .zip(colors.map(rusty_components::theme::Rgba8::color))
            .collect();
        swatches(ui, &pairs);
    });
    section(
        ui,
        "Type scale",
        "Geist, with Geist Mono for code and keys.",
        |ui| {
            for (name, size) in [
                ("2xs", t.font_size_2xs),
                ("xs", t.font_size_xs),
                ("sm", t.font_size_sm),
                ("md", t.font_size_md),
                ("base", t.font_size),
                ("lg", t.font_size_lg),
                ("xl", t.font_size_xl),
                ("2xl", t.font_size_2xl),
            ] {
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [60.0, 18.0],
                        egui::Label::new(RichText::new(name).color(theme.muted())),
                    );
                    ui.label(
                        RichText::new(format!("The quick brown fox · {size:.1}px"))
                            .font(theme.font(size, Weight::Regular)),
                    );
                });
            }
            ui.label(
                RichText::new("Medium 500 · Strong 600")
                    .font(theme.font(t.font_size, Weight::Medium)),
            );
            ui.label(RichText::new("let mono = \"Geist Mono\";").font(theme.mono(t.font_size_md)));
        },
    );
    section(ui, "Control heights and radii", "", |ui| {
        row(ui, |ui| {
            for size in Size::ALL {
                let height = size.control_height(t);
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(72.0, height), egui::Sense::hover());
                ui.painter().rect(
                    rect,
                    rusty_components::theme::radius(t.radius),
                    theme.surface(),
                    egui::Stroke::new(1.0, theme.border()),
                    egui::StrokeKind::Inside,
                );
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    format!("{} {height}", size.name()),
                    theme.font(t.font_size_xs, Weight::Regular),
                    theme.muted(),
                );
            }
        });
        row(ui, |ui| {
            for (name, radius) in [
                ("xs", t.radius_xs),
                ("sm", t.radius_sm),
                ("base", t.radius),
                ("lg", t.radius_lg),
                ("xl", t.radius_xl),
            ] {
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(72.0, 48.0), egui::Sense::hover());
                ui.painter().rect(
                    rect,
                    rusty_components::theme::radius(radius),
                    theme.surface(),
                    egui::Stroke::new(1.0, theme.border_strong()),
                    egui::StrokeKind::Inside,
                );
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    format!("{name} {radius}"),
                    theme.font(t.font_size_xs, Weight::Regular),
                    theme.muted(),
                );
            }
        });
    });
}
