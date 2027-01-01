//! What several widgets share: tones, focus rings, overlay frames and text layout, and the
//! helpers in its modules: accessibility information compiled once ([`access`]), a builder's setters
//! ([`builder`]), chords in the platform's notation ([`chord`]), typed temporary
//! memory and a keyed memo ([`memory`]), the target of a file drop ([`file_drop`]), a field's
//! Enter and Escape ([`keys`]), its keys and caret around egui's text edit ([`typing`]), presses
//! ([`press`]), drags ([`drag`]), rows that move ([`reorder`]), painting above a layer ([`layer`]),
//! scrolling to what takes focus ([`reveal`]), bars that are one Tab stop ([`rove`]) and what
//! presses select ([`selection`]).

pub(crate) mod access;
pub(crate) mod auto_scroll;
pub(crate) mod builder;
pub(crate) mod chord;
pub(crate) mod drag;
pub(crate) mod drop_spot;
pub(crate) mod file_drop;
#[cfg(any(
    feature = "canvas",
    feature = "code",
    feature = "pdf",
    feature = "rich-text"
))]
pub(crate) mod hidden;
pub(crate) mod keys;
pub(crate) mod layer;
pub(crate) mod letters;
pub(crate) mod memory;
pub(crate) mod part;
pub(crate) mod press;
pub(crate) mod reorder;
pub(crate) mod reveal;
pub(crate) mod rove;
pub(crate) mod selection;
pub(crate) mod sort;
pub(crate) mod text_edit;
pub(crate) mod touch;
pub(crate) mod typing;
#[cfg(all(
    target_arch = "wasm32",
    any(feature = "conversation", feature = "picture-loader")
))]
pub(crate) mod web_picture;

use self::access::accesskit_node;
pub(crate) use self::builder::{forward_setters, set_field, setters};
pub(crate) use self::reveal::{
    focus_by_key, focus_in_place, focused_in_place, reveal_focus, reveal_focus_at,
};
use std::sync::Arc;

use egui::{
    Color32, CornerRadius, FocusDirection, FontId, Frame, Galley, Margin, Painter, Pos2, Rect,
    Response, RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetText,
};
use rusty_theme::Theme;

/// Draws the next frame after `seconds`, or lets it be when that is longer than a `Duration` holds
/// (a delay of "never").
pub(crate) fn repaint_after_seconds(ctx: &egui::Context, seconds: f64) {
    if let Ok(wait) = std::time::Duration::try_from_secs_f64(seconds.max(0.0)) {
        ctx.request_repaint_after(wait);
    }
}

/// How a control that presses takes the pointer: Tab reaches it while it is `enabled`; a disabled one
/// only shows the pointer, and takes no focus.
pub(crate) fn click_sense(enabled: bool) -> Sense {
    if enabled {
        Sense::click()
    } else {
        Sense::hover()
    }
}

/// The number `value` hashes to, the same for as long as the program runs.
#[cfg(any(feature = "conversation", feature = "canvas"))]
pub(crate) fn hash_of(value: impl std::hash::Hash) -> u64 {
    use std::hash::Hasher as _;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

/// How an item of a group that is one Tab stop takes the pointer: every item presses, and Tab
/// reaches only the one that `is_stop`.
pub(crate) fn stop_sense(is_stop: bool) -> Sense {
    if is_stop {
        Sense::click()
    } else {
        Sense::CLICK
    }
}

/// [`stop_sense`] of an item that may be disabled, which only shows the pointer.
pub(crate) fn item_sense(enabled: bool, is_stop: bool) -> Sense {
    if enabled {
        stop_sense(is_stop)
    } else {
        Sense::hover()
    }
}

/// How a mark or an area that presses for a control beside it takes the pointer: Tab never reaches
/// it, `enabled` or not.
pub(crate) fn mark_sense(enabled: bool) -> Sense {
    if enabled {
        Sense::CLICK
    } else {
        Sense::hover()
    }
}

/// `zoom` in percent where it can be drawn, finite and above 0, else 100.
pub(crate) fn zoom_or_fit(zoom: f64) -> f64 {
    if zoom.is_finite() && zoom > 0.0 {
        zoom
    } else {
        100.0
    }
}

/// The tone of a badge or menu item (`data-tone` in ui-components).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub enum Tone {
    /// Muted, the default.
    #[default]
    Neutral,
    /// `--ref-info`.
    Info,
    /// `--ref-success`.
    Success,
    /// `--ref-warning`, filled with the bright `--ref-warning-fill`.
    Warning,
    /// `--ref-danger`.
    Danger,
}

impl Tone {
    /// Every tone.
    pub const ALL: [Self; 5] = [
        Self::Neutral,
        Self::Info,
        Self::Success,
        Self::Warning,
        Self::Danger,
    ];

    /// The tone's color for text, borders and marks on the canvas (`--ref-tone`).
    pub fn color(self, theme: &Theme) -> Color32 {
        let tokens = theme.tokens;
        match self {
            Self::Neutral => theme.muted(),
            Self::Info => tokens.info.color(),
            Self::Success => tokens.success.color(),
            Self::Warning => tokens.warning.color(),
            Self::Danger => tokens.danger.color(),
        }
    }

    /// What the tone fills with (`--ref-tone-fill`): the tone, but warning's bright gold.
    pub fn fill(self, theme: &Theme) -> Color32 {
        match self {
            Self::Warning => theme.tokens.warning_fill.color(),
            Self::Neutral | Self::Info | Self::Success | Self::Danger => self.color(theme),
        }
    }

    /// Text on the tone's fill (`--ref-on-tone-fill`).
    pub fn on_fill(self, theme: &Theme) -> Color32 {
        match self {
            Self::Warning => theme.tokens.on_warning_fill.color(),
            Self::Neutral | Self::Info | Self::Success | Self::Danger => theme.canvas(),
        }
    }

