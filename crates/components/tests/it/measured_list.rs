//! The list of items of any height: what it draws, the reader's place in it and scrolling to an
//! item, by the names a reader sees.

use egui::{Align, Key, Role, ScrollArea, Ui, vec2};
use egui_kittest::{Harness, kittest::NodeT as _, kittest::Queryable as _};
use rusty_components::{Button, MeasuredItem, MeasuredList, TextField};

use super::support::{Drive as _, wheel_event, window_of};

/// One item: its number, the room below its button, and whether it heads a group.
#[derive(Clone)]
struct Entry {
    number: usize,
    room: f32,
    header: bool,
}

struct Page {
    entries: Vec<Entry>,
    kept: Option<usize>,
    goal: Option<(String, Option<Align>)>,
    /// The item open, which a press on another closes.
    open: Option<usize>,
    note: String,
    drawn: usize,
    width: f32,
}

fn entries(count: usize) -> Vec<Entry> {
    (1..=count)
        .map(|number| Entry {
            number,
            // Heights of their own, so a guess is seldom right.
            room: (number * 37 % 90) as f32,
            header: false,
        })
        .collect()
}

const VIEW: f32 = 300.0;

fn draw(ui: &mut Ui, page: &mut Page) {
    let items: Vec<MeasuredItem> = page
        .entries
        .iter()
        .map(|entry| {
            let key = entry.number.to_string();
            if entry.header {
                MeasuredItem::header(key)
            } else {
                MeasuredItem::new(key).kept(page.kept == Some(entry.number))
            }
        })
        .collect();
    ui.set_max_width(page.width);
    ScrollArea::vertical().max_height(VIEW).show(ui, |ui| {
        ui.label("Before the list");
        let mut list = MeasuredList::new("notes", &items).label("Notes");
        if let Some((key, align)) = page.goal.take() {
            list = list.scroll_to(key, align);
        }
        let entries = &page.entries;
        let (open, note) = (&mut page.open, &mut page.note);
        page.drawn = list
            .show(ui, |ui, index| {
                let Some(entry) = entries.get(index) else {
                    return;
                };
                if entry.header {
                    ui.label(format!("Group {}", entry.number));
                    return;
                }
                if ui
                    .add(Button::new(format!("Note {}", entry.number)))
                    .clicked()
                {
                    *open = Some(entry.number);
                }
                if *open == Some(entry.number) {
                    ui.add_space(120.0);
                }
                if entry.number == 3 {
                    TextField::new("Reply to note 3", note).show(ui);
                }
                ui.add_space(entry.room);
            })
            .drawn;
    });
}

fn page(entries: Vec<Entry>) -> Harness<'static, Page> {
    let page = Page {
        entries,
        kept: None,
        goal: None,
        open: None,
        note: String::new(),
        drawn: 0,
        width: 360.0,
    };
    let mut harness = window_of(vec2(400.0, 340.0), page, draw);
    harness.run_steps(3);
    harness
}

fn scroll_to(harness: &mut Harness<'_, Page>, number: usize, align: Option<Align>) {
    harness.state_mut().goal = Some((number.to_string(), align));
    harness.run_steps(14);
}

fn top(harness: &Harness<'_, Page>, number: usize) -> f32 {
    harness
        .rect_of(Role::Button, &format!("Note {number}"))
        .top()
}

#[track_caller]
fn assert_stands(harness: &Harness<'_, Page>, number: usize, was: f32) {
    let now = top(harness, number);
    assert!(
        (now - was).abs() < 1.0,
        "note {number} stood at {was} and is at {now}"
    );
}

fn turn(harness: &mut Harness<'_, Page>, by: f32) {
    harness.hover_at(egui::pos2(100.0, 150.0));
    harness.event(wheel_event(vec2(0.0, by)));
    harness.run_steps(12);
}

// RC-MEASURED-LIST-1.1, RC-MEASURED-LIST-1.2: only the items near the view are drawn, wherever it
// stands, and the whole length can be scrolled.
#[test]
fn only_items_near_the_view_are_drawn() {
    let mut harness = page(entries(400));
    assert!(harness.shows(Role::Button, "Note 1"));
    assert!(!harness.shows(Role::Button, "Note 60"));
    assert!(harness.state().drawn < 30, "{}", harness.state().drawn);
    turn(&mut harness, -1.0e6);
    assert!(harness.shows(Role::Button, "Note 400"));
    assert!(!harness.shows(Role::Button, "Note 1"));
    assert!(harness.state().drawn < 30, "{}", harness.state().drawn);
}

// RC-MEASURED-LIST-1.3: an item the host keeps is drawn out of view.
#[test]
fn a_kept_item_is_drawn_out_of_view() {
    let mut harness = page(entries(400));
    assert!(!harness.shows(Role::Button, "Note 200"));
    harness.state_mut().kept = Some(200);
    harness.run_steps(2);
    assert!(harness.shows(Role::Button, "Note 200"));
}

// RC-MEASURED-LIST-1.3: typing goes on in a field scrolled out of view, and Tab reaches the next
// item from there.
#[test]
fn the_focused_item_stays_when_scrolled_away() {
    let mut harness = page(entries(400));
    harness
        .focus(Role::TextInput, "Reply to note 3")
        .run_steps(2);
    turn(&mut harness, -6000.0);
    assert!(!harness.shows(Role::Button, "Note 6"), "that far away");
    harness
        .type_in(Role::TextInput, "Reply to note 3", "still here")
        .run_steps(2);
    assert_eq!(harness.state().note, "still here");
    harness.press(Key::Tab).run_steps(3);
    assert!(harness.has_focus(Role::Button, "Note 4"));
}

