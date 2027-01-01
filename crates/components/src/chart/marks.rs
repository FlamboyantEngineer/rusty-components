//! Drawn values (RC-CHART-4): named images behind one tab stop, moved between by the arrow
//! keys, each opening a tooltip while hovered or focused.

use std::hash::Hash;

use crate::common::access;
use crate::common::access::Describe as _;
use crate::common::sort::OrderOnce as _;
use egui::{
    Color32, Event, EventFilter, Frame, Id, Key, Margin, Modifiers, Pos2, Rect, Role, Sense, Ui,
    Vec2, WidgetInfo, pos2, vec2,
};
use rusty_theme::{Theme, Weight};

use super::frame::{Key2, Memory, Place, ValueRef};
use crate::common::focus_visible;
use crate::common::layer::{in_layer, interact_pos, pointer_over};

/// Where a drawn value takes the pointer.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Hit {
    Rect(Rect),
    Circle(Pos2, f32),
    /// A ring segment from `start` to `end` turns, clockwise from the top.
    Slice {
        centre: Pos2,
        inner: f32,
        outer: f32,
        start: f32,
        end: f32,
    },
}

impl Hit {
    fn contains(&self, pos: Pos2) -> bool {
        match *self {
            Self::Rect(rect) => rect.expand(0.5).contains(pos),
            // A point takes the pointer a little beyond its edge.
            Self::Circle(centre, radius) => centre.distance(pos) <= radius + 3.0,
            Self::Slice {
                centre,
                inner,
                outer,
                start,
                end,
            } => {
                let offset = pos - centre;
                let distance = offset.length();
                let turn = (offset.x.atan2(-offset.y) / std::f32::consts::TAU).rem_euclid(1.0);
                distance >= inner && distance <= outer && turn >= start && turn <= end
            }
        }
    }

    /// The box the value's widget takes, and its tooltip points at.
    pub fn bounds(&self) -> Rect {
        match *self {
            Self::Rect(rect) => rect,
            Self::Circle(centre, radius) => {
                Rect::from_center_size(centre, Vec2::splat(radius * 2.0))
            }
            Self::Slice {
                centre,
                inner,
                outer,
                start,
                end,
            } => {
                let at = |radius: f32, turn: f32| {
                    let angle = turn * std::f32::consts::TAU;
                    centre + vec2(angle.sin(), -angle.cos()) * radius
                };
                let middle = f32::midpoint(start, end);
                let mut rect = Rect::from_two_pos(at(inner, start), at(outer, start));
                for point in [
                    at(inner, end),
                    at(outer, end),
                    at(outer, middle),
                    at(inner, middle),
                ] {
                    rect.extend_with(point);
                }
                // The ring's top, right, bottom and left, where the slice passes them.
                for turn in [0.0, 0.25, 0.5, 0.75, 1.0] {
                    if (start..=end).contains(&turn) {
                        rect.extend_with(at(outer, turn));
                    }
                }
                rect
            }
        }
    }
}

/// What a value's tooltip shows beside its color swatch (RC-CHART-4.4).
pub(crate) struct Tip {
    pub title: Option<String>,
    pub label: String,
    pub value: String,
}

/// Tells the values at one place apart: the first keeps the place's identity, the next count on.
#[derive(Default)]
pub(crate) struct Places(egui::IdMap<usize>);

impl Places {
    /// The identity of the next value at `place`.
    pub fn next(&mut self, place: impl Hash + std::fmt::Debug) -> Place {
        let place = Id::NULL.with(place);
        let seen = self.0.entry(place).or_default();
        *seen += 1;
        (place.value(), *seen - 1)
    }
}

/// The series a value belongs to, named by the id the host gave it. That is hashed once for all the
/// series' values, whose egui ids follow from the hash and their place.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Series<'a> {
    pub id: &'a str,
    values: Id,
}

impl<'a> Series<'a> {
    pub fn new(chart: Id, id: &'a str) -> Self {
        Self {
            id,
            values: chart.with(("series", id)),
        }
    }

