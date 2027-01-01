//! The "Options" sections of the overlay, tab, data view and file labs: one live sample each, its
//! rarer options turned on by switches.

use egui::{AsIdSalt, Context, Id, Ui};
use rusty_components::{
    AgendaRange, Board, BoardColumn, BodyLayout, Button, CalendarEvent, CalendarTime, CalendarView,
    CalendarViewState, ColumnFilter, ConfirmDialog, ConfirmOutcome, Date, Dialog, DialogAction,
    DialogFocus, Drawer, FileField, FileFieldItem, FileUpload, FileUploadItem, FileUploadVariant,
    Glyph, HoverCard, InitialFocus, LoadingCard, LoadingRegion, MultipleFileBehavior, Popover,
    SegmentedChoice, SelectionMode, Size, SortDescriptor, SortDirection, StatusDot, Switch, Table,
    TableColumn, TableState, Tabs, Theme, Timeline, TimelineItem, TimelineRow, ToastContent,
    ToastOptions, ToastQueue, Tone, Tree, TreeNode, TreeState, Variant,
};

use crate::section::{caption, log, row, section};

/// What a sample keeps between frames under `key`.
fn kept<T: Clone + Default + Send + Sync + 'static>(ctx: &Context, key: impl AsIdSalt) -> T {
    let id = Id::unique("lab-options").with(key);
    ctx.data(|data| data.get_temp(id)).unwrap_or_default()
}

/// Keeps `value` under `key` for the next frame.
fn keep<T: Clone + Send + Sync + 'static>(ctx: &Context, key: impl AsIdSalt, value: T) {
    let id = Id::unique("lab-options").with(key);
    ctx.data_mut(|data| data.insert_temp(id, value));
}

/// A row of switches, off at first, whose states are kept under `lab`.
fn switches<const N: usize>(ui: &mut Ui, lab: &str, names: [&str; N]) -> [bool; N] {
    let mut on = [false; N];
    row(ui, |ui| {
        for (value, name) in on.iter_mut().zip(names) {
            *value = kept(ui.ctx(), (lab, name));
            if ui.add(Switch::new(value, name)).changed() {
                keep(ui.ctx(), (lab, name), *value);
            }
        }
    });
    ui.add_space(8.0);
    on
}

/// A button that opens the sample kept under `key`; whether it is open.
fn opener(ui: &mut Ui, key: &str, label: &str) -> bool {
    let mut open: bool = kept(ui.ctx(), key);
    open |= ui.add(Button::new(label)).clicked();
    open
}

