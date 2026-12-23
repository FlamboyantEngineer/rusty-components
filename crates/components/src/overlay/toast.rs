//! Toast queue, region and list (`specs/TOAST.md`).

use crate::common::access::{accesskit_node, info_labeled};
use crate::common::repaint_after_seconds;
use crate::strings;
use std::sync::{Arc, Mutex, MutexGuard};

use egui::{
    Align2, Area, Color32, Context, Id, Margin, Order, Rect, Sense, Stroke, Ui, UiBuilder,
    accesskit::{Live, Role},
    pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::{
    Button, Glyph, Spinner, Tone, Variant,
    common::{drag, focus_visible},
};

/// The most toasts a queue keeps that would pass by themselves.
const MAX_PASSING: usize = 20;

/// A toast's key in its queue.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ToastKey(u64);

/// What a toast says (RC-TOAST-3).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ToastContent {
    /// The title.
    pub title: String,
    /// An optional description under it.
    pub description: Option<String>,
    /// `Info` (the default), `Success`, `Warning` or `Danger`; neutral reads as info.
    pub tone: Tone,
    /// Replaces the glyph with a spinner while work runs; a pending toast has no timeout.
    pub pending: bool,
    /// An action button's label; pressing it reports the toast in
    /// [`ToastRegionResponse::actions`] and closes it.
    pub action: Option<String>,
    /// Replaces the tone's glyph.
    pub icon: Option<Glyph>,
}

impl ToastContent {
    /// A toast titled `title`.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            ..Self::default()
        }
    }

    /// Adds a description.
    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Sets the tone.
    #[must_use]
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// Marks it pending.
    #[must_use]
    pub fn pending(mut self, pending: bool) -> Self {
        self.pending = pending;
        self
    }

    /// Adds an action.
    #[must_use]
    pub fn action(mut self, label: impl Into<String>) -> Self {
        self.action = Some(label.into());
        self
    }

    /// Replaces the tone's glyph.
    #[must_use]
    pub fn icon(mut self, icon: Glyph) -> Self {
        self.icon = Some(icon);
        self
    }

    fn glyph(&self) -> Glyph {
        self.icon.unwrap_or(match self.tone {
            Tone::Success => Glyph::CheckCircle,
            Tone::Warning => Glyph::WarningTriangle,
            Tone::Danger => Glyph::ExclamationCircle,
            Tone::Info | Tone::Neutral => Glyph::InformationCircle,
        })
    }

    fn is_urgent(&self) -> bool {
        matches!(self.tone, Tone::Warning | Tone::Danger)
    }
}

/// How a toast is added.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ToastOptions {
    /// Milliseconds it lives; `Some(0)` keeps it until dismissed; `None` takes the queue's
    /// default (0 for a pending toast).
    pub timeout: Option<u64>,
    /// An id: adding a toast with the id of one still open replaces it (RC-TOAST-1.3).
    pub id: Option<String>,
}

impl ToastOptions {
    /// Lives `timeout` milliseconds (`0`: until dismissed).
    #[must_use]
    pub fn timeout(mut self, timeout: u64) -> Self {
        self.timeout = Some(timeout);
        self
    }

    /// Replaces an open toast with the same id.
    #[must_use]
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }
}

#[derive(Debug)]
struct Entry {
    key: ToastKey,
    id: Option<String>,
    content: ToastContent,
    /// Milliseconds left, while it has a lifetime.
    remaining: Option<f64>,
    /// Whether its lifetime runs: from the first pass that shows it, not from the one before.
    started: bool,
    /// When it started leaving, for its exit.
    closing: Option<f64>,
    /// Whether it leaves without being reported as closed (replaced or cleared).
    silent: bool,
}

impl Entry {
    /// Whether it is open and would close by itself without anything to press first.
    fn passes(&self) -> bool {
        self.closing.is_none()
            && self.remaining.is_some()
            && self.content.action.is_none()
            && !self.content.pending
    }
}

#[derive(Debug)]
struct State {
    next: u64,
    entries: Vec<Entry>,
    max_visible: usize,
    default_timeout: u64,
    last_time: Option<f64>,
    closed: Vec<ToastKey>,
}

