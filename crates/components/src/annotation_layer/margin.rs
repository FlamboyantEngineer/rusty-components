//! The annotation margin: a card per annotation level with its anchor, stacked without overlap,
//! or a marker per annotation that opens its card (`annotation-margin.tsx`,
//! RC-ANNOTATION-LAYER-2).

use crate::common::access;
use std::collections::{BTreeSet, HashMap};

use egui::{
    Align, CursorIcon, Id, Key, Layout, Modifiers, Pos2, Rect, Response, Role, Sense, Shape,
    Stroke, Ui, UiBuilder, WidgetInfo, pos2, vec2,
};
use rusty_theme::Theme;

use super::stack::{CardCrowding, CardInput, stack_annotation_cards};
use super::{AnchoredAnnotation, Annotation, Memory};
use crate::{
    Glyph,
    common::{
        focus_visible,
        layer::{in_layer, on_top},
        paint_focus_halo,
    },
    strings,
};

/// `.ui-annotation-layer { grid-template-columns: … minmax(200px, 280px) }`.
const CARDS_MIN_WIDTH: f32 = 200.0;
/// See [`CARDS_MIN_WIDTH`].
const CARDS_MAX_WIDTH: f32 = 280.0;
/// `.ui-annotation-layer__marker { min-width: 28px; height: 28px }`.
const MARKER_SIZE: f32 = 28.0;
/// `.ui-annotation-layer__entry[data-open] { width: 260px }`.
const OPEN_ENTRY_WIDTH: f32 = 260.0;
/// `.ui-annotation-layer__entry { gap: 6px }`.
const ENTRY_GAP: f32 = 6.0;
/// `.ui-annotation-layer__marker svg { width: 16px; height: 16px }`.
const MARKER_GLYPH: f32 = 16.0;
/// `.ui-annotation-layer__card[data-orphaned] { outline-offset: 2px }`.
const OUTLINE_OFFSET: f32 = 2.0;

/// How the margin shows its annotations (`presentation`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AnnotationPresentation {
    /// A card for every annotation.
    #[default]
    Cards,
    /// A marker for each annotation, which opens its card below it.
    Icons,
}

/// What a card shows about its annotation (`AnnotationCardState`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AnnotationCardState {
    /// The annotation is the current one.
    pub current: bool,
    /// Its anchor is gone; a target scrolled or clipped out of view is not gone.
    pub orphaned: bool,
}

/// What a marker shows about its annotation (`AnnotationMarkerState`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AnnotationMarkerState {
    /// The annotation is the current one.
    pub current: bool,
    /// Its anchor is gone.
    pub orphaned: bool,
    /// Its card is open below the marker.
    pub open: bool,
}

type InsetFn<'a> = Box<dyn Fn(&Annotation) -> Option<f32> + 'a>;
type MarkerFn<'a> = Box<dyn Fn(&Annotation, AnnotationMarkerState) -> Option<Glyph> + 'a>;

/// The margin beside an [`super::AnnotationLayer`]'s content (`AnnotationMargin`): give it to
/// [`super::AnnotationLayer::show_with_margin`].
#[must_use]
pub struct AnnotationMargin<'a> {
    label: Option<String>,
    gap: f32,
    presentation: AnnotationPresentation,
    crowding: CardCrowding,
    open: Option<&'a mut BTreeSet<String>>,
    default_open: Option<BTreeSet<String>>,
    inset: Option<InsetFn<'a>>,
    marker: Option<MarkerFn<'a>>,
    clears_current_on_blur: bool,
}

impl Default for AnnotationMargin<'_> {
    fn default() -> Self {
        Self::new()
    }
}

/// Where the layer puts the margin.
#[derive(Clone, Copy)]
pub(super) struct Place<'t> {
    pub id: Id,
    pub origin: Pos2,
    pub width: f32,
    pub theme: &'t Theme,
}

/// What the margin did this pass.
pub(super) struct Outcome {
    pub height: f32,
    pub open_changed: bool,
}

/// One entry drawn this pass.
struct Drawn {
    /// The widget arrow keys focus: the card, or in icons its marker.
    target: Id,
    rect: Rect,
}

impl<'a> AnnotationMargin<'a> {
    /// A margin of cards, 8 points apart, pushing crowded cards down.
    pub fn new() -> Self {
        Self {
            label: None,
            gap: 8.0,
            presentation: AnnotationPresentation::Cards,
            crowding: CardCrowding::Push,
            open: None,
            default_open: None,
            inset: None,
            marker: None,
            clears_current_on_blur: false,
        }
    }