    fn value_id(&self, place: Place) -> Id {
        self.values.with(place)
    }
}

/// A drawn value: its series and place, which are its identity, its index in its series as the host
/// gave it, its series row for the keyboard, where it sits along the shared axis, its shape and its
/// color. Its name and tooltip text come from the chart's `describe`, asked only for a screen reader
/// and for the one active value (UIC-CHART-1.5).
pub(crate) struct Mark<'a> {
    pub series: Series<'a>,
    pub place: Place,
    pub index: usize,
    pub row: usize,
    pub along: f64,
    pub hit: Hit,
    pub color: Color32,
}

impl Mark<'_> {
    fn id(&self) -> Id {
        self.series.value_id(self.place)
    }

    fn is(&self, key: &Key2) -> bool {
        self.place == key.1 && self.series.id == key.0
    }

    /// What the chart keeps of the value between frames.
    fn key(&self) -> Key2 {
        (self.series.id.to_owned(), self.place)
    }

    /// The value as the chart reports it.
    fn value(&self) -> ValueRef {
        ValueRef {
            series: self.series.id.to_owned(),
            index: self.index,
        }
    }
}

/// A value's name (`<series>, <place>: <value>`, RC-CHART-4.2) and tooltip, by its index among
/// the marks.
pub(crate) type Describe<'a> = &'a dyn Fn(usize, &Mark<'_>) -> Option<(String, Tip)>;

/// How the arrow keys move between values.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Nav {
    /// Along a series with left and right, between series with up and down; `swap` turns them
    /// for a horizontal bar chart, whose categories run down.
    Series { swap: bool },
    /// A calendar's days: up and down a day, left and right a week.
    Calendar,
}

/// The values' state this frame.
#[derive(Clone, Copy, Default)]
pub(crate) struct State {
    /// The hovered or focused value.
    pub active: Option<usize>,
    /// The value with the keyboard's focus ring.
    pub ring: Option<usize>,
}

impl State {
    pub fn is_active(&self, index: usize) -> bool {
        self.active == Some(index)
    }

    pub fn has_ring(&self, index: usize) -> bool {
        self.ring == Some(index)
    }
}