impl State {
    /// Takes out the oldest passing toasts beyond [`MAX_PASSING`] and reports them closed, so what
    /// happened while the window rested does not play back for minutes (RC-TOAST-1.7).
    fn drop_oldest(&mut self) {
        let passing = self.entries.iter().filter(|entry| entry.passes()).count();
        let mut beyond = passing.saturating_sub(MAX_PASSING);
        let closed = &mut self.closed;
        self.entries.retain(|entry| {
            let drop = beyond > 0 && entry.passes();
            if drop {
                beyond -= 1;
                closed.push(entry.key);
            }
            !drop
        });
    }
}

/// A queue of toasts that the host adds to whenever its logic decides, and a [`ToastRegion`] or
/// [`ToastList`] shows (`createToastQueue`, RC-TOAST-1). Clones share the queue, and it can be
/// added to from other threads.
#[derive(Clone, Debug)]
pub struct ToastQueue {
    state: Arc<Mutex<State>>,
}

impl Default for ToastQueue {
    fn default() -> Self {
        Self::new()
    }
}

impl ToastQueue {
    /// A queue showing at most five toasts, each living 5 seconds by default.
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(State {
                next: 0,
                entries: Vec::new(),
                max_visible: 5,
                default_timeout: 5000,
                last_time: None,
                closed: Vec::new(),
            })),
        }
    }

    /// Limits how many show at once; the others wait (`maxVisibleToasts`).
    #[must_use]
    pub fn max_visible(self, max: usize) -> Self {
        self.lock().max_visible = max.max(1);
        self
    }

    /// The lifetime of a toast added without a timeout (`defaultTimeout`, 5000 ms).
    #[must_use]
    pub fn default_timeout(self, timeout: u64) -> Self {
        self.lock().default_timeout = timeout;
        self
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Adds a toast, newest first, and returns its key (RC-TOAST-1.1).
    pub fn add(&self, content: ToastContent, options: ToastOptions) -> ToastKey {
        let mut state = self.lock();
        state.next += 1;
        let key = ToastKey(state.next);
        if let Some(id) = &options.id {
            for entry in &mut state.entries {
                if entry.id.as_ref() == Some(id) && entry.closing.is_none() {
                    entry.closing = Some(f64::NEG_INFINITY);
                    entry.silent = true;
                }
            }
        }
        let remaining = lifetime(&content, options.timeout, state.default_timeout);
        state.entries.push(Entry {
            key,
            id: options.id,
            content,
            remaining,
            started: false,
            closing: None,
            silent: false,
        });
        state.drop_oldest();
        key
    }

    /// Changes a toast's content where it is; `timeout` gives it a new lifetime counted from now
    /// (RC-TOAST-1.6). Does nothing for a toast closing or gone.
    pub fn update(&self, key: ToastKey, content: ToastContent, timeout: Option<u64>) {
        let mut state = self.lock();
        let default = state.default_timeout;
        if let Some(entry) = state
            .entries
            .iter_mut()
            .find(|entry| entry.key == key && entry.closing.is_none())
        {
            let was_pending = entry.content.pending;
            if timeout.is_some() || content.pending || was_pending {
                entry.remaining = lifetime(&content, timeout, default);
                entry.started = false;
            }
            entry.content = content;
        }
    }

    /// Closes one toast: it plays its exit and is reported closed (RC-TOAST-1.4).
    pub fn close(&self, key: ToastKey) {
        let mut state = self.lock();
        if let Some(entry) = state
            .entries
            .iter_mut()
            .find(|entry| entry.key == key && entry.closing.is_none())
        {
            entry.closing = Some(f64::NEG_INFINITY);
        }
    }

    /// Removes every toast at once, reporting none as closed.
    pub fn clear(&self) {
        self.lock().entries.clear();
    }

    /// The open toasts, newest first, with their content.
    pub fn toasts(&self) -> Vec<(ToastKey, ToastContent)> {
        let state = self.lock();
        state
            .entries
            .iter()
            .rev()
            .filter(|entry| entry.closing.is_none())
            .map(|entry| (entry.key, entry.content.clone()))
            .collect()
    }

    /// The toasts that closed (by their timer, dismissal, action or `close`) since the last call:
    /// their `onClose`.
    pub fn take_closed(&self) -> Vec<ToastKey> {
        std::mem::take(&mut self.lock().closed)
    }

    /// Counts down the visible toasts' lifetimes, unless `paused`, and removes those whose exit
    /// ended. Returns the visible entries' keys, newest first.
    fn tick(&self, now: f64, paused: bool, exit: f64) -> Vec<ToastKey> {
        let mut state = self.lock();
        let elapsed = state.last_time.map_or(0.0, |last| (now - last) * 1000.0);
        state.last_time = Some(now);
        let max = state.max_visible;
        let mut closed = Vec::new();
        state.entries.retain(|entry| match entry.closing {
            Some(at)
                if at.is_finite() && now - at >= exit || at == f64::NEG_INFINITY && exit <= 0.0 =>
            {
                if !entry.silent {
                    closed.push(entry.key);
                }
                false
            }
            _ => true,
        });
        let mut visible = Vec::new();
        let mut open = 0;
        for entry in state.entries.iter_mut().rev() {
            if entry.closing.is_none() {
                if open >= max {
                    continue;
                }
                open += 1;
                // The time since the last pass is none of a toast's that was not showing then:
                // egui draws nothing while nothing happens (RC-TOAST-1.2).
                let started = std::mem::replace(&mut entry.started, true);
                if started
                    && !paused
                    && let Some(remaining) = &mut entry.remaining
                {
                    *remaining -= elapsed;
                    if *remaining <= 0.0 {
                        entry.closing = Some(now);
                    }
                }
            } else if entry.closing == Some(f64::NEG_INFINITY) {
                entry.closing = Some(now);
            }
            visible.push(entry.key);
        }
        state.closed.extend(closed);
        visible
    }

    /// The seconds until a visible toast's lifetime, unless `paused`, or exit ends; infinite when
    /// nothing runs, so an application with a lasting toast rests.
    fn next_change(&self, now: f64, paused: bool, exit: f64) -> f64 {
        let state = self.lock();
        let mut open = 0;
        let mut next = f64::INFINITY;
        for entry in state.entries.iter().rev() {
            let left = match (entry.closing, entry.remaining) {
                (Some(at), _) if at.is_finite() => at + exit - now,
                (Some(_), _) => 0.0,
                (None, remaining) => {
                    open += 1;
                    if open > state.max_visible || paused {
                        continue;
                    }
                    remaining.map_or(f64::INFINITY, |left| left / 1000.0)
                }
            };
            next = next.min(left);
        }
        next
    }

    fn entry(&self, key: ToastKey) -> Option<(ToastContent, bool, Option<f64>)> {
        let state = self.lock();
        state
            .entries
            .iter()
            .find(|entry| entry.key == key)
            .map(|entry| {
                (
                    entry.content.clone(),
                    entry.closing.is_some(),
                    entry.remaining,
                )
            })
    }
}