    /// The tone's name, as labs print it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Neutral => "neutral",
            Self::Info => "info",
            Self::Success => "success",
            Self::Warning => "warning",
            Self::Danger => "danger",
        }
    }
}

/// Whether a part of `size` at the cursor shows, or is within about three rows of the view: a
/// windowed list whose rows differ in height draws only these, so Tab reaches the next row.
pub(crate) fn near_view(ui: &Ui, size: Vec2) -> bool {
    /// Three rows of a list.
    const NEAR: f32 = 96.0;
    ui.is_rect_visible(Rect::from_min_size(ui.cursor().min, size).expand(NEAR))
}

/// Whether the widget has keyboard focus that the keyboard moved there, the egui reading of
/// CSS `:focus-visible`: a click focuses without a ring (RC-FOCUS-1.1).
pub fn focus_visible(response: &Response) -> bool {
    reveal_focus(response);
    response
        .focused_via()
        .is_some_and(|direction| direction != FocusDirection::None)
        || reveal::keyed(response)
}

/// Takes focus from the text edit of a field whose text commits when focus leaves it, as soon as
/// the pointer is pressed outside `own`, the field with its buttons (RC-FIELD-6.4). egui itself
/// waits for the release, which is also when a click lands: a list drawn before the field has then
/// already shown another record, and the draft would be committed to that one. Call it after the
/// text edit and before asking whether focus left. A press on a floating layer over the field (its
/// own menu or list) keeps focus.
pub(crate) fn leave_on_press(response: &Response, own: Rect) {
    if response.has_focus() && pressed_elsewhere(&response.ctx, response.layer_id, own) {
        response.surrender_focus();
    }
}

/// [`leave_on_press`] for a field of several controls, any of which may have focus; `focused` says
/// one has. Returns whether focus left.
pub(crate) fn group_left_on_press(ui: &Ui, focused: bool, own: Rect) -> bool {
    let leaves = focused && pressed_elsewhere(ui.ctx(), ui.layer_id(), own);
    if leaves {
        ui.memory_mut(|memory| {
            if let Some(id) = memory.focused() {
                memory.surrender_focus(id);
            }
        });
    }
    leaves
}

/// Whether the pointer was pressed outside `own`, a field on `layer`, and not on a floating layer
/// over it.
fn pressed_elsewhere(ctx: &egui::Context, own_layer: egui::LayerId, own: Rect) -> bool {
    press::pressed_at(ctx).is_some_and(|pos| {
        match ctx
            .layer_id_at(pos)
            .filter(|_| !layer::on_top(ctx, own_layer, pos))
        {
            Some(other) => other.order < egui::Order::Foreground,
            None => !own.contains(layer::in_layer(ctx, own_layer, pos)),
        }
    })
}

/// Whether focus that was on the widget `lost`, no longer drawn, may be placed anew: the window has
/// the keyboard and nothing else took focus.
pub(crate) fn focus_is_free(ui: &Ui, lost: egui::Id) -> bool {
    ui.input(|input| input.focused)
        && ui.memory(|memory| memory.focused().is_none_or(|focused| focused == lost))
}

/// `--ref-focus-halo`: a ring outside the widget, clear of it by a gap in the page's color, or a
/// control filled with the accent would only look larger (RC-FOCUS-1.2).
pub fn paint_focus_halo(painter: &Painter, rect: Rect, corner: CornerRadius, theme: &Theme) {
    let grow = |amount: f32| {
        let add = amount.round() as u8;
        CornerRadius {
            nw: corner.nw.saturating_add(add),
            ne: corner.ne.saturating_add(add),
            sw: corner.sw.saturating_add(add),
            se: corner.se.saturating_add(add),
        }
    };
    match theme.flavor {
        rusty_theme::Flavor::Reference => {
            for (reach, color) in [(2.0, theme.canvas()), (4.0, theme.focus())] {
                painter.rect_stroke(
                    rect.expand(reach),
                    grow(reach),
                    Stroke::new(2.0, color),
                    StrokeKind::Inside,
                );
            }
        }
        rusty_theme::Flavor::Shadcn => {
            painter.rect_stroke(
                rect.expand(3.0),
                grow(3.0),
                Stroke::new(2.0, theme.focus().gamma_multiply(0.45)),
                StrokeKind::Inside,
            );
            painter.rect_stroke(
                rect.expand(1.0),
                grow(1.0),
                Stroke::new(1.0, theme.focus()),
                StrokeKind::Inside,
            );
        }
    }
}

/// The painter for what lies on a disabled control's own fill: [`Theme::disabled_on`] has dimmed it
/// already, and egui's fade of a disabled `Ui` would make it see-through.
pub(crate) fn mark_painter(ui: &Ui) -> Painter {
    let mut painter = ui.painter().clone();
    let faded = ui.visuals().disabled_alpha();
    if !ui.is_enabled() && faded > 0.0 {
        painter.set_opacity(ui.opacity() / faded);
    }
    painter
}

/// `--ref-focus-inset`: a ring inside the widget, for rows that fill their container.
pub fn paint_focus_inset(painter: &Painter, rect: Rect, corner: CornerRadius, theme: &Theme) {
    painter.rect_stroke(
        rect,
        corner,
        Stroke::new(2.0, theme.focus()),
        StrokeKind::Inside,
    );
}

/// The frame of a menu, list box or popover: raised, bordered, shadowed (RC-MENU-1.1).
pub fn overlay_frame(theme: &Theme) -> Frame {
    raised_frame(
        theme,
        rusty_theme::radius(theme.tokens.radius),
        Margin::same(4),
    )
}

/// A child in `rect` whose parts stand under one another from its top left.
pub(crate) fn column_in(rect: Rect) -> egui::UiBuilder {
    egui::UiBuilder::new()
        .max_rect(rect)
        .layout(egui::Layout::top_down(egui::Align::Min))
}