    /// Names the list of cards (`aria-label`), `Annotations` by default.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Space kept between stacked cards (`gap`, 8 by default).
    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap.max(0.0);
        self
    }

    /// Cards for every annotation, or a marker for each (`presentation`).
    pub fn presentation(mut self, presentation: AnnotationPresentation) -> Self {
        self.presentation = presentation;
        self
    }

    /// What the cards before the current one do where they do not fit above it (`crowding`).
    pub fn crowding(mut self, crowding: CardCrowding) -> Self {
        self.crowding = crowding;
        self
    }

    /// The annotations whose cards are open in the icons presentation, held by the owner
    /// (`openKeys`).
    pub fn open(mut self, open: &'a mut BTreeSet<String>) -> Self {
        self.open = Some(open);
        self
    }

    /// The cards open at first, while the margin holds them (`defaultOpenKeys`).
    pub fn default_open(mut self, open: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.default_open = Some(open.into_iter().map(Into::into).collect());
        self
    }

    /// Where each card or entry starts, in points from the margin's start edge; `None` leaves it
    /// where the margin puts it (`getInlineOffset`).
    pub fn inline_offset(mut self, inset: impl Fn(&Annotation) -> Option<f32> + 'a) -> Self {
        self.inset = Some(Box::new(inset));
        self
    }

    /// A marker's glyph in the icons presentation; `None`, or no function, shows its number
    /// (`renderMarker`).
    pub fn marker(
        mut self,
        marker: impl Fn(&Annotation, AnnotationMarkerState) -> Option<Glyph> + 'a,
    ) -> Self {
        self.marker = Some(Box::new(marker));
        self
    }

    /// Makes no annotation current once focus leaves the margin and its popups
    /// (`clearsCurrentOnBlur`).
    pub fn clears_current_on_blur(mut self, clears: bool) -> Self {
        self.clears_current_on_blur = clears;
        self
    }

    /// The open cards: the owner's or the margin's own.
    fn open_set(&self, memory: &Memory) -> BTreeSet<String> {
        self.open
            .as_deref()
            .cloned()
            .unwrap_or_else(|| memory.open.clone())
    }

    /// The margin's column width, 0 while the layer has no annotations (`data-empty`).
    pub(super) fn width(&mut self, room: f32, memory: &mut Memory, empty: bool) -> f32 {
        if let Some(open) = self.default_open.take()
            && !memory.open_seeded
        {
            memory.open = open;
        }
        memory.open_seeded = true;
        if empty {
            return 0.0;
        }
        match self.presentation {
            AnnotationPresentation::Cards => room.clamp(CARDS_MIN_WIDTH, CARDS_MAX_WIDTH),
            AnnotationPresentation::Icons if self.open_set(memory).is_empty() => MARKER_SIZE,
            AnnotationPresentation::Icons => OPEN_ENTRY_WIDTH,
        }
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one pass over the entries: place, draw, keys and focus"
    )]
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "egui's keys: only the named ones act here, and egui adds more"
    )]
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        place: Place<'_>,
        anchors: &[AnchoredAnnotation],
        current: &mut Option<String>,
        memory: &mut Memory,
        card: &mut dyn FnMut(&mut Ui, &Annotation, AnnotationCardState),
    ) -> Outcome {
        let ctx = ui.ctx().clone();
        let icons = self.presentation == AnnotationPresentation::Icons;
        let mut open = self.open_set(memory);
        let open_before = open.clone();
        let placements = stack_annotation_cards(
            &anchors
                .iter()
                .map(|anchor| CardInput {
                    id: anchor.annotation.id.clone(),
                    anchor_top: anchor.top,
                    height: memory
                        .heights
                        .get(&anchor.annotation.id)
                        .copied()
                        .unwrap_or(0.0),
                })
                .collect::<Vec<_>>(),
            current.as_deref(),
            self.gap,
            self.crowding,
        );
        let entry_id = |key: &str| place.id.with(("annotation-entry", key));
        let target_of = |key: &str| {
            if icons {
                entry_id(key).with("marker")
            } else {
                entry_id(key)
            }
        };

        let focused = ui.ctx().memory(egui::Memory::focused);
        // The tab stop: the entry holding focus (arrow keys just moved it there), else the
        // current one, else the first.
        let tab_stop = placements
            .iter()
            .find(|placement| focused == Some(target_of(&placement.id)))
            .or_else(|| {
                placements
                    .iter()
                    .find(|placement| Some(&placement.id) == current.as_ref())
            })
            .or_else(|| placements.first())
            .map(|placement| placement.id.clone());
        let by_id: HashMap<&str, &Annotation> = anchors
            .iter()
            .map(|anchor| (anchor.annotation.id.as_str(), &anchor.annotation))
            .collect();
        let label = self
            .label
            .clone()
            .unwrap_or_else(|| strings::ANNOTATIONS.to_owned());
        let mut list = ui.new_child(
            UiBuilder::new()
                .id_salt("annotation-margin")
                .max_rect(Rect::from_min_size(place.origin, vec2(place.width, 0.0)))
                .layout(Layout::top_down(Align::Min))
                .accessibility_role(Role::List)
                .accessibility_label(label),
        );

        let focused_rect = focused.and_then(|id| ctx.read_response(id)).map(|r| r.rect);
        let mut drawn: Vec<Drawn> = Vec::new();
        let mut heights = HashMap::new();
        let mut focus_entry = None;
        let mut focus_inside = None;
        let mut pressed = None;
        let mut step: Option<(usize, Key)> = None;
        let total = placements.len();
        for (index, placement) in placements.iter().enumerate() {
            let Some(annotation) = by_id.get(placement.id.as_str()).copied() else {
                continue;
            };
            let key = placement.id.as_str();
            let is_current = current.as_deref() == Some(key);
            let is_tab = tab_stop.as_deref() == Some(key);
            let is_open = open.contains(key);
            let width = match (icons, is_open) {
                (false, _) => place.width,
                (true, false) => MARKER_SIZE,
                (true, true) => OPEN_ENTRY_WIDTH,
            };
            let x = self
                .inset
                .as_ref()
                .and_then(|inset| inset(annotation))
                .map_or_else(
                    || place.origin.x + place.width - width,
                    |inset| place.origin.x + inset,
                );
            // `.ui-annotation-layer__card { transition: top var(--ref-duration-fast) ease }`: a
            // card pushed by its neighbours glides to its new place (RC-ANNOTATION-LAYER-2.12).
            let top = place.origin.y
                + crate::motion::tween(
                    &ctx,
                    entry_id(key).with("top"),
                    placement.top,
                    place.theme.tokens.duration_fast,
                    crate::motion::Ease::Smooth,
                );
            let sense = match (icons, is_tab) {
                (false, true) => Sense::FOCUSABLE | Sense::CLICK,
                _ => Sense::CLICK,
            };
            let mut entry = list.new_child(
                UiBuilder::new()
                    .scope_id(entry_id(key))
                    .max_rect(Rect::from_min_size(pos2(x, top), vec2(width, 0.0)))
                    .layout(Layout::top_down(Align::Min))
                    .sense(sense)
                    .accessibility_role(Role::ListItem),
            );
            let card_state = AnnotationCardState {
                current: is_current,
                orphaned: placement.orphaned,
            };
            let mut marker_response = None;
            if icons {
                let state = AnnotationMarkerState {
                    current: is_current,
                    orphaned: placement.orphaned,
                    open: is_open,
                };
                let glyph = self
                    .marker
                    .as_ref()
                    .and_then(|marker| marker(annotation, state));
                let response = draw_marker(
                    &mut entry,
                    place.theme,
                    target_of(key),
                    is_tab,
                    state,
                    glyph,
                    (index, total),
                );
                if response.clicked() {
                    if is_open {
                        open.remove(key);
                    } else {
                        open.insert(key.to_owned());
                    }
                }
                if open.contains(key) {
                    entry.add_space(ENTRY_GAP);
                    entry.set_width(OPEN_ENTRY_WIDTH);
                    card(&mut entry, annotation, card_state);
                }
                marker_response = Some(response);
            } else {
                card(&mut entry, annotation, card_state);
            }
            let rect = entry.min_rect();
            let response = entry.response();
            access::placed(&response);
            if !icons {
                access::accesskit_node(&ctx, response.id, &mut |node| {
                    node.set_label(strings::annotation_marker(index + 1, total));
                });
                paint_card_frame(&entry, &response, rect, card_state, place.theme);
            }
            heights.insert(placement.id.clone(), rect.height());

            let target = marker_response.as_ref().unwrap_or(&response);
            let in_entry = focused.is_some_and(|id| id == response.id)
                || focused_rect.is_some_and(|focus| rect.contains_rect(focus))
                || target.has_focus();
            if in_entry {
                focus_entry = Some(placement.id.clone());
                if !target.has_focus() {
                    focus_inside = Some(placement.id.clone());
                }
            }
            // A press released in the entry activates it, as focus a press brings does on the
            // web: egui gives a pressed button no focus (RC-ANNOTATION-LAYER-2.11).
            let (pressed_now, released_at) = ui.input(|input| {
                (
                    input.pointer.primary_pressed(),
                    input
                        .pointer
                        .primary_released()
                        .then(|| input.pointer.interact_pos())
                        .flatten(),
                )
            });
            // Only the part of an entry a scroll area around the layer leaves in view is pressed.
            let visible = rect.intersect(ui.clip_rect());
            let layer = ui.layer_id();
            if pressed_now
                && let Some(at) = ui.input(|input| input.pointer.interact_pos())
                && visible.contains(in_layer(&ctx, layer, at))
                && on_top(&ctx, layer, at)
            {
                memory.pressed_entry = Some(placement.id.clone());
            }
            if let Some(at) = released_at
                && visible.contains(in_layer(&ctx, layer, at))
                && memory.pressed_entry.as_deref() == Some(key)
                && !egui::Popup::is_any_open(&ctx)
            {
                pressed = Some(placement.id.clone());
            }
            // Arrow keys, Home and End on the card itself (in icons its marker) move between them.
            if target.has_focus() && step.is_none() {
                for key in [Key::ArrowDown, Key::ArrowUp, Key::Home, Key::End] {
                    if ui.input_mut(|input| input.consume_key(Modifiers::NONE, key)) {
                        step = Some((index, key));
                    }
                }
            }
            // Escape inside an open card closes it and focuses its marker.
            // egui drops focus on Escape before the pass, so read where it was last pass.
            if icons
                && open.contains(key)
                && memory.focus_inside.as_deref() == Some(key)
                && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape))
            {
                open.remove(key);
                ctx.memory_mut(|m| m.request_focus(target.id));
            }
            drawn.push(Drawn {
                target: target.id,
                rect,
            });
        }

        if let Some((index, key)) = step {
            let final_index = drawn.len().saturating_sub(1);
            let to = match key {
                Key::ArrowDown => (index + 1).min(final_index),
                Key::ArrowUp => index.saturating_sub(1),
                Key::Home => 0,
                _ => final_index,
            };
            if let Some(entry) = drawn.get(to) {
                // egui does not scroll to what takes focus, as a browser does.
                ui.scroll_to_rect(entry.rect, None);
                ctx.memory_mut(|m| {
                    m.request_focus(entry.target);
                    // egui's own arrow navigation would move focus again.
                    m.move_focus(egui::FocusDirection::None);
                });
            }
        }

        if ctx.input(|input| !input.pointer.any_down()) {
            memory.pressed_entry = None;
        }
        self.follow_focus(&ctx, focus_entry, current, memory);
        memory.focus_inside = focus_inside;
        if let Some(pressed) = pressed {
            *current = Some(pressed);
        }

        let bottom = drawn
            .iter()
            .map(|entry| entry.rect.bottom() - place.origin.y)
            .fold(0.0_f32, f32::max);
        if heights != memory.heights {
            if heights.keys().all(|key| memory.heights.contains_key(key)) {
                ctx.request_repaint();
            } else {
                ctx.request_discard("annotation cards measured");
            }
            memory.heights = heights;
        }
        let open_changed = open != open_before;
        if let Some(held) = self.open.as_deref_mut() {
            held.clone_from(&open);
        } else {
            memory.open = open;
        }
        Outcome {
            height: bottom,
            open_changed,
        }
    }

    /// Focus moving into an entry makes its annotation current once no press is held
    /// (RC-ANNOTATION-LAYER-2.4, 2.10, 2.11); focus leaving the margin may clear it (2.9).
    fn follow_focus(
        &self,
        ctx: &egui::Context,
        focus_entry: Option<String>,
        current: &mut Option<String>,
        memory: &mut Memory,
    ) {
        let popup = egui::Popup::is_any_open(ctx);
        if focus_entry != memory.focus_entry {
            memory.pending.clone_from(&focus_entry);
        }
        if popup {
            // A card's menu opened: its press does not make the card current.
            memory.pending = None;
        }
        let held = ctx.input(|input| input.pointer.any_down());
        if let Some(pending) = memory.pending.clone()
            && !held
        {
            if focus_entry.as_ref() == Some(&pending) && current.as_ref() != Some(&pending) {
                *current = Some(pending);
            }
            memory.pending = None;
        }
        if focus_entry.is_some() {
            memory.margin_focused = true;
        } else if !popup {
            if memory.margin_focused && self.clears_current_on_blur {
                *current = None;
            }
            memory.margin_focused = false;
        }
        memory.focus_entry = focus_entry;
    }
}