// RC-MEASURED-LIST-1.4, RC-MEASURED-LIST-1.5: a header is drawn and not counted; items tell their
// place among all.
#[test]
fn items_tell_their_place_and_headers_are_not_counted() {
    let mut all = entries(300);
    all[0].header = true;
    all[2].header = true;
    let harness = page(all);
    assert!(harness.shows_label("Group 1"));
    let list = harness.get_by_role_and_label(Role::List, "Notes");
    assert_eq!(list.accesskit_node().data().size_of_set(), Some(298));
    let places: Vec<_> = harness
        .query_all_by_role(Role::ListItem)
        .take(3)
        .map(|item| item.accesskit_node().data().position_in_set())
        .collect();
    let first = places[0].expect("a list item tells its place");
    assert_eq!(places, [Some(first), Some(first + 1), Some(first + 2)]);
}

// RC-MEASURED-LIST-2.2: an item never drawn comes to the place asked for, and one in view already
// stays.
#[test]
fn scrolls_to_an_item_never_drawn() {
    let mut harness = page(entries(400));
    scroll_to(&mut harness, 250, Some(Align::Center));
    let row = harness.rect_of(Role::Button, "Note 250");
    assert!(row.top() > 40.0 && row.bottom() < VIEW, "{row:?}");
    let was = top(&harness, 250);
    scroll_to(&mut harness, 250, None);
    assert_stands(&harness, 250, was);
    scroll_to(&mut harness, 20, Some(Align::Min));
    assert!(top(&harness, 20) < 40.0, "{}", top(&harness, 20));
}

// RC-MEASURED-LIST-2.2: a key that is not there asks nothing.
#[test]
fn an_unknown_key_scrolls_nowhere() {
    let mut harness = page(entries(100));
    let was = top(&harness, 1);
    scroll_to(&mut harness, 900, Some(Align::Center));
    assert_stands(&harness, 1, was);
}

// RC-MEASURED-LIST-2.1: items that come, go or grow above the view leave what is read in place.
#[test]
fn the_readers_place_holds_while_items_above_change() {
    let mut harness = page(entries(400));
    scroll_to(&mut harness, 200, Some(Align::Min));
    let was = top(&harness, 201);
    let added = entries(406).split_off(400);
    harness.state_mut().entries.splice(0..0, added);
    harness.run_steps(3);
    assert_stands(&harness, 201, was);
    harness.state_mut().entries.drain(10..40);
    harness.run_steps(3);
    assert_stands(&harness, 201, was);
    // Kept, so its new height shows at once.
    harness.state_mut().kept = Some(100);
    harness.run_steps(3);
    let grown = harness
        .state_mut()
        .entries
        .iter_mut()
        .find(|e| e.number == 100);
    grown.expect("note 100 is there").room += 333.0;
    harness.run_steps(3);
    assert_stands(&harness, 201, was);
}

// RC-MEASURED-LIST-2.1: no frame shows what is read elsewhere while items above it come or grow.
#[test]
fn no_frame_shows_a_jump() {
    let mut harness = page(entries(400));
    harness.state_mut().kept = Some(100);
    scroll_to(&mut harness, 200, Some(Align::Min));
    let was = top(&harness, 201);
    let added = entries(406).split_off(400);
    harness.state_mut().entries.splice(0..0, added);
    for _ in 0..4 {
        harness.step();
        assert_stands(&harness, 201, was);
    }
    let mut entries = harness.state_mut().entries.iter_mut();
    let grown = entries.find(|entry| entry.number == 100);
    grown.expect("note 100 is there").room += 333.0;
    for _ in 0..4 {
        harness.step();
        assert_stands(&harness, 201, was);
    }
}

// RC-MEASURED-LIST-2.2: the last item asked for at the top stands as high as the content allows.
#[test]
fn the_last_item_scrolls_as_far_as_it_goes() {
    let mut harness = page(entries(400));
    scroll_to(&mut harness, 400, Some(Align::Min));
    let last = harness.rect_of(Role::Button, "Note 400");
    assert!(last.bottom() < VIEW + 10.0, "{last:?}");
    let was = last.top();
    harness.run_steps(5);
    assert_stands(&harness, 400, was);
}

// RC-MEASURED-LIST-2.1: scrolling up past items measured for the first time moves by the wheel's
// turn, not by their guesses.
#[test]
fn scrolling_up_past_unmeasured_items_does_not_jump() {
    let mut harness = page(entries(400));
    scroll_to(&mut harness, 300, Some(Align::Min));
    for number in [299, 298, 297, 296, 295] {
        let was = top(&harness, number);
        turn(&mut harness, 60.0);
        let moved = top(&harness, number) - was;
        assert!((moved - 60.0).abs() < 1.5, "note {number} moved {moved}");
    }
}

// RC-MEASURED-LIST-2.1: opening an item closes the one above it, and the pressed one stays under
// the pointer.
#[test]
fn the_pressed_item_stays_under_the_pointer() {
    let mut harness = page(entries(400));
    scroll_to(&mut harness, 200, Some(Align::Min));
    harness.click(Role::Button, "Note 200").run_steps(4);
    assert_eq!(harness.state().open, Some(200));
    let was = top(&harness, 201);
    harness.click(Role::Button, "Note 201").run_steps(4);
    assert_eq!(harness.state().open, Some(201));
    assert_stands(&harness, 201, was);
}

// RC-MEASURED-LIST-1.2, RC-MEASURED-LIST-2.1: at another width the item read stays in view.
#[test]
fn a_new_width_keeps_the_place() {
    let mut harness = page(entries(400));
    scroll_to(&mut harness, 200, Some(Align::Min));
    let was = top(&harness, 200);
    harness.state_mut().width = 220.0;
    harness.run_steps(4);
    assert_stands(&harness, 200, was);
}