/// Indices of `marks` grouped by row, each row ordered along the axis, given order breaking ties.
fn rows(marks: &[Mark<'_>]) -> Vec<Vec<usize>> {
    let mut rows: Vec<(usize, Vec<usize>)> = Vec::new();
    for (index, mark) in marks.iter().enumerate() {
        match rows.iter_mut().find(|(row, _)| *row == mark.row) {
            Some((_, members)) => members.push(index),
            None => rows.push((mark.row, vec![index])),
        }
    }
    rows.into_iter()
        .map(|(_, mut members)| {
            let along = |at: &usize| marks.get(*at).map_or(f64::NAN, |mark| mark.along);
            members.order_by(|a, b| along(a).total_cmp(&along(b)));
            members
        })
        .collect()
}

fn step(marks: &[Mark<'_>], current: usize, nav: Nav, ui: &Ui) -> Option<usize> {
    let pressed = |key| ui.input(|input| input.key_pressed(key) && !input.modifiers.any());
    // At rest there is nothing to look for among the values, which can be thousands.
    let keys = [
        Key::ArrowUp,
        Key::ArrowDown,
        Key::ArrowLeft,
        Key::ArrowRight,
        Key::Home,
        Key::End,
    ];
    if !keys.into_iter().any(pressed) {
        return None;
    }
    let Nav::Series { swap } = nav else {
        // By day, not by place among the marks: a long calendar leaves days out of view out.
        let day = marks.get(current)?.index;
        let last = marks.last()?.index;
        let to = if pressed(Key::ArrowUp) {
            day.checked_sub(1)?
        } else if pressed(Key::ArrowDown) {
            day + 1
        } else if pressed(Key::ArrowLeft) {
            day.checked_sub(7)?
        } else if pressed(Key::ArrowRight) {
            day + 7
        } else if pressed(Key::Home) {
            day % 7
        } else if pressed(Key::End) {
            day + (last - day) / 7 * 7
        } else {
            return None;
        };
        return marks.binary_search_by_key(&to, |mark| mark.index).ok();
    };
    let (next, previous, next_row, previous_row) = if swap {
        (
            Key::ArrowDown,
            Key::ArrowUp,
            Key::ArrowRight,
            Key::ArrowLeft,
        )
    } else {
        (
            Key::ArrowRight,
            Key::ArrowLeft,
            Key::ArrowDown,
            Key::ArrowUp,
        )
    };
    let rows = rows(marks);
    let (row, place) = rows.iter().enumerate().find_map(|(row, members)| {
        members
            .iter()
            .position(|member| *member == current)
            .map(|place| (row, place))
    })?;
    let members = rows.get(row)?;
    let along = |at: usize| marks.get(at).map_or(f64::NAN, |mark| mark.along);
    let nearest = |row: &Vec<usize>| {
        let here = along(current);
        row.iter().copied().min_by(|a, b| {
            (along(*a) - here)
                .abs()
                .total_cmp(&(along(*b) - here).abs())
                .then(a.cmp(b))
        })
    };
    if pressed(next) {
        members.get(place + 1).copied()
    } else if pressed(previous) {
        place
            .checked_sub(1)
            .and_then(|place| members.get(place))
            .copied()
    } else if pressed(Key::Home) {
        members.first().copied()
    } else if pressed(Key::End) {
        members.last().copied()
    } else if pressed(next_row) {
        rows.get(row + 1).and_then(nearest)
    } else if pressed(previous_row) {
        row.checked_sub(1)
            .and_then(|row| rows.get(row))
            .and_then(nearest)
    } else {
        None
    }
}

/// Registers the values as named images, moves the keyboard's value, finds the hovered one and
/// shows the active value's tooltip. Paint the values after, with the returned state.
pub(crate) fn interact(
    ui: &Ui,
    chart: Id,
    memory: &mut Memory,
    marks: &[Mark<'_>],
    nav: Nav,
    area: Rect,
    describe: Describe<'_>,
) -> State {
    if marks.is_empty() {
        memory.current = None;
        return State::default();
    }
    let mut current = memory
        .current
        .as_ref()
        .and_then(|key| marks.iter().position(|mark| mark.is(key)))
        .unwrap_or(0);
    let id_at = |at: usize| marks.get(at).map(Mark::id);
    if let Some(current_id) = id_at(current)
        && ui.memory(|m| m.has_focus(current_id))
    {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                current_id,
                EventFilter {
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    escape: true,
                    ..EventFilter::default()
                },
            );
        });
        if let Some(next) = step(marks, current, nav, ui).filter(|next| *next != current)
            && let Some(next_id) = id_at(next)
        {
            current = next;
            ui.memory_mut(|m| m.request_focus(next_id));
        }
    }
    let hovered = if pointer_over(ui, area) {
        ui.ctx()
            .pointer_hover_pos()
            .map(|pos| in_layer(ui.ctx(), ui.layer_id(), pos))
            .and_then(|pos| marks.iter().rposition(|mark| mark.hit.contains(pos)))
    } else {
        None
    };
    if ui.input(|input| input.pointer.primary_pressed()) {
        memory.pressed = pointer_over(ui, area);
    }
    if let Some(at) = click_on(ui, area, memory) {
        memory.clicked = marks
            .iter()
            .rfind(|mark| mark.hit.contains(at))
            .map(Mark::value);
    }
    if let Some(hovered) = hovered
        && ui.input(|input| input.pointer.primary_pressed())
        && let Some(hovered_id) = id_at(hovered)
    {
        current = hovered;
        ui.memory_mut(|m| m.request_focus(hovered_id));
    }
    let is = |mark: Option<&Mark<'_>>, key: Option<&Key2>| match (mark, key) {
        (Some(mark), Some(key)) => mark.is(key),
        (None, None) => true,
        (Some(_), None) | (None, Some(_)) => false,
    };
    if !is(marks.get(current), memory.current.as_ref()) {
        memory.current = marks.get(current).map(Mark::key);
    }
    let mut focused = None;
    for (index, mark) in marks.iter().enumerate() {
        let sense = if index == current {
            Sense::FOCUSABLE
        } else {
            Sense::hover()
        };
        let response = ui.interact(mark.hit.bounds(), mark.id(), sense);
        access::widget_info(&response, &|| {
            let name = describe(index, mark).map(|(name, _)| name);
            WidgetInfo::labeled(Role::Image, true, name.unwrap_or_default())
        });
        if index == current && response.has_focus() {
            focused = Some((index, focus_visible(&response)));
            if ui.is_enabled() && ui.input(chosen) {
                memory.clicked = Some(mark.value());
            }
        }
    }
    let active = hovered.or(focused.map(|(index, _)| index));
    let active_mark = active.and_then(|index| marks.get(index));
    if !is(active_mark, memory.dismissed.as_ref()) {
        memory.dismissed = None;
    }
    // The tooltip takes the Escape that closes it, so a dialog around the chart stays open; egui may
    // run the frame again with the same press, which is then taken again.
    let frame = ui.ctx().cumulative_frame_nr();
    if active.is_some()
        && (memory.dismissed.is_none() || memory.dismissed_at == Some(frame))
        && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape))
    {
        memory.dismissed = active_mark.map(Mark::key);
        memory.dismissed_at = Some(frame);
    }
    if let Some(index) = active
        && memory.dismissed.is_none()
        && let Some(mark) = marks.get(index)
        && let Some((_, tip)) = describe(index, mark)
    {
        tooltip(ui, chart, mark, &tip);
    }
    State {
        active,
        ring: focused.and_then(|(index, ring)| ring.then_some(index)),
    }
}