/// A child in `rect` whose parts stand in a row, centred up and down.
pub(crate) fn row_in(rect: Rect) -> egui::UiBuilder {
    egui::UiBuilder::new()
        .max_rect(rect)
        .layout(egui::Layout::left_to_right(egui::Align::Center))
}

/// A raised surface: `--ref-raised` fill, a 1 px `--ref-border`, `corner` and the token shadow,
/// `padding` inside (menus, popovers, tooltips, toasts and toolbars differ only in these two).
pub(crate) fn raised_frame(theme: &Theme, corner: CornerRadius, padding: Margin) -> Frame {
    Frame::new()
        .fill(theme.raised())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(corner)
        .shadow(rusty_theme::shadow(theme))
        .inner_margin(padding)
}

/// `area`, the vertical scroll area of a collection that is at most `most` high, sized inside a page
/// that scrolls: there no box bounds it, so it takes its own height up to what shows of the page,
/// wherever on the page it starts. egui gives it what is left of the page's first screen, and 64 px
/// further down. In a box with a height of its own it stays within that one.
pub(crate) fn sized_in_page(ui: &Ui, area: ScrollArea, most: f32) -> ScrollArea {
    let mut inner = ui.stack();
    // Each `Ui` ends where the one around it does, within the frames between them, or at its own
    // top once that lies past the end.
    while inner.kind() != Some(egui::UiKind::ScrollArea) {
        let Some(outer) = inner.parent.as_ref().filter(|_| !inner.is_area_ui()) else {
            return area;
        };
        let end = outer.max_rect.bottom() - inner.frame().total_margin().bottom;
        if (inner.max_rect.bottom() - end.max(inner.max_rect.top())).abs() > 1.0 {
            return area;
        }
        inner = outer;
    }
    area.min_scrolled_height(ui.clip_rect().height().min(most))
}

/// The height of a line in an egui text edit: the font's row and the style's extra line spacing
/// (`Theme::leading`). A box that centres its text edit measures with it, or the text sits low.
pub(crate) fn edit_line(ui: &Ui, font: &FontId) -> f32 {
    ui.fonts_mut(|fonts| fonts.row_height(font)) + ui.spacing().extra_text_line_spacing
}

/// The placeholder of a text edit in `font`, on the line its typed text will take: egui gives the
/// style's extra line spacing to typed text only (RC-TEXT-FIELD-1.5).
pub(crate) fn placeholder(
    ui: &Ui,
    text: impl Into<String>,
    font: &FontId,
    color: Color32,
) -> RichText {
    RichText::new(text)
        .font(font.clone())
        .line_height(Some(edit_line(ui, font)))
        .color(color)
}

/// The most of `text` from its start that holds at most `limit` characters without cutting a
/// letter from its marks or an emoji in two.
#[cfg(feature = "conversation")]
pub(crate) fn whole_prefix(text: &str, limit: usize) -> &str {
    use unicode_segmentation::UnicodeSegmentation as _;

    let mut count = 0;
    let mut end = 0;
    for (start, cluster) in text.grapheme_indices(true) {
        count += cluster.chars().count();
        if count > limit {
            break;
        }
        end = start + cluster.len();
    }
    part::str_part(text, ..end)
}

/// The one of `ink` and `other` that contrasts more with `ground`, by the WCAG contrast ratio;
/// `ink` when they are even.
#[cfg(any(feature = "data-views", feature = "math"))]
pub(crate) fn better_ink(ground: Color32, ink: Color32, other: Color32) -> Color32 {
    fn luminance(color: Color32) -> f32 {
        let color = egui::Rgba::from(color);
        0.2126 * color.r() + 0.7152 * color.g() + 0.0722 * color.b()
    }
    let contrast = |ink: Color32| {
        let (one, two) = (luminance(ink), luminance(ground));
        (one.max(two) + 0.05) / (one.min(two) + 0.05)
    };
    if contrast(other) > contrast(ink) {
        other
    } else {
        ink
    }
}

/// The closed outline of `rect` with the corners `corner`, for a dashed border.
pub(crate) fn rect_outline(rect: Rect, corner: CornerRadius) -> Vec<egui::Pos2> {
    let mut points = Vec::new();
    egui::epaint::tessellator::path::rounded_rectangle(
        &mut points,
        egui::epaint::RoundedRect::new(rect, corner),
    );
    points.extend(points.first().copied());
    points
}

/// The outline of `rect` dashed all the way round, along the corners `corner` of what it frames.
pub(crate) fn dashed_rect(
    rect: Rect,
    corner: CornerRadius,
    stroke: Stroke,
    dash: f32,
    gap: f32,
) -> Vec<egui::Shape> {
    egui::Shape::dashed_line(&rect_outline(rect, corner), stroke, dash, gap)
}

/// `border-style: dashed` along a pill whose stroke's middle is `rect`, a circle where it is
/// square: dashes about 3 pixels long
/// and as far apart, a whole number of them all the way round, each one bent line.
pub(crate) fn dashed_pill(rect: Rect, stroke: Stroke) -> Vec<egui::Shape> {
    // Short enough that a piece of the smallest arc looks round.
    const PIECE: f32 = 0.5;
    let radius = rect.height() / 2.0;
    let straight = (rect.width() - rect.height()).max(0.0);
    let arc = std::f32::consts::PI * radius;
    let length = 2.0 * (straight + arc);
    // The point `at` pixels clockwise from the left end of the top edge.
    let point = |at: f32| {
        let (half, side) = if at < straight + arc {
            (at, 1.0)
        } else {
            (at - straight - arc, -1.0)
        };
        let offset = if half < straight {
            egui::vec2(half - straight / 2.0, -radius)
        } else {
            let (sin, cos) = ((half - straight) / radius).sin_cos();
            egui::vec2(straight / 2.0 + radius * sin, -radius * cos)
        };
        rect.center() + side * offset
    };
    let count = (length / 6.0).round().max(1.0);
    let dash = length / count / 2.0;
    let pieces = (dash / PIECE).ceil().max(1.0);
    (0..count as usize)
        .map(|index| {
            let start = index as f32 * dash * 2.0;
            let points = (0..=pieces as usize)
                .map(|piece| point(start + dash * piece as f32 / pieces))
                .collect();
            egui::Shape::line(points, stroke)
        })
        .collect()
}