fn lifetime(content: &ToastContent, timeout: Option<u64>, default: u64) -> Option<f64> {
    let timeout = match timeout {
        Some(timeout) => timeout,
        None if content.pending => 0,
        None => default,
    };
    (timeout > 0).then_some(timeout as f64)
}

/// What a region or list reports.
#[derive(Debug, Default)]
pub struct ToastRegionResponse {
    /// Toasts whose action the reader pressed this pass; they are closing.
    pub actions: Vec<ToastKey>,
    /// Toasts the reader dismissed this pass.
    pub dismissed: Vec<ToastKey>,
}

/// Shows a queue's toasts in a landmark at the bottom end of the screen, above every other
/// layer, piled until the reader hovers or focuses it (RC-TOAST-2).
#[must_use = "show it with `.show(ctx)`"]
pub struct ToastRegion<'q> {
    queue: &'q ToastQueue,
    id: Id,
    label: String,
}

impl<'q> ToastRegion<'q> {
    /// A region for `queue`.
    pub fn new(queue: &'q ToastQueue) -> Self {
        Self {
            queue,
            id: Id::unique("rusty-components/toast-region"),
            label: "Notifications".to_owned(),
        }
    }

    /// Names the landmark (`aria-label`).
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// Keys the region, for a page with two.
    pub fn id_salt(mut self, salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        self.id = Id::unique(salt);
        self
    }

