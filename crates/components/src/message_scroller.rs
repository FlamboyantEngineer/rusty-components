//! A message scroller: a named, keyboard-scrollable viewport around a log of messages that opens
//! where asked, follows or anchors as messages arrive, keeps the reader's place as history is
//! prepended, offers jumps to either edge and announces completed arrivals
//! (`specs/MESSAGE-SCROLLER.md`, after ui-components' `MessageScroller`).

use std::collections::{HashMap, HashSet};
use std::hash::Hash;

use egui::{Align, Key, Layout, Modifiers, Rect, Response, Role, Sense, Ui, UiBuilder, pos2, vec2};
use rusty_theme::{Size, Theme};

use crate::{Announcer, Button, Glyph, Politeness, Variant, strings};

/// How the scroller moves as messages arrive (`scrollMode`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ScrollerMode {
    /// Keeps the reader's place. The default.
    #[default]
    None,
    /// Keeps the latest message in view.
    Follow,
    /// Holds each newly appended or newly marked anchor at the top, then follows.
    Anchor,
}

/// Where an existing conversation opens (`defaultScrollPosition`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ScrollerOpening {
    /// At the end. The default.
    #[default]
    End,
    /// At the top.
    Start,
    /// At the latest marked anchor.
    LastAnchor,
}

/// The edge a jump button brings into view (`direction`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ScrollerEdge {
    /// The first message.
    Start,
    /// The latest message. The default.
    #[default]
    End,
}

/// One row of the log (`MessageScrollerItem`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScrollerItem {
    /// The message's stable id; a row without one is decorative.
    pub message_id: Option<String>,
    /// Marks the row held at the top in anchor mode, and where `LastAnchor` opens.
    pub scroll_anchor: bool,
    /// Still streaming: busy, and announced once it completes.
    pub streaming: bool,
}

impl ScrollerItem {
    /// A message row with `id`.
    pub fn message(id: impl Into<String>) -> Self {
        Self {
            message_id: Some(id.into()),
            ..Self::default()
        }
    }

    /// A decorative row.
    pub fn decorative() -> Self {
        Self::default()
    }

    /// Marks it as the anchor.
    #[must_use]
    pub fn scroll_anchor(mut self, anchor: bool) -> Self {
        self.scroll_anchor = anchor;
        self
    }

    /// Marks it streaming.
    #[must_use]
    pub fn streaming(mut self, streaming: bool) -> Self {
        self.streaming = streaming;
        self
    }
}

/// What [`MessageScroller::show`] reports.
#[derive(Debug)]
pub struct ScrollerResponse {
    /// The viewport region.
    pub response: Response,
    /// The jump button pressed this frame.
    pub jumped: Option<ScrollerEdge>,
}

/// What the scroller keeps between frames.
#[derive(Clone, Debug, Default)]
struct Memory {
    opened: bool,
    scanned: bool,
    known: HashSet<String>,
    anchors: HashMap<String, bool>,
    pending: HashSet<String>,
    heights: Vec<(Option<String>, f32)>,
    offset: f32,
    following: bool,
    anchor: Option<String>,
    place: Option<(String, f32)>,
    content: f32,
    viewport: f32,
    open_at: Option<String>,
    /// The opening position, held against measured heights until it settles.
    settle: Option<Settle>,
}

/// Where a conversation opened (RC-MESSAGE-SCROLLER-2.2).
#[derive(Clone, Debug)]
enum Settle {
    End,
    Row(String),
}

/// The rows newly added after the last row that was there before, or none on the first scan.
fn new_tail<'i>(items: &'i [ScrollerItem], known: &HashSet<String>) -> Vec<&'i ScrollerItem> {
    let messages: Vec<&ScrollerItem> = items.iter().filter(|i| i.message_id.is_some()).collect();
    if known.is_empty() {
        return messages;
    }
    let last = messages
        .iter()
        .rposition(|i| i.message_id.as_ref().is_some_and(|id| known.contains(id)));
    last.map_or_else(Vec::new, |last| {
        messages.get(last + 1..).unwrap_or_default().to_vec()
    })
}

/// A message scroller (RC-MESSAGE-SCROLLER-1): a viewport named by `label` ("Conversation" by
/// default) holding a log of the rows the closure draws.
#[must_use = "show it with `.show(ui, ..)`"]
pub struct MessageScroller<'a> {
    id_salt: egui::IdSalt,
    items: &'a [ScrollerItem],
    mode: ScrollerMode,
    opening: ScrollerOpening,
    label: Option<String>,
    height: Option<f32>,
    buttons: Vec<(ScrollerEdge, Option<String>)>,
}