/// A dashed line along `path`, as [`egui::Shape::dashed_line`] draws it, with only the dashes near
/// `clip`: a line as long as a year axis, or one that leaves a zoomed plot far behind, would
/// otherwise make millions of them. They stand where they would on the whole path.
#[cfg(any(feature = "data-views", feature = "charts"))]
pub(crate) fn dashed_line(
    clip: Rect,
    path: &[egui::Pos2],
    stroke: Stroke,
    dash: f32,
    gap: f32,
) -> Vec<egui::Shape> {
    let near = clip.expand(stroke.width.max(dash + gap));
    let (dash, period) = (f64::from(dash), f64::from(dash + gap));
    // Points far off lose their pixels in `f32`.
    let wide = |at: egui::Pos2| [f64::from(at.x), f64::from(at.y)];
    let mut shapes = Vec::new();
    let mut walked = 0.0;
    for &[from, to] in path.array_windows() {
        let (start, end) = (wide(from), wide(to));
        let by = [end[0] - start[0], end[1] - start[1]];
        let length = by[0].hypot(by[1]);
        if !(length > 0.0 && length.is_finite()) {
            continue;
        }
        if let Some((enter, leave)) = crossing(near, start, by) {
            let place = |along: f64| {
                let part = ((along - walked) / length).clamp(0.0, 1.0);
                egui::pos2(
                    (start[0] + by[0] * part) as f32,
                    (start[1] + by[1] * part) as f32,
                )
            };
            let first = ((walked + enter * length) / period).floor();
            let last = ((walked + leave * length) / period).floor();
            for step in 0..=(last - first) as usize {
                let dash_start = (first + step as f64) * period;
                let (low, high) = (
                    dash_start.max(walked),
                    (dash_start + dash).min(walked + length),
                );
                if high > low {
                    shapes.push(egui::Shape::line_segment([place(low), place(high)], stroke));
                }
            }
        }
        walked += length;
    }
    shapes
}

/// The part of the segment from `start` along `by` inside `area`, as shares of its length.
#[cfg(any(feature = "data-views", feature = "charts"))]
fn crossing(area: Rect, start: [f64; 2], by: [f64; 2]) -> Option<(f64, f64)> {
    let sides = [area.x_range(), area.y_range()];
    let (mut enter, mut leave) = (0.0_f64, 1.0_f64);
    for ((start, by), side) in start.into_iter().zip(by).zip(sides) {
        let (low, high) = (f64::from(side.min) - start, f64::from(side.max) - start);
        if by == 0.0 {
            if low > 0.0 || high < 0.0 {
                return None;
            }
        } else {
            let (one, two) = (low / by, high / by);
            enter = enter.max(one.min(two));
            leave = leave.min(one.max(two));
        }
    }
    (enter <= leave).then_some((enter, leave))
}

/// Whether the drag on `response` ended this pass by letting go. egui also ends a drag on Escape
/// and reports it as a stop; that one is abandoned, so whatever commits on a stop asks this.
pub(crate) fn drag_dropped(response: &Response) -> bool {
    response.drag_stopped() && response.enabled() && !drag_abandoned(&response.ctx)
}

/// Takes an Escape pressed this pass for what the widget had under way, so that an overlay around
/// it does not close on it too (RC-OVERLAY-2.1). Ask it last: it takes the key.
pub(crate) fn take_escape_key(ui: &Ui) -> bool {
    ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
}

/// Whether Escape was pressed this pass, which abandons a drag that runs.
pub(crate) fn drag_abandoned(ctx: &egui::Context) -> bool {
    ctx.input(|input| input.key_pressed(egui::Key::Escape))
}

/// Trailing controls laid out by the width they took last frame, so the content before them can
/// be sized first and the reading and tab order stay start to end. The width lives under the
/// row's key; a change of more than half a pixel is stored and asks for another layout.
#[derive(Clone, Copy, Debug)]
#[cfg(feature = "conversation")]
pub(crate) struct Trail {
    key: egui::Id,
    /// The width the controls took last frame, 0 when there were none.
    pub(crate) width: f32,
}

#[cfg(feature = "conversation")]
impl Trail {
    /// The trail of `key` with the width it measured last frame.
    pub(crate) fn remembered(ctx: &egui::Context, key: egui::Id) -> Self {
        Self {
            key,
            width: memory::load(ctx, key).unwrap_or(0.0),
        }
    }

    /// Draws the controls left to right in `rect`, centred across it, `gap` apart, measures them
    /// and remembers the width for the next frame. Returns what `draw` returned.
    #[expect(
        clippy::expect_used,
        reason = "the trail calls its draw closure exactly once"
    )]
    pub(crate) fn show<R>(
        self,
        ui: &mut Ui,
        rect: Rect,
        gap: f32,
        draw: impl FnOnce(&mut Ui) -> R,
    ) -> R {
        let mut draw = Some(draw);
        let mut inner = None;
        self.show_dyn(ui, rect, gap, &mut |ui| {
            inner = draw.take().map(|draw| draw(ui));
        });
        inner.expect("the trail draws its controls once")
    }

    fn show_dyn(self, ui: &mut Ui, rect: Rect, gap: f32, draw: &mut dyn FnMut(&mut Ui)) {
        let mut trail = ui.new_child(crate::common::row_in(rect).id_salt(self.key));
        trail.spacing_mut().item_spacing.x = gap;
        draw(&mut trail);
        let used = trail.min_rect().width();
        let measured = if used > 0.5 { used } else { 0.0 };
        keep_size(ui, self.key, self.width, measured, "trailing controls");
    }
}

