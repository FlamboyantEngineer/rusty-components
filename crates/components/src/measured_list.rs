//! A long list of items of any height, such as comment threads or cards: only those near the view
//! are drawn, the others keep the room they took, and what the reader looks at stays in place while
//! heights change (`specs/MEASURED-LIST.md`).

use std::collections::{HashMap, HashSet};
use std::hash::Hash;

use egui::{
    Align, IdSalt, Layout, Rangef, Rect, Response, Role, Ui, UiBuilder, style::ScrollAnimation,
    vec2,
};

use crate::common::access;
use crate::common::memory::{put_state, take_state};
use crate::common::setters;

/// The room an item is taken for before any is measured: about a card of three lines. It only
/// sets how long the scroll bar looks at first.
const FIRST_GUESS: f32 = 96.0;
/// The space between items (`gap: 8px`, as between the threads of a comment list).
const GAP: f32 = 8.0;
/// Sizes and places closer than this are the same.
const SAME: f32 = 0.5;
/// How many passes a scroll to an item may take while the items around it are measured.
const SETTLING: u32 = 12;

/// One item of a [`MeasuredList`]: its key, and whether it heads a group.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MeasuredItem {
    key: String,
    header: bool,
    kept: bool,
}

impl MeasuredItem {
    /// An item with a stable `key`, unique in its list: its height, the ids of what it draws and
    /// the reader's place go by it.
    pub fn new(key: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            header: false,
            kept: false,
        }
    }

    /// The header of the items after it, which assistive technology does not count among them.
    pub fn header(key: impl Into<String>) -> Self {
        Self {
            header: true,
            ..Self::new(key)
        }
    }

    setters! {
        /// Draws the item wherever it stands, such as the selected one or one with a draft open
        /// (RC-MEASURED-LIST-1.3). The one that holds the focus is drawn anyway.
        #[must_use]
        kept(kept: bool) = kept;
    }

    /// Its key.
    pub fn key(&self) -> &str {
        &self.key
    }
}

/// What [`MeasuredList::show`] reports.
#[derive(Debug)]
pub struct MeasuredListResponse {
    /// The list.
    pub response: Response,
    /// How many items were drawn; the others only kept their room.
    pub drawn: usize,
}

/// A height as measured, and the width it was measured at.
#[derive(Clone, Copy, Debug)]
struct Measured {
    width: f32,
    height: f32,
}

/// An item to bring into view, until it stands still there.
#[derive(Clone, Debug)]
struct Goal {
    key: String,
    align: Option<Align>,
    /// Where its top stood against the view's when the view was last moved for it.
    stood: Option<f32>,
    passes: u32,
    /// The view was moved for it in the last pass, which shows in the next one.
    moving: bool,
}

/// What a list keeps between passes.
#[derive(Clone, Debug, Default)]
struct Memory {
    heights: HashMap<String, Measured>,
    /// The item that holds the reader's place, and its top below the list's.
    place: Option<(String, f32)>,
    /// The item that holds the focus.
    focused: Option<String>,
    goal: Option<Goal>,
    /// The height an item that was not measured is taken for.
    guess: Option<f32>,
    /// How far the last pass moved the content to hold the reader's place. A scroll area draws
    /// that two passes later, so the list stands so far off itself in the one between.
    owed: f32,
}

impl Memory {
    /// Takes the average of the measured items for the height of the others. Only with the list's
    /// start in view: further down each new average would move all that is read.
    fn learn(&mut self) {
        let count = self.heights.len();
        if count > 0 {
            let sum: f32 = self.heights.values().map(|m| m.height).sum();
            self.guess = Some(sum / count as f32);
        }
    }

    /// The height `key` is taken for before it is drawn.
    fn expected(&self, key: &str, guess: f32) -> f32 {
        self.heights.get(key).map_or(guess, |known| known.height)
    }

    /// Forgets the items that left, now and then.
    fn forget_left(&mut self, items: &[MeasuredItem]) {
        if self.heights.len() > items.len() * 2 + 64 {
            let here: HashSet<&str> = items.iter().map(MeasuredItem::key).collect();
            self.heights.retain(|key, _| here.contains(key.as_str()));
        }
    }
}

/// Where one item stood in this pass.
#[derive(Clone, Copy)]
struct Row {
    top: f32,
    bottom: f32,
}