/// The viewport's padding and the rows' gap (`padding: 12px`, `margin-block-end: 12px`).
const PADDING: f32 = 12.0;

impl Memory {
    /// Where the view settles this frame, from the tops measured this frame: the anchor's row,
    /// the end it follows or settles to, the row it opened at, or, while the reader `still` does
    /// not scroll, the row it was placed at.
    fn target(
        &self,
        anchor_top: Option<f32>,
        limit: f32,
        still: bool,
        measured_top: &dyn Fn(&str) -> Option<f32>,
    ) -> Option<f32> {
        if let Some(top) = anchor_top {
            Some(top - PADDING)
        } else if self.following {
            Some(limit)
        } else if let Some(settle) = &self.settle {
            match settle {
                Settle::End => Some(limit),
                Settle::Row(key) => measured_top(key).map(|top| top - PADDING),
            }
        } else if still && let Some((key, delta)) = &self.place {
            measured_top(key).map(|top| top - delta)
        } else {
            None
        }
    }

    /// Each item's height as last frame measured it, by its message where it has one, else by
    /// its place; 40 for one not measured yet.
    fn estimated_heights(&self, items: &[ScrollerItem]) -> Vec<f32> {
        let mut by_key: HashMap<&str, f32> = HashMap::with_capacity(self.heights.len());
        for (key, height) in &self.heights {
            if let Some(key) = key {
                by_key.entry(key.as_str()).or_insert(*height);
            }
        }
        let height_of = |item: &ScrollerItem, index: usize| {
            item.message_id
                .as_deref()
                .and_then(|key| by_key.get(key).copied())
                .or_else(|| {
                    self.heights
                        .get(index)
                        .filter(|(key, _)| key.is_none())
                        .map(|(_, h)| *h)
                })
                .unwrap_or(40.0)
        };
        let heights: Vec<f32> = items
            .iter()
            .enumerate()
            .map(|(i, item)| height_of(item, i))
            .collect();
        heights
    }

    /// Where the scroller opens: at the row to open at (its top `open_top`), the start, or the
    /// end, which it then follows when it `follows`. Gives the offset to start from.
    fn open(
        &mut self,
        open_top: Option<f32>,
        opening: ScrollerOpening,
        (limit, follows): (f32, bool),
    ) -> f32 {
        if let Some(top) = open_top {
            self.settle = self.open_at.clone().map(Settle::Row);
            top - PADDING
        } else if opening == ScrollerOpening::Start {
            0.0
        } else {
            self.following = follows;
            self.settle = Some(Settle::End);
            limit
        }
    }

    /// Takes in this frame's items: the arrivals since last frame, the anchor to follow or open
    /// at, and the messages that finished (RC-MESSAGE-SCROLLER-1.2, 2.1). Gives how many did.
    fn scan(
        &mut self,
        items: &[ScrollerItem],
        mode: ScrollerMode,
        opening: ScrollerOpening,
    ) -> usize {
        let tail = if self.scanned {
            new_tail(items, &self.known)
        } else {
            Vec::new()
        };
        let last_anchor = items
            .iter()
            .rev()
            .find(|i| i.scroll_anchor && i.message_id.is_some())
            .and_then(|i| i.message_id.clone());
        let newly_marked = last_anchor.as_ref().is_some_and(|key| {
            tail.iter().any(|i| i.message_id.as_ref() == Some(key))
                || self.anchors.get(key) == Some(&false)
        });
        if mode == ScrollerMode::Anchor && newly_marked {
            if self.opened {
                self.anchor.clone_from(&last_anchor);
                self.following = true;
            } else {
                self.open_at.clone_from(&last_anchor);
            }
        }
        if !self.opened && opening == ScrollerOpening::LastAnchor {
            self.open_at.clone_from(&last_anchor);
        }
        if mode != ScrollerMode::Anchor {
            self.anchor = None;
        }
        if let Some(anchor) = &self.anchor
            && !items
                .iter()
                .any(|i| i.message_id.as_ref() == Some(anchor) && i.scroll_anchor)
        {
            self.anchor = None;
        }
        let mut count = 0;
        let streaming: HashMap<&str, bool> = items
            .iter()
            .filter_map(|i| i.message_id.as_deref().map(|id| (id, i.streaming)))
            .collect();
        self.pending
            .retain(|key| match streaming.get(key.as_str()) {
                Some(true) => true,
                Some(false) => {
                    count += 1;
                    false
                }
                None => false,
            });
        for item in &tail {
            if let Some(key) = &item.message_id {
                if item.streaming {
                    self.pending.insert(key.clone());
                } else {
                    count += 1;
                }
            }
        }
        self.scanned = true;
        self.known = items.iter().filter_map(|i| i.message_id.clone()).collect();
        self.anchors = items
            .iter()
            .filter_map(|i| i.message_id.clone().map(|id| (id, i.scroll_anchor)))
            .collect();
        count
    }
}

