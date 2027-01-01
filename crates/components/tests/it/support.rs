//! What the behaviour tests share: acting on a widget by its role and name and reading it back, as
//! a reader does, and the input events and helpers more than one file needs.

use std::sync::{Arc, Mutex, PoisonError};

use egui::{
    Color32, ColorImage, Context, Event, Key, Modifiers, MouseWheelUnit, PointerButton, Pos2, Rect,
    Ui, Vec2,
    accesskit::{Role, Toggled},
    emath::TSTransform,
    load::{ImageLoadResult, ImageLoader, ImagePoll, LoadError, SizeHint},
    pos2, vec2,
};
use egui_kittest::{
    Harness, HarnessBuilder,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{Date, PickerOption, Validation, ValidationStatus, Validity};

/// Acts on the one widget a role and a name (or a name alone) find and returns the harness, so
/// that a test says how many frames follow; and reads what that widget shows.
pub(super) trait Drive {
    fn click(&mut self, role: Role, label: &str) -> &mut Self;
    fn click_label(&mut self, label: &str) -> &mut Self;
    fn focus(&mut self, role: Role, label: &str) -> &mut Self;
    fn focus_label(&mut self, label: &str) -> &mut Self;
    /// The widget must have the focus: typed text reaches no other.
    fn type_in(&mut self, role: Role, label: &str, text: &str) -> &mut Self;
    fn press(&mut self, key: Key) -> &mut Self;
    fn press_with(&mut self, modifiers: Modifiers, key: Key) -> &mut Self;
    /// Whether it is there; two of one name fail the test.
    fn shows(&self, role: Role, label: &str) -> bool;
    fn shows_label(&self, label: &str) -> bool;
    /// These fail the test when it is not there.
    fn has_focus(&self, role: Role, label: &str) -> bool;
    fn is_disabled(&self, role: Role, label: &str) -> bool;
    fn is_disabled_label(&self, label: &str) -> bool;
    fn is_invalid(&self, role: Role, label: &str) -> bool;
    fn is_selected(&self, role: Role, label: &str) -> Option<bool>;
    fn is_busy(&self, role: Role, label: &str) -> bool;
    fn is_expanded(&self, role: Role, label: &str) -> Option<bool>;
    fn toggled(&self, role: Role, label: &str) -> Option<Toggled>;
    fn value_of(&self, role: Role, label: &str) -> Option<String>;
    fn rect_of(&self, role: Role, label: &str) -> Rect;
    fn rect_of_label(&self, label: &str) -> Rect;
}

impl<S> Drive for Harness<'_, S> {
    #[track_caller]
    fn click(&mut self, role: Role, label: &str) -> &mut Self {
        self.get_by_role_and_label(role, label).click();
        self
    }

    #[track_caller]
    fn click_label(&mut self, label: &str) -> &mut Self {
        self.get_by_label(label).click();
        self
    }

    #[track_caller]
    fn focus(&mut self, role: Role, label: &str) -> &mut Self {
        self.get_by_role_and_label(role, label).focus();
        self
    }

    #[track_caller]
    fn focus_label(&mut self, label: &str) -> &mut Self {
        self.get_by_label(label).focus();
        self
    }

    #[track_caller]
    fn type_in(&mut self, role: Role, label: &str, text: &str) -> &mut Self {
        let node = self.get_by_role_and_label(role, label);
        // A list opened by typing shows its active option as focused; the field keeps the focus.
        let focus = self.ctx.memory(egui::Memory::focused);
        assert!(
            focus.is_some_and(|id| id.accesskit_id() == node.accesskit_node().locate().0),
            "typed text goes to the focused widget: focus {label:?} first"
        );
        node.type_text(text);
        self
    }

    fn press(&mut self, key: Key) -> &mut Self {
        self.key_press(key);
        self
    }

    fn press_with(&mut self, modifiers: Modifiers, key: Key) -> &mut Self {
        self.key_press_modifiers(modifiers, key);
        self
    }

    #[track_caller]
    fn shows(&self, role: Role, label: &str) -> bool {
        self.query_by_role_and_label(role, label).is_some()
    }

    #[track_caller]
    fn shows_label(&self, label: &str) -> bool {
        self.query_by_label(label).is_some()
    }

    #[track_caller]
    fn has_focus(&self, role: Role, label: &str) -> bool {
        self.get_by_role_and_label(role, label).is_focused()
    }

    #[track_caller]
    fn is_disabled(&self, role: Role, label: &str) -> bool {
        let node = self.get_by_role_and_label(role, label);
        node.accesskit_node().is_disabled()
    }

    #[track_caller]
    fn is_disabled_label(&self, label: &str) -> bool {
        self.get_by_label(label).accesskit_node().is_disabled()
    }

    #[track_caller]
    fn is_invalid(&self, role: Role, label: &str) -> bool {
        let node = self.get_by_role_and_label(role, label);
        node.accesskit_node().data().invalid().is_some()
    }

    #[track_caller]
    fn is_selected(&self, role: Role, label: &str) -> Option<bool> {
        let node = self.get_by_role_and_label(role, label);
        node.accesskit_node().is_selected()
    }

    #[track_caller]
    fn is_busy(&self, role: Role, label: &str) -> bool {
        let node = self.get_by_role_and_label(role, label);
        node.accesskit_node().is_busy()
    }

    #[track_caller]
    fn is_expanded(&self, role: Role, label: &str) -> Option<bool> {
        let node = self.get_by_role_and_label(role, label);
        node.accesskit_node().data().is_expanded()
    }

    #[track_caller]
    fn toggled(&self, role: Role, label: &str) -> Option<Toggled> {
        let node = self.get_by_role_and_label(role, label);
        node.accesskit_node().toggled()
    }

    #[track_caller]
    fn value_of(&self, role: Role, label: &str) -> Option<String> {
        self.get_by_role_and_label(role, label).value()
    }

    #[track_caller]
    fn rect_of(&self, role: Role, label: &str) -> Rect {
        self.get_by_role_and_label(role, label).rect()
    }

    #[track_caller]
    fn rect_of_label(&self, label: &str) -> Rect {
        self.get_by_label(label).rect()
    }
}