/// A dialog's and a confirmation's options.
pub fn dialog(ui: &mut Ui) {
    section(
        ui,
        "Options",
        "Column lays the body out as a column that fills the height. Refusing to be dismissed disables Cancel and the close button; the actions still close it.",
        |ui| {
            let [column, content, no_cancel, held, no_escape, alert, primary] = switches(
                ui,
                "dialog",
                [
                    "Column body",
                    "Footer content",
                    "Without Cancel",
                    "Refuse every dismissal",
                    "Ignore Escape",
                    "Alert",
                    "Start on Save",
                ],
            );
            let mut open = opener(ui, "dialog-open", "Open with these options");
            let mut dialog = Dialog::new("options")
                .title("Rename the shelf")
                .show_close_button(true)
                .primary_action(DialogAction::new("Save"))
                .body_layout(if column {
                    BodyLayout::Column
                } else {
                    BodyLayout::Block
                })
                .alert(alert)
                .dismiss_disabled(held)
                .escape_dismiss_disabled(no_escape || held)
                .initial_focus(if primary {
                    DialogFocus::Primary
                } else {
                    DialogFocus::First
                });
            if content {
                dialog = dialog.footer_content(|ui| caption(ui, "Saved a minute ago"));
            }
            if no_cancel {
                dialog = dialog.cancel_action(None);
            }
            let shown = dialog.show(ui.ctx(), &mut open, |ui, _| {
                caption(ui, "The name shows on every label printed for the shelf.");
                let _ = ui.add(Button::new("Suggest a name").size(Size::Sm));
            });
            if shown.action.is_some() {
                open = false;
            }
            if let Some(reason) = shown.closed {
                log(ui, format!("Options dialog closed: {reason:?}"));
            }
            keep(ui.ctx(), "dialog-open", open);
        },
    );
    section(
        ui,
        "Confirmation options",
        "A third action between Cancel and the confirm action, held pending here while its work runs.",
        |ui| {
            let [secondary, pending, confirm, outside] = switches(
                ui,
                "confirm",
                [
                    "Third action",
                    "Third action pending",
                    "Start on Delete",
                    "Close on an outside press",
                ],
            );
            let mut open = opener(ui, "confirm-open", "Confirm with these options");
            let mut dialog = ConfirmDialog::new("confirm-options", "Delete this list?")
                .message("Its 12 entries go with it.")
                .confirm_label("Delete")
                .secondary_pending(pending)
                .auto_focus_confirm(confirm)
                .outside_dismiss_disabled(!outside);
            if secondary {
                dialog = dialog.secondary_action_label("Archive instead");
            }
            if let Some(outcome) = dialog.show(ui.ctx(), &mut open) {
                open &= outcome == ConfirmOutcome::Cancel;
                log(ui, format!("Confirmation options: {outcome:?}"));
            }
            keep(ui.ctx(), "confirm-open", open);
        },
    );
}

/// A popover's options.
pub fn popover(ui: &mut Ui) {
    section(
        ui,
        "Options",
        "Its distance from the trigger and along it, whether it flips when there is no room, its padding and where the focus starts.",
        |ui| {
            let [far, across, fixed, flush, dialog, no_escape] = switches(
                ui,
                "popover",
                [
                    "24 px away",
                    "40 px along",
                    "Never flip",
                    "No padding",
                    "Focus the popover itself",
                    "Ignore Escape",
                ],
            );
            let trigger = ui.add(Button::new("Open with these options"));
            let mut popover = Popover::new("options")
                .label("Options")
                .cross_offset(if across { 40.0 } else { 0.0 })
                .should_flip(!fixed)
                .flush(flush)
                .escape_dismiss_disabled(no_escape)
                .initial_focus(if dialog {
                    InitialFocus::Dialog
                } else {
                    InitialFocus::First
                });
            if far {
                popover = popover.offset(24.0);
            }
            let _ = popover.show(&trigger, |ui, close| {
                caption(ui, "Drawn with the options above.");
                if ui.add(Button::new("Close").size(Size::Sm)).clicked() {
                    close.close();
                }
            });
        },
    );
}

/// A hover card's options.
pub fn hover_card(ui: &mut Ui) {
    section(
        ui,
        "Options",
        "A held card is open without the pointer until Escape closes it; let go and held anew, it opens again.",
        |ui| {
            let [held, quick, slow, far, arrow] = switches(
                ui,
                "hover-card",
                [
                    "Held",
                    "Without the delay",
                    "Close after 2 seconds",
                    "24 px away",
                    "Arrow",
                ],
            );
            let trigger = ui.add(Button::new("Rest here"));
            let mut card = HoverCard::new("options")
                .label("Options")
                .held(held)
                .show_arrow(arrow);
            if quick {
                card = card.delay(0);
            }
            if slow {
                card = card.close_delay(2_000);
            }
            if far {
                card = card.offset(24.0);
            }
            let _ = card.show(&trigger, |ui| caption(ui, "Drawn with the options above."));
            ui.add_space(80.0);
        },
    );
}