    /// Draws the region and counts down the lifetimes of its toasts, paused while it is hovered
    /// or focused (RC-TOAST-1.2).
    pub fn show(self, ctx: &Context) -> ToastRegionResponse {
        let theme = Theme::of_ctx(ctx);
        let now = ctx.input(|input| input.time);
        let expanded_id = self.id.with("expanded");
        let expanded = ctx.data(|data| data.get_temp::<bool>(expanded_id).unwrap_or(false));
        let exit = f64::from(theme.tokens.duration_fast);
        let keys = self.queue.tick(now, expanded, exit);
        let mut response = ToastRegionResponse::default();
        if keys.is_empty() {
            if expanded {
                ctx.data_mut(|data| data.insert_temp(expanded_id, false));
            }
            return response;
        }
        let screen = ctx.content_rect();
        // `.ui-toast-region`: 16 px from the bottom and end edges, min(400px, 100vw - 32px).
        let edge = 16.0;
        let width = 400.0_f32.min(screen.width() - 2.0 * edge);
        let heights_id = self.id.with("heights");
        let heights: Vec<(ToastKey, f32)> =
            ctx.data(|data| data.get_temp(heights_id).unwrap_or_default());
        let height_of = |key: ToastKey| {
            heights
                .iter()
                .find(|(seen, _)| *seen == key)
                .map_or(56.0, |(_, height)| *height)
        };
        let bottom = screen.bottom() - edge;
        let right = screen.right() - edge;
        let area = Area::new(self.id)
            .order(Order::Tooltip)
            .fixed_pos(pos2(right - width, screen.top()))
            .pivot(Align2::LEFT_TOP)
            .constrain(false)
            .interactable(true);
        let mut new_heights = Vec::new();
        let mut bounds = Rect::NOTHING;
        let mut focus_inside = false;
        area.show(ctx, |ui| {
            let landmark = ui.interact(
                Rect::from_min_size(pos2(right - width, bottom), vec2(width, 0.0)),
                self.id.with("landmark"),
                Sense::hover(),
            );
            let label = self.label.clone();
            info_labeled(&landmark, Role::Region, true, &label);
            let mut y = bottom;
            let mut order: Vec<(usize, &ToastKey)> = keys.iter().enumerate().collect();
            if !expanded {
                // A pile paints its oldest card first, so the newest covers it.
                order.reverse();
            }
            for (index, key) in order {
                let Some((content, closing, _)) = self.queue.entry(*key) else {
                    continue;
                };
                let height = height_of(*key);
                if expanded {
                    // Spread: newest at the bottom, 8 px apart.
                    let rect =
                        Rect::from_min_size(pos2(right - width, y - height), vec2(width, height));
                    y -= height + 8.0;
                    let drawn = draw_toast(
                        ui,
                        self.id,
                        self.queue,
                        *key,
                        &content,
                        closing,
                        rect,
                        true,
                        &mut response,
                    );
                    focus_inside |= drawn.1;
                    new_heights.push((*key, drawn.0.height()));
                    bounds = bounds.union(drawn.0);
                } else if index == 0 {
                    let rect = Rect::from_min_size(
                        pos2(right - width, bottom - height),
                        vec2(width, height),
                    );
                    let drawn = draw_toast(
                        ui,
                        self.id,
                        self.queue,
                        *key,
                        &content,
                        closing,
                        rect,
                        true,
                        &mut response,
                    );
                    focus_inside |= drawn.1;
                    new_heights.push((*key, drawn.0.height()));
                    bounds = bounds.union(drawn.0);
                } else {
                    // Piled behind the newest: 10 px higher and 5% narrower per step, those past
                    // the second out of sight behind it.
                    let step = index.min(2) as f32;
                    let front = keys.first().map_or(0.0, |&first| height_of(first));
                    let narrow = width * (1.0 - 0.05 * step);
                    let rect = Rect::from_min_size(
                        pos2(
                            right - width + (width - narrow) / 2.0,
                            bottom - front - 10.0 * step,
                        ),
                        vec2(narrow, front),
                    );
                    if index < 3 {
                        paint_card(ui, rect, &content, &theme, ui.layer_id(), 1.0 - 0.25 * step);
                        bounds = bounds.union(rect);
                        new_heights.push((*key, height));
                    }
                    announce(ui, self.id.with(key.0), rect, &content);
                }
            }
        });
        let hovered = ctx
            .pointer_hover_pos()
            .is_some_and(|pos| bounds.expand(4.0).contains(pos));
        let expands = hovered || focus_inside;
        if expands != expanded || new_heights != heights {
            ctx.request_repaint();
        }
        ctx.data_mut(|data| {
            data.insert_temp(expanded_id, expands);
            data.insert_temp(heights_id, new_heights);
        });
        repaint_after_seconds(ctx, self.queue.next_change(now, expands, exit));
        response
    }
}