/// A long list whose items the host draws, each as tall as it turns out (RC-MEASURED-LIST-1).
///
/// It stands in the scroll area around it, beside whatever else that holds. It draws the items
/// within a view's height of the view, those marked [`MeasuredItem::kept`] and the one in focus
/// with its neighbours; the others leave the room they took when last drawn at this width. While
/// heights change, the item the reader pressed or reads stays where it is.
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// use rusty_components::{MeasuredItem, MeasuredList};
/// let orders: Vec<String> = (1..=500).map(|n| format!("Order {n}")).collect();
/// let items: Vec<MeasuredItem> = orders.iter().map(MeasuredItem::new).collect();
/// egui::ScrollArea::vertical().show(ui, |ui| {
///     MeasuredList::new("orders", &items).show(ui, |ui, index| {
///         if let Some(order) = orders.get(index) {
///             ui.label(order);
///         }
///     });
/// });
/// # });
/// ```
#[must_use = "show it with `.show(ui, item)`"]
#[derive(Clone, Debug)]
pub struct MeasuredList<'a> {
    id_salt: IdSalt,
    items: &'a [MeasuredItem],
    label: Option<String>,
    gap: f32,
    estimate: Option<f32>,
    goal: Option<(String, Option<Align>)>,
}

impl<'a> MeasuredList<'a> {
    /// A list of `items`; `id_salt` tells lists apart.
    pub fn new(id_salt: impl Hash + std::fmt::Debug, items: &'a [MeasuredItem]) -> Self {
        Self {
            id_salt: IdSalt::new(id_salt),
            items,
            label: None,
            gap: GAP,
            estimate: None,
            goal: None,
        }
    }

    setters! {
        /// Names the list for assistive technology.
        label(label: impl Into<String>) = Some(label.into());
        /// The space between items; 8 by default.
        gap(gap: f32) = crate::layout::bound(gap).unwrap_or(GAP);
        /// The height an item is taken for until it is drawn; the average of the measured ones by
        /// default.
        estimated_height(height: f32) => estimate = crate::layout::bound(height);
    }

    /// Scrolls the item `key` into view, at `align` of the view, or as little as it takes with
    /// `None` (RC-MEASURED-LIST-2.2). Ask in one frame: the list keeps at it until the item stands
    /// there, while those around it are measured. A key that is not in the list asks nothing.
    pub fn scroll_to(mut self, key: impl Into<String>, align: Option<Align>) -> Self {
        self.goal = Some((key.into(), align));
        self
    }

    /// Draws the list, `item` drawing the one at an index, header or not, in a column as wide as
    /// the list.
    pub fn show(self, ui: &mut Ui, mut item: impl FnMut(&mut Ui, usize)) -> MeasuredListResponse {
        crate::common::upright(ui, |ui| self.show_dyn(ui, &mut item))
    }

    /// [`Self::show`]'s body, compiled once.
    fn show_dyn(self, ui: &mut Ui, item: &mut dyn FnMut(&mut Ui, usize)) -> MeasuredListResponse {
        let id = ui.make_persistent_id(self.id_salt).with("measured-list");
        let mut memory: Memory = take_state(ui.ctx(), id);
        memory.forget_left(self.items);
        if let Some((key, align)) = &self.goal {
            memory.goal = Some(Goal {
                key: key.clone(),
                align: *align,
                stood: None,
                passes: 0,
                moving: false,
            });
        }
        if let Some(goal) = &memory.goal
            && !self.items.iter().any(|item| item.key == goal.key)
        {
            memory.goal = None;
        }
        let mut builder = UiBuilder::new()
            .layout(Layout::top_down(Align::Min))
            .accessibility_role(Role::List);
        if let Some(label) = &self.label {
            builder = builder.accessibility_label(label.clone());
        }
        let guess = self.estimate.or(memory.guess).unwrap_or(FIRST_GUESS);
        let shift = std::mem::take(&mut memory.owed);
        // What came, went or changed its known height before the reader's place is made up for
        // before anything is drawn.
        let ahead = if memory.goal.is_none() && out_of_sight(ui, ui.cursor().top() + shift) {
            self.moved_ahead(&mut memory, guess)
        } else {
            0.0
        };
        let shift = shift - ahead;
        let top = ui.cursor().top() + shift;
        let (mut rows, mut drawn) = (Vec::new(), 0);
        let response = access::scope(ui, builder, |ui| {
            (rows, drawn) = self.rows(ui, &mut memory, (guess, shift), item);
        })
        .response;
        let counted = self.items.iter().filter(|item| !item.header).count();
        access::set_size(ui.ctx(), response.id, counted);
        if memory.goal.is_some() {
            self.seek(ui, &mut memory, top, &rows);
        } else {
            self.hold(ui, &mut memory, (top, ahead), &rows);
        }
        if memory.guess.is_none() || top >= ui.clip_rect().top() - SAME {
            memory.learn();
        }
        put_state(ui.ctx(), id, memory);
        MeasuredListResponse { response, drawn }
    }