/// A drawer's options.
pub fn drawer(ui: &mut Ui) {
    section(
        ui,
        "Options",
        "Escape during a swipe puts the drawer back, whether Escape closes it or not.",
        |ui| {
            let [held, no_escape] =
                switches(ui, "drawer", ["Refuse every dismissal", "Ignore Escape"]);
            let mut open = opener(ui, "drawer-open", "Open with these options");
            let shown = Drawer::new("options")
                .title("Filters")
                .show_close_button(true)
                .dismiss_disabled(held)
                .escape_dismiss_disabled(no_escape || held)
                .show(ui.ctx(), &mut open, |ui, close| {
                    caption(ui, "The button closes it whatever the options say.");
                    if ui.add(Button::new("Done").size(Size::Sm)).clicked() {
                        close.close();
                    }
                });
            if let Some(reason) = shown.closed {
                log(ui, format!("Options drawer closed: {reason:?}"));
            }
            keep(ui.ctx(), "drawer-open", open);
        },
    );
}

/// How long a toast stays and where the region is. Returns its distance from the end edge.
pub fn toast(ui: &mut Ui, queue: &ToastQueue) -> f32 {
    section(
        ui,
        "How long it stays",
        "A timeout of its own, or none: the toast stays until it is dismissed.",
        |ui| {
            row(ui, |ui| {
                for (label, timeout) in [("One second", 1_000), ("Until dismissed", 0)] {
                    if ui.add(Button::new(label)).clicked() {
                        queue.add(
                            ToastContent::new(label),
                            ToastOptions::default().timeout(timeout),
                        );
                    }
                }
            });
        },
    );
    let mut inset = 0.0;
    section(
        ui,
        "Beside a panel",
        "Further from the end edge, the toasts leave a panel there free.",
        |ui| {
            let [beside] = switches(ui, "toast", ["360 px from the edge"]);
            inset = if beside { 360.0 } else { 0.0 };
        },
    );
    inset
}

/// A loading region's options.
pub fn loading_region(ui: &mut Ui) {
    section(
        ui,
        "Options",
        "With a delay the overlay shows only once loading takes that long. Over the whole window it ends by itself after three seconds.",
        |ui| {
            let [loading, delayed] = switches(ui, "loading", ["Loading", "After one second"]);
            let now = ui.input(|input| input.time);
            let mut until: f64 = kept(ui.ctx(), "loading-until");
            if ui
                .add(Button::new("Cover the window for 3 seconds"))
                .clicked()
            {
                until = now + 3.0;
                keep(ui.ctx(), "loading-until", until);
            }
            let _ = LoadingRegion::new("options")
                .loading(loading || now < until)
                .fullscreen(now < until)
                .delay(if delayed { 1_000 } else { 0 })
                .card(LoadingCard::new().label("Sorting the shelf"))
                .show(ui, |ui| {
                    ui.set_min_height(140.0);
                    ui.set_width(ui.available_width());
                    caption(ui, "Forty books by title.");
                });
            if now < until {
                ui.ctx().request_repaint();
            }
        },
    );
}

/// The glyphs, counts and descriptions of tabs.
pub fn tabs(ui: &mut Ui) {
    section(
        ui,
        "Options",
        "A glyph before each label, a count after it (Archive holds 140), a description for assistive technology and a dot for unsaved changes, which moves no label.",
        |ui| {
            let [icons, counts, low, described, unsaved] = switches(
                ui,
                "tabs",
                [
                    "Glyphs",
                    "Counts",
                    "Counts to 9",
                    "Descriptions",
                    "Unsaved draft",
                ],
            );
            let mut current: usize = kept(ui.ctx(), "tab");
            let mut tabs = Tabs::new(&mut current, [(0, "Inbox"), (1, "Drafts"), (2, "Archive")]);
            if icons {
                tabs = tabs.icons(vec![
                    Some(Glyph::Envelope),
                    Some(Glyph::PencilSquare),
                    Some(Glyph::Folder),
                ]);
            }
            if counts {
                tabs = tabs.counts(vec![3, 0, 140]);
            }
            if low {
                tabs = tabs.count_max(9);
            }
            if described {
                tabs =
                    tabs.descriptions(vec![Some("Unread messages first".to_owned()), None, None]);
            }
            if unsaved {
                let dot = StatusDot::new(Tone::Warning, "Unsaved changes");
                tabs = tabs.statuses(vec![None, Some(dot)]);
            }
            let _ = ui.add(tabs);
            keep(ui.ctx(), "tab", current);
        },
    );
}