/// Paints a toast's card behind the front one of a pile, at `opacity`, on `layer`.
fn paint_card(
    ui: &Ui,
    rect: Rect,
    content: &ToastContent,
    theme: &Theme,
    layer: egui::LayerId,
    opacity: f32,
) {
    let painter = ui.ctx().layer_painter(layer);
    let (fill, border) = card_colors(content, theme);
    let corner = rusty_theme::radius(theme.tokens.radius);
    painter.add(rusty_theme::shadow(theme).as_shape(rect, corner));
    painter.rect(
        rect,
        corner,
        fill.gamma_multiply(opacity),
        Stroke::new(1.0, border.gamma_multiply(opacity)),
        egui::StrokeKind::Inside,
    );
}

/// The toast's background, tinted by its tone over the raised surface, and its tinted border.
fn card_colors(content: &ToastContent, theme: &Theme) -> (Color32, Color32) {
    let tokens = theme.tokens;
    let tone = tone_color(content, theme);
    (
        Theme::mix(theme.raised(), tone, tokens.tint_subtle),
        Theme::mix(theme.border(), tone, tokens.tint_border),
    )
}

fn tone_color(content: &ToastContent, theme: &Theme) -> Color32 {
    match content.tone {
        Tone::Neutral | Tone::Info => theme.tokens.info.color(),
        tone @ (Tone::Success | Tone::Warning | Tone::Danger) => tone.color(theme),
    }
}