    /// How far the item that holds the reader's place moves within the list by what is known
    /// before it is drawn; its place moves along.
    fn moved_ahead(&self, memory: &mut Memory, guess: f32) -> f32 {
        let Some((key, was)) = memory.place.take() else {
            return 0.0;
        };
        let mut now = 0.0;
        for entry in self.items {
            if entry.key == key {
                memory.place = Some((key, now));
                return now - was;
            }
            now += memory.expected(&entry.key, guess) + self.gap;
        }
        0.0
    }

    /// Lays the items out, `shift` off the list's own place: those to draw drawn and measured, the
    /// others as room. Answers where each stands and how many were drawn.
    fn rows(
        &self,
        ui: &mut Ui,
        memory: &mut Memory,
        (guess, shift): (f32, f32),
        item: &mut dyn FnMut(&mut Ui, usize),
    ) -> (Vec<Row>, usize) {
        let spacing = ui.spacing().item_spacing;
        ui.spacing_mut().item_spacing.y = 0.0;
        let width = ui.available_width();
        ui.set_min_width(width);
        // What stands just past the view is there for Tab to reach, and measured before it shows.
        let view = ui.clip_rect();
        let near = view.y_range().expand(view.height());
        let focused = memory
            .focused
            .as_ref()
            .and_then(|key| self.items.iter().position(|item| item.key == *key));
        let holds_focus = |ui: &Ui| {
            let focus = ui.memory(egui::Memory::focused);
            focus.is_some_and(|id| {
                ui.ctx()
                    .viewport(|view| view.this_pass.widgets.contains(id))
            })
        };
        let mut focus_drawn = holds_focus(ui);
        memory.focused = None;
        let mut rows = Vec::with_capacity(self.items.len());
        let (mut drawn, mut place) = (0, 0);
        ui.add_space(shift);
        for (index, entry) in self.items.iter().enumerate() {
            if index > 0 {
                ui.add_space(self.gap);
            }
            let top = ui.cursor().top();
            let known = memory.heights.get(&entry.key).copied();
            let height = memory.expected(&entry.key, guess);
            let wanted = entry.kept
                || Rangef::new(top, top + height).intersects(near)
                || focused.is_some_and(|focused| focused.abs_diff(index) <= 1)
                || memory
                    .goal
                    .as_ref()
                    .is_some_and(|goal| goal.key == entry.key);
            if wanted {
                drawn += 1;
                let mut builder = crate::common::keyed(ui, ("item", &entry.key));
                if !entry.header {
                    builder = builder.accessibility_role(Role::ListItem);
                }
                let shown = access::scope(ui, builder, |ui| {
                    ui.spacing_mut().item_spacing = spacing;
                    item(ui, index);
                });
                if !entry.header {
                    access::place_in_set(ui.ctx(), shown.response.id, place);
                }
                let measured = Measured {
                    width,
                    height: ui.cursor().top() - top,
                };
                let same = known.is_some_and(|known| {
                    (known.height - measured.height).abs() < SAME
                        && (known.width - width).abs() < SAME
                });
                if !same {
                    memory.heights.insert(entry.key.clone(), measured);
                }
                if !focus_drawn && holds_focus(ui) {
                    focus_drawn = true;
                    memory.focused = Some(entry.key.clone());
                }
            } else {
                ui.allocate_space(vec2(width, height));
            }
            place += usize::from(!entry.header);
            rows.push(Row {
                top,
                bottom: ui.cursor().top(),
            });
        }
        // The content stays as long as it is.
        if shift < 0.0 {
            ui.allocate_space(vec2(width, -shift));
        }
        (rows, drawn)
    }