/// Scrolls from `offset` by the key the focused viewport takes: arrows a line, page keys a
/// viewport less a line, Home and End to the ends.
fn scroll_keys(ui: &Ui, offset: f32, viewport: f32, limit: f32) -> f32 {
    let step = |key: Key| ui.input_mut(|i| i.consume_key(Modifiers::NONE, key));
    let page = (viewport - 40.0).max(40.0);
    let next = if step(Key::ArrowDown) {
        offset + 40.0
    } else if step(Key::ArrowUp) {
        offset - 40.0
    } else if step(Key::PageDown) {
        offset + page
    } else if step(Key::PageUp) {
        offset - page
    } else if step(Key::Home) {
        0.0
    } else if step(Key::End) {
        limit
    } else {
        offset
    };
    next.clamp(0.0, limit)
}

impl<'a> MessageScroller<'a> {
    /// A scroller of `items`, oldest first.
    pub fn new(id_salt: impl Hash + std::fmt::Debug, items: &'a [ScrollerItem]) -> Self {
        Self {
            id_salt: egui::IdSalt::new(id_salt),
            items,
            mode: ScrollerMode::None,
            opening: ScrollerOpening::End,
            label: None,
            height: None,
            buttons: Vec::new(),
        }
    }

    /// How it moves as messages arrive (RC-MESSAGE-SCROLLER-2.1).
    pub fn scroll_mode(mut self, mode: ScrollerMode) -> Self {
        self.mode = mode;
        self
    }

    /// Where it opens (RC-MESSAGE-SCROLLER-2.2).
    pub fn default_position(mut self, opening: ScrollerOpening) -> Self {
        self.opening = opening;
        self
    }

    /// Names the viewport.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Its height; the space left by default.
    pub fn height(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }

    /// Adds a jump button toward `edge`, reading `label` ("Jump to latest" or "Scroll backward"
    /// by default), shown while that edge is out of view (RC-MESSAGE-SCROLLER-2.2).
    pub fn jump_button(mut self, edge: ScrollerEdge, label: Option<&str>) -> Self {
        self.buttons.push((edge, label.map(str::to_owned)));
        self
    }

    /// Shows the scroller, drawing row `index` with `row`.
    pub fn show(self, ui: &mut Ui, mut row: impl FnMut(&mut Ui, usize)) -> ScrollerResponse {
        self.show_rows(ui, &mut row)
    }

    // One copy of the body for every caller's closure (generic shell).
    fn show_rows(self, ui: &mut Ui, row: &mut dyn FnMut(&mut Ui, usize)) -> ScrollerResponse {
        crate::common::upright(ui, |ui| self.show_rows_upright(ui, row))
    }

