//! What overlays and the lists of pickers owe the reader wherever they open: placement in a small
//! window, the Escape key, and where focus goes. Driven by role and label as a user would.

use egui::{Key, Pos2, Rect, Role, pos2, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    Button, CascaderField, CascaderOption, ColorField, Combobox, Command, CommandPalette,
    ConfirmDialog, ConfirmOutcome, Date, DateTimeField, Dialog, DialogAction, DialogFocus,
    Disclosure, Drawer, DropdownMenu, EmojiPicker, Input, LeaveDecision, LoadingCard,
    LoadingRegion, NavigationLink, NavigationMenu, PeoplePicker, PeriodField, PickerOption,
    PickerPerson, Placement, Popover, RelativeDateField, Select, SelectField, ToastContent,
    ToastOptions, ToastQueue, ToastRegion, TooltipExt as _, Tour, TourStep, TourTarget,
    UnsavedChangesGuard, UnsavedEditor, context_menu,
};

use super::menus::{PASSES, click, focus, press, settle, sized};
use super::support::{
    Drive as _, calendar_button, focused_label, page_of, wheel_event, window_of, zoomed_scene,
};

fn harness<S>(state: S, app: impl FnMut(&mut egui::Ui, &mut S) + 'static) -> Harness<'static, S> {
    sized(vec2(900.0, 700.0), state, app)
}

fn shown<S>(harness: &Harness<'_, S>, label: &str) -> bool {
    harness.query_all_by_label(label).next().is_some()
}

fn click_at<S>(harness: &mut Harness<'_, S>, at: Pos2) {
    harness.hover_at(at);
    harness.drag_at(at);
    harness.drop_at(at);
    harness.run_steps(PASSES);
}

// --- Escape --------------------------------------------------------------------------------------

/// Every picker and menu that opens over the page it is on.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Picker {
    Select,
    Combobox,
    People,
    #[cfg(feature = "data-views")]
    Zone,
    Relative,
    Date,
    Period,
    Color,
    Cascader,
    Navigation,
    Menu,
    PlainSelect,
    Context,
}

impl Picker {
    const ALL: &[Self] = &[
        Self::Select,
        Self::Combobox,
        Self::People,
        #[cfg(feature = "data-views")]
        Self::Zone,
        Self::Relative,
        Self::Date,
        Self::Period,
        Self::Color,
        Self::Cascader,
        Self::Navigation,
        Self::Menu,
        Self::PlainSelect,
        Self::Context,
    ];

    /// Draws it, named "Pick", with 40 choices where it takes a list.
    fn show(self, ui: &mut egui::Ui, value: &mut Option<String>) {
        let now = Date::new(2026, 3, 5).map_or(0, Date::days) as f64 * 86_400.0;
        match self {
            Self::Select => {
                SelectField::single("Pick", value)
                    .options(options())
                    .show(ui);
            }
            Self::Combobox => {
                Combobox::single("pick", value)
                    .label("Pick")
                    .default_items(options())
                    .show(ui);
            }
            Self::People => {
                PeoplePicker::single("Pick", value)
                    .recent(
                        (0..5).map(|n| PickerPerson::new(format!("u{n}"), format!("Person {n}"))),
                    )
                    .show(ui);
            }
            #[cfg(feature = "data-views")]
            Self::Zone => {
                rusty_components::TimeZoneField::new("Pick", value).show(ui);
            }
            Self::Relative => {
                RelativeDateField::date("Pick", value).now(now).show(ui);
            }
            Self::Date => {
                DateTimeField::date("Pick", value).now(now).show(ui);
            }
            Self::Period => {
                PeriodField::month("Pick", value).now(now).show(ui);
            }
            Self::Color => {
                ColorField::new("Pick", value).show(ui);
            }
            Self::Cascader => {
                let options = [
                    CascaderOption::new("a", "Alpha"),
                    CascaderOption::new("b", "Beta"),
                ];
                CascaderField::new("Pick", &mut None)
                    .options(&options)
                    .show(ui);
            }
            Self::Navigation => {
                NavigationMenu::new("Main")
                    .open_on_hover(false)
                    .show(ui, |nav| {
                        nav.item("pick", "Pick", |panel| {
                            panel.link(NavigationLink::new("Planting"));
                        });
                    });
            }
            Self::Menu => {
                let _ = DropdownMenu::new("Pick").show(ui, |menu| {
                    let _ = menu.item("One");
                });
            }
            Self::PlainSelect => {
                let _ = ui.add(Select::new(&mut 0, [(0, "Zero"), (1, "One")]));
            }
            Self::Context => {
                context_menu(&ui.add(Button::new("Pick")), |menu| {
                    let _ = menu.item("One");
                });
            }
        }
    }

    /// Opens it as a reader with a mouse does.
    fn open<S>(self, harness: &mut Harness<'_, S>) {
        match self {
            Self::Select | Self::Relative => {
                harness.click(Role::ComboBox, "Pick");
            }
            #[cfg(feature = "data-views")]
            Self::Zone => {
                harness.click(Role::ComboBox, "Pick");
            }
            Self::Combobox | Self::People => {
                settle(harness.focus(Role::EditableComboBox, "Pick"));
                harness.key_press(Key::ArrowDown);
            }
            Self::Date => calendar_button(harness).click(),
            Self::PlainSelect => harness.get_by_role(Role::ComboBox).click(),
            Self::Context => harness.get_by_label("Pick").click_secondary(),
            Self::Period | Self::Color | Self::Cascader | Self::Navigation | Self::Menu => {
                harness.click(Role::Button, "Pick");
            }
        }
        settle(harness);
    }
}

fn options() -> Vec<PickerOption> {
    (0..40)
        .map(|index| PickerOption::new(format!("o{index}"), format!("Fruit {index}")))
        .collect()
}

#[derive(Clone, Copy, Debug)]
enum Host {
    Dialog,
    Drawer,
    Popover,
}

struct Hosted {
    open: bool,
    value: Option<String>,
}

