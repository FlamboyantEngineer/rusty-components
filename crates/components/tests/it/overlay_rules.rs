//! What overlays and the lists of pickers owe the reader wherever they open: placement in a small
//! window, the Escape key, and where focus goes. Driven by role and label as a user would.

use egui::{Key, Pos2, Rect, Role, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    Button, CascaderField, CascaderOption, ColorField, Combobox, Date, DateTimeField, Dialog,
    Drawer, DropdownMenu, Input, LoadingCard, LoadingRegion, NavigationLink, NavigationMenu,
    PeoplePicker, PeriodField, PickerOption, PickerPerson, Popover, RelativeDateField, Select,
    SelectField, TimeZoneField, ToastContent, ToastOptions, ToastQueue, ToastRegion, Tour,
    TourStep, TourTarget, context_menu,
};

/// Passes an overlay takes to open, close or settle at most.
const PASSES: usize = 20;

fn sized<S>(
    size: egui::Vec2,
    state: S,
    app: impl FnMut(&mut egui::Ui, &mut S) + 'static,
) -> Harness<'static, S> {
    let mut harness = Harness::builder()
        .with_size(size)
        .build_ui_state(app, state);
    harness.run_steps(PASSES);
    harness
}

fn harness<S>(state: S, app: impl FnMut(&mut egui::Ui, &mut S) + 'static) -> Harness<'static, S> {
    sized(vec2(900.0, 700.0), state, app)
}

fn press<S>(harness: &mut Harness<'_, S>, key: Key) {
    harness.key_press(key);
    harness.run_steps(PASSES);
}

fn click<S>(harness: &mut Harness<'_, S>, label: &str) {
    harness.get_by_label(label).click();
    harness.run_steps(PASSES);
}

fn focus<S>(harness: &mut Harness<'_, S>, label: &str) {
    harness.get_by_label(label).focus();
    harness.run_steps(PASSES);
}

fn shown<S>(harness: &Harness<'_, S>, label: &str) -> bool {
    harness.query_all_by_label(label).next().is_some()
}

/// The label of the node with keyboard focus.
fn focused<S>(harness: &Harness<'_, S>) -> Option<String> {
    harness
        .query_by(|node| node.is_focused() && node.label().is_some())
        .and_then(|node| node.accesskit_node().label())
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
    const ALL: [Self; 13] = [
        Self::Select,
        Self::Combobox,
        Self::People,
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
            Self::Zone => {
                TimeZoneField::new("Pick", value).show(ui);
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
            Self::Select | Self::Zone | Self::Relative => {
                harness
                    .get_by_role_and_label(Role::ComboBox, "Pick")
                    .click();
            }
            Self::Combobox | Self::People => {
                harness
                    .get_by_role_and_label(Role::ComboBox, "Pick")
                    .focus();
                harness.run_steps(PASSES);
                harness.key_press(Key::ArrowDown);
            }
            Self::Date => harness
                .get_by_role_and_label(Role::Button, "Calendar")
                .click(),
            Self::PlainSelect => harness.get_by_role(Role::ComboBox).click(),
            Self::Context => harness.get_by_label("Pick").click_secondary(),
            Self::Period | Self::Color | Self::Cascader | Self::Navigation | Self::Menu => {
                harness.get_by_role_and_label(Role::Button, "Pick").click();
            }
        }
        harness.run_steps(PASSES);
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
        for picker in Picker::ALL {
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
    let mut harness = Harness::new_ui_state(
        move |ui, add: &mut Option<&'static str>| {
            if let Some(title) = add.take() {
                shown_queue.add(ToastContent::new(title), ToastOptions::default());
            }
            ToastRegion::new(&shown_queue).show(ui.ctx());
        },
        None,
    );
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
                .into_iter()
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
        harness.key_press(Key::ArrowDown);
        harness.step();
    }
    harness.run_steps(PASSES);
    let last = harness
        .get_by_role_and_label(Role::ListBoxOption, "Fruit 39")
        .rect();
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
        let last = harness.get_by_label("Last").rect();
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
    harness
        .get_by_role_and_label(Role::TextInput, "Notes")
        .click();
    harness.run_steps(PASSES);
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
            label => harness.get_by_label(label).rect().center(),
        };
        click_at(&mut harness, at);
        assert!(!shown(&harness, "Inside"), "{target}");
    }
    let mut harness = harness(String::new(), header);
    click(&mut harness, "Pick");
    harness
        .get_by_role_and_label(Role::TextInput, "Notes")
        .click();
    harness.run_steps(PASSES);
    assert_eq!(focused(&harness).as_deref(), Some("Notes"));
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
    let page = harness.get_by_label("Page top").rect().top();
    let line = harness.get_by_label("Line 0").rect();
    harness.hover_at(line.center());
    harness.run_steps(2);
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        source: egui::MouseWheelSource::Wheel,
        delta: vec2(0.0, -100.0),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run_steps(PASSES);
    assert_eq!(harness.get_by_label("Page top").rect().top(), page);
    assert!(harness.get_by_label("Line 0").rect().top() < line.top() - 50.0);
}