/// Draws one toast in `rect` (its height from last pass): glyph or spinner, title and
/// description, action and dismiss button (RC-TOAST-3). Returns the drawn rectangle and whether
/// focus is inside it.
#[expect(
    clippy::too_many_arguments,
    reason = "a drawing step of one pass, split out for length: its arguments are that pass's state, not an API"
)]
fn draw_toast(
    ui: &mut Ui,
    base: Id,
    queue: &ToastQueue,
    key: ToastKey,
    content: &ToastContent,
    closing: bool,
    rect: Rect,
    swipe: bool,
    response: &mut ToastRegionResponse,
) -> (Rect, bool) {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    // Keyed under the region or list drawing it, so two queues' toasts never share an id.
    let id = base.with(key.0);
    let drag_id = id.with("swipe");
    let travel = ui.data(|data| data.get_temp::<f32>(drag_id)).unwrap_or(0.0);
    let rect = rect.translate(vec2(travel.max(0.0), 0.0));
    let card = ui.interact(rect, id, if swipe { Sense::DRAG } else { Sense::hover() });
    let card = drag::primary(card);
    if swipe && !closing {
        if card.dragged() {
            // `drag_delta` reads the context's input, so it is read before `data_mut` takes the
            // context's lock: reading it inside the closure would lock the context twice.
            let moved = travel + card.drag_delta().x;
            ui.data_mut(|data| data.insert_temp(drag_id, moved));
        }
        if card.drag_stopped() {
            // Released 50 px or more toward the end: dismissed (RC-TOAST-4.2).
            if travel >= 50.0 {
                queue.close(key);
                response.dismissed.push(key);
            } else {
                ui.data_mut(|data| data.insert_temp(drag_id, 0.0_f32));
            }
        }
    }
    let mut child = ui.new_child(
        UiBuilder::new()
            .id_salt(id.with("ui"))
            .max_rect(Rect::from_min_size(
                rect.min,
                vec2(rect.width(), f32::INFINITY),
            ))
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    // `.ui-toast[data-exiting] { opacity: 0 }` under `transition: opacity var(--ref-duration)`,
    // within the queue's exit time (RC-TOAST-1.6).
    let shown = crate::motion::toggle(
        ui.ctx(),
        id.with("exit"),
        !closing,
        tokens.duration_fast,
        crate::motion::Ease::Smooth,
    );
    if closing {
        child.disable();
    }
    child.multiply_opacity(shown);
    let (fill, border) = card_colors(content, &theme);
    let corner = rusty_theme::radius(tokens.radius);
    let mut focused = false;
    // `.ui-toast`: padding 10px 10px 10px 12px, 8 px gaps.
    let frame = egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, border))
        .corner_radius(corner)
        .shadow(rusty_theme::shadow(&theme))
        .inner_margin(Margin {
            left: 12,
            right: 10,
            top: 10,
            bottom: 10,
        });
    // `.ui-toast[data-entering] { animation: ref-toast-enter var(--ref-duration) ease-out }`:
    // from transparent, 12 px down (RC-TOAST-1.6).
    let drawn = crate::motion::entrance(
        &mut child,
        id.with("enter"),
        tokens.duration,
        vec2(0.0, 12.0),
        |child| {
            frame
                .show(child, |ui| {
                    let inner = ui.available_rect_before_wrap();
                    let icon = tokens.icon_size_lg;
                    // `.ui-toast`: align-items center on a row at least as tall as its small buttons.
                    // The text's height is known only once drawn, so the row uses the previous pass's.
                    let height_id = id.with("text-height");
                    let last: Option<f32> = ui.data(|data| data.get_temp(height_id));
                    let row = Size::Sm.control_height(tokens).max(last.unwrap_or(0.0));
                    let middle = inner.top() + row / 2.0;
                    let buttons_rect = Rect::from_min_max(
                        pos2(inner.left(), inner.top()),
                        pos2(inner.right(), inner.top() + row),
                    );
                    let mut buttons = ui.new_child(
                        UiBuilder::new()
                            .id_salt("buttons")
                            .max_rect(buttons_rect)
                            .layout(egui::Layout::right_to_left(egui::Align::Center)),
                    );
                    buttons.spacing_mut().item_spacing.x = 8.0;
                    let dismiss = buttons.add(
                        Button::icon(Glyph::XMark, strings::DISMISS)
                            .variant(Variant::Ghost)
                            .size(Size::Sm),
                    );
                    focused |= dismiss.has_focus();
                    if dismiss.clicked() && !closing {
                        queue.close(key);
                        response.dismissed.push(key);
                    }
                    if let Some(action) = &content.action {
                        let pressed = buttons.add(
                            Button::new(action.as_str())
                                .variant(Variant::Tertiary)
                                .size(Size::Sm),
                        );
                        focused |= pressed.has_focus();
                        if pressed.clicked() && !closing {
                            response.actions.push(key);
                            queue.close(key);
                        }
                    }
                    let buttons_width = buttons.min_rect().width();
                    let text_left = inner.left() + icon + 8.0;
                    let text_width = (inner.right() - buttons_width - 8.0 - text_left).max(60.0);
                    let top = last.map_or(0.0, |height| ((row - height) / 2.0).max(0.0));
                    let mut lines = ui.new_child(
                        UiBuilder::new()
                            .id_salt("text")
                            .max_rect(Rect::from_min_size(
                                pos2(text_left, inner.top() + top),
                                vec2(text_width, f32::INFINITY),
                            ))
                            .layout(egui::Layout::top_down(egui::Align::Min)),
                    );
                    text_lines(&mut lines, content, &theme);
                    let text = lines.min_rect();
                    if last.is_none_or(|last| (last - text.height()).abs() > 0.5) {
                        ui.data_mut(|data| data.insert_temp(height_id, text.height()));
                        ui.ctx().request_repaint();
                    }
                    let glyph_rect = Rect::from_center_size(
                        pos2(inner.left() + icon / 2.0, middle),
                        egui::Vec2::splat(icon),
                    );
                    if content.pending {
                        Spinner::new()
                            .size(icon)
                            .color(tokens.info.color())
                            .paint(ui, glyph_rect);
                    } else {
                        content.glyph().paint(
                            ui.painter(),
                            glyph_rect,
                            tone_color(content, &theme),
                        );
                    }
                    announce(ui, id, text, content);
                    let bottom = (inner.top() + row).max(text.bottom());
                    ui.advance_cursor_after_rect(Rect::from_min_max(
                        inner.min,
                        pos2(inner.right(), bottom),
                    ));
                })
                .response
        },
    );
    if focus_visible(&card) {
        crate::common::paint_focus_halo(ui.painter(), drawn.rect, corner, &theme);
    }
    (drawn.rect, focused)
}