    /// Keeps the reader's place (RC-MEASURED-LIST-2.1): when the item that holds it moved within
    /// the list, as those before it were measured, grew, came or went, the view moves along.
    /// `ahead` was made up for before the items were drawn.
    fn hold(&self, ui: &Ui, memory: &mut Memory, (top, ahead): (f32, f32), rows: &[Row]) {
        let view = ui.clip_rect();
        let mut late = 0.0;
        if out_of_sight(ui, top)
            && let Some((key, was)) = &mut memory.place
            && let Some(index) = self.items.iter().position(|item| item.key == *key)
            && let Some(row) = rows.get(index)
        {
            let now = row.top - top;
            if (now - *was).abs() > SAME {
                late = now - *was;
                *was = now;
            }
        }
        if ahead.abs() > SAME || late != 0.0 {
            // A wheel turned in the same pass would take the scroll area's own target back, so its
            // turn goes with it.
            let turned = ui.rect_contains_pointer(view);
            let turn = ui.input_mut(|input| {
                let turn = &mut input.smooth_scroll_delta.y;
                if turned { std::mem::take(turn) } else { 0.0 }
            });
            let delta = turn - ahead - late;
            ui.scroll_with_delta_animation(vec2(0.0, delta), ScrollAnimation::none());
            memory.owed = delta;
            let reason = "a measured list keeps the reader's place";
            crate::common::lay_out_again(ui.ctx(), late != 0.0, reason);
        }
        if late == 0.0 {
            memory.place = self.place(ui, memory, view, rows).and_then(|index| {
                Some((
                    self.items.get(index)?.key.clone(),
                    rows.get(index)?.top - top,
                ))
            });
        }
    }

    /// The item that holds the reader's place: the one they press, else the one in focus, else the
    /// first that starts in view, else the one the view stands in.
    fn place(&self, ui: &Ui, memory: &Memory, view: Rect, rows: &[Row]) -> Option<usize> {
        let shows = |row: &Row| row.bottom > view.top() + SAME && row.top < view.bottom() - SAME;
        let pressed = ui
            .input(|input| {
                let acts = input.pointer.any_pressed() || input.pointer.any_released();
                input.pointer.interact_pos().filter(|_| acts)
            })
            .filter(|at| view.contains(*at))
            .and_then(|at| {
                rows.iter()
                    .position(|row| (row.top..row.bottom).contains(&at.y))
            });
        let focused = || {
            let key = memory.focused.as_ref()?;
            let index = self.items.iter().position(|item| item.key == *key)?;
            rows.get(index).filter(|row| shows(row)).map(|_| index)
        };
        pressed
            .or_else(focused)
            .or_else(|| {
                rows.iter()
                    .position(|row| row.top >= view.top() - SAME && shows(row))
            })
            .or_else(|| rows.iter().position(shows))
    }

    /// Scrolls to the item asked for until it stands where it should, or as near as the content
    /// allows (RC-MEASURED-LIST-2.2).
    fn seek(&self, ui: &Ui, memory: &mut Memory, top: f32, rows: &[Row]) {
        let Some(mut goal) = memory.goal.take() else {
            return;
        };
        let index = self.items.iter().position(|item| item.key == goal.key);
        let Some(row) = index.and_then(|index| rows.get(index)) else {
            return;
        };
        memory.place = Some((goal.key.clone(), row.top - top));
        let reason = "a measured list scrolls to an item";
        if goal.moving {
            goal.moving = false;
            memory.goal = Some(goal);
            crate::common::lay_out_again(ui.ctx(), true, reason);
            return;
        }
        let view = ui.clip_rect();
        let to_top = view.top() - row.top;
        let to_bottom = view.bottom() - row.bottom;
        let delta = match goal.align {
            Some(Align::Min) => to_top,
            Some(Align::Center) => f32::midpoint(to_top, to_bottom),
            Some(Align::Max) => to_bottom,
            // One taller than the view shows its start.
            None if to_top > 0.0 || to_bottom < to_top => to_top,
            None => to_bottom.min(0.0),
        };
        let stands = row.top - view.top();
        let stuck = goal
            .stood
            .is_some_and(|stood| (stood - stands).abs() < SAME);
        if delta.abs() < SAME || stuck || goal.passes > SETTLING {
            return;
        }
        ui.scroll_with_delta_animation(vec2(0.0, delta), ScrollAnimation::none());
        goal.stood = Some(stands);
        goal.passes += 1;
        goal.moving = true;
        memory.goal = Some(goal);
        crate::common::lay_out_again(ui.ctx(), true, reason);
    }
}

/// Whether a list's start at `top` is above the view, so changes there would move what is read. A
/// finger, or a scroll bar's handle, that drags scrolls the content itself.
fn out_of_sight(ui: &Ui, top: f32) -> bool {
    top < ui.clip_rect().top() - SAME && ui.ctx().dragged_id().is_none()
}