/// A window of `size` that shows `page`; the test says how many frames follow.
pub(super) fn window<'a>(size: Vec2, page: impl FnMut(&mut Ui) + 'a) -> Harness<'a> {
    Harness::builder().with_size(size).build_ui(page)
}

/// A window of `size` that shows `page` with `state`.
pub(super) fn window_of<'a, S>(
    size: Vec2,
    state: S,
    page: impl FnMut(&mut Ui, &mut S) + 'a,
) -> Harness<'a, S> {
    Harness::builder()
        .with_size(size)
        .build_ui_state(page, state)
}

/// A window of the usual size that shows `page` with `state`.
pub(super) fn page_of<'a, S>(state: S, page: impl FnMut(&mut Ui, &mut S) + 'a) -> Harness<'a, S> {
    Harness::new_ui_state(page, state)
}

/// Replacing the displayed items with fresh ids must stop growing egui's state after warm-up.
#[track_caller]
pub(super) fn assert_stable_state<S>(harness: &mut Harness<'_, S>, replace: impl Fn(&mut S, u32)) {
    let mut show = |topics: std::ops::Range<u32>| {
        for topic in topics {
            replace(harness.state_mut(), topic);
            harness.run_steps(4);
        }
        harness.ctx.data(egui::util::IdTypeMap::len)
    };
    assert_eq!(
        show(0..3),
        show(3..9),
        "replacing items should not grow egui state after warm-up"
    );
}

/// A window of 900 by 700 built by `builder` whose page is a zoomed layer: `draw` at most `inner`
/// large, where `to_screen` puts it.
pub(super) fn zoomed_scene<S: 'static>(
    builder: HarnessBuilder<S>,
    (to_screen, inner): (TSTransform, Vec2),
    state: S,
    mut draw: impl FnMut(&mut Ui, &mut S) + 'static,
) -> Harness<'static, S> {
    let page = move |ui: &mut Ui, state: &mut S| {
        let mut shown = to_screen.inverse() * ui.max_rect();
        egui::Scene::new()
            .zoom_range(0.1..=4.0)
            .sense(egui::Sense::hover())
            .max_inner_size(inner)
            .show(ui, &mut shown, |ui| draw(ui, state));
    };
    let builder = builder.with_size(vec2(900.0, 700.0));
    let mut harness = builder.build_ui_state(page, state);
    harness.run_steps(10);
    harness
}