/// An empty text to keep beside laid-out text that outlives its frame, its address in that text's
/// key: egui hands back the same one until it drops what it laid out (when the font atlas fills or
/// the fonts change), which leaves kept galleys pointing at nothing. It rasterizes no glyph.
pub(crate) fn atlas_probe(ui: &Ui) -> Arc<Galley> {
    ui.fonts_mut(|fonts| {
        fonts.layout_no_wrap(String::new(), FontId::default(), egui::Color32::PLACEHOLDER)
    })
}

/// Lays out one line of text without wrapping; paint it with the widget's text color as the
/// fallback, which a `RichText` color overrides.
pub fn galley(ui: &Ui, text: impl Into<WidgetText>, font: FontId) -> Arc<Galley> {
    text.into().into_galley(
        ui,
        Some(egui::TextWrapMode::Extend),
        f32::INFINITY,
        egui::FontSelection::FontId(font),
    )
}

/// Makes the node of `id` a live region: `role` (status or alert) read `live` and whole.
pub(crate) fn live_region(
    ui: &Ui,
    id: egui::Id,
    role: egui::accesskit::Role,
    live: egui::accesskit::Live,
) {
    accesskit_node(ui.ctx(), id, &mut |node| {
        node.set_role(role);
        node.set_live(live);
        node.set_live_atomic();
    });
}

/// The heights and the trailing width `row_with_trail` measured last frame.
#[derive(Clone, Copy, Debug, Default)]
struct RowMemory {
    height: f32,
    main: f32,
    trail: f32,
}

/// A row like CSS `display: flex`: `lead` pixels left free at the start (for a glyph the caller
/// paints), then `main` in a column taking the width the trailing part leaves, then `trail` left
/// to right, `gap` apart, all aligned on the row by `cross` (`align-items`). The trailing width
/// and the heights come from last frame, so widgets keep their reading and tab order.
pub(crate) fn row_with_trail(
    ui: &mut Ui,
    id: egui::Id,
    cross: egui::Align,
    lead: f32,
    gap: f32,
    main: impl FnOnce(&mut Ui),
    trail: impl FnOnce(&mut Ui),
) -> Rect {
    let (mut main, mut trail) = (Some(main), Some(trail));
    row_with_trail_dyn(
        ui,
        id,
        (cross, lead, gap),
        &mut |ui| {
            if let Some(main) = main.take() {
                main(ui);
            }
        },
        &mut |ui| {
            if let Some(trail) = trail.take() {
                trail(ui);
            }
        },
    )
}

/// [`row_with_trail`]'s body, compiled once.
fn row_with_trail_dyn(
    ui: &mut Ui,
    id: egui::Id,
    (cross, lead, gap): (egui::Align, f32, f32),
    main: &mut dyn FnMut(&mut Ui),
    trail: &mut dyn FnMut(&mut Ui),
) -> Rect {
    let known: Option<RowMemory> = memory::load(ui.ctx(), id);
    let memory = known.unwrap_or_default();
    let width = ui.available_width();
    let lead_room = if lead > 0.0 { lead + gap } else { 0.0 };
    let trail_room = if memory.trail > 0.0 {
        memory.trail + gap
    } else {
        0.0
    };
    let main_width = (width - lead_room - trail_room).max(0.0);
    let layout = egui::Layout::left_to_right(cross);
    let row = ui.allocate_ui_with_layout(egui::vec2(width, memory.height), layout, |ui| {
        ui.spacing_mut().item_spacing.x = gap;
        let origin = ui.cursor().min;
        let free = (memory.height - memory.main).max(0.0);
        let top = origin.y
            + match cross {
                egui::Align::Min => 0.0,
                egui::Align::Center => free / 2.0,
                egui::Align::Max => free,
            };
        let main_rect = Rect::from_min_size(
            egui::pos2(origin.x + lead_room, top),
            egui::vec2(main_width, f32::INFINITY),
        );
        let column = ui.scope_builder(crate::common::column_in(main_rect), |ui| {
            ui.set_width(main_width);
            main(ui);
        });
        let main_height = column.response.rect.height();
        let start = ui.cursor().min.x;
        let before = ui.min_rect().max.x;
        trail(ui);
        let end = ui.min_rect().max.x;
        let trail_width = if end > before + 0.5 { end - start } else { 0.0 };
        (main_height, trail_width)
    });
    let (main_height, trail_width) = row.inner;
    let rect = row.response.rect;
    let next = RowMemory {
        height: rect.height().max(main_height),
        main: main_height,
        trail: trail_width,
    };
    let changed = (next.height - memory.height).abs() > 0.5
        || (next.main - memory.main).abs() > 0.5
        || (next.trail - memory.trail).abs() > 0.5;
    if changed {
        memory::store(ui.ctx(), id, next);
        lay_out_again(ui.ctx(), known.is_none(), "a row's trailing part measured");
    }
    rect
}

/// Shows a thin bar while content overflows, not only under the pointer, for a part that may end
/// at a whole row, where nothing else tells that it goes on.
pub(crate) fn keep_bars_shown(scroll: &mut egui::style::ScrollStyle) {
    scroll.floating_width = 4.0;
    scroll.dormant_handle_opacity = 0.5;
}

/// Asks for another layout by a size measured this frame. With no size known before (`first`) the
/// frame is laid out again before it shows, so nothing appears in a wrong place; a size that
/// changed takes effect in the next frame, which keeps a resize to one layout a frame
/// (RC-LAYOUT-4.1).
pub(crate) fn lay_out_again(ctx: &egui::Context, first: bool, reason: &'static str) {
    if first {
        ctx.request_discard(reason);
    }
    // egui lays a frame out twice at most, so a size first known in the last pass waits a frame.
    if !first || !ctx.will_discard() {
        ctx.request_repaint();
    }
}