/// Segments that show glyphs alone.
pub fn segmented(ui: &mut Ui) {
    section(
        ui,
        "Glyphs alone",
        "Each segment is a square named by its label, which its tooltip shows.",
        |ui| {
            let mut view: usize = kept(ui.ctx(), "segment");
            let _ = ui.add(
                SegmentedChoice::new(&mut view, [(0, "List"), (1, "Folders"), (2, "Pages")])
                    .icon_only(vec![Glyph::Bars3, Glyph::Folder, Glyph::Document]),
            );
            keep(ui.ctx(), "segment", view);
        },
    );
}

/// A book of the table's sample and the volumes under it.
struct Book {
    title: &'static str,
    shelf: &'static str,
    volumes: &'static [Self],
}

const fn book(title: &'static str, shelf: &'static str, volumes: &'static [Book]) -> Book {
    Book {
        title,
        shelf,
        volumes,
    }
}

static BOOKS: [Book; 4] = [
    book("A field guide to moss", "North", &[]),
    book(
        "Bridges by hand",
        "South",
        &[
            book("Stone and arch", "South", &[]),
            book("Rope and plank", "East", &[]),
        ],
    ),
    book("Clouds and weather", "North", &[]),
    book("Dyes from the garden", "East", &[]),
];

/// A table's options.
pub fn table(ui: &mut Ui) {
    section(
        ui,
        "Options",
        "An owner that sorts and filters gets the reader's wishes and gives the rows: here it only names them. While the owner filters, these are the first 4 of 40 rows.",
        |ui| {
            let [owner_sorts, owner_filters, keep_one, tree] = switches(
                ui,
                "table",
                [
                    "The owner sorts",
                    "The owner filters",
                    "Keep one row selected",
                    "Expand from the shelf",
                ],
            );
            let mut state = kept::<Option<TableState>>(ui.ctx(), "table").unwrap_or_default();
            let columns = [
                TableColumn::new("title", "Title", |book: &Book| book.title.into())
                    .sortable(true)
                    .export_text(|book: &Book| format!("{} ({})", book.title, book.shelf)),
                TableColumn::new("shelf", "Shelf", |book: &Book| book.shelf.into())
                    .sortable(true)
                    .filter(ColumnFilter::Text),
            ];
            let mut table = Table::new("Books", &BOOKS, &columns, |book| book.title.to_owned())
                .child_rows(|book| book.volumes)
                .selection_mode(SelectionMode::Single)
                .disallow_empty_selection(keep_one)
                .sorted_by_owner(owner_sorts)
                .filtered_by_owner(owner_filters);
            if owner_filters {
                table = table.page_size(4).row_count(40);
            }
            if tree {
                table = table.tree_column("shelf");
            }
            let _ = table.show(ui, &mut state);
            let sort = state.sort.first().map_or_else(
                || "none".to_owned(),
                |SortDescriptor { column, direction }| {
                    let way = match direction {
                        SortDirection::Ascending => "ascending",
                        SortDirection::Descending => "descending",
                    };
                    format!("{column}, {way}")
                },
            );
            caption(ui, &format!("Asked order: {sort}."));
            keep(ui.ctx(), "table", Some(state));
        },
    );
}