/// The buttons "First" and "Second", which choose the one of two records `shown`.
#[cfg(feature = "code")]
pub(super) fn record_buttons(ui: &mut Ui, shown: &mut usize) {
    for (index, name) in ["First", "Second"].into_iter().enumerate() {
        if ui.add(rusty_components::Button::new(name)).clicked() {
            *shown = index;
        }
    }
}

/// `button` going down or up at `pos`, no modifier held.
pub(super) fn button_event(pos: Pos2, button: PointerButton, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

/// The primary button going down or up at `pos`.
pub(super) fn primary(pos: Pos2, pressed: bool) -> Event {
    button_event(pos, PointerButton::Primary, pressed)
}

/// A wheel turned by `delta` points.
pub(super) fn wheel_event(delta: Vec2) -> Event {
    wheel_turn(MouseWheelUnit::Point, delta, Modifiers::NONE)
}

/// A wheel turned by `delta` of `unit` with `modifiers` held.
pub(super) fn wheel_turn(unit: MouseWheelUnit, delta: Vec2, modifiers: Modifiers) -> Event {
    Event::MouseWheel {
        unit,
        delta,
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers,
    }
}

/// `key` going down.
pub(super) fn key_event(key: Key, modifiers: Modifiers) -> Event {
    key_held(key, modifiers, 0)
}

/// Sends `event` and shows the frames it asks for.
fn send<S>(harness: &mut Harness<'_, S>, event: Event) {
    harness.event(event);
    harness.run();
}

/// The primary button goes down or up at `at`, and the frames after.
pub(super) fn press_at<S>(harness: &mut Harness<'_, S>, at: Pos2, pressed: bool) {
    send(harness, primary(at, pressed));
}

/// Presses the primary button at `from` and moves to `to` in `steps` equal moves, showing the
/// frames after each event and leaving the button down.
pub(super) fn carry<S>(harness: &mut Harness<'_, S>, from: Pos2, to: Pos2, steps: u8) {
    send(harness, Event::PointerMoved(from));
    press_at(harness, from, true);
    for step in 1..=steps {
        let at = from + (to - from) * (f32::from(step) / f32::from(steps));
        send(harness, Event::PointerMoved(at));
    }
}

/// Drags with the primary button in `steps` equal moves, showing the frames after each event.
pub(super) fn drag<S>(harness: &mut Harness<'_, S>, from: Pos2, to: Pos2, steps: u8) {
    carry(harness, from, to, steps);
    press_at(harness, to, false);
}

/// Presses `key`, and shows the frames after as well as those a moved focus asks for.
#[cfg(feature = "data-views")]
pub(super) fn press_settled<S>(harness: &mut Harness<'_, S>, modifiers: Modifiers, key: Key) {
    harness.press_with(modifiers, key).run();
    harness.run();
}

/// Those of the rows `names` that show, from the top down.
#[cfg(feature = "data-views")]
pub(super) fn rows_down<S>(harness: &Harness<'_, S>, names: &[&str]) -> Vec<String> {
    let mut found = names_down(harness, Role::Row);
    found.retain(|name| names.contains(&name.as_str()));
    found
}

/// Clicks the secondary button at `at`.
pub(super) fn right_click<S>(harness: &mut Harness<'_, S>, at: Pos2) {
    click_with(harness, PointerButton::Secondary, at);
}

/// Clicks `button` at `at`.
pub(super) fn click_with<S>(harness: &mut Harness<'_, S>, button: PointerButton, at: Pos2) {
    send(harness, Event::PointerMoved(at));
    for pressed in [true, false] {
        send(harness, button_event(at, button, pressed));
    }
    harness.run();
}

/// Types `text` as a keyboard does, a letter at a time.
#[cfg(feature = "code")]
pub(super) fn type_letters<S>(harness: &mut Harness<'_, S>, text: &str) {
    for letter in text.chars() {
        send(harness, Event::Text(letter.to_string()));
    }
}

/// What an input method shows before it commits `text`.
pub(super) fn preedit(text: &str) -> Event {
    Event::Ime(egui::ImeEvent::Preedit {
        text: text.to_owned(),
        active_range_chars: None,
    })
}

/// A file dropped on the window, known by its path alone.
#[derive(Debug)]
pub(super) struct DroppedPath(pub(super) std::path::PathBuf);

impl egui::DroppedFile for DroppedPath {
    fn path(&self) -> &std::path::Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        Ok(Vec::new())
    }
}