// RC-OVERLAY-2.1: with a picker or a menu open inside a dialog, a drawer or a popover, Escape
// closes the picker and leaves what holds it open; the next Escape closes that.
#[test]
fn escape_closes_a_list_before_the_overlay_around_it() {
    let mut wrong = Vec::new();
    for host in [Host::Dialog, Host::Drawer, Host::Popover] {
        for &picker in Picker::ALL {
            let mut harness = harness(
                Hosted {
                    open: true,
                    value: None,
                },
                move |ui, state: &mut Hosted| {
                    let (open, value) = (&mut state.open, &mut state.value);
                    let ctx = ui.ctx().clone();
                    match host {
                        Host::Dialog => {
                            Dialog::new("host").title("Host").show(&ctx, open, |ui, _| {
                                picker.show(ui, value);
                            });
                        }
                        Host::Drawer => {
                            Drawer::new("host").title("Host").show(&ctx, open, |ui, _| {
                                picker.show(ui, value);
                            });
                        }
                        Host::Popover => {
                            let anchor =
                                Rect::from_min_size(Pos2::new(300.0, 20.0), vec2(60.0, 30.0));
                            Popover::new("host").title("Host").show_open(
                                &ctx,
                                open,
                                None,
                                anchor,
                                |ui, _| picker.show(ui, value),
                            );
                        }
                    }
                },
            );
            let count = |harness: &Harness<'_, Hosted>| harness.query_all_by(|_| true).count();
            let closed = count(&harness);
            picker.open(&mut harness);
            assert!(count(&harness) > closed, "{picker:?} opens in a {host:?}");
            press(&mut harness, Key::Escape);
            if !harness.state().open || count(&harness) != closed {
                wrong.push((host, picker, "closes both, or not its list"));
                continue;
            }
            press(&mut harness, Key::Escape);
            if harness.state().open {
                wrong.push((host, picker, "keeps its host open"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

// --- Tour ----------------------------------------------------------------------------------------

// RC-TOUR-1.5: a step whose target is out of sight shows inside the window, without an arrow,
// so its buttons can be reached; once the target shows, the step points at it.
#[test]
fn a_tour_step_for_a_target_out_of_sight_stays_in_the_window() {
    let window = Rect::from_min_size(Pos2::ZERO, vec2(600.0, 400.0));
    for rect in [
        None,
        Some(Rect::from_min_size(
            Pos2::new(20.0, 5000.0),
            vec2(80.0, 30.0),
        )),
    ] {
        let mut harness = sized(window.size(), (true, 0), move |ui, (open, step)| {
            let mut deep = egui::Id::NULL;
            egui::ScrollArea::vertical()
                .max_height(200.0)
                .show(ui, |ui| {
                    for line in 0..60 {
                        ui.label(format!("Line {line}"));
                        if line == 40 {
                            deep = ui.add(Button::new("Deep")).id;
                        }
                    }
                });
            let target = rect.map_or(TourTarget::Widget(deep), TourTarget::Rect);
            let steps = [TourStep::new("Here", "Look at this.").target(target)];
            Tour::new("tour", &steps).show(ui.ctx(), open, step);
        });
        let finish = harness.get_by_role_and_label(Role::Button, "Finish");
        assert!(window.contains_rect(finish.rect()), "{:?}", finish.rect());
        finish.click();
        harness.run_steps(PASSES);
        assert!(!harness.state().0);
    }
}

// --- Toasts --------------------------------------------------------------------------------------

/// Draws one pass at `time` seconds.
fn pass_at<S>(harness: &mut Harness<'_, S>, time: f64) {
    harness.input_mut().time = Some(time);
    harness.step();
}

// RC-TOAST-1.2: a toast's lifetime starts when it first shows, however long nothing was drawn
// before it; so does the lifetime an update gives.
#[test]
fn a_toast_added_after_a_pause_lives_its_whole_time() {
    let queue = ToastQueue::new();
    let shown_queue = queue.clone();
    let mut harness = page_of(None, move |ui, add: &mut Option<&'static str>| {
        if let Some(title) = add.take() {
            shown_queue.add(ToastContent::new(title), ToastOptions::default());
        }
        ToastRegion::new(&shown_queue).show(ui.ctx());
    });
    pass_at(&mut harness, 1.0);
    *harness.state_mut() = Some("Saved");
    pass_at(&mut harness, 61.0);
    assert_eq!(queue.toasts().len(), 1, "it shows");
    pass_at(&mut harness, 65.5);
    assert_eq!(queue.toasts().len(), 1, "still within its five seconds");
    pass_at(&mut harness, 66.5);
    assert_eq!(queue.toasts().len(), 0, "its time is up");

    let key = queue.add(
        ToastContent::new("Saving").pending(true),
        ToastOptions::default(),
    );
    pass_at(&mut harness, 70.0);
    queue.update(key, ToastContent::new("Saved"), Some(5000));
    pass_at(&mut harness, 100.0);
    assert_eq!(
        queue.toasts().len(),
        1,
        "an update counts from its own pass"
    );
    pass_at(&mut harness, 105.5);
    assert_eq!(queue.toasts().len(), 0);
}

// RC-TOAST-1.2, 1.3: a waiting toast's lifetime starts when its turn comes.
#[test]
fn a_waiting_toast_starts_its_time_when_it_shows() {
    let queue = ToastQueue::new().max_visible(1);
    let shown_queue = queue.clone();
    let mut harness = Harness::new_ui(move |ui| {
        ToastRegion::new(&shown_queue).show(ui.ctx());
    });
    pass_at(&mut harness, 1.0);
    queue.add(ToastContent::new("Second"), ToastOptions::default());
    let first = queue.add(ToastContent::new("First"), ToastOptions::default());
    pass_at(&mut harness, 2.0);
    queue.close(first);
    pass_at(&mut harness, 60.0);
    pass_at(&mut harness, 64.0);
    assert_eq!(queue.toasts().len(), 1, "its five seconds run from 60");
}

// RC-TOAST-2.4: a region beside a panel leaves the panel free, gets narrower where that takes it,
// and stays on the screen where there is no room.
#[test]
fn a_region_beside_a_panel_leaves_its_controls_free() {
    let edges = |inset: f32| {
        let queue = ToastQueue::new();
        queue.add(ToastContent::new("Saved"), ToastOptions::default());
        let mut harness = Harness::builder()
            .with_size(egui::vec2(800.0, 400.0))
            .build_ui(move |ui| {
                ToastRegion::new(&queue).end_inset(inset).show(ui.ctx());
            });
        harness.run_steps(3);
        let region = harness.get_by_label("Notifications").rect();
        let dismiss = harness.get_by_label("Dismiss").rect();
        assert!(dismiss.right() <= region.right() && dismiss.bottom() <= 400.0);
        (region.left().round(), region.right().round())
    };
    assert_eq!(edges(0.0), (384.0, 784.0));
    assert_eq!(edges(300.0), (84.0, 484.0));
    assert_eq!(edges(500.0), (16.0, 284.0));
    assert_eq!(edges(700.0), (16.0, 256.0));
}

// --- Placement -----------------------------------------------------------------------------------

/// The panels over the page that reach out of `window`.
fn outside<S>(harness: &Harness<'_, S>, window: Rect) -> Vec<Rect> {
    harness.ctx.memory(|memory| {
        memory
            .layer_ids()
            .filter(|layer| layer.order == egui::Order::Foreground)
            .filter_map(|layer| memory.area_rect(layer.id))
            .filter(|rect| !window.contains_rect(*rect))
            .collect()
    })
}

// RC-OVERLAY-1.1, 1.5: wherever its field is, an open picker lies inside the window; one with too
// little room on either side takes the side with more and scrolls.
#[test]
fn a_picker_opens_inside_the_window() {
    let mut wrong = Vec::new();
    for size in [vec2(900.0, 700.0), vec2(640.0, 480.0), vec2(420.0, 300.0)] {
        for place in [0.0, 0.5, 1.0] {
            // A navigation panel hangs under its bar wherever that is, as its reference's does.
            for picker in Picker::ALL
                .iter()
                .copied()
                .filter(|picker| *picker != Picker::Navigation)
            {
                let window = Rect::from_min_size(Pos2::ZERO, size);
                let mut harness = sized(size, None, move |ui, value: &mut Option<String>| {
                    ui.add_space((size.y - 90.0) * place);
                    picker.show(ui, value);
                });
                picker.open(&mut harness);
                let panels = outside(&harness, window);
                if !panels.is_empty() {
                    wrong.push((picker, size, place, panels));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

// RC-OVERLAY-1.5: the last option of a list cut to the room can be reached.
#[test]
fn the_last_option_of_a_cut_list_is_seen() {
    let mut harness = harness(None, |ui, value: &mut Option<String>| {
        ui.add_space(340.0);
        SelectField::single("Pick", value)
            .options(options())
            .show(ui);
    });
    Picker::Select.open(&mut harness);
    for _ in 0..45 {
        harness.press(Key::ArrowDown).step();
    }
    harness.run_steps(PASSES);
    let last = harness.rect_of(Role::ListBoxOption, "Fruit 39");
    assert!(last.bottom() <= 700.0 - 8.0, "{last:?}");
}

// RC-OVERLAY-1.5: a popover too tall for either side scrolls its content.
#[test]
fn a_tall_popover_scrolls() {
    for non_modal in [false, true] {
        let mut harness = sized(vec2(420.0, 300.0), (), move |ui, ()| {
            ui.add_space(120.0);
            let trigger = ui.add(Button::new("Pick"));
            Popover::new("tall")
                .label("Tall")
                .non_modal(non_modal)
                .show(&trigger, |ui, _| {
                    for line in 0..30 {
                        ui.label(format!("Line {line}"));
                    }
                    ui.add(Button::new("Last"));
                });
        });
        click(&mut harness, "Pick");
        harness.get_by_label("Last").scroll_to_me();
        harness.run_steps(PASSES);
        let last = harness.rect_of_label("Last");
        assert!(last.top() >= 0.0 && last.bottom() <= 300.0, "{last:?}");
    }
}

// --- Popover -------------------------------------------------------------------------------------

/// A non-modal popover's button above a text field, and a button.
fn header(ui: &mut egui::Ui, text: &mut String) {
    let trigger = ui.add(Button::new("Pick"));
    Popover::new("p")
        .label("Panel")
        .non_modal(true)
        .show(&trigger, |ui, _| {
            ui.add(Button::new("Inside"));
        });
    // Clear of the open panel.
    ui.add_space(200.0);
    ui.add(Input::new(text).label("Notes").id_salt("n"));
    ui.add(Button::new("Other"));
}

// RC-POPOVER-2.3: a non-modal popover opens by a click while a field drawn after it has focus.
#[test]
fn a_non_modal_popover_opens_while_a_later_field_has_focus() {
    let mut harness = harness(String::new(), header);
    harness.click(Role::TextInput, "Notes").run_steps(PASSES);
    click(&mut harness, "Pick");
    assert!(shown(&harness, "Inside"));
    click(&mut harness, "Pick");
    assert!(!shown(&harness, "Inside"), "its trigger closes it");
}

// RC-POPOVER-2.3: a press on the page, a button or a field closes it and goes through.
#[test]
fn a_press_outside_closes_a_non_modal_popover() {
    for target in ["page", "Other", "Notes"] {
        let mut harness = harness(String::new(), header);
        click(&mut harness, "Pick");
        click(&mut harness, "Inside");
        assert!(shown(&harness, "Inside"), "a press inside keeps it");
        let at = match target {
            "page" => Pos2::new(700.0, 600.0),
            label => harness.rect_of_label(label).center(),
        };
        click_at(&mut harness, at);
        assert!(!shown(&harness, "Inside"), "{target}");
    }
    let mut harness = harness(String::new(), header);
    click(&mut harness, "Pick");
    harness.click(Role::TextInput, "Notes").run_steps(PASSES);
    assert_eq!(focused_label(&harness).as_deref(), Some("Notes"));
}

// --- Loading -------------------------------------------------------------------------------------

// RC-LOADING-3.3: a region with little or nothing in it yet shows the card at a readable width,
// and a card in no room at all draws without failing.
#[test]
fn a_loading_card_fits_an_empty_region() {
    let empty = harness((), |ui, ()| {
        LoadingRegion::new("r").loading(true).show(ui, |_| ());
    });
    let card = empty.get_by_role(Role::Status).rect();
    assert!(card.width() >= 200.0 && card.left() >= 0.0, "{card:?}");
    let small = harness((), |ui, ()| {
        LoadingRegion::new("r").loading(true).show(ui, |ui| {
            ui.label("text");
        });
    });
    assert!(small.get_by_role(Role::Status).rect().width() >= 200.0);
    for width in [0.0, 20.0, 31.0, 40.0] {
        let narrow = harness((), move |ui, ()| {
            let room = Rect::from_min_size(Pos2::new(8.0, 8.0), vec2(width, 300.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(room), |ui| {
                ui.add(LoadingCard::new().hint("Reading").step(1, 2));
            });
        });
        assert!(narrow.query_by_role(Role::Status).is_some());
    }
}

// --- What assistive technology hears -------------------------------------------------------------

/// Whether a node named `label` is within reach of assistive technology.
fn reachable<S>(harness: &Harness<'_, S>, label: &str) -> bool {
    harness
        .query_all_by_label(label)
        .any(|node| !node.accesskit_node().is_hidden())
}

/// The overlays that block the page.
const MODAL: [&str; 6] = ["dialog", "confirm", "drawer", "popover", "tour", "palette"];

/// Draws the overlay `kind`, named "Host", with one button in it.
fn host_overlay(
    ctx: &egui::Context,
    kind: &str,
    open: &mut bool,
    trigger: Option<&egui::Response>,
) {
    let inside = |ui: &mut egui::Ui| {
        ui.add(Button::new("Inside"));
    };
    match kind {
        "dialog" => {
            let dialog = Dialog::new("host").title("Host");
            dialog.show(ctx, open, |ui, _| inside(ui));
        }
        "confirm" => {
            let dialog = ConfirmDialog::new("host", "Host");
            dialog.content(inside).show(ctx, open);
        }
        "drawer" => {
            let drawer = Drawer::new("host").title("Host");
            drawer.show(ctx, open, |ui, _| inside(ui));
        }
        "tour" => {
            let steps = [TourStep::new("Host", "Inside")];
            Tour::new("host", &steps).show(ctx, open, &mut 0);
        }
        "palette" => {
            let commands = [Command::new("inside", "Inside").into()];
            let palette = CommandPalette::new("host", &commands);
            palette.label("Host").show(ctx, open);
        }
        _ => {
            let anchor = Rect::from_min_size(Pos2::new(300.0, 100.0), vec2(60.0, 30.0));
            let anchor = trigger.map_or(anchor, |trigger| trigger.rect);
            let popover = Popover::new("host")
                .title("Host")
                .non_modal(kind != "popover");
            popover.show_open(ctx, open, trigger, anchor, |ui, _| inside(ui));
        }
    }
}

/// Draws the modal overlay `kind` over a page with a button that counts its clicks.
fn modal(ui: &mut egui::Ui, kind: &str, open: &mut bool, clicks: &mut u32) {
    if ui.add(Button::new("Behind")).clicked() {
        *clicks += 1;
    }
    host_overlay(ui.ctx(), kind, open, None);
}

// RC-OVERLAY-3.4: a modal overlay is one named modal dialog that holds its content, and the page
// behind it is out of reach of assistive technology.
#[test]
fn a_modal_overlay_hides_the_page_from_assistive_technology() {
    for kind in MODAL {
        let mut harness = harness((true, 0), move |ui, (open, clicks)| {
            modal(ui, kind, open, clicks);
        });
        let dialogs: Vec<_> = harness
            .query_all_by(|node| matches!(node.role(), Role::Dialog | Role::AlertDialog))
            .map(|node| {
                let node = node.accesskit_node();
                (node.label(), node.is_modal(), node.children().count() > 0)
            })
            .collect();
        assert_eq!(dialogs, [(Some("Host".to_owned()), true, true)], "{kind}");
        assert!(reachable(&harness, "Inside"), "{kind}");
        assert!(!reachable(&harness, "Behind"), "{kind}: the page is hidden");
        harness.state_mut().0 = false;
        harness.run_steps(PASSES);
        assert!(reachable(&harness, "Behind"), "{kind}: and back after");
        click(&mut harness, "Behind");
        assert_eq!(harness.state().1, 1);
    }
}

// --- Disclosure ----------------------------------------------------------------------------------

// RC-DISCLOSURE-2.3: a header's actions stand inside the panel from the first frame it shows.
#[test]
fn header_actions_are_placed_on_the_first_frame() {
    let mut harness = sized(vec2(400.0, 300.0), false, |ui, shown: &mut bool| {
        if *shown {
            Disclosure::new("d", "A section with quite a long title that is cut")
                .actions(|ui| {
                    ui.add(Button::new("Edit all of it"));
                })
                .show(ui, |ui| ui.label("in"));
        }
    });
    *harness.state_mut() = true;
    harness.step();
    let action = harness.rect_of_label("Edit all of it");
    assert!(action.right() <= 400.0, "{action:?}");
}

// --- Focus ---------------------------------------------------------------------------------------

/// A page of three buttons, the middle one opening the overlay `kind`.
fn opener(ui: &mut egui::Ui, kind: &str, open: &mut bool) {
    ui.add(Button::new("Before"));
    let trigger = ui.add(Button::new("Pick"));
    if trigger.clicked() && !kind.contains("popover") {
        *open = true;
    }
    host_overlay(ui.ctx(), kind, open, Some(&trigger));
    ui.add(Button::new("After"));
}

const OPENED: [&str; 5] = ["dialog", "confirm", "drawer", "popover", "popover beside"];

// RC-OVERLAY-3.3: an overlay opened with the mouse gives focus back to the button that was
// pressed, whether the reader closes it or the host does.
#[test]
fn an_overlay_opened_by_mouse_returns_focus_to_its_trigger() {
    for kind in OPENED {
        for by_host in [false, true] {
            let mut harness = harness(false, move |ui, open: &mut bool| opener(ui, kind, open));
            click(&mut harness, "Pick");
            assert!(shown(&harness, "Inside"), "{kind}");
            if by_host {
                *harness.state_mut() = false;
                harness.run_steps(PASSES);
            } else {
                press(&mut harness, Key::Escape);
            }
            assert!(!shown(&harness, "Inside"), "{kind}");
            assert_eq!(
                focused_label(&harness).as_deref(),
                Some("Pick"),
                "{kind}, closed by the host: {by_host}"
            );
            press(&mut harness, Key::Tab);
            assert_eq!(focused_label(&harness).as_deref(), Some("After"), "{kind}");
        }
    }
}

// RC-NAVIGATION-MENU-2.4: a panel opened with the mouse closes on Escape.
#[test]
fn escape_closes_a_navigation_panel_opened_by_mouse() {
    let mut harness = harness(None, |ui, value: &mut Option<String>| {
        Picker::Navigation.show(ui, value);
    });
    click(&mut harness, "Pick");
    assert!(shown(&harness, "Planting"));
    press(&mut harness, Key::Escape);
    assert!(!shown(&harness, "Planting"));
    assert_eq!(focused_label(&harness).as_deref(), Some("Pick"));
}

// RC-OVERLAY-3.3: a dialog opened from a dialog returns focus into it, whichever is drawn first.
#[test]
fn focus_returns_into_the_dialog_beneath() {
    for second_first in [false, true] {
        let mut harness = harness((true, false), move |ui, (first, second)| {
            let ctx = ui.ctx().clone();
            let ctx = &ctx;
            let mut open_second = false;
            let upper = |second: &mut bool| {
                Dialog::new("second")
                    .title("Second")
                    .show(ctx, second, |ui, _| {
                        ui.add(Button::new("Upper"));
                    });
            };
            if second_first {
                upper(second);
            }
            Dialog::new("first")
                .title("First")
                .show(ctx, first, |ui, _| {
                    ui.add(Button::new("Lower"));
                    open_second = ui.add(Button::new("More")).clicked();
                });
            *second |= open_second;
            if !second_first {
                upper(second);
            }
        });
        focus(&mut harness, "More");
        press(&mut harness, Key::Enter);
        assert!(shown(&harness, "Upper"));
        press(&mut harness, Key::Escape);
        assert!(!shown(&harness, "Upper"));
        assert_eq!(
            focused_label(&harness).as_deref(),
            Some("More"),
            "{second_first}"
        );
    }
}

// --- Dialog --------------------------------------------------------------------------------------

// RC-DIALOG-8.1, RC-OVERLAY-1.4: the wheel over a floating dialog scrolls it, not the page.
#[test]
fn the_wheel_over_a_non_modal_dialog_scrolls_it() {
    let mut harness = harness((), |ui, ()| {
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.label("Page top");
            ui.allocate_space(vec2(100.0, 3000.0));
        });
        Dialog::new("d")
            .title("Float")
            .non_modal(true)
            .show(ui.ctx(), &mut true, |ui, _| {
                for line in 0..80 {
                    ui.label(format!("Line {line}"));
                }
            });
    });
    let page = harness.rect_of_label("Page top").top();
    let line = harness.rect_of_label("Line 0");
    harness.hover_at(line.center());
    harness.run_steps(2);
    harness.event(wheel_event(vec2(0.0, -100.0)));
    harness.run_steps(PASSES);
    let moved = harness.rect_of_label("Page top").top() - page;
    assert!(moved.abs() < 0.1, "the page scrolled by {moved}");
    assert!(harness.rect_of_label("Line 0").top() < line.top() - 50.0);
}

// RC-DIALOG-3.1, 21.8: a confirmation without Cancel starts on its confirm action, so Enter
// acknowledges it.
#[test]
fn an_acknowledgement_starts_on_its_action() {
    let mut harness = harness((false, None), |ui, (open, outcome)| {
        if ui.add(Button::new("Ask")).clicked() {
            *open = true;
        }
        let answer = ConfirmDialog::new("c", "Sure?")
            .cancel_label(None::<String>)
            .show(ui.ctx(), open);
        if answer.is_some() {
            *outcome = answer;
            *open = false;
        }
    });
    focus(&mut harness, "Ask");
    press(&mut harness, Key::Enter);
    assert_eq!(focused_label(&harness).as_deref(), Some("Confirm"));
    press(&mut harness, Key::Enter);
    assert_eq!(harness.state().1, Some(ConfirmOutcome::Confirm));
}

// RC-DIALOG-3.1: asked to start on a button it does not show, or a disabled one, a dialog starts
// on its first focus stop.
#[test]
fn a_dialog_without_the_wanted_button_starts_on_its_first_stop() {
    for (wanted, enabled, refuses) in [
        (DialogFocus::Cancel, None, false),
        (DialogFocus::Cancel, Some(true), true),
        (DialogFocus::Primary, None, false),
        (DialogFocus::Primary, Some(false), false),
    ] {
        let mut harness = harness(false, move |ui, open: &mut bool| {
            *open |= ui.add(Button::new("Ask")).clicked();
            let mut dialog = Dialog::new("d")
                .title("Host")
                .initial_focus(wanted)
                .dismiss_disabled(refuses);
            if let Some(enabled) = enabled {
                dialog = dialog.primary_action(DialogAction::new("Go").enabled(enabled));
            }
            dialog.show(ui.ctx(), open, |ui, _| {
                ui.add(Button::new("Inside"));
            });
        });
        focus(&mut harness, "Ask");
        press(&mut harness, Key::Enter);
        assert_eq!(
            focused_label(&harness).as_deref(),
            Some("Inside"),
            "{wanted:?} {enabled:?} {refuses}"
        );
    }
}

// --- Unsaved changes -----------------------------------------------------------------------------

#[derive(Default)]
struct Closing {
    decisions: Vec<LeaveDecision>,
    commands: Vec<egui::ViewportCommand>,
    finish: bool,
    /// The editor has nothing to save.
    clean: bool,
    /// The guard lets the window close without asking.
    no_confirm: bool,
}

/// An editor that stays dirty (unless `clean`) whatever the reader decides.
fn closing(ui: &mut egui::Ui, state: &mut Closing) {
    let guard = UnsavedChangesGuard::new("guard").confirm_close(!state.no_confirm);
    guard.register(ui.ctx(), "a", UnsavedEditor::new(!state.clean, "Notes"));
    if std::mem::take(&mut state.finish) {
        guard.finish_save(ui.ctx(), Ok(()));
    }
    state.decisions.extend(guard.show(ui.ctx()));
}

/// Asks the window to close, and notes what the application answers in that pass.
fn close_window(harness: &mut Harness<'_, Closing>) {
    let id = harness.ctx.viewport_id();
    harness
        .input_mut()
        .viewports
        .entry(id)
        .or_default()
        .events
        .push(egui::ViewportEvent::Close);
    harness.step();
    note_commands(harness);
    harness
        .input_mut()
        .viewports
        .entry(id)
        .or_default()
        .events
        .clear();
    harness.run_steps(PASSES);
}

fn note_commands(harness: &mut Harness<'_, Closing>) {
    let commands: Vec<_> = harness
        .output()
        .viewport_output
        .values()
        .flat_map(|output| output.commands.clone())
        .collect();
    harness.state_mut().commands = commands;
}

// RC-UNSAVED-1.4: the close request the guard sent itself, after Discard or a finished save, goes
// through; a later one asks again.
#[test]
fn a_window_let_go_is_not_asked_again() {
    for save in [false, true] {
        let mut harness = harness(Closing::default(), closing);
        close_window(&mut harness);
        assert!(
            harness
                .state()
                .commands
                .contains(&egui::ViewportCommand::CancelClose)
        );
        assert!(shown(&harness, "Unsaved changes"));
        if save {
            click(&mut harness, "Save");
            harness.state_mut().finish = true;
            harness.step();
        } else {
            harness.click_label("Discard").step();
            harness.step();
        }
        close_window(&mut harness);
        assert!(
            harness.state().commands.is_empty(),
            "save: {save}, {:?}",
            harness.state().commands
        );
        assert!(!shown(&harness, "Unsaved changes"), "save: {save}");
        close_window(&mut harness);
        assert!(shown(&harness, "Unsaved changes"), "a new request asks");
    }
}

// RC-UNSAVED-2.6: closing the window while a save runs keeps the running question; the save then
// answers it and the window closes.
#[test]
fn leaving_again_while_a_save_runs_keeps_it() {
    let mut harness = harness(Closing::default(), closing);
    close_window(&mut harness);
    harness.click_label("Save").run_steps(PASSES);
    close_window(&mut harness);
    harness.click_label("Save");
    harness.click_label("Discard").run_steps(PASSES);
    let saved = LeaveDecision::Save(vec!["a".to_owned()]);
    assert_eq!(harness.state().decisions, std::slice::from_ref(&saved));
    harness.state_mut().finish = true;
    harness.step();
    note_commands(&mut harness);
    assert_eq!(harness.state().decisions, [saved, LeaveDecision::Leave]);
    assert_eq!(harness.state().commands, [egui::ViewportCommand::Close]);
}

// RC-UNSAVED-2.5: Stay and Escape end the question while its save runs; the save's late result
// leaves nothing, and does not answer the next question.
#[test]
fn staying_while_a_save_runs_ends_the_question() {
    for by_key in [false, true] {
        let mut harness = harness(Closing::default(), closing);
        close_window(&mut harness);
        harness.click_label("Save").run_steps(PASSES);
        if by_key {
            harness.key_press(Key::Escape);
        } else {
            harness.click_label("Stay");
        }
        harness.run_steps(PASSES);
        assert!(!shown(&harness, "Unsaved changes"));
        let decided = [
            LeaveDecision::Save(vec!["a".to_owned()]),
            LeaveDecision::Stay,
        ];
        assert_eq!(harness.state().decisions, decided);
        close_window(&mut harness);
        assert!(shown(&harness, "Unsaved changes"), "a new request asks");
        harness.state_mut().finish = true;
        harness.run_steps(PASSES);
        assert!(shown(&harness, "Unsaved changes"));
        assert_eq!(harness.state().decisions, decided, "by key: {by_key}");
    }
}

// RC-POPOVER-2.5: a popover closes when its trigger is disabled, by itself or by the region
// around it, and stays closed after.
#[test]
fn a_popover_closes_when_its_trigger_is_disabled() {
    for non_modal in [false, true] {
        let mut harness = harness(false, move |ui, loading: &mut bool| {
            LoadingRegion::new("region")
                .loading(*loading)
                .show(ui, |ui| {
                    let trigger = ui.add(Button::new("Pick"));
                    Popover::new("p")
                        .label("P")
                        .non_modal(non_modal)
                        .show(&trigger, |ui, _| {
                            ui.add(Button::new("Delete"));
                        });
                });
        });
        click(&mut harness, "Pick");
        assert!(shown(&harness, "Delete"));
        *harness.state_mut() = true;
        harness.run_steps(PASSES);
        assert!(!shown(&harness, "Delete"), "non-modal: {non_modal}");
        *harness.state_mut() = false;
        harness.run_steps(PASSES);
        assert!(!shown(&harness, "Delete"));
    }
}

// RC-OVERLAY-3.5: an overlay the host stops drawing instead of closing is a new opening the next
// time: focus moves in again, and back to the opener after each.
#[test]
fn an_overlay_left_undrawn_opens_afresh() {
    for kind in ["dialog", "drawer", "popover", "palette"] {
        let mut harness = harness(false, move |ui, open: &mut bool| {
            ui.add(Button::new("Before"));
            *open |= ui.add(Button::new("Pick")).clicked();
            if *open {
                modal(ui, kind, open, &mut 0);
            }
        });
        focus(&mut harness, "Pick");
        for turn in 0..3 {
            press(&mut harness, Key::Enter);
            let inside = harness
                .query_by(|node| node.is_focused() && node.role() != Role::Window)
                .map(|node| node.accesskit_node().id());
            assert!(inside.is_some(), "{kind}, turn {turn}: focus moves in");
            assert_ne!(
                focused_label(&harness).as_deref(),
                Some("Pick"),
                "{kind}, turn {turn}"
            );
            *harness.state_mut() = false;
            harness.run_steps(PASSES);
            assert_eq!(
                focused_label(&harness).as_deref(),
                Some("Pick"),
                "{kind}, turn {turn}"
            );
        }
    }
}

// RC-POPOVER-1.8, RC-OVERLAY-3.5: a popover whose trigger went away with its page is closed when
// the page comes back.
#[test]
fn a_popover_does_not_come_back_with_its_page() {
    let mut harness = harness(true, |ui, page: &mut bool| {
        if *page {
            let trigger = ui.add(Button::new("Pick"));
            Popover::new("p").label("P").show(&trigger, |ui, _| {
                ui.add(Button::new("Inside"));
            });
        }
    });
    click(&mut harness, "Pick");
    assert!(shown(&harness, "Inside"));
    *harness.state_mut() = false;
    harness.run_steps(PASSES);
    *harness.state_mut() = true;
    harness.run_steps(PASSES);
    assert!(shown(&harness, "Pick") && !shown(&harness, "Inside"));
}

// RC-OVERLAY-3.6: nor does the list, calendar or panel of a field or a menu.
#[test]
fn a_picker_does_not_come_back_open_with_its_page() {
    let mut wrong = Vec::new();
    for &picker in Picker::ALL {
        let mut harness = harness((true, None), move |ui, (page, value)| {
            if *page {
                picker.show(ui, value);
            }
        });
        let count =
            |harness: &Harness<'_, (bool, Option<String>)>| harness.query_all_by(|_| true).count();
        let closed = count(&harness);
        picker.open(&mut harness);
        assert!(count(&harness) > closed, "{picker:?} opens");
        harness.state_mut().0 = false;
        harness.run_steps(PASSES);
        harness.state_mut().0 = true;
        harness.run_steps(PASSES);
        if count(&harness) != closed {
            wrong.push((picker, "comes back open"));
            continue;
        }
        picker.open(&mut harness);
        if count(&harness) <= closed {
            wrong.push((picker, "opens no more"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

// RC-OVERLAY-3.6: the owner of a field hears that its list closed.
#[test]
fn a_field_left_open_reports_that_it_closed() {
    type Heard = [Vec<bool>; 2];
    let mut harness = harness((true, Heard::default()), |ui, (page, heard)| {
        if *page {
            let select = SelectField::single("Fruit", &mut None)
                .options(options())
                .show(ui);
            heard[0].extend(select.open_changed);
            let day = DateTimeField::date("Day", &mut None).show(ui);
            heard[1].extend(day.open_changed);
        }
    });
    for (index, role, label) in [
        (0, Role::ComboBox, "Fruit"),
        (1, Role::Button, "Calendar, Day"),
    ] {
        harness.click(role, label).run_steps(PASSES);
        for page in [false, true] {
            harness.state_mut().0 = page;
            harness.run_steps(PASSES);
        }
        assert_eq!(harness.state().1[index], [true, false], "{label}");
    }
}

// RC-OVERLAY-3.7: the calendar, the periods, the colors, the options and the emoji a widget opens
// are one dialog, named as the field, that holds its controls.
#[test]
fn a_picker_is_one_dialog_around_its_controls() {
    for (picker, role, inside) in [
        (Picker::Date, Role::Button, "Next"),
        (Picker::Period, Role::Button, "Next"),
        (Picker::Color, Role::Slider, "Hue"),
        (Picker::Cascader, Role::ListBoxOption, "Beta"),
    ] {
        let mut harness = harness(None, move |ui, value| picker.show(ui, value));
        picker.open(&mut harness);
        assert_eq!(harness.query_all_by_role(Role::Dialog).count(), 1);
        let dialog = harness.get_by_role_and_label(Role::Dialog, "Pick");
        assert!(
            dialog.query_by_role_and_label(role, inside).is_some(),
            "{picker:?} holds {inside}"
        );
    }
    for popover in [false, true] {
        let mut harness = harness((), move |ui, ()| {
            let picker = EmojiPicker::new("emoji");
            if popover {
                let trigger = ui.add(Button::new("Pick"));
                picker.popover(&trigger, Placement::BOTTOM);
            } else {
                picker.show(ui);
            }
        });
        if popover {
            click(&mut harness, "Pick");
        }
        let dialog = harness.get_by_role(Role::Dialog);
        assert_eq!(
            dialog.accesskit_node().label().as_deref(),
            Some("Emoji picker")
        );
        assert!(
            dialog.query_all_by_role(Role::Tab).count() > 1,
            "it holds its categories, popover: {popover}"
        );
    }
}

// --- Tooltip -------------------------------------------------------------------------------------

// RC-TOOLTIP-1.5: Escape closes a tooltip and goes on, so the dialog around it closes on the same
// press.
#[test]
fn escape_on_a_tooltip_reaches_the_dialog_around_it() {
    let mut harness = harness(true, |ui, open: &mut bool| {
        let ctx = ui.ctx().clone();
        Dialog::new("d").title("Order").show(&ctx, open, |ui, _| {
            ui.add(Button::new("Send").tooltip("Sends it today"));
        });
    });
    while focused_label(&harness).as_deref() != Some("Send") {
        press(&mut harness, Key::Tab);
    }
    assert!(shown(&harness, "Sends it today"));
    press(&mut harness, Key::Escape);
    assert!(!shown(&harness, "Sends it today"));
    assert!(!*harness.state());
}

// RC-TOOLTIP-1.4: one tooltip shows at a time: the one that opened last.
#[test]
fn one_tooltip_shows_at_a_time() {
    let mut harness = harness((), |ui, ()| {
        let _one = ui.add(Button::new("One")).tooltip("First hint");
        let _two = ui.add(Button::new("Two")).tooltip("Second hint");
    });
    press(&mut harness, Key::Tab);
    assert!(shown(&harness, "First hint"));
    harness.get_by_label("Two").hover();
    harness.run_steps(80);
    assert!(shown(&harness, "Second hint"));
    assert!(!shown(&harness, "First hint"));
}

// RC-LOADING-2.5: a fullscreen cover is a status read aloud and no dialog, over a page or a dialog,
// whose controls it takes away while it shows.
#[test]
fn a_fullscreen_cover_is_a_status_and_no_dialog() {
    for in_dialog in [false, true] {
        let mut harness = harness(false, move |ui, loading: &mut bool| {
            let region = |ui: &mut egui::Ui| {
                LoadingRegion::new("r")
                    .loading(*loading)
                    .fullscreen(true)
                    .card(LoadingCard::new().label("Saving").description("One moment"))
                    .show(ui, |ui| ui.add(Button::new("Behind")));
            };
            if in_dialog {
                let ctx = ui.ctx().clone();
                Dialog::new("d")
                    .title("Order")
                    .show(&ctx, &mut true, |ui, _| region(ui));
            } else {
                region(ui);
            }
        });
        assert!(reachable(&harness, "Behind"));
        *harness.state_mut() = true;
        harness.run_steps(PASSES);
        let status = harness.get_by_role_and_label(Role::Status, "Saving One moment");
        let mut node = Some(status.accesskit_node());
        while let Some(at) = node {
            assert!(!at.is_hidden(), "in a dialog: {in_dialog}");
            assert_ne!(at.role(), Role::Dialog, "in a dialog: {in_dialog}");
            assert!(!at.data().is_busy(), "in a dialog: {in_dialog}");
            node = at.parent();
        }
        assert!(!reachable(&harness, "Behind"), "in a dialog: {in_dialog}");
        let dialogs = harness.query_all_by_role(Role::Dialog).count();
        assert_eq!(dialogs, usize::from(in_dialog));
        *harness.state_mut() = false;
        harness.run_steps(PASSES);
        assert!(reachable(&harness, "Behind"));
    }
}

// RC-LOADING-3.4: a region that blocked the focused field gives it focus back when it is done,
// unless focus went elsewhere.
#[test]
fn a_loading_region_gives_focus_back() {
    for fullscreen in [false, true] {
        for moved in [false, true] {
            let mut harness = harness((false, String::new()), move |ui, (loading, text)| {
                ui.add(Button::new("Elsewhere"));
                LoadingRegion::new("r")
                    .loading(*loading)
                    .fullscreen(fullscreen)
                    .show(ui, |ui| {
                        ui.add(Input::new(text).label("Notes").id_salt("n"));
                    });
            });
            harness.click(Role::TextInput, "Notes").run_steps(PASSES);
            harness.state_mut().0 = true;
            harness.run_steps(PASSES);
            assert_eq!(focused_label(&harness), None);
            if moved && !fullscreen {
                focus(&mut harness, "Elsewhere");
            }
            harness.state_mut().0 = false;
            harness.run_steps(PASSES);
            let expected = if moved && !fullscreen {
                "Elsewhere"
            } else {
                "Notes"
            };
            assert_eq!(focused_label(&harness).as_deref(), Some(expected));
        }
    }
}

// RC-OVERLAY-1.6: a panel above its anchor keeps its foot there on every frame while its content
// grows and shrinks.
#[test]
fn a_panel_above_its_anchor_does_not_jump_as_it_grows() {
    for non_modal in [false, true] {
        let mut harness = sized(vec2(420.0, 300.0), 40.0, move |ui, height: &mut f32| {
            ui.add_space(250.0);
            let trigger = ui.add(Button::new("Pick"));
            Popover::new("p")
                .label("P")
                .non_modal(non_modal)
                .show(&trigger, |ui, _| {
                    ui.allocate_space(vec2(40.0, *height));
                    ui.add(Button::new("Last"));
                });
        });
        click(&mut harness, "Pick");
        let rest = harness.rect_of_label("Last").bottom();
        for height in [120.0, 60.0] {
            *harness.state_mut() = height;
            for frame in 0..4 {
                harness.step();
                let now = harness.rect_of_label("Last").bottom();
                assert!(
                    (now - rest).abs() <= 1.0,
                    "frame {frame} at {height}: {now}, not {rest}"
                );
            }
        }
    }
}

// RC-POPOVER-1.9: the trigger says that it opens a dialog and whether it is open.
#[test]
fn a_popover_trigger_says_what_it_opens() {
    let mut harness = harness(String::new(), header);
    for expanded in [false, true] {
        let trigger = harness.get_by_label("Pick");
        let node = trigger.accesskit_node();
        assert_eq!(node.data().is_expanded(), Some(expanded));
        assert_eq!(
            node.data().has_popup(),
            Some(egui::accesskit::HasPopup::Dialog)
        );
        click(&mut harness, "Pick");
    }
}

// RC-UNSAVED-1.3: while an editor is dirty, closing the window is cancelled and the question opens;
// a clean editor, or a guard without `confirm_close`, lets the window close.
#[test]
fn closing_the_window_asks_only_while_dirty() {
    let cases = [
        (false, false, true),
        (true, false, false),
        (false, true, false),
    ];
    for (clean, no_confirm, asks) in cases {
        let mut harness = harness(
            Closing {
                clean,
                no_confirm,
                ..Closing::default()
            },
            closing,
        );
        close_window(&mut harness);
        let cancelled = harness
            .state()
            .commands
            .contains(&egui::ViewportCommand::CancelClose);
        assert_eq!(cancelled, asks, "clean {clean}, no confirm {no_confirm}");
        assert_eq!(
            shown(&harness, "Unsaved changes"),
            asks,
            "clean {clean}, no confirm {no_confirm}"
        );
    }
}

/// Whether the one editor registers this pass, and what the guard says after.
#[derive(Default)]
struct Registering {
    register: bool,
    dirty: bool,
    seen: Vec<bool>,
}

// RC-UNSAVED-1.1: editors register each pass under their key; one that stops registering leaves
// the guard.
#[test]
fn editors_that_stop_registering_leave_the_guard() {
    let mut harness = harness(
        Registering {
            register: true,
            dirty: true,
            seen: Vec::new(),
        },
        |ui, state: &mut Registering| {
            let guard = UnsavedChangesGuard::new("guard");
            if state.register {
                guard.register(ui.ctx(), "notes", UnsavedEditor::new(state.dirty, "Notes"));
            }
            state.seen.push(guard.is_dirty(ui.ctx()));
        },
    );
    harness.run_steps(2);
    assert_eq!(
        harness.state().seen.last(),
        Some(&true),
        "a dirty editor registered"
    );
    harness.state_mut().dirty = false;
    harness.run_steps(2);
    assert_eq!(harness.state().seen.last(), Some(&false), "it saved");
    harness.state_mut().dirty = true;
    harness.run_steps(2);
    assert_eq!(harness.state().seen.last(), Some(&true));
    harness.state_mut().register = false;
    harness.run_steps(3);
    assert_eq!(
        harness.state().seen.last(),
        Some(&false),
        "the editor that stopped registering left"
    );
}

/// A page of three buttons and a menu; what "Pick" opens takes the button away, or disables it.
/// The state is what is open and what is left of the button: whole, disabled or gone.
fn consuming(ui: &mut egui::Ui, by_menu: bool, removes: bool, last: bool, state: &mut (bool, u8)) {
    let (open, spent) = state;
    // As the labs' page does: it reads the focused widget before its content is drawn.
    if let Some(focused) = ui.memory(egui::Memory::focused) {
        ui.memory(|memory| memory.has_focus(focused));
    }
    ui.add(Button::new("Before"));
    let ctx = ui.ctx().clone();
    ui.add_enabled_ui(*spent == 0, |ui| {
        if by_menu {
            if *spent < 2 {
                DropdownMenu::new("Pick").show(ui, |menu| {
                    if menu.item("Spend").clicked() {
                        *spent = if removes { 2 } else { 1 };
                    }
                });
            }
        } else if *spent < 2 && ui.add(Button::new("Pick")).clicked() {
            *open = true;
        }
    });
    if !last {
        ui.add_enabled(false, Button::new("Never"));
        ui.add(Button::new("After"));
    }
    Dialog::new("consume")
        .title("Consume")
        .show(&ctx, open, |ui, control| {
            if ui.add(Button::new("Spend")).clicked() {
                *spent = if removes { 2 } else { 1 };
                control.close();
            }
        });
}

// RC-OVERLAY-3.3: an opener that what the reader did disabled or took away hands focus to the next
// control after it, or to the one before it when none follows.
#[test]
fn an_opener_that_is_spent_hands_focus_to_its_neighbour() {
    for by_menu in [false, true] {
        for removes in [false, true] {
            for last in [false, true] {
                for by_key in [false, true] {
                    let case = format!("menu {by_menu}, removes {removes}, last {last}, {by_key}");
                    let mut harness = harness((false, 0_u8), move |ui, state| {
                        consuming(ui, by_menu, removes, last, state);
                    });
                    if by_key {
                        focus(&mut harness, "Pick");
                        press(&mut harness, Key::Enter);
                        focus(&mut harness, "Spend");
                        press(&mut harness, Key::Enter);
                    } else {
                        click(&mut harness, "Pick");
                        click(&mut harness, "Spend");
                    }
                    assert!(harness.state().1 > 0 && !shown(&harness, "Spend"), "{case}");
                    let expected = if last { "Before" } else { "After" };
                    assert_eq!(focused_label(&harness).as_deref(), Some(expected), "{case}");
                }
            }
        }
    }
}

// RC-OVERLAY-3.3: inside a dialog the neighbour is one of that dialog's.
#[test]
fn a_spent_opener_in_a_dialog_keeps_focus_in_it() {
    let mut harness = harness((true, false, false), |ui, (first, second, spent)| {
        let ctx = ui.ctx().clone();
        ui.add(Button::new("Page"));
        Dialog::new("first")
            .title("First")
            .show(&ctx, first, |ui, _| {
                ui.add(Button::new("Lower"));
                *second |= ui.add_enabled(!*spent, Button::new("More")).clicked();
            });
        Dialog::new("second")
            .title("Second")
            .show(&ctx, second, |ui, control| {
                if ui.add(Button::new("Upper")).clicked() {
                    *spent = true;
                    control.close();
                }
            });
    });
    click(&mut harness, "More");
    click(&mut harness, "Upper");
    assert_eq!(focused_label(&harness).as_deref(), Some("Lower"));
}

/// An open overlay of `kind` with a text field, which refuses Escape.
fn refusing(ui: &mut egui::Ui, kind: &str, open: &mut bool, text: &mut String) {
    let ctx = ui.ctx().clone();
    let anchor = ui.add(Button::new("Anchor")).rect;
    let mut field = |ui: &mut egui::Ui| {
        ui.add(Button::new("First"));
        ui.add(Input::new(text).label("Name"));
        DropdownMenu::new("Menu").show(ui, |menu| {
            menu.item("Row");
        });
    };
    let dialog = Dialog::new("host").title("Host");
    let drawer = Drawer::new("host").title("Host");
    match kind {
        "locked" => {
            dialog
                .dismiss_disabled(true)
                .primary_action(DialogAction::new("Save").pending(true))
                .show(&ctx, open, |ui, _| field(ui));
        }
        "escape" => {
            dialog
                .escape_dismiss_disabled(true)
                .show(&ctx, open, |ui, _| field(ui));
        }
        "beside" => {
            dialog
                .non_modal(true)
                .dismiss_disabled(true)
                .show(&ctx, open, |ui, _| field(ui));
        }
        "drawer" => {
            drawer
                .dismiss_disabled(true)
                .show(&ctx, open, |ui, _| field(ui));
        }
        "drawer escape" => {
            drawer
                .escape_dismiss_disabled(true)
                .show(&ctx, open, |ui, _| field(ui));
        }
        _ => {
            Popover::new("host")
                .title("Host")
                .non_modal(kind != "popover")
                .escape_dismiss_disabled(true)
                .show_open(&ctx, open, None, anchor, |ui, _| field(ui));
        }
    }
}

// RC-DIALOG-2.5, RC-DRAWER-2.5, RC-POPOVER-2.1: an Escape the overlay refuses leaves the
// keyboard where it was, each time; one that closes a menu inside it is the menu's.
#[test]
fn a_refused_escape_leaves_the_focus_in_the_overlay() {
    for kind in [
        "locked",
        "escape",
        "beside",
        "drawer",
        "drawer escape",
        "popover",
        "popover beside",
    ] {
        let mut harness = harness((true, String::new()), move |ui, (open, text)| {
            refusing(ui, kind, open, text);
        });
        focus(&mut harness, "Name");
        for typed in ["x", "xy"] {
            press(&mut harness, Key::Escape);
            assert!(harness.state().0, "{kind} stays open");
            assert_eq!(focused_label(&harness).as_deref(), Some("Name"), "{kind}");
            let last = typed.chars().last().map(String::from).unwrap_or_default();
            harness.event(egui::Event::Text(last));
            harness.run_steps(PASSES);
            assert_eq!(harness.state().1, typed, "{kind}");
        }
        focus(&mut harness, "Menu");
        press(&mut harness, Key::Enter);
        assert!(shown(&harness, "Row"), "{kind}");
        press(&mut harness, Key::Escape);
        assert!(!shown(&harness, "Row"), "{kind}");
        assert_eq!(focused_label(&harness).as_deref(), Some("Menu"), "{kind}");
    }
}

// RC-DIALOG-2.5: with two open, a refused Escape is the upper one's.
#[test]
fn a_refused_escape_belongs_to_the_newest_dialog() {
    let mut harness = harness((true, false), |ui, (first, second)| {
        let ctx = ui.ctx().clone();
        Dialog::new("first")
            .title("First")
            .escape_dismiss_disabled(true)
            .show(&ctx, first, |ui, _| {
                *second |= ui.add(Button::new("More")).clicked();
            });
        Dialog::new("second")
            .title("Second")
            .escape_dismiss_disabled(true)
            .show(&ctx, second, |ui, control| {
                ui.add(Button::new("Upper"));
                if ui.add(Button::new("Leave")).clicked() {
                    control.close();
                }
            });
    });
    for _ in 0..2 {
        click(&mut harness, "More");
        focus(&mut harness, "Leave");
        press(&mut harness, Key::Escape);
        assert_eq!(focused_label(&harness).as_deref(), Some("Leave"));
        click(&mut harness, "Leave");
        assert_eq!(focused_label(&harness).as_deref(), Some("More"));
        press(&mut harness, Key::Escape);
        assert_eq!(focused_label(&harness).as_deref(), Some("More"));
    }
}

/// The transform of the zoomed layer in [`scene`].
fn zoomed() -> egui::emath::TSTransform {
    egui::emath::TSTransform::new(vec2(150.0, 75.0), 1.5)
}

/// `draw` in a layer at 150%, moved by 150 and 75 points.
fn scene<S: 'static>(
    state: S,
    draw: impl FnMut(&mut egui::Ui, &mut S) + 'static,
) -> Harness<'static, S> {
    let builder = Harness::builder().with_accessibility_check(false);
    zoomed_scene(builder, (zoomed(), vec2(480.0, 380.0)), state, draw)
}

/// The panels open over the page, on the screen.
fn panels<S>(harness: &Harness<'_, S>) -> Vec<Rect> {
    harness.ctx.memory(|memory| {
        memory
            .layer_ids()
            .filter(|layer| layer.order >= egui::Order::Foreground)
            .filter(|layer| memory.areas().is_visible(layer))
            .filter_map(|layer| memory.area_rect(layer.id))
            .collect()
    })
}

// RC-OVERLAY-1.1: in a zoomed layer a panel opens against its trigger where it shows on the
// screen, at least as wide as it there when it takes its width.
#[test]
fn a_panel_opens_at_its_trigger_in_a_zoomed_layer() {
    for picker in Picker::ALL {
        if *picker == Picker::Context {
            continue;
        }
        let mut harness = scene(None, move |ui, value: &mut Option<String>| {
            ui.set_width(220.0);
            ui.add_space(120.0);
            picker.show(ui, value);
        });
        let trigger = if matches!(picker, Picker::Navigation | Picker::Menu) {
            harness.rect_of_label("Pick")
        } else {
            harness
                .query_by_role(Role::ComboBox)
                .or_else(|| harness.query_by_role(Role::EditableComboBox))
                .or_else(|| harness.query_all_by_role(Role::Button).next())
                .map(|node| node.rect())
                .unwrap()
        };
        let trigger = zoomed() * trigger;
        if matches!(picker, Picker::Combobox | Picker::People) {
            // A press on their text only places the caret.
            picker.open(&mut harness);
        } else {
            let at = pos2(trigger.right() - 16.0, trigger.center().y);
            click_at(&mut harness, at);
        }
        let panels = panels(&harness);
        // The calendar opens at the start of the date's field, not of its button.
        let start = if *picker == Picker::Date {
            zoomed().translation.x
        } else {
            trigger.left()
        };
        assert!(
            panels.iter().any(|panel| {
                (panel.left() - start).abs() < 24.0
                    && (0.0..40.0).contains(&(panel.top() - trigger.bottom()))
            }),
            "{picker:?}: {panels:?} against {trigger}"
        );
        if *picker == Picker::Select {
            assert!(
                panels
                    .iter()
                    .any(|panel| panel.width() >= trigger.width() - 1.0)
            );
        }
    }
}

// RC-OVERLAY-1.1: so do popovers, hover cards, tour steps and floating toolbars.
#[test]
fn a_floating_panel_opens_at_its_anchor_in_a_zoomed_layer() {
    for kind in ["popover", "beside", "card", "tour", "toolbar"] {
        let mut harness = scene((), move |ui, ()| {
            ui.add_space(120.0);
            let trigger = ui.add(Button::new("Pick"));
            let inside = |ui: &mut egui::Ui| {
                ui.add(Button::new("Inside"));
            };
            match kind {
                "card" => {
                    let _ = rusty_components::HoverCard::new("c")
                        .delay(0)
                        .placement(Placement::BOTTOM)
                        .show(&trigger, inside);
                }
                "tour" => {
                    let steps =
                        [TourStep::new("Inside", "").target(TourTarget::Widget(trigger.id))];
                    Tour::new("t", &steps).show(ui.ctx(), &mut true, &mut 0);
                }
                "toolbar" => {
                    let _ = rusty_components::FloatingToolbar::new("f", "Tools")
                        .target(Some(trigger.rect))
                        .placement(Placement::BOTTOM)
                        .show(ui, inside);
                }
                _ => {
                    Popover::new("p")
                        .label("P")
                        .non_modal(kind == "beside")
                        .show(&trigger, |ui, _| inside(ui));
                }
            }
        });
        let trigger = zoomed() * harness.rect_of_label("Pick");
        if kind.starts_with(['p', 'b']) {
            click_at(&mut harness, trigger.center());
        } else {
            harness.hover_at(trigger.center());
            harness.run_steps(PASSES);
        }
        let role = if kind == "tour" {
            Role::Heading
        } else {
            Role::Button
        };
        let inside = harness.rect_of(role, "Inside");
        assert!(
            (inside.center().x - trigger.center().x).abs() < 160.0
                && (0.0..80.0).contains(&(inside.top() - trigger.bottom())),
            "{kind}: {inside} against {trigger}"
        );
    }
}

// RC-TOAST-2.2: every toast is a live region with its whole text, those piled behind the newest and
// those past the pile too.
#[test]
fn every_toast_of_a_pile_is_announced() {
    let queue = ToastQueue::new();
    for title in ["One", "Two", "Three", "Four"] {
        queue.add(
            ToastContent::new(title)
                .description("Saved")
                .tone(rusty_components::Tone::Danger),
            ToastOptions::default().timeout(0),
        );
    }
    let mut harness = harness((), move |ui, ()| {
        ToastRegion::new(&queue).show(ui.ctx());
    });
    harness.run_steps(PASSES);
    for title in ["One", "Two", "Three", "Four"] {
        let label = format!("{title} Saved");
        let node = harness.get_by_role_and_label(Role::Alert, &label);
        let node = node.accesskit_node();
        assert_eq!(node.live(), egui::accesskit::Live::Assertive, "{title}");
    }
    assert_eq!(
        harness
            .query_all_by_role_and_label(Role::Button, "Dismiss")
            .count(),
        1,
        "only the newest has its buttons"
    );
}

/// How a dialog stands in the window.
#[derive(Clone, Copy, Debug)]
enum Stand {
    Centred,
    Beside,
    Sheet(rusty_components::Edge),
}

// RC-DIALOG-1.3, 8.1, 8.3: every dialog grows with its content up to its limit, and only then
// scrolls.
#[test]
fn a_dialog_grows_with_its_content_wherever_it_stands() {
    use rusty_components::Edge;
    for stand in [
        Stand::Centred,
        Stand::Beside,
        Stand::Sheet(Edge::Top),
        Stand::Sheet(Edge::Bottom),
        Stand::Sheet(Edge::Left),
    ] {
        let mut harness = sized(vec2(800.0, 600.0), 3, move |ui, rows: &mut usize| {
            let dialog = Dialog::new("d")
                .title("Title")
                .primary_action(DialogAction::new("Save"));
            let dialog = match stand {
                Stand::Centred => dialog,
                Stand::Beside => dialog.non_modal(true),
                Stand::Sheet(edge) => dialog.sheet(edge),
            };
            dialog.show(ui.ctx(), &mut true, |ui, _| {
                for row in 0..*rows {
                    ui.label(format!("Row {row}"));
                }
            });
        });
        let extent = |harness: &Harness<'_, usize>| {
            let top = harness.rect_of(Role::Heading, "Title").top();
            let save = harness.rect_of(Role::Button, "Save");
            (top, save)
        };
        for rows in [3, 14, 60, 14, 3] {
            *harness.state_mut() = rows;
            harness.run_steps(PASSES);
            let (top, save) = extent(&harness);
            assert!(
                top >= 0.0 && save.bottom() <= 600.0,
                "{stand:?} with {rows} rows leaves the window: {top}, {save}"
            );
            if rows == 14 {
                let last = harness.rect_of_label("Row 13");
                assert!(
                    last.bottom() <= save.top(),
                    "{stand:?}: the last of 14 rows is cut, {last} under {save}"
                );
            }
        }
        // Cut to the window, not short of it.
        *harness.state_mut() = 60;
        harness.run_steps(PASSES);
        let (top, save) = extent(&harness);
        assert!(save.bottom() - top > 480.0, "{stand:?}: {top} to {save}");
    }
}

// RC-DIALOG-2.1: the scrim starts where the panel ends, however far the panel could still grow.
#[test]
fn a_press_just_below_a_short_dialog_closes_it() {
    let mut harness = sized(vec2(800.0, 600.0), true, |ui, open: &mut bool| {
        Dialog::new("d")
            .title("Title")
            .primary_action(DialogAction::new("Save"))
            .show(ui.ctx(), open, |ui, _| {
                ui.label("Row");
            });
    });
    let save = harness.rect_of(Role::Button, "Save");
    click_at(&mut harness, pos2(400.0, save.bottom() + 8.0));
    assert!(*harness.state(), "the footer's padding is the panel's");
    click_at(&mut harness, pos2(400.0, save.bottom() + 40.0));
    assert!(!*harness.state());
}

// RC-DIALOG-4.1, RC-DRAWER-4.1, RC-POPOVER-3.1, RC-TOUR-1.2: a title is a heading of level 2, and
// headings in the content start at 3 whatever section the overlay was opened from.
#[test]
fn overlay_titles_are_headings_of_level_two() {
    let level = |harness: &Harness<'_, bool>, label: &str| {
        let heading = harness.get_by_role_and_label(Role::Heading, label);
        // accesskit counts from 0.
        heading
            .accesskit_node()
            .data()
            .level()
            .map(|level| level + 1)
    };
    for kind in ["dialog", "drawer", "popover"] {
        let harness = harness(true, move |ui, open| {
            rusty_components::heading::with_section_level(ui, 4, |ui| {
                let ctx = ui.ctx().clone();
                let inside = |ui: &mut egui::Ui| {
                    rusty_components::EmptyState::new("Nothing here").show(ui, |_| {});
                };
                match kind {
                    "dialog" => {
                        Dialog::new("d")
                            .title("Title")
                            .show(&ctx, open, |ui, _| inside(ui));
                    }
                    "drawer" => {
                        Drawer::new("d")
                            .title("Title")
                            .show(&ctx, open, |ui, _| inside(ui));
                    }
                    _ => {
                        Popover::new("d").title("Title").show_open(
                            &ctx,
                            open,
                            None,
                            Rect::ZERO,
                            |ui, _| inside(ui),
                        );
                    }
                }
                rusty_components::EmptyState::new("Page").show(ui, |_| {});
            });
        });
        assert_eq!(level(&harness, "Title"), Some(2), "{kind}");
        assert_eq!(level(&harness, "Nothing here"), Some(3), "{kind}");
        assert_eq!(level(&harness, "Page"), Some(5), "{kind}");
    }
    let tour = harness(true, |ui, open| {
        let steps = [TourStep::new("Title", "Text")];
        Tour::new("t", &steps).show(ui.ctx(), open, &mut 0);
    });
    assert_eq!(level(&tour, "Title"), Some(2));
}

// RC-DIALOG-5.2, 6.1, 6.3: while the other action runs, neither the shortcut nor the content runs
// the primary action, as a press does not.
#[test]
fn the_primary_action_waits_for_the_other_one() {
    for pending in [false, true] {
        let mut harness = harness(Vec::new(), move |ui, outcomes: &mut Vec<ConfirmOutcome>| {
            outcomes.extend(
                ConfirmDialog::new("d", "Save changes?")
                    .confirm_label("Save")
                    .secondary_action_label("Discard")
                    .secondary_pending(pending)
                    .show(ui.ctx(), &mut true),
            );
        });
        harness
            .press_with(egui::Modifiers::COMMAND, Key::Enter)
            .run_steps(PASSES);
        assert_eq!(harness.state().is_empty(), pending);

        let mut content = self::harness(Vec::new(), move |ui, actions| {
            let shown = Dialog::new("d")
                .title("Save changes?")
                .primary_action(DialogAction::new("Save"))
                .secondary_action(DialogAction::new("Discard").pending(pending))
                .show(ui.ctx(), &mut true, |ui, control| {
                    if ui.add(Button::new("Run")).clicked() {
                        control.run_primary_action();
                    }
                });
            actions.extend(shown.action);
        });
        click(&mut content, "Run");
        assert_eq!(content.state().is_empty(), pending);
    }
}

// RC-TOAST-1.7: of the toasts that would pass by themselves the queue keeps the newest twenty; what
// waits for the reader stays.
#[test]
fn a_queue_keeps_twenty_passing_toasts() {
    let queue = ToastQueue::new();
    let lasting = ToastOptions::default().timeout(0);
    let kept = [
        queue.add(ToastContent::new("Lasting"), lasting),
        queue.add(
            ToastContent::new("Pending").pending(true),
            ToastOptions::default(),
        ),
        queue.add(
            ToastContent::new("Act").action("Undo"),
            ToastOptions::default(),
        ),
    ];
    let passing: Vec<_> = (0..60)
        .map(|n| {
            queue.add(
                ToastContent::new(format!("Note {n}")),
                ToastOptions::default(),
            )
        })
        .collect();
    let open: Vec<_> = queue.toasts().into_iter().map(|(key, _)| key).collect();
    assert_eq!(open.len(), 23);
    assert!(kept.iter().all(|key| open.contains(key)));
    assert!(passing[40..].iter().all(|key| open.contains(key)));
    assert_eq!(
        queue.take_closed(),
        passing[..40],
        "the others are reported"
    );
}

// RC-DIALOG-2.4, RC-DIALOG-21.3: Cancel still works while an action runs, so a confirmation that
// opens pending starts on it as well.
#[test]
fn a_confirmation_that_opens_pending_has_focus() {
    for pending in [false, true] {
        let mut harness = harness(true, move |ui, open| {
            ConfirmDialog::new("leave", "Leave?")
                .pending(pending)
                .content(|ui| {
                    ui.add(Button::new("Reason"));
                })
                .show(ui.ctx(), open);
        });
        harness.run_steps(PASSES);
        assert_eq!(
            focused_label(&harness).as_deref(),
            Some("Cancel"),
            "{pending}"
        );
    }
}

// RC-HOVER-CARD-1.6: a card goes with its trigger: it does not flash up when the trigger returns.
#[test]
fn a_hover_card_does_not_come_back_with_its_trigger() {
    let mut harness = harness(true, |ui, drawn| {
        if *drawn {
            let trigger = ui.add(Button::new("Pick"));
            let _ = rusty_components::HoverCard::new("c").show(&trigger, |ui| {
                ui.label("About");
            });
        }
    });
    let at = harness.rect_of_label("Pick").center();
    harness.hover_at(at);
    harness.run_steps(PASSES);
    assert!(shown(&harness, "About"));
    *harness.state_mut() = false;
    harness.run_steps(PASSES);
    harness.hover_at(pos2(800.0, 600.0));
    harness.run_steps(PASSES);
    *harness.state_mut() = true;
    for _ in 0..PASSES {
        harness.step();
        assert!(!shown(&harness, "About"));
    }
    harness.hover_at(at);
    harness.run_steps(PASSES);
    assert!(shown(&harness, "About"), "it still opens");
}

// RC-LOADING-1.2: progress that is no number, as of 0 of 0 items, is no measured progress.
#[test]
fn a_loading_card_without_a_measure_shows_no_percentage() {
    for value in [f32::NAN, f32::INFINITY] {
        let harness = harness((), move |ui, ()| {
            ui.add(LoadingCard::new().label("Reading").progress(value));
        });
        assert!(harness.query_by_label_contains("%").is_none(), "{value}");
        let bar = harness.get_by_role_and_label(Role::ProgressIndicator, "Reading");
        assert_eq!(bar.accesskit_node().numeric_value(), None, "{value}");
    }
}

// RC-TOAST-1.7: the oldest is the one whose last message is oldest: an update brings a new one, so
// the outcome of a long task stays while older notices go.
#[test]
fn an_updated_toast_is_a_new_message() {
    let queue = ToastQueue::new();
    let add = |text: &str| queue.add(ToastContent::new(text), ToastOptions::default());
    let task = queue.add(
        ToastContent::new("Exporting").pending(true),
        ToastOptions::default(),
    );
    let notes: Vec<_> = (0..20).map(|n| add(&format!("Note {n}"))).collect();
    queue.update(task, ToastContent::new("Exported"), None);
    assert_eq!(queue.take_closed(), notes[..1], "twenty stay at an update");
    add("One more");
    assert_eq!(queue.take_closed(), notes[1..2]);
    let open = queue.toasts();
    assert_eq!(open.len(), 20);
    assert_eq!(open.last().map(|(key, _)| *key), Some(task), "in its place");
}

// RC-OVERLAY-3.2: Tab cycles through the controls of a dialog; the dialog itself, which held focus
// while it opened, is no stop.
#[test]
fn tab_stops_at_the_controls_of_a_dialog_only() {
    let mut harness = harness(true, |ui, open| {
        let _ = Dialog::new("d")
            .title("Title")
            .primary_action(DialogAction::new("Save"))
            .show(ui.ctx(), open, |ui, _| {
                ui.add(Button::new("Body"));
            });
    });
    let mut stops = Vec::new();
    for _ in 0..5 {
        stops.push(focused_label(&harness).unwrap_or_default());
        press(&mut harness, Key::Tab);
    }
    assert_eq!(stops, ["Body", "Cancel", "Save", "Body", "Cancel"]);
}

// RC-OVERLAY-3.2: a dialog without controls, or that starts on itself, keeps the keyboard.
#[test]
fn a_dialog_without_controls_keeps_the_keyboard() {
    let mut harness = harness(true, |ui, open| {
        ui.add(Button::new("Page"));
        let _ = Dialog::new("d")
            .title("Title")
            .cancel_action(None)
            .initial_focus(DialogFocus::Dialog)
            .show(ui.ctx(), open, |ui, _| {
                ui.label("Nothing to press");
            });
    });
    for _ in 0..3 {
        assert_eq!(focused_label(&harness).as_deref(), Some("Title"));
        press(&mut harness, Key::Tab);
    }
    press(&mut harness, Key::Escape);
    assert!(!*harness.state(), "Escape still closes it");
}

/// A name whose card, opened at once, holds what `card` draws, then a button.
fn ada(card: fn(&mut egui::Ui) -> egui::Response) -> Harness<'static, ()> {
    harness((), move |ui, ()| {
        let trigger = ui.add(Button::new("Ada"));
        let _ = rusty_components::HoverCard::new("c")
            .delay(0)
            .label("Ada Lovelace")
            .show(&trigger, card);
        ui.add(Button::new("Next"));
    })
}

// RC-HOVER-CARD-1.4: Tab goes from a name whose card is open to the next control of the page.
#[test]
fn tab_passes_an_open_hover_card_by() {
    let mut harness = ada(|ui| ui.label("About Ada"));
    press(&mut harness, Key::Tab);
    assert!(shown(&harness, "About Ada"), "the card is open");
    assert_eq!(focused_label(&harness).as_deref(), Some("Ada"));
    press(&mut harness, Key::Tab);
    assert_eq!(focused_label(&harness).as_deref(), Some("Next"));
}

/// Two names with a card each, side by side.
fn two_cards() -> Harness<'static, ()> {
    harness((), |ui, ()| {
        // Side by side, the first name's card under it stays clear of the second.
        ui.horizontal(|ui| {
            for name in ["Ana", "Ben"] {
                let trigger = ui.add(Button::new(name));
                let _ = rusty_components::HoverCard::new("c")
                    .delay(0)
                    .show(&trigger, |ui| ui.label(format!("About {name}")));
                ui.add_space(100.0);
            }
        });
    })
}

// RC-HOVER-CARD-1.2: with the keyboard on one name and the pointer on another, one card is open.
#[test]
fn a_second_card_closes_the_first() {
    let mut harness = two_cards();
    press(&mut harness, Key::Tab);
    assert!(shown(&harness, "About Ana"));
    let ben = harness.rect_of(Role::Button, "Ben").center();
    harness.event(egui::Event::PointerMoved(ben));
    for _ in 0..20 {
        harness.step();
    }
    assert!(shown(&harness, "About Ben"));
    assert!(!shown(&harness, "About Ana"), "the first gave way");
}

// RC-HOVER-CARD-2.2: an offset counts whether it is set before or after the arrow.
#[test]
fn a_hover_card_keeps_its_offset_with_an_arrow() {
    let top = |build: fn(rusty_components::HoverCard) -> rusty_components::HoverCard| {
        let mut harness = harness((), move |ui, ()| {
            let trigger = ui.add(Button::new("Ada"));
            let _ = build(rusty_components::HoverCard::new("c").held(true))
                .show(&trigger, |ui| ui.label("About Ada"));
        });
        harness.run_steps(3);
        crate::drawing::painted_text(&harness, "About Ada")
            .rect
            .top()
    };
    let before = top(|card| card.offset(24.0).show_arrow(true));
    let after = top(|card| card.show_arrow(true).offset(24.0));
    assert_eq!(before, after);
    assert_eq!(top(|card| card.offset(f32::NAN)), top(|card| card));
}

// RC-TOAST-1.4: `clear` takes every toast out at once and reports none.
#[test]
fn clearing_the_toasts_reports_none() {
    let queue = ToastQueue::new();
    for text in ["One", "Two"] {
        queue.add(ToastContent::new(text), ToastOptions::default());
    }
    queue.clear();
    assert_eq!(queue.toasts().len(), 0);
    assert_eq!(queue.take_closed(), Vec::new());
}

// RC-LOADING-1.3: the hint and the step stand on one line.
#[test]
fn a_loading_hint_stands_beside_its_step() {
    let harness = harness((), |ui, ()| {
        ui.add(LoadingCard::new().hint("contacts.csv").step(2, 3));
    });
    let hint = harness.get_by_label("contacts.csv").rect();
    let step = harness.get_by_label("2 of 3").rect();
    assert!(
        (hint.center().y - step.center().y).abs() < 1.0,
        "{hint:?} beside {step:?}"
    );
}

// RC-DIALOG-6.1: in a text of several lines Control+Enter belongs to the text, read-only too, so
// the dialog stays as it is; from a text of one line it runs the primary action.
#[test]
fn control_enter_in_a_text_of_several_lines_runs_no_action() {
    type Draw = fn(&mut egui::Ui, &mut String);
    let editors: [(&str, Role, bool, Draw); 5] = [
        ("input", Role::TextInput, true, |ui, text| {
            ui.add(Input::new(text).label("Note"));
        }),
        ("textarea", Role::MultilineTextInput, false, |ui, text| {
            ui.add(rusty_components::Textarea::new(text).label("Note"));
        }),
        ("read-only", Role::MultilineTextInput, false, |ui, text| {
            ui.add(
                rusty_components::Textarea::new(text)
                    .label("Note")
                    .read_only(true),
            );
        }),
        ("field", Role::MultilineTextInput, false, |ui, text| {
            let _ = rusty_components::TextField::new("Note", text)
                .multiline(true)
                .show(ui);
        }),
        ("group", Role::MultilineTextInput, false, |ui, text| {
            ui.add(rusty_components::InputGroup::textarea(text).label("Note"));
        }),
    ];
    for (name, role, runs, draw) in editors {
        let mut harness = harness((String::new(), 0_u32), move |ui, (text, actions)| {
            let shown = Dialog::new("d")
                .title("Edit")
                .primary_action(DialogAction::new("Save"))
                .show(ui.ctx(), &mut true, |ui, _| draw(ui, text));
            *actions += u32::from(shown.action.is_some());
        });
        harness.run_steps(PASSES);
        harness.click(role, "Note").run_steps(PASSES);
        harness
            .press_with(egui::Modifiers::COMMAND, Key::Enter)
            .run_steps(PASSES);
        assert_eq!(harness.state().1, u32::from(runs), "{name}");
    }
}

// RC-DIALOG-6.1: the editors that draw their own text keep the chord as well.
#[cfg(feature = "full")]
#[test]
fn control_enter_in_an_editor_runs_no_action() {
    for rich in [false, true] {
        let start = (
            String::new(),
            rusty_components::RichTextDocument::default(),
            0_u32,
        );
        let mut harness = harness(start, move |ui, (text, document, actions)| {
            let shown = Dialog::new("d")
                .title("Edit")
                .primary_action(DialogAction::new("Save"))
                .show(ui.ctx(), &mut true, |ui, _| {
                    if rich {
                        let _ = rusty_components::RichTextEditor::new("Note", document).show(ui);
                    } else {
                        let _ = rusty_components::CodeEditor::new(text)
                            .label("Note")
                            .show(ui);
                    }
                });
            *actions += u32::from(shown.action.is_some());
        });
        harness.run_steps(PASSES);
        harness
            .click(Role::MultilineTextInput, "Note")
            .run_steps(PASSES);
        harness
            .press_with(egui::Modifiers::COMMAND, Key::Enter)
            .run_steps(PASSES);
        assert_eq!(harness.state().2, 0, "rich: {rich}");
    }
}

// RC-HOVER-CARD-1.1: Tab from the trigger moves into the open card, through its controls.
#[test]
fn tab_from_the_trigger_moves_into_an_open_hover_card() {
    let mut harness = ada(|ui| ui.add(Button::new("Write to Ada")));
    press(&mut harness, Key::Tab);
    assert!(shown(&harness, "Write to Ada"), "the card is open");
    assert_eq!(focused_label(&harness).as_deref(), Some("Ada"));
    let mut stops = Vec::new();
    while stops.last().is_none_or(|stop| stop != "Write to Ada") && stops.len() < 3 {
        press(&mut harness, Key::Tab);
        stops.extend(focused_label(&harness));
    }
    assert_eq!(stops.last().map(String::as_str), Some("Write to Ada"));
    assert!(!stops.iter().any(|stop| stop == "Next"), "{stops:?}");
}

// RC-TOOLTIP-1.3: the focus that a closed dialog gives back shows no hint of the button that opened
// it; the pointer does. RC-TOOLTIP-1.6: one that is scrolled away shows none.
#[test]
fn focus_given_back_shows_no_hint() {
    let mut harness = window_of(egui::vec2(600.0, 400.0), false, |ui, open: &mut bool| {
        if ui.add(Button::new("Add").tooltip("Adds a note")).clicked() {
            *open = true;
        }
        Dialog::new("add")
            .title("Add a note")
            .show(ui.ctx(), open, |ui, _| {
                ui.label("Note");
            });
    });
    let hint = |harness: &Harness<'_, bool>| {
        super::drawing::texts(&harness.output().shapes)
            .any(|text| text.galley.text() == "Adds a note")
    };
    harness.press(Key::Tab).run_steps(4);
    assert!(hint(&harness), "the keyboard came by itself");
    harness.press(Key::Enter).run_steps(6);
    assert!(harness.shows(Role::Dialog, "Add a note"));
    harness.press(Key::Escape).run_steps(8);
    assert!(!harness.shows(Role::Dialog, "Add a note"));
    assert!(harness.has_focus(Role::Button, "Add"));
    assert!(!hint(&harness));
    harness.get_by_role_and_label(Role::Button, "Add").hover();
    harness.run_steps(8);
    assert!(hint(&harness));
}

// RC-TOOLTIP-1.6: a focused button that is scrolled away shows no hint at the edge.
#[test]
fn a_button_scrolled_away_shows_no_hint() {
    let mut harness = window_of(egui::vec2(400.0, 300.0), 0.0, |ui, offset: &mut f32| {
        egui::ScrollArea::vertical()
            .vertical_scroll_offset(*offset)
            .show(ui, |ui| {
                ui.add(Button::new("Add").tooltip("Adds a note"));
                ui.add_space(900.0);
            });
    });
    let hint = |harness: &Harness<'_, f32>| {
        super::drawing::texts(&harness.output().shapes)
            .any(|text| text.galley.text() == "Adds a note")
    };
    harness.press(Key::Tab).run_steps(4);
    assert!(hint(&harness));
    *harness.state_mut() = 200.0;
    harness.run_steps(4);
    assert!(!hint(&harness));
}