/// The toast `id`'s content at `rect` as an atomic live region: polite for info and success,
/// assertive for warning and danger (RC-TOAST-2.2).
fn announce(ui: &Ui, id: Id, rect: Rect, content: &ToastContent) {
    let live = ui.interact(rect, id.with("content"), Sense::hover());
    let (role, politeness) = if content.is_urgent() {
        (Role::Alert, Live::Assertive)
    } else {
        (Role::Status, Live::Polite)
    };
    let name = match &content.description {
        Some(description) => format!("{} {description}", content.title),
        None => content.title.clone(),
    };
    info_labeled(&live, role, true, &name);
    crate::common::live_region(ui, live.id, role, politeness);
    if content.pending {
        accesskit_node(ui.ctx(), live.id, &mut egui::accesskit::Node::set_busy);
    }
}

/// The title and, under it, the description.
fn text_lines(ui: &mut Ui, content: &ToastContent, theme: &Theme) {
    let tokens = theme.tokens;
    ui.spacing_mut().item_spacing.y = 2.0;
    ui.add(
        egui::Label::new(
            egui::RichText::new(&content.title)
                .font(theme.font(tokens.font_size, Weight::Strong))
                .color(theme.text()),
        )
        .wrap(),
    );
    if let Some(description) = &content.description {
        ui.add(
            egui::Label::new(
                egui::RichText::new(description)
                    .font(theme.font(tokens.font_size_md, Weight::Regular))
                    .color(theme.muted()),
            )
            .wrap(),
        );
    }
}

/// Draws a queue's visible toasts in place, newest first, without the pile, the landmark or the
/// pausing of a region, for previews (RC-TOAST-2.3).
#[must_use = "show it with `.show(ui)`"]
pub struct ToastList<'q> {
    queue: &'q ToastQueue,
}

impl<'q> ToastList<'q> {
    /// A list for `queue`.
    pub fn new(queue: &'q ToastQueue) -> Self {
        Self { queue }
    }

    /// Draws the list at `ui`'s width, 8 px apart, and counts down the lifetimes.
    pub fn show(self, ui: &mut Ui) -> ToastRegionResponse {
        let theme = Theme::of(ui);
        let now = ui.input(|input| input.time);
        let exit = f64::from(theme.tokens.duration_fast);
        let keys = self.queue.tick(now, false, exit);
        let mut response = ToastRegionResponse::default();
        let width = ui.available_width();
        let base = ui.scope_id().with("rusty-components/toast-list");
        for key in keys {
            let Some((content, closing, _)) = self.queue.entry(key) else {
                continue;
            };
            let top = ui.cursor().min;
            let rect = Rect::from_min_size(top, vec2(width, 56.0));
            let (drawn, _) = draw_toast(
                ui,
                base,
                self.queue,
                key,
                &content,
                closing,
                rect,
                false,
                &mut response,
            );
            ui.allocate_rect(
                Rect::from_min_size(top, vec2(width, drawn.height())),
                Sense::hover(),
            );
            ui.add_space(8.0);
        }
        repaint_after_seconds(ui.ctx(), self.queue.next_change(now, false, exit));
        response
    }
}