/// Drops the file at `path` on the window.
pub(super) fn drop_file<S>(harness: &mut Harness<'_, S>, path: &str) {
    let file = Arc::new(DroppedPath(path.into()));
    harness.input_mut().dropped_files.push(file);
    harness.run();
}

/// The name of the widget that holds the focus.
pub(super) fn focused_label<S>(harness: &Harness<'_, S>) -> Option<String> {
    harness
        .query_by(|node| node.is_focused() && node.label().is_some())
        .and_then(|node| node.accesskit_node().label())
}

/// The names of the widgets of `role`, in order; one without a name reads as nothing.
pub(super) fn names_of<S>(harness: &Harness<'_, S>, role: Role) -> Vec<String> {
    harness
        .query_all_by_role(role)
        .map(|node| node.accesskit_node().label().unwrap_or_default())
        .collect()
}

/// The names of the widgets of `role` from top to bottom.
pub(super) fn names_down<S>(harness: &Harness<'_, S>, role: Role) -> Vec<String> {
    let mut nodes: Vec<_> = harness.query_all_by_role(role).collect();
    nodes.sort_by(|a, b| a.rect().min.y.total_cmp(&b.rect().min.y));
    let names = nodes.iter().map(|node| node.accesskit_node().label());
    names.map(Option::unwrap_or_default).collect()
}

/// The texts the last frame copied.
pub(super) fn copied_texts<S>(harness: &Harness<'_, S>) -> Vec<String> {
    let commands = &harness.output().platform_output.commands;
    commands
        .iter()
        .filter_map(|command| match command {
            egui::OutputCommand::CopyText(text) => Some(text.clone()),
            egui::OutputCommand::TextSelectionSettled(_)
            | egui::OutputCommand::CopyImage(_)
            | egui::OutputCommand::OpenUrl(_) => None,
        })
        .collect()
}

/// Answers what `serve` says for an address, and keeps the addresses it was asked for.
pub(super) struct Pictures {
    serve: fn(&str) -> ImageLoadResult,
    asked: Mutex<Vec<String>>,
}

impl Pictures {
    pub(super) const ID: &'static str = "test-pictures";

    pub(super) fn new(serve: fn(&str) -> ImageLoadResult) -> Arc<Self> {
        let asked = Mutex::default();
        Arc::new(Self { serve, asked })
    }

    /// The addresses asked for so far, in order and with repeats.
    pub(super) fn asked(&self) -> Vec<String> {
        let asked = self.asked.lock();
        asked.unwrap_or_else(PoisonError::into_inner).clone()
    }
}

impl ImageLoader for Pictures {
    fn id(&self) -> &'static str {
        Self::ID
    }

    fn load(&self, _ctx: &Context, uri: &str, _size_hint: SizeHint) -> ImageLoadResult {
        let asked = self.asked.lock();
        asked
            .unwrap_or_else(PoisonError::into_inner)
            .push(uri.to_owned());
        (self.serve)(uri)
    }

    fn forget(&self, _uri: &str) {}

    fn forget_all(&self) {}

    fn byte_size(&self) -> usize {
        0
    }
}

/// A picture of one color.
pub(super) fn filled(size: [usize; 2], color: Color32) -> ImagePoll {
    let image = Arc::new(ColorImage::filled(size, color));
    ImagePoll::Ready { image }
}

/// Serves `test://<w>x<h>` as a picture of that size; anything else under `test://` fails.
pub(super) fn test_images(uri: &str) -> ImageLoadResult {
    let Some(size) = uri.strip_prefix("test://") else {
        return Err(LoadError::NotSupported);
    };
    let mut sides = size.split('x').map(str::parse::<usize>);
    match (sides.next(), sides.next()) {
        (Some(Ok(w)), Some(Ok(h))) => Ok(filled([w, h], Color32::BLUE)),
        _ => Err(LoadError::Loading("missing".to_owned())),
    }
}