/// Keeps the size `now` a part measured under `id`, where it was laid out by `laid`, and asks for
/// another layout when they differ.
pub(crate) fn keep_size(ui: &Ui, id: egui::Id, laid: f32, now: f32, reason: &'static str) {
    if (now - laid).abs() > 0.5 {
        let first = memory::load::<f32>(ui.ctx(), id).is_none();
        memory::store(ui.ctx(), id, now);
        lay_out_again(ui.ctx(), first, reason);
    }
}

/// The trailing width a [`row_with_trail`] of `id` measured last frame.
pub(crate) fn remembered_trail(ui: &Ui, id: egui::Id) -> f32 {
    memory::load::<RowMemory>(ui.ctx(), id).map_or(0.0, |memory| memory.trail)
}

/// Keeps the trailing width of a [`row_with_trail`] of `id` whose caller stacks the parts in a
/// narrow room, so that it puts them side by side again once they fit.
pub(crate) fn remember_trail(ui: &Ui, id: egui::Id, trail: f32) {
    let memory: RowMemory = memory::load(ui.ctx(), id).unwrap_or_default();
    if (memory.trail - trail).abs() > 0.5 {
        memory::store(ui.ctx(), id, RowMemory { trail, ..memory });
        ui.ctx().request_repaint();
    }
}

/// The marker of a list item `level` lists deep, counted from 0: a disc, a circle, then squares, as
/// a browser's `list-style`. No interface font has a glyph for all three. `radius` is the round
/// ones' and `side` the square's.
#[cfg(any(feature = "compare", feature = "conversation", feature = "rich-text"))]
pub(crate) fn list_bullet(
    center: egui::Pos2,
    (radius, side): (f32, f32),
    level: usize,
    color: egui::Color32,
) -> egui::Shape {
    match level {
        0 => egui::Shape::circle_filled(center, radius, color),
        // egui strokes a circle outside the radius it is given.
        1 => egui::Shape::circle_stroke(center, radius - 1.0, Stroke::new(1.0, color)),
        _ => egui::Shape::rect_filled(
            Rect::from_center_size(center, Vec2::splat(side)),
            egui::CornerRadius::ZERO,
            color,
        ),
    }
}

/// Runs `add` where it can lay its parts out from its top left corner, `ui.cursor().min`. That is
/// the next place only in a layout that runs to the right or down: in one that runs to the left or
/// up the corner is infinitely far away. There `add` gets a `Ui` of its own, with the room the
/// layout has left, placed by the size `add` took the pass before: next to the widget before it,
/// aligned across as the layout asks (RC-LAYOUT-3.1). Every widget that reads its corner from the
/// cursor starts with this.
#[expect(clippy::expect_used, reason = "the widget is laid out exactly once")]
pub(crate) fn upright<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    erased(add, |add| upright_dyn(ui, add)).expect("the widget is laid out once")
}

/// Hands `run` the one-shot `content` as a `dyn` closure without its result, and gives the result
/// back: `run`'s body is compiled once, not again for each content. `None` when `run` does not call it.
pub(crate) fn erased<R>(
    content: impl FnOnce(&mut Ui) -> R,
    run: impl FnOnce(&mut dyn FnMut(&mut Ui)),
) -> Option<R> {
    let (mut content, mut inner) = (Some(content), None);
    run(&mut |ui| inner = content.take().map(|content| content(ui)));
    inner
}

/// What `show` answers for `content` that it draws through a closure without its result.
#[expect(
    clippy::expect_used,
    reason = "a layout draws its content exactly once"
)]
pub(crate) fn with_response<R>(
    content: impl FnOnce(&mut Ui) -> R,
    show: impl FnOnce(&mut dyn FnMut(&mut Ui)) -> egui::Response,
) -> egui::InnerResponse<R> {
    let mut response = None;
    let inner = erased(content, |content| response = Some(show(content)));
    let drawn = inner.zip(response);
    let (inner, response) = drawn.expect("the layout draws its content once");
    egui::InnerResponse { inner, response }
}

/// [`upright`]'s body, compiled once.
fn upright_dyn(ui: &mut Ui, add: &mut dyn FnMut(&mut Ui)) {
    if ui.cursor().min.is_finite() {
        return add(ui);
    }
    let key = ui
        .unique_id()
        .with(("rusty-components/upright", ui.next_auto_id()));
    let last: Option<Vec2> = memory::load(ui.ctx(), key);
    let builder = crate::common::column_in(upright_rect(ui, last));
    let size = ui.scope_builder(builder, add).response.rect.size();
    if last.is_none_or(|last| (last - size).abs().max_elem() > 0.5) {
        memory::store(ui.ctx(), key, size);
        let reason = "a widget in a layout from the end";
        lay_out_again(ui.ctx(), last.is_none(), reason);
    }
}

/// The room left in a layout that runs left or up, moved so that a widget of `size` at its top left
/// corner stands where the layout puts the next widget.
fn upright_rect(ui: &Ui, size: Option<egui::Vec2>) -> Rect {
    let room = ui.available_rect_before_wrap();
    let Some(size) = size else {
        return room;
    };
    let layout = ui.layout();
    let (across, down) = match layout.main_dir() {
        egui::Direction::RightToLeft => (egui::Align::Max, layout.vertical_align()),
        egui::Direction::BottomUp => (layout.horizontal_align(), egui::Align::Max),
        egui::Direction::LeftToRight | egui::Direction::TopDown => return room,
    };
    let shift = |align: egui::Align, free: f32| {
        let part = match align {
            egui::Align::Min => 0.0,
            egui::Align::Center => 0.5,
            egui::Align::Max => 1.0,
        };
        if free.is_finite() {
            part * free.max(0.0)
        } else {
            0.0
        }
    };
    let free = room.size() - size;
    room.translate(egui::vec2(shift(across, free.x), shift(down, free.y)))
}