/// A tree's options.
pub fn tree(ui: &mut Ui) {
    section(
        ui,
        "Options",
        "A picker's tree, a wider indent, a short menu of its own and labels the caller draws.",
        |ui| {
            let [picker, wide, menu, painted] = switches(
                ui,
                "tree",
                ["Picker", "32 px indent", "Own menu", "Own labels"],
            );
            let nodes = [
                TreeNode::new("garden", "Garden").children(vec![
                    TreeNode::new("beds", "Beds").children(vec![TreeNode::new("mint", "Mint")]),
                    TreeNode::new("pond", "Pond"),
                ]),
                TreeNode::new("shed", "Shed"),
            ];
            let mut state = kept::<Option<TreeState>>(ui.ctx(), "tree").unwrap_or_default();
            let mut paint = |ui: &mut Ui, node: &TreeNode, at: rusty_components::TreeRowLabel| {
                let theme = Theme::of(ui);
                ui.painter().text(
                    at.rect.left_center(),
                    egui::Align2::LEFT_CENTER,
                    node.label.to_uppercase(),
                    egui::FontId::proportional(theme.tokens.font_size_sm),
                    theme.muted(),
                );
            };
            let mut tree = Tree::new("options", "Places")
                .selection_mode(SelectionMode::Single)
                .picker(picker);
            if wide {
                tree = tree.indent(32.0);
            }
            if menu {
                tree = tree.item_menu(|_| vec![("open".to_owned(), "Open".to_owned())]);
            }
            if painted {
                tree = tree.label_painter(&mut paint);
            }
            ui.set_max_width(320.0);
            let shown = tree.show(ui, &nodes, &mut state, |_, _| {});
            if let Some((node, entry)) = shown.menu_action {
                log(ui, format!("Menu {entry} on {node}"));
            }
            keep(ui.ctx(), "tree", Some(state));
        },
    );
}

/// A board's options.
pub fn board(ui: &mut Ui) {
    section(
        ui,
        "Options",
        "The caller's controls in the column headers, and a lane that starts collapsed.",
        |ui| {
            let columns = [
                BoardColumn::new("todo", "To do"),
                BoardColumn::new("done", "Done"),
            ];
            let lanes = [
                rusty_components::BoardLane::new("kitchen", "Kitchen"),
                rusty_components::BoardLane::new("hall", "Hall"),
            ];
            let cards = [
                ("shelf", "Put up the shelf", "todo", "kitchen"),
                ("lamp", "Change the lamp", "done", "kitchen"),
                ("coat", "Mend the coat hook", "todo", "hall"),
            ];
            let mut pressed = None;
            let _ = Board::new(
                "Chores",
                &columns,
                &cards,
                |card| card.0.to_owned(),
                |card| card.2.to_owned(),
            )
            .text(|card| card.1.to_owned())
            .lanes(&lanes, |card| card.3.to_owned())
            .default_collapsed_lanes(&["hall"])
            .column_actions(|ui, column| {
                let sort = Button::icon(Glyph::ArrowsUpDown, format!("Sort {}", column.title));
                if ui
                    .add(sort.variant(Variant::Ghost).size(Size::Sm))
                    .clicked()
                {
                    pressed = Some(column.title.clone());
                }
            })
            .show(ui, |ui, card, _| {
                ui.label(card.1);
            });
            if let Some(title) = pressed {
                log(ui, format!("Sort {title}"));
            }
        },
    );
}

/// A calendar's options.
pub fn calendar_view(ui: &mut Ui) {
    section(
        ui,
        "Options",
        "Fewer events in a month's cell, longer bars for short events, an agenda of the whole month with its empty days, and events of which only the walk may move.",
        |ui| {
            let [few, tall, month, empty, guarded] = switches(
                ui,
                "calendar",
                [
                    "One event a day",
                    "Short events as an hour",
                    "Agenda of the month",
                    "Agenda with empty days",
                    "Only the walk may move",
                ],
            );
            let day = Date::from_days(20_523);
            let mut state = kept::<Option<CalendarViewState>>(ui.ctx(), "calendar")
                .unwrap_or_else(|| CalendarViewState::new(day));
            let at = |hour, minute| CalendarTime::new(day, hour, minute);
            let events = [
                CalendarEvent::timed("walk", "Walk", at(9, 0), at(9, 30)),
                CalendarEvent::timed("call", "Call", at(10, 0), at(10, 10)),
                CalendarEvent::all_day("fair", "Fair", day, day),
            ];
            let mut view = CalendarView::new("Small calendar", &events, &mut state)
                .today(day)
                .editable(true)
                .agenda_range(if month {
                    AgendaRange::Month
                } else {
                    AgendaRange::Week
                })
                .agenda_empty_days(empty);
            if few {
                view = view.max_events(1);
            }
            if tall {
                view = view.min_event_minutes(60);
            }
            if guarded {
                view = view.can_change(|event, _| event.id == "walk");
            }
            let _ = view.show(ui);
            keep(ui.ctx(), "calendar", Some(state));
        },
    );
}