/// Download addresses for both attachments and the viewer. Only a web page resolves a
/// relative address (RC-ATTACHMENT-1.6, RC-MEDIA-VIEWER-4.2).
pub(super) const DOWNLOAD_URLS: [(&str, bool); 6] = [
    ("https://example.com/page.html", true),
    ("http://example.com/page.html", true),
    ("/files/page.html", cfg!(target_arch = "wasm32")),
    ("data:text/html,<p>Hello</p>", false),
    ("blob:https://example.com/1", false),
    ("bytes://page", false),
];

/// 9:30 UTC on 5 March 2026, in seconds since 1970.
pub(super) fn now() -> f64 {
    let day = Date::new(2026, 3, 5).map_or(0, Date::days);
    (day * 86_400 + 9 * 3_600 + 30 * 60) as f64
}

/// Seven fruits to pick from, the last of them disabled.
pub(super) fn fruits() -> Vec<PickerOption> {
    ["Apple", "Apricot", "Banana", "Cherry", "Mango", "Pear"]
        .into_iter()
        .map(|label| PickerOption::new(label.to_lowercase(), label))
        .chain([PickerOption::new("quince", "Quince").disabled(true)])
        .collect()
}

/// What a value field has reported: how often its value changed and was committed, and its list
/// and validation as of the last frame.
#[derive(Default)]
pub(super) struct Seen {
    pub(super) changes: usize,
    pub(super) commits: usize,
    pub(super) open: bool,
    pub(super) status: ValidationStatus,
    pub(super) message: Option<String>,
    pub(super) validity: Vec<Validity>,
}

impl Seen {
    pub(super) fn validation(&mut self, validation: &Validation) {
        self.status = validation.status;
        self.message.clone_from(&validation.message);
        let issues = validation.issues.iter();
        self.validity = issues.filter_map(|issue| issue.validity).collect();
    }
}

/// Draws `show` in a side panel dragged closed: at every width from 60 points down to none.
pub(super) fn drawn_at_every_width(show: impl Fn(&mut Ui) + 'static) -> Harness<'static, u8> {
    let mut harness = Harness::new_ui_state(
        move |ui, width: &mut u8| {
            let size = vec2(f32::from(*width), 300.0);
            let area = Rect::from_min_size(pos2(8.0, 8.0), size);
            ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| show(ui));
        },
        60,
    );
    for width in (0..60).rev() {
        *harness.state_mut() = width;
        harness.run_steps(2);
    }
    harness
}

/// What screen readers were told of: every node of a live region that has words, by its id. A node
/// that joins them is announced, one that stays is not.
pub(super) fn spoken<S>(harness: &Harness<'_, S>) -> Vec<(String, String)> {
    harness
        .root()
        .children_recursive()
        .filter_map(|node| {
            let node = node.accesskit_node();
            let text = node.label().or_else(|| node.value())?;
            let told = node.live() != egui::accesskit::Live::Off
                && node.role() != Role::TextRun
                && !text.is_empty();
            told.then(|| (format!("{:?}", node.id()), text))
        })
        .collect()
}

/// The button that opens the calendar of the one date field on show.
pub(super) fn calendar_button<'h>(harness: &'h Harness<'_, impl Sized>) -> egui_kittest::Node<'h> {
    harness.get_by(|node| {
        let label = node.label().unwrap_or_default();
        node.role() == Role::Button && label.starts_with("Calendar, ")
    })
}

/// The links `commands` ask the platform to open: each address and whether in a new tab.
fn links(commands: &[egui::OutputCommand]) -> Vec<(String, bool)> {
    let opened = commands.iter().filter_map(|command| {
        if let egui::OutputCommand::OpenUrl(open) = command {
            Some((open.url.clone(), open.new_tab))
        } else {
            None
        }
    });
    opened.collect()
}

/// The links the page asked to open so far in this pass.
pub(super) fn opened_so_far(ui: &Ui) -> Vec<(String, bool)> {
    ui.ctx().output(|output| links(&output.commands))
}

/// The links the last frame opened.
pub(super) fn opened_links<S>(harness: &Harness<'_, S>) -> Vec<(String, bool)> {
    links(&harness.output().platform_output.commands)
}