    /// [`Self::show_rows`] in a layout that runs down from the top left.
    fn show_rows_upright(
        self,
        ui: &mut Ui,
        row: &mut dyn FnMut(&mut Ui, usize),
    ) -> ScrollerResponse {
        let id = ui.make_persistent_id(self.id_salt);
        let ctx = ui.ctx().clone();
        let theme = Theme::of(ui);
        let memory_id = id.with("memory");
        let mut memory: Memory = ctx
            .data_mut(|d| d.remove_temp(memory_id))
            .unwrap_or_default();
        let announcer = Announcer::new(id.with("announcer"));
        let follows = self.mode != ScrollerMode::None;

        // Arrivals, anchors and completions (RC-MESSAGE-SCROLLER-1.2, 2.1).
        let count = memory.scan(self.items, self.mode, self.opening);
        if count > 0 {
            announcer.announce(&ctx, strings::new_message_count(count), Politeness::Polite);
        }

        // Estimates from last frame.
        let heights = memory.estimated_heights(self.items);
        let mut tops = Vec::with_capacity(heights.len());
        let mut y = PADDING;
        for h in &heights {
            tops.push(y);
            y += h + PADDING;
        }
        let height = self
            .height
            .unwrap_or_else(|| ui.available_height())
            .max(60.0);
        let viewport = height;
        let index_of = |key: &str| {
            self.items
                .iter()
                .position(|i| i.message_id.as_deref() == Some(key))
        };
        let spacer = |bottom: f32, anchor_top: Option<f32>| {
            anchor_top.map_or(0.0, |top| {
                (viewport - PADDING - (bottom - (top - PADDING))).max(0.0)
            })
        };
        let top_at = |index: usize| tops.get(index).copied();
        let anchor_top_est = memory.anchor.as_deref().and_then(index_of).and_then(top_at);
        let content_est = y + spacer(y - PADDING, anchor_top_est);
        let limit_est = (content_est - viewport).max(0.0);

        // Where to start this frame.
        let mut offset = memory.offset;
        if !memory.opened && !self.items.is_empty() {
            let open_top = memory
                .open_at
                .as_deref()
                .and_then(index_of)
                .and_then(top_at);
            offset = memory.open(open_top, self.opening, (limit_est, follows));
        } else if let Some(top) = anchor_top_est {
            offset = top - PADDING;
        } else if memory.following {
            offset = limit_est;
        } else if let Some((key, delta)) = &memory.place
            && let Some(top) = index_of(key).and_then(top_at)
        {
            offset = top - delta;
        }
        let used = offset.clamp(0.0, limit_est);

        // The viewport: a named region that is a keyboard scroll stop.
        let label = self
            .label
            .clone()
            .unwrap_or_else(|| strings::CONVERSATION.to_owned());
        let mut measured: Vec<Option<(f32, f32)>> = vec![None; self.items.len()];
        let mut anchor_top = None;
        let width = ui.available_width();
        let region = UiBuilder::new()
            .scope_id(id.with("viewport"))
            .sense(Sense::FOCUSABLE)
            .accessibility_role(Role::Region)
            .accessibility_label(label.clone());
        let scope = ui.scope_builder(region, |ui| {
            ui.set_width(width);
            ui.set_height(viewport);
            // The scroller places itself: no spring back from an offset past last frame's end.
            ui.spacing_mut().scroll.kinetic.rubber_band = false;
            egui::ScrollArea::vertical()
                .id_salt(id.with("scroll"))
                .auto_shrink([false, false])
                .max_height(viewport)
                .vertical_scroll_offset(used)
                .show_viewport(ui, |ui, _| {
                    let origin = ui.max_rect().min.y;
                    let builder = UiBuilder::new()
                        .max_rect(ui.max_rect().shrink2(vec2(PADDING, 0.0)))
                        .layout(Layout::top_down(Align::Min))
                        .accessibility_role(Role::Log);
                    ui.scope_builder(builder, |ui| {
                        ui.spacing_mut().item_spacing.y = PADDING;
                        ui.add_space(PADDING);
                        for (index, item) in self.items.iter().enumerate() {
                            let top = ui.cursor().min.y;
                            let key = item
                                .message_id
                                .clone()
                                .unwrap_or_else(|| format!("#{index}"));
                            let inner = ui.scope_builder(
                                UiBuilder::new().id_salt(("scroller-item", &key)),
                                |ui| {
                                    if item.streaming {
                                        ui.ctx().accesskit_node_builder(
                                            ui.unique_id(),
                                            egui::accesskit::Node::set_busy,
                                        );
                                    }
                                    row(ui, index);
                                },
                            );
                            let rect = inner.response.rect;
                            if let Some(slot) = measured.get_mut(index) {
                                *slot = Some((top - origin, rect.max.y.max(top) - top));
                            }
                            if memory.anchor.is_some() && memory.anchor == item.message_id {
                                anchor_top = Some(top - origin);
                            }
                        }
                        let bottom = ui.min_rect().max.y - origin;
                        let space = spacer(bottom, anchor_top);
                        if space > 0.0 {
                            ui.add_space(space);
                        }
                        ui.add_space(0.0);
                    });
                })
        });
        let scroll = scope.inner;
        let response = scope.response;
        crate::common::access::placed(&response);
        // The region's bounds come only from its widget info.
        crate::common::access::info_labeled(&response, Role::Region, true, &label);
        let content = scroll.content_size.y;
        let at = scroll.state.clamped_offset().y;
        let limit = (content - viewport).max(0.0);
        memory.heights = self
            .items
            .iter()
            .zip(&measured)
            .map(|(item, m)| (item.message_id.clone(), m.map_or(40.0, |(_, h)| h)))
            .collect();
        let previous_limit = (memory.content - memory.viewport).max(0.0);
        memory.content = content;
        memory.viewport = viewport;
        if !self.items.is_empty() {
            memory.opened = true;
            memory.open_at = None;
        }

        // The reader's scrolling stops following and anchoring; the end follows again.
        let moved = (at - used).abs();
        // An offset past last frame's end is clamped to it before the content grows.
        let clamped = used > at && at >= previous_limit.min(limit) - 0.5;
        if moved >= 1.0 && !clamped {
            memory.following = follows && at >= limit - 1.0;
            memory.anchor = None;
            memory.settle = None;
        }
        // Growth that used up the anchor's reserve follows.
        if let Some(top) = anchor_top
            && content - (top - PADDING) > viewport + 0.5
            && self.mode == ScrollerMode::Anchor
        {
            memory.anchor = None;
            memory.following = true;
        }
        let measured_top = |key: &str| {
            index_of(key)
                .and_then(|index| measured.get(index).copied().flatten())
                .map(|(top, _)| top)
        };
        let target = memory.target(anchor_top, limit, moved < 1.0, &measured_top);
        let mut next = at;
        if let Some(target) = target {
            let target = target.clamp(0.0, limit);
            if (target - at).abs() > 0.5 {
                next = target;
                ctx.request_discard("message scroller settles its scroll position");
                ctx.request_repaint();
            } else {
                memory.settle = None;
            }
        }

        // The keyboard scroll stop: arrows, page keys, Home and End scroll the viewport.
        if response.has_focus() {
            let before = next;
            next = scroll_keys(ui, next, viewport, limit);
            if (next - before).abs() > 0.0 {
                memory.following = follows && next >= limit - 1.0;
                memory.anchor = None;
                memory.place = None;
                ctx.request_repaint();
            }
            ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
        }
        memory.offset = next;
        memory.place = measured
            .iter()
            .zip(self.items)
            .filter(|(_, item)| item.message_id.is_some())
            .find(|(m, _)| m.is_some_and(|(t, h)| t + h > next))
            .and_then(|(m, item)| {
                m.map(|(t, _)| (item.message_id.clone().unwrap_or_default(), t - next))
            });

        // The jump buttons (RC-MESSAGE-SCROLLER-2.2).
        let mut jumped = None;
        let rect = response.rect;
        for (edge, text) in &self.buttons {
            let shown = match edge {
                ScrollerEdge::Start => next > 1.0,
                ScrollerEdge::End => limit - next > 1.0,
            };
            if !shown {
                continue;
            }
            let words = text.clone().unwrap_or_else(|| {
                match edge {
                    ScrollerEdge::Start => strings::SCROLL_BACKWARD,
                    ScrollerEdge::End => strings::JUMP_TO_LATEST,
                }
                .to_owned()
            });
            let glyph = match edge {
                ScrollerEdge::Start => Glyph::ArrowUp,
                ScrollerEdge::End => Glyph::ArrowDown,
            };
            let h = theme.tokens.control_height_sm;
            let y = match edge {
                ScrollerEdge::Start => rect.min.y + 12.0,
                ScrollerEdge::End => rect.max.y - 12.0 - h,
            };
            let mut child = ui.new_child(
                UiBuilder::new()
                    .max_rect(Rect::from_min_size(
                        pos2(rect.min.x, y),
                        vec2(rect.width(), h),
                    ))
                    .layout(Layout::top_down(Align::Center)),
            );
            let button = Button::new(words)
                .start_glyph(glyph)
                .variant(Variant::Outline)
                .size(Size::Sm);
            if child
                .push_id(id.with(("jump", *edge as u8)), |ui| ui.add(button))
                .inner
                .clicked()
            {
                jumped = Some(*edge);
                memory.anchor = None;
                memory.place = None;
                match edge {
                    ScrollerEdge::Start => {
                        memory.offset = 0.0;
                        memory.following = false;
                    }
                    ScrollerEdge::End => {
                        memory.offset = limit;
                        memory.following = follows;
                    }
                }
                response.request_focus();
                ctx.request_repaint();
            }
        }
        announcer.show(ui);
        ctx.data_mut(|d| d.insert_temp(memory_id, memory));
        ScrollerResponse { response, jumped }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-MESSAGE-SCROLLER-1.2: only rows after the last retained message are arrivals.
    #[test]
    fn finds_the_new_tail() {
        let items = [
            ScrollerItem::message("old"),
            ScrollerItem::message("a"),
            ScrollerItem::decorative(),
            ScrollerItem::message("b"),
            ScrollerItem::message("c"),
        ];
        let known: HashSet<String> = ["a".to_owned(), "b".to_owned()].into_iter().collect();
        let tail: Vec<_> = new_tail(&items, &known)
            .into_iter()
            .filter_map(|i| i.message_id.clone())
            .collect();
        assert_eq!(tail, vec!["c".to_owned()]);
    }
}