/// Which changes of a timeline the owner takes.
pub fn timeline(ui: &mut Ui) {
    section(
        ui,
        "Changes the owner allows",
        "Both bars are editable, but only the first may move and neither may be resized.",
        |ui| {
            let rows = [TimelineRow::new("house", "House")];
            let start = Date::from_days(20_520);
            let end = Date::from_days(20_523);
            let items = [
                TimelineItem::bar("paint", "house", "Paint", start, end),
                TimelineItem::bar(
                    "floor",
                    "house",
                    "Floor",
                    Date::from_days(20_526),
                    Date::from_days(20_530),
                ),
            ];
            let shown = Timeline::new("House plan", &rows, &items)
                .editable(true)
                .can_change(|item, kind| {
                    item.id == "paint" && kind == rusty_components::TimelineChangeKind::Move
                })
                .show(ui);
            if let Some(change) = shown.change {
                log(ui, format!("Asked to move {}", change.next.label));
            }
        },
    );
}

/// A file field's options.
pub fn file_field(ui: &mut Ui) {
    section(
        ui,
        "Options",
        "The caller's own actions and preview for a held file, a smallest size, whole folders, and an offer of several files to a field of one.",
        |ui| {
            let [actions, preview, folders, refuse, quiet] = switches(
                ui,
                "file-field",
                [
                    "Own actions",
                    "Own preview",
                    "Folders",
                    "Refuse several files",
                    "No title for removed files",
                ],
            );
            let saved = vec![FileFieldItem::new("plan", "Plan.pdf").size(82_000)];
            let mut held = kept::<Option<Vec<FileFieldItem>>>(ui.ctx(), "files")
                .unwrap_or_else(|| saved.clone());
            let mut field = FileField::new("Plan", &mut held)
                .committed(saved)
                .min_size(1_000)
                .accept_directory(folders)
                .hide_removed_label(quiet)
                .show_restore_button(true)
                .multiple_file_behavior(if refuse {
                    MultipleFileBehavior::Reject
                } else {
                    MultipleFileBehavior::First
                })
                .description("At least 1 KB");
            if actions {
                field = field.file_actions(|ui, _| {
                    let _ = ui.add(Button::icon(Glyph::Link, "Copy link").size(Size::Sm));
                    true
                });
            }
            if preview {
                field = field.file_preview(|ui, file| {
                    caption(ui, &file.name.to_uppercase());
                    true
                });
            }
            let _ = field.show(ui);
            keep(ui.ctx(), "files", Some(held));
        },
    );
}

/// An upload's options.
pub fn file_upload(ui: &mut Ui) {
    section(
        ui,
        "Options",
        "A drop zone that takes a folder's files, with the caller's own preview and actions for each listed file.",
        |ui| {
            let files = [FileUploadItem::new("notes", "Notes.txt").size(2_000)];
            let shown = FileUpload::new("Import notes")
                .file_preview(|ui, file| {
                    caption(ui, &file.name.to_uppercase());
                    true
                })
                .file_actions(|ui, _| {
                    let _ = ui.add(Button::icon(Glyph::Link, "Copy link").size(Size::Sm));
                    true
                })
                .variant(FileUploadVariant::Dropzone)
                .accept_directory(true)
                .min_size(1_000)
                .files(&files)
                .show(ui);
            if shown.browse_requested {
                log(ui, "Asked for a folder");
            }
        },
    );
}