/// `key` held down at `step`: the press at step 0, a repeat after it.
pub(super) fn key_held(key: Key, modifiers: Modifiers, step: usize) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: step > 0,
        modifiers,
    }
}

/// `key` let go.
pub(super) fn key_up(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: false,
        repeat: false,
        modifiers,
    }
}

/// Accept a suggestion and continue typing. The harness normally draws a frame per queued
/// event, so use the raw input to deliver all three events in one frame.
#[cfg(feature = "conversation")]
pub(super) fn choose_then_type<S>(harness: &mut Harness<'_, S>, text: &str, one_frame: bool) {
    let events = [
        key_held(Key::Enter, Modifiers::NONE, 0),
        key_up(Key::Enter, Modifiers::NONE),
        Event::Text(text.to_owned()),
    ];
    if one_frame {
        harness.input_mut().events.extend(events);
    } else {
        for event in events {
            harness.event(event);
        }
    }
}

/// Open a composer's mention list and leave it for the preceding control.
#[cfg(feature = "conversation")]
#[track_caller]
pub(super) fn assert_shift_tab_leaves_mentions<S>(
    harness: &mut Harness<'_, S>,
    label: &str,
    open: impl Fn(&Harness<'_, S>) -> bool,
) {
    harness.run();
    harness.focus(Role::MultilineTextInput, label).run_steps(3);
    harness.event(Event::Text("@".to_owned()));
    harness.run_steps(4);
    assert!(open(harness), "typing @ should open mentions in {label}");
    harness.press_with(Modifiers::SHIFT, Key::Tab).run_steps(6);
    assert!(
        harness.has_focus(Role::Button, "Before"),
        "Shift+Tab should move focus before {label}"
    );
    assert!(!open(harness), "leaving {label} should close mentions");
}

/// Holds `key` for five frames, one press and four repeats, and gives `read` after each.
pub(super) fn hold<S, T>(
    harness: &mut Harness<'_, S>,
    modifiers: Modifiers,
    key: Key,
    read: impl Fn(&Harness<'_, S>) -> T,
) -> Vec<T> {
    let mut seen = Vec::new();
    for step in 0..5 {
        harness.event(key_held(key, modifiers, step));
        harness.step();
        seen.push(read(harness));
    }
    seen
}

/// Holds the row `label` at the lower edge of the 200 points a page shows of what `show` draws,
/// which has no height of its own: the page scrolls.
pub(super) fn assert_edge_scrolls_the_page(
    (role, label): (Role, &str),
    mut show: impl FnMut(&mut Ui) + 'static,
) {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(400.0, 300.0))
        .build_ui_state(
            move |ui, offset: &mut f32| {
                let page = egui::ScrollArea::vertical().max_height(200.0);
                let shown = page.show(ui, |ui| {
                    ui.set_max_height(3000.0);
                    show(ui);
                });
                *offset = shown.state.clamped_offset().y;
            },
            0.0,
        );
    harness.run();
    let from = harness.rect_of(role, label).center();
    harness.event(Event::PointerMoved(from));
    harness.step();
    harness.event(primary(from, true));
    harness.step();
    let edge = egui::pos2(from.x, 204.0);
    harness.event(Event::PointerMoved(edge));
    harness.run_steps(120);
    assert!(*harness.state() > 100.0, "scrolled {}", harness.state());
    harness.event(primary(edge, false));
    harness.run();
}

/// The box named `label` has the focus and is framed as at rest: its border has not the focus color,
/// and no ring stands around it.
#[cfg(feature = "conversation")]
pub(super) fn assert_no_focus_frame<S>(harness: &Harness<'_, S>, label: &str) {
    assert!(
        harness.has_focus(Role::MultilineTextInput, label),
        "{label} has the focus"
    );
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let field = harness.rect_of(Role::MultilineTextInput, label);
    let mut frames = crate::drawing::painted_rects(&harness.output().shapes);
    frames.retain(|frame| frame.rect.contains_rect(field) && frame.stroke.width > 0.0);
    let bordered = |color| frames.iter().any(|frame| frame.stroke.color == color);
    assert!(
        bordered(theme.tokens.field_border.color()),
        "the rest border: {frames:?}"
    );
    assert!(
        !bordered(theme.focus()),
        "no focus color or ring: {frames:?}"
    );
}