/// Whether Enter or Space went down this frame, alone; a held key's repeats do not count.
fn chosen(input: &egui::InputState) -> bool {
    input.events.iter().any(|event| {
        matches!(
            event,
            Event::Key { key: Key::Enter | Key::Space, pressed: true, repeat: false, modifiers, .. }
                if modifiers.is_none()
        )
    })
}

/// Where a click that began and ended on the values in `area` landed.
fn click_on(ui: &Ui, area: Rect, memory: &Memory) -> Option<Pos2> {
    let clicked = memory.pressed
        && ui.is_enabled()
        && ui.input(|input| input.pointer.primary_clicked())
        && pointer_over(ui, area);
    clicked.then(|| interact_pos(ui)).flatten()
}

/// Takes a click beside the values in `area` for the value drawn nearest to it, as a line's points
/// are too small to aim at (RC-CHART-4.8). Call it after [`interact`].
pub(crate) fn click_nearest(ui: &Ui, area: Rect, marks: &[Mark<'_>], memory: &mut Memory) {
    if memory.clicked.is_some() {
        return;
    }
    if let Some(at) = click_on(ui, area, memory) {
        let far = |mark: &Mark<'_>| mark.hit.bounds().center().distance_sq(at);
        memory.clicked = marks
            .iter()
            .min_by(|a, b| far(a).total_cmp(&far(b)))
            .map(Mark::value);
    }
}

/// The active value as the chart reports it.
pub(crate) fn active_ref(marks: &[Mark<'_>], state: State) -> Option<ValueRef> {
    marks.get(state.active?).map(Mark::value)
}

/// The tooltip: the place, a swatch in the series' color, the series and the value in strong
/// (RC-CHART-4.4). Drawn as the default (label) tooltip: canvas text on the text color.
fn tooltip(ui: &Ui, chart: Id, mark: &Mark<'_>, tip: &Tip) {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let frame = Frame::new()
        .fill(theme.text())
        .corner_radius(rusty_theme::radius(tokens.radius_sm))
        .inner_margin(Margin::symmetric(8, 4))
        .shadow(rusty_theme::shadow(&theme));
    let color = theme.canvas();
    // .ui-tooltip: small medium text on lines 1.4 tall; the title is regular, the value strong.
    let regular = theme.font(tokens.font_size_sm, Weight::Regular);
    let medium = theme.font(tokens.font_size_sm, Weight::Medium);
    let strong = theme.font(tokens.font_size_sm, Weight::Strong);
    let line = (tokens.font_size_sm * 1.4).round();
    let anchor = crate::common::layer::on_screen(ui.ctx(), ui.layer_id(), mark.hit.bounds());
    let shown = egui::Popup::new(
        chart.with("tooltip"),
        ui.ctx().clone(),
        anchor,
        ui.layer_id(),
    )
    .kind(egui::PopupKind::Tooltip)
    .open(true)
    // The Tooltip's `placement = 'top'` and 8px offset; egui flips it below without room above.
    .align(egui::RectAlign::TOP)
    .gap(8.0)
    .frame(frame)
    .interactable(false)
    .width(280.0)
    .show(|ui| {
        // Each line is laid out by hand, `line` tall with its text centred (CSS half-leading);
        // the swatch's bottom sits on the text's baseline (`vertical-align: baseline`).
        let title = tip
            .title
            .as_ref()
            .map(|title| crate::common::galley(ui, title, regular.clone()));
        let label = crate::common::galley(ui, &tip.label, medium);
        let value = crate::common::galley(ui, &tip.value, strong);
        let second = 12.0 + label.size().x + 6.0 + value.size().x;
        let width = title
            .as_ref()
            .map_or(second, |title| title.size().x.max(second));
        let rows = if title.is_some() { 2.0 } else { 1.0 };
        let (rect, _) = ui.allocate_exact_size(vec2(width, line * rows), Sense::hover());
        let centred = |top: f32, height: f32| top + (line - height) / 2.0;
        // Paints one text and names it for assistive technology, as a Label would.
        let text = |ui: &mut Ui, at: Pos2, galley: std::sync::Arc<egui::Galley>, tint: Color32| {
            let rect = Rect::from_min_size(at, galley.size());
            let name = galley.text().to_owned();
            ui.interact(
                rect,
                ui.scope_id().with(("tooltip-text", &name)),
                Sense::hover(),
            )
            .describe(&|| egui::WidgetInfo::labeled(egui::Role::Label, true, &name));
            ui.painter().galley(at, galley, tint);
        };
        let mut top = rect.min.y;
        if let Some(title) = title {
            let y = centred(top, title.size().y);
            text(ui, pos2(rect.min.x, y), title, color.gamma_multiply(0.85));
            top += line;
        }
        let y = centred(top, label.size().y);
        let baseline = y + label.rows.first().map_or(label.size().y, |row| {
            row.pos.y + row.glyphs.first().map_or(row.size.y, |glyph| glyph.pos.y)
        });
        ui.painter().rect_filled(
            Rect::from_min_size(pos2(rect.min.x, baseline - 8.0), Vec2::splat(8.0)),
            rusty_theme::radius(tokens.radius_xs),
            mark.color,
        );
        let x = rect.min.x + 12.0;
        let label_width = label.size().x;
        text(ui, pos2(x, y), label, color);
        let value_y = centred(top, value.size().y);
        text(ui, pos2(x + label_width + 6.0, value_y), value, color);
    });
    if let Some(shown) = shown {
        paint_arrow(
            ui.ctx(),
            shown.response.layer_id,
            shown.response.rect,
            anchor,
            &theme,
        );
    }
}

/// The tooltip's arrow (`.ui-tooltip__arrow`, a 4px border triangle): 8px wide and 4px deep,
/// pointing from the panel's edge at the value's centre, down when the panel is above the value
/// and up when it flipped below.
fn paint_arrow(
    ctx: &egui::Context,
    layer: egui::LayerId,
    panel: Rect,
    anchor: Rect,
    theme: &Theme,
) {
    let radius = rusty_theme::radius(theme.tokens.radius_sm);
    let inset = f32::from(radius.ne.max(radius.nw)) + 4.0;
    let x = anchor.center().x.clamp(
        panel.min.x + inset,
        (panel.max.x - inset).max(panel.min.x + inset),
    );
    let points = if panel.max.y <= anchor.center().y {
        let y = panel.max.y;
        vec![pos2(x - 4.0, y), pos2(x + 4.0, y), pos2(x, y + 4.0)]
    } else {
        let y = panel.min.y;
        vec![pos2(x - 4.0, y), pos2(x, y - 4.0), pos2(x + 4.0, y)]
    };
    ctx.layer_painter(layer).add(egui::Shape::convex_polygon(
        points,
        theme.text(),
        egui::Stroke::NONE,
    ));
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use egui::{Pos2, RawInput, Rect, vec2};

    use super::*;

    /// Runs `interact` over `count` marks for one frame and counts the `describe` calls.
    fn described(count: usize, accessibility: bool) -> usize {
        let ctx = egui::Context::default();
        if accessibility {
            ctx.enable_accesskit();
        }
        let calls = Cell::new(0);
        let chart = Id::NULL.with("chart");
        let series = Series::new(chart, "s");
        let marks: Vec<Mark<'_>> = (0..count)
            .map(|index| Mark {
                series,
                place: (index as u64, 0),
                index,
                row: 0,
                along: index as f64,
                hit: Hit::Circle(Pos2::new(10.0 + index as f32, 10.0), 3.0),
                color: Color32::RED,
            })
            .collect();
        let describe = |index: usize, _: &Mark<'_>| {
            calls.set(calls.get() + 1);
            Some((
                format!("s, {index}"),
                Tip {
                    title: None,
                    label: "s".to_owned(),
                    value: index.to_string(),
                },
            ))
        };
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0))),
            ..RawInput::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            let mut memory = Memory::default();
            let area = Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0));
            interact(
                ui,
                chart,
                &mut memory,
                &marks,
                Nav::Series { swap: false },
                area,
                &describe,
            );
        });
        output.textures_delta.clear();
        calls.get()
    }

    // RC-CHART-4.2, 4.4, UIC-CHART-1.5: names and tooltips are built only when read: none
    // without a screen reader and nothing active, one per value with one.
    #[test]
    fn names_are_built_only_when_read() {
        assert_eq!(described(1_000, false), 0);
        assert_eq!(described(50, true), 50);
    }

    // RC-CHART-4.3: a value's id comes from its series' id and its place alone, so it stays the
    // same whatever is drawn before it, and the kept value is written only when it moves.
    #[test]
    fn a_value_keeps_its_id_and_the_chart_its_kept_value() {
        let chart = Id::NULL.with("chart");
        let mark = |series, place| Mark {
            series: Series::new(chart, series),
            place: (place, 0),
            index: 0,
            row: 0,
            along: 0.0,
            hit: Hit::Circle(Pos2::new(10.0, 10.0), 3.0),
            color: Color32::RED,
        };
        let ids =
            [("a", 1), ("a", 2), ("b", 1), ("b", 2)].map(|(series, at)| mark(series, at).id());
        let unique: std::collections::HashSet<Id> = ids.iter().copied().collect();
        assert_eq!(unique.len(), 4);
        assert_eq!(mark("b", 2).id(), ids[3]);
        let ctx = egui::Context::default();
        let mut memory = Memory::default();
        let mut run = |marks: &[Mark<'_>]| {
            let mut output = ctx.run_ui(RawInput::default(), |ui| {
                let nav = Nav::Series { swap: false };
                interact(
                    ui,
                    chart,
                    &mut memory,
                    marks,
                    nav,
                    Rect::NOTHING,
                    &|_, _| None,
                );
            });
            output.textures_delta.clear();
            memory.current.as_ref().map(|(id, at)| (id.as_ptr(), at.0))
        };
        let first = run(&[mark("a", 1), mark("a", 2)]);
        assert_eq!(first.map(|(_, at)| at), Some(1));
        assert_eq!(
            run(&[mark("b", 1), mark("a", 1)]),
            first,
            "not written again"
        );
    }
}