/// The marker button of an entry in the icons presentation.
fn draw_marker(
    ui: &mut Ui,
    theme: &Theme,
    id: Id,
    is_tab: bool,
    state: AnnotationMarkerState,
    glyph: Option<Glyph>,
    (index, total): (usize, usize),
) -> Response {
    let (row, _) = ui.allocate_exact_size(vec2(ui.max_rect().width(), MARKER_SIZE), Sense::hover());
    let rect = Rect::from_min_size(
        pos2(row.right() - MARKER_SIZE, row.top()),
        vec2(MARKER_SIZE, MARKER_SIZE),
    );
    let sense = if is_tab {
        Sense::FOCUSABLE | Sense::CLICK
    } else {
        Sense::CLICK
    };
    let response = ui
        .interact(rect, id, sense)
        .on_hover_cursor(CursorIcon::PointingHand);
    let label = strings::annotation_marker(index + 1, total);
    access::widget_info(&response, &|| {
        WidgetInfo::labeled(Role::Button, true, &label)
    });
    access::accesskit_node(ui.ctx(), id, &mut |node| {
        node.set_expanded(state.open);
    });
    let painter = ui.painter();
    let radius = rusty_theme::radius(theme.tokens.radius_full);
    let hovered = response.hovered();
    let fill = if hovered {
        theme.hover()
    } else {
        theme.surface()
    };
    painter.rect_filled(rect, radius, fill);
    let border = if state.current {
        theme.tokens.warning_fill.color()
    } else {
        theme.border()
    };
    if state.orphaned {
        // `border-style: dashed` around the round marker.
        let ring = MARKER_SIZE / 2.0 - 0.5;
        let points: Vec<Pos2> = (0..=48)
            .map(|step| {
                let angle = step as f32 / 48.0 * std::f32::consts::TAU;
                rect.center() + egui::Vec2::angled(angle) * ring
            })
            .collect();
        painter.extend(Shape::dashed_line(
            &points,
            Stroke::new(1.0, border),
            3.0,
            3.0,
        ));
    } else {
        painter.rect_stroke(
            rect,
            radius,
            Stroke::new(1.0, border),
            egui::StrokeKind::Inside,
        );
    }
    let ink = if hovered || state.current {
        theme.text()
    } else {
        theme.muted()
    };
    if let Some(glyph) = glyph {
        glyph.paint(
            painter,
            Rect::from_center_size(rect.center(), vec2(MARKER_GLYPH, MARKER_GLYPH)),
            ink,
        );
    } else {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            (index + 1).to_string(),
            theme.font(theme.tokens.font_size_xs, rusty_theme::Weight::Regular),
            ink,
        );
    }
    if focus_visible(&response) {
        paint_focus_halo(painter, rect, radius, theme);
    }
    response
}

/// A card's outline: dashed while orphaned, the focus ring while the card itself has keyboard
/// focus.
fn paint_card_frame(
    ui: &Ui,
    response: &Response,
    rect: Rect,
    state: AnnotationCardState,
    theme: &Theme,
) {
    let radius = rusty_theme::radius(theme.tokens.radius);
    if state.orphaned {
        let mut shapes: Vec<Shape> = Vec::new();
        crate::field::dashed_frame(
            &mut shapes,
            rect.expand(OUTLINE_OFFSET + 1.0),
            rusty_theme::radius(theme.tokens.radius + OUTLINE_OFFSET + 1.0),
            Stroke::new(1.0, theme.border_strong()),
        );
        ui.painter().extend(shapes);
    }
    if focus_visible(response) {
        paint_focus_halo(ui.painter(), rect, radius, theme);
    }
}