/// A circle `radius` wide with its edge inside, as a CSS border box draws it: egui strokes a circle
/// outside the radius it is given.
pub(crate) fn paint_ring(
    painter: &Painter,
    center: Pos2,
    radius: f32,
    fill: Color32,
    edge: Stroke,
) {
    painter.circle(center, (radius - edge.width).max(0.5), fill, edge);
}

/// A left-to-right row as [`line_row`] lays it out (`height` tall at least, growing with its
/// content), but built from `builder`, so the row can carry a role, a name or a live region.
pub(crate) fn row_scope<R>(
    ui: &mut Ui,
    builder: egui::UiBuilder,
    (height, align): (f32, egui::Align),
    content: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    upright(ui, |ui| {
        let rect = Rect::from_min_size(ui.cursor().min, egui::vec2(ui.available_width(), height));
        let builder = builder
            .max_rect(rect)
            .layout(egui::Layout::left_to_right(align));
        access::scope(ui, builder, content)
    })
}

/// `ui.horizontal`, but `height` tall at least: egui's own starts as tall as a medium control,
/// whatever smaller things stand in it.
pub(crate) fn line_row<R>(
    ui: &mut Ui,
    height: f32,
    content: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    let control = std::mem::replace(&mut ui.spacing_mut().interact_size.y, height);
    let shown = ui.horizontal(|ui| {
        ui.spacing_mut().interact_size.y = control;
        content(ui)
    });
    ui.spacing_mut().interact_size.y = control;
    shown
}

/// Goes to the next line of a wrapping row that has no room left for a block `width` wide. Call it
/// on the row's own `Ui`: a child's cannot move it.
pub(crate) fn wrap_for(ui: &mut Ui, width: f32) {
    let layout = ui.layout();
    if layout.main_dir() == egui::Direction::LeftToRight
        && layout.main_wrap()
        && ui.available_size_before_wrap().x < width
        && ui.cursor().min.x > ui.max_rect().min.x + 0.5
    {
        ui.end_row();
    }
}

/// `ui.add_enabled_ui`, but in a disabled `Ui` it dims nothing a second time (RC-THEME-2.5).
pub(crate) fn enabled_ui<R>(
    ui: &mut Ui,
    enabled: bool,
    content: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    let disables = !enabled && ui.is_enabled();
    ui.add_enabled_ui(!disables, content)
}

/// Sets how strong egui paints a disabled `ui`, from now on: at `alpha` in place of the opacity
/// `Ui::disable` gave it.
fn set_dim(ui: &mut Ui, alpha: f32) {
    let old = ui.visuals().disabled_alpha();
    if !ui.is_enabled() && old > 0.0 {
        ui.set_opacity(ui.opacity() / old * alpha);
    }
    ui.visuals_mut().disabled_alpha = alpha;
}

/// Takes egui's fade off a disabled `ui`: what it holds draws its own disabled look, a text
/// control the inactive fill and muted text, a button or a check box its colors dimmed
/// (RC-FIELD-1.13).
pub(crate) fn undim(ui: &mut Ui) {
    set_dim(ui, 1.0);
}

/// Draws a text control, which while disabled keeps its frame and its muted text at full strength
/// (`labs/reference/base.css`); the shadcn stylesheets of an input, a select and a combobox fade
/// it as a whole instead (`opacity: 0.5`, RC-FIELD-2.1).
pub(crate) fn text_control<R>(ui: &mut Ui, enabled: bool, content: impl FnOnce(&mut Ui) -> R) -> R {
    if enabled && ui.is_enabled() {
        return content(ui);
    }
    let theme = Theme::of(ui);
    let alpha = match theme.flavor {
        rusty_theme::Flavor::Reference => 1.0,
        rusty_theme::Flavor::Shadcn => theme.tokens.disabled_opacity,
    };
    undimmed(ui, |ui| {
        if ui.is_enabled() {
            ui.multiply_opacity(alpha);
        } else {
            set_dim(ui, alpha);
        }
        content(ui)
    })
}

/// Draws `content` with egui's fade [taken off](undim) `ui`, and puts the fade back after it.
pub(crate) fn undimmed<R>(ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> R {
    let kept = (ui.opacity(), ui.visuals().disabled_alpha());
    undim(ui);
    let out = content(ui);
    ui.set_opacity(kept.0);
    ui.visuals_mut().disabled_alpha = kept.1;
    out
}

/// The text color of a [`text_control`]: muted while disabled, but the text's own where the shadcn
/// stylesheet fades the control (`color: inherit`).
pub(crate) fn control_ink(theme: &Theme, enabled: bool) -> egui::Color32 {
    match theme.flavor {
        rusty_theme::Flavor::Reference if !enabled => theme.muted(),
        rusty_theme::Flavor::Reference | rusty_theme::Flavor::Shadcn => theme.text(),
    }
}

/// Draws `content` top down in a block at most `width` wide. In a row or a grid cell the block
/// starts at the top of the row, where egui would start it at the row's middle and let it grow
/// down from there, and in a wrapping row it goes to the next line when this one has no room.
pub(crate) fn column<R>(
    ui: &mut Ui,
    width: f32,
    content: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    let layout = *ui.layout();
    let down = egui::Layout::top_down(egui::Align::Min);
    if layout.main_dir() != egui::Direction::LeftToRight
        || layout.vertical_align() == egui::Align::Max
    {
        return ui.allocate_ui_with_layout(egui::vec2(width, 0.0), down, content);
    }
    wrap_for(ui, width);
    let rect = Rect::from_min_size(ui.cursor().min, egui::vec2(width, 0.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(down));
    let inner = content(&mut child);
    let used = child.min_rect();
    ui.advance_cursor_after_rect(used);
    let response = ui.interact(used, child.unique_id(), egui::Sense::hover());
    egui::InnerResponse { inner, response }
}

/// `text` in `font`, its lines as tall as the theme's (RC-THEME-3.2): egui gives the style's extra
/// line spacing to plain strings only.
pub(crate) fn rich(theme: &Theme, text: impl Into<String>, font: FontId) -> RichText {
    RichText::new(text)
        .line_height(Some(theme.line_height(font.size)))
        .font(font)
}

/// [`rich`] in the font of the text around it.
pub(crate) fn rich_body(ui: &Ui, text: impl Into<String>) -> RichText {
    let font = egui::FontSelection::Default.resolve(ui.style());
    RichText::new(text).line_height(Some(Theme::of(ui).line_height(font.size)))
}

/// The `Ui` of the item `key` of a list. The ids of the widgets inside count from its own id, so
/// they stay (and with them focus, a held press and an open menu) while items before it come and
/// go; `id_salt` and `push_id` mix the item's place into them. `key` is unique within `ui`.
pub(crate) fn keyed(ui: &Ui, key: impl egui::AsIdSalt) -> egui::UiBuilder {
    egui::UiBuilder::new().scope_id(ui.scope_id().with(key))
}

/// A control's `response`, marked as egui marks one whose widget edited its value this pass
/// (RC-FIELD-1.11).
pub(crate) fn marked(mut response: Response, changed: bool) -> Response {
    if changed {
        response.mark_changed();
    }
    response
}

/// Adds `text` in `font` and `color`, wrapped to the width.
pub(crate) fn text(ui: &mut Ui, text: &str, font: FontId, color: Color32) -> Response {
    let text = rich(&Theme::of(ui), text, font).color(color);
    ui.add(egui::Label::new(text).wrap())
}

/// [`text`] cut to one line at the width.
pub(crate) fn text_cut(ui: &mut Ui, text: &str, font: FontId, color: Color32) -> Response {
    let text = rich(&Theme::of(ui), text, font).color(color);
    ui.add(egui::Label::new(text).truncate())
}

/// [`text`] at `size` in the muted color.
pub(crate) fn muted_text(ui: &mut Ui, text: &str, size: f32) -> Response {
    let theme = Theme::of(ui);
    let font = theme.font(size, rusty_theme::Weight::Regular);
    self::text(ui, text, font, theme.muted())
}

/// [`galley`], wrapped to `room` where the layout of `ui` wraps text (a column or a wrapping
/// row); one line in a plain row.
pub(crate) fn wrapping_galley(
    ui: &Ui,
    text: impl Into<WidgetText>,
    font: FontId,
    room: f32,
) -> Arc<Galley> {
    if ui.wrap_mode() == egui::TextWrapMode::Extend {
        return galley(ui, text, font);
    }
    text.into().into_galley(
        ui,
        Some(egui::TextWrapMode::Wrap),
        room.max(1.0),
        egui::FontSelection::FontId(font),
    )
}

#[cfg(feature = "conversation")]
/// Takes out the typing (text, keys, pastes) that came after the event at `index` this pass, so a
/// completion list's choice lands first and what was typed after it lands next pass, as a
/// browser handles the keys in order: Enter on a suggestion, then "and" typed before the next
/// frame, inserts the pill and then "and".
pub(crate) fn defer_typing_after(ui: &Ui, index: usize) -> Vec<egui::Event> {
    ui.input_mut(|input| {
        let rest = input.events.split_off((index + 1).min(input.events.len()));
        let mut deferred = Vec::new();
        for event in rest {
            if matches!(
                event,
                egui::Event::Text(_) | egui::Event::Key { .. } | egui::Event::Paste(_)
            ) {
                deferred.push(event);
            } else {
                input.events.push(event);
            }
        }
        deferred
    })
}

#[cfg(feature = "conversation")]
/// Puts typing [`defer_typing_after`] took out back before this pass's events.
pub(crate) fn replay_typing(ui: &Ui, deferred: &mut Vec<egui::Event>) {
    if deferred.is_empty() {
        return;
    }
    let events = std::mem::take(deferred);
    ui.input_mut(|input| {
        input.events.splice(0..0, events);
    });
}

/// Keeps the wheel from the views around a scrolling strip while the pointer is over it and its
/// content overflows along `axis` (0 across, 1 down), so reaching an end never scrolls the page
/// from under the pointer, as ui-components' scroll strip holds the wheel at both ends. Control
/// or Command with the wheel still reaches the page (zooming).
pub(crate) fn hold_strip_wheel<R>(
    ui: &Ui,
    strip: &egui::scroll_area::ScrollAreaOutput<R>,
    axis: usize,
) {
    let overflows = strip.content_size[axis] > strip.inner_rect.size()[axis] + 0.5;
    if overflows && layer::pointer_over(ui, strip.inner_rect) {
        ui.input_mut(|input| {
            if !(input.modifiers.ctrl || input.modifiers.command) {
                input.smooth_scroll_delta = egui::Vec2::ZERO;
            }
        });
    }
}

/// The flag at `at` of a list kept beside another, false past its end.
pub(crate) fn flag(flags: &[bool], at: usize) -> bool {
    flags.get(at).copied().unwrap_or(false)
}

/// Sets the flag at `at` of a list kept beside another; past its end it changes nothing.
pub(crate) fn set_flag(flags: &mut [bool], at: usize, value: bool) {
    if let Some(slot) = flags.get_mut(at) {
        *slot = value;
    }
}

/// Appends formatted text to `out`, as `write!` does. Writing to a `String` cannot fail: its
/// `fmt::Write` implementation always answers `Ok`, so there is no error to drop.
pub(crate) fn append(out: &mut String, args: std::fmt::Arguments<'_>) {
    #[expect(
        clippy::let_underscore_must_use,
        reason = "String's fmt::Write never returns an error"
    )]
    let _ = std::fmt::Write::write_fmt(out, args);
}
