//! Bubbles and messages: the parts of a conversation (`specs/CONVERSATION.md`).

use egui::{
    Align, Color32, Frame, InnerResponse, Layout, Margin, Rect, Response, Role, Stroke, Ui,
    UiBuilder, UiStackInfo, Vec2, pos2, vec2,
};
use rusty_theme::{Theme, Weight};

use crate::common::memory;
use crate::common::{galley, setters};

/// Which side of the conversation a bubble or message sits on (`data-align`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MessageAlign {
    /// The inline start, as for others' messages. The default.
    #[default]
    Start,
    /// The inline end, as for the reader's own messages.
    End,
}

/// A bubble's surface (`data-variant`), shadcn/ui's set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BubbleVariant {
    /// The message's own surface: the canvas.
    #[default]
    Default,
    /// A quiet filled surface.
    Secondary,
    /// A subdued surface.
    Muted,
    /// A wash of the accent color.
    Tinted,
    /// A border without a fill.
    Outline,
    /// Neither, as for an assistant's text.
    Ghost,
    /// A failed or refused message, in the danger color.
    Destructive,
}

impl BubbleVariant {
    /// Every variant.
    pub const ALL: [Self; 7] = [
        Self::Default,
        Self::Secondary,
        Self::Muted,
        Self::Tinted,
        Self::Outline,
        Self::Ghost,
        Self::Destructive,
    ];

    /// The variant's name, as labs print it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Secondary => "secondary",
            Self::Muted => "muted",
            Self::Tinted => "tinted",
            Self::Outline => "outline",
            Self::Ghost => "ghost",
            Self::Destructive => "destructive",
        }
    }

    /// Fill, border and text color.
    fn colors(self, theme: &Theme) -> (Color32, Color32, Color32) {
        let tokens = theme.tokens;
        let none = Color32::TRANSPARENT;
        match self {
            Self::Default => (theme.canvas(), none, theme.text()),
            Self::Secondary => (
                Theme::mix(theme.canvas(), theme.text(), tokens.tint_subtle),
                none,
                theme.text(),
            ),
            Self::Muted => (theme.surface(), none, theme.text()),
            Self::Tinted => (
                Theme::mix(theme.canvas(), theme.accent(), tokens.tint_subtle),
                none,
                theme.text(),
            ),
            Self::Outline => (none, theme.border(), theme.text()),
            Self::Ghost => (none, none, theme.text()),
            Self::Destructive => {
                let danger = tokens.danger.color();
                (
                    Theme::mix(theme.canvas(), danger, tokens.tint_subtle),
                    Theme::mix(none, danger, tokens.tint_border),
                    danger,
                )
            }
        }
    }
}

/// Marks a bubble's `Ui` for what draws inside it.
const BUBBLE_TAG: &str = "rusty-components/bubble";

/// Whether `ui` draws in a bubble, which is as wide as its content: running text there takes the
/// room of its words, not the whole line.
#[cfg(feature = "conversation")]
pub(crate) fn in_bubble(ui: &Ui) -> bool {
    let mut around = ui.stack().iter();
    around.any(|part| part.tags().contains(BUBBLE_TAG))
}

/// The edge of a bubble its reactions overlap (`data-side`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ReactionSide {
    /// The bottom edge. The default.
    #[default]
    Bottom,
    /// The top edge.
    Top,
}

/// A bubble: a rounded surface around one part of a message, as wide as its content up to 64
/// characters, on the start or end side (RC-BUBBLE-1).
#[must_use = "show it with `bubble.show(ui, ..)`"]
#[derive(Clone, Copy, Debug, Default)]
pub struct Bubble {
    variant: BubbleVariant,
    align: MessageAlign,
    reactions: Option<(ReactionSide, MessageAlign)>,
    fill: Option<Color32>,
}

impl Bubble {
    /// A default bubble on the start side.
    pub fn new() -> Self {
        Self::default()
    }

    /// Its surface.
    pub fn variant(mut self, variant: BubbleVariant) -> Self {
        self.variant = variant;
        self
    }

    /// A fill in place of the variant's, such as an embedded transcript's received wash.
    #[cfg(feature = "conversation")]
    pub(crate) fn fill(mut self, fill: Color32) -> Self {
        self.fill = Some(fill);
        self
    }

    /// Its side of the conversation.
    pub fn align(mut self, align: MessageAlign) -> Self {
        self.align = align;
        self
    }

    /// Where [`Bubble::show_with_reactions`] puts the reactions: overlapping `side`, 12 pixels
    /// in from `align` (bottom and end by default).
    pub fn reactions_at(mut self, side: ReactionSide, align: MessageAlign) -> Self {
        self.reactions = Some((side, align));
        self
    }

    /// Shows the bubble around `content`.
    pub fn show<R>(self, ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        crate::common::with_response(content, |content| self.show_dyn(ui, content))
    }

    /// [`Self::show`] without the content's type.
    fn show_dyn(self, ui: &mut Ui, content: &mut dyn FnMut(&mut Ui)) -> Response {
        let theme = Theme::of(ui);
        // max-inline-size: min(100%, 64ch).
        let ch = galley(ui, "0", theme.font(theme.tokens.font_size, Weight::Regular))
            .size()
            .x;
        let (fill, border, text) = self.variant.colors(&theme);
        let fill = self.fill.unwrap_or(fill);
        // padding: 8px 14px, none inline for ghost.
        let padding_x: i8 = if self.variant == BubbleVariant::Ghost {
            0
        } else {
            14
        };
        let chrome = 2.0 * f32::from(padding_x) + 2.0;
        let row = ui.available_rect_before_wrap();
        let max_width = row.width().min(64.0 * ch + chrome);
        // An end bubble is as wide as its content, which shows only once laid out: it starts
        // where last frame's width puts its end edge at the row's end.
        let id = ui.next_auto_id().with("bubble-width");
        let x = match self.align {
            MessageAlign::Start => row.min.x,
            MessageAlign::End => {
                let width: Option<f32> = memory::load(ui.ctx(), id);
                row.max.x - width.unwrap_or(max_width)
            }
        };
        let rect = Rect::from_min_size(pos2(x, row.min.y), vec2(max_width, f32::INFINITY));
        let builder = UiBuilder::new()
            .max_rect(rect)
            .ui_stack_info(UiStackInfo::default().with_tag(BUBBLE_TAG))
            .layout(Layout::top_down(Align::Min));
        let shown = ui.scope_builder(builder, |ui| {
            Frame::new()
                .fill(fill)
                .stroke(Stroke::new(1.0, border))
                .corner_radius(rusty_theme::radius(theme.tokens.radius_xl))
                .inner_margin(Margin::symmetric(padding_x, 8))
                .show(ui, |ui| {
                    ui.set_max_width((max_width - chrome).max(0.0));
                    ui.visuals_mut().override_text_color = Some(text);
                    content(ui);
                });
        });
        let response = shown.response;
        if self.align == MessageAlign::End {
            let width = response.rect.width();
            let before: Option<f32> = memory::load(ui.ctx(), id);
            if before.is_none_or(|before| (before - width).abs() > 0.5) {
                // A new bubble, or one whose text wrapped anew as its room changed (a side
                // panel resized), shows only in its place: the pass is laid out again by this
                // width, so its start edge never trails the row's end (RC-BUBBLE-1.3).
                ui.ctx()
                    .request_discard("an end bubble takes its place by its new width");
                memory::store(ui.ctx(), id, width);
                ui.ctx().request_repaint();
            }
        }
        response
    }

    /// Shows the bubble around `content`, with `reactions` (such as a reaction bar) in a pill
    /// that overlaps one edge; the bubble keeps 12 pixels of room there so the pill covers no
    /// text (RC-BUBBLE-1.2).
    pub fn show_with_reactions<R>(
        self,
        ui: &mut Ui,
        content: impl FnOnce(&mut Ui) -> R,
        reactions: impl FnOnce(&mut Ui),
    ) -> InnerResponse<R> {
        let (side, align) = self
            .reactions
            .unwrap_or((ReactionSide::Bottom, MessageAlign::End));
        // margin-block: 12px on the reactions' side.
        if side == ReactionSide::Top {
            ui.add_space(12.0);
        }
        let response = self.show(ui, content);
        if side == ReactionSide::Bottom {
            ui.add_space(12.0);
        }
        let theme = Theme::of(ui);
        let bubble = response.response.rect;
        // inset-block: -14px; min-block-size: 20px.
        let top = match side {
            ReactionSide::Bottom => bubble.max.y + 14.0 - 20.0,
            ReactionSide::Top => bubble.min.y - 14.0,
        };
        // inset-inline: 12px. An end pill is placed by last frame's width.
        let id = response.response.id.with("reactions-width");
        let last: f32 = memory::load(ui.ctx(), id).unwrap_or(0.0);
        let x = match align {
            MessageAlign::Start => bubble.min.x + 12.0,
            MessageAlign::End => bubble.max.x - 12.0 - last,
        };
        // padding: 0 6px; min-block-size: 20px; gap: 4px.
        let room = Rect::from_min_size(pos2(x + 6.0, top), vec2(bubble.width(), 20.0));
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(room)
                .layout(Layout::left_to_right(Align::Center)),
        );
        let background = child.painter().add(egui::Shape::Noop);
        child.spacing_mut().item_spacing.x = 4.0;
        child.style_mut().override_font_id =
            Some(theme.font(theme.tokens.font_size_sm, Weight::Regular));
        reactions(&mut child);
        let content = child.min_rect();
        let pill = Rect::from_min_max(
            pos2(x, top),
            pos2(
                content.max.x.max(x + 6.0) + 6.0,
                top + content.height().max(20.0),
            ),
        );
        child.painter().set(
            background,
            egui::epaint::RectShape::new(
                pill,
                rusty_theme::radius(theme.tokens.radius_full.min(127.0)),
                theme.raised(),
                Stroke::new(1.0, theme.border()),
                egui::StrokeKind::Inside,
            ),
        );
        if (pill.width() - last).abs() > 0.5 {
            if align == MessageAlign::End {
                ui.ctx()
                    .request_discard("an end reactions pill takes its place by its new width");
            }
            memory::store(ui.ctx(), id, pill.width());
            ui.ctx().request_repaint();
        }
        response
    }
}

/// Stacks consecutive bubbles of one message, 4 pixels apart (RC-BUBBLE-1.2).
pub fn bubble_group<R>(ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    stack(ui, 4.0, content)
}

/// Stacks consecutive messages of one author, 8 pixels apart (RC-MESSAGE-1.2).
pub fn message_group<R>(ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    stack(ui, 8.0, content)
}

fn stack<R>(ui: &mut Ui, gap: f32, content: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    crate::common::with_response(content, |content| {
        let builder = UiBuilder::new().layout(Layout::top_down(Align::Min));
        let shown = ui.scope_builder(builder, |ui| {
            ui.spacing_mut().item_spacing.y = gap;
            content(ui);
        });
        shown.response
    })
}

/// Caller content drawn later, such as a message's footer.
type Slot<'a> = Box<dyn FnOnce(&mut Ui) + 'a>;

/// A message: an article named by the caller, with an optional avatar beside its content at
/// the content's end edge, a header over the body and a footer under it (RC-MESSAGE-1).
#[must_use = "show it with `message.show(ui, ..)`"]
pub struct Message<'a> {
    name: String,
    align: MessageAlign,
    avatar: Option<String>,
    header: Option<String>,
    footer: Option<Slot<'a>>,
    streaming: bool,
}

impl<'a> Message<'a> {
    /// A message named `name`, such as "Message from Ada".
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            align: MessageAlign::Start,
            avatar: None,
            header: None,
            footer: None,
            streaming: false,
        }
    }

    setters! {
        /// Its side of the conversation; an end-aligned message puts its avatar on the end side.
        align(align: MessageAlign) = align;
        /// The author's initials in a round avatar slot.
        avatar(initials: impl Into<String>) = Some(initials.into());
        /// The author's name, the time or other metadata before the body, muted.
        header(header: impl Into<String>) = Some(header.into());
        /// Metadata or actions after the body, such as copy and retry buttons.
        footer(footer: impl FnOnce(&mut Ui) + 'a) = Some(Box::new(footer));
        /// Marks the article busy while its content streams in.
        streaming(streaming: bool) = streaming;
    }

    /// Shows the message with `body` as its content.
    pub fn show<R>(self, ui: &mut Ui, body: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        crate::common::with_response(body, |body| self.show_dyn(ui, body))
    }

    /// [`Self::show`] without the body's type.
    fn show_dyn(self, ui: &mut Ui, body: &mut dyn FnMut(&mut Ui)) -> Response {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let builder = UiBuilder::new()
            .accessibility_role(Role::Article)
            .accessibility_label(self.name.clone());
        crate::common::access::scope(ui, builder, |ui| {
            if self.streaming {
                crate::common::access::accesskit_node(
                    ui.ctx(),
                    ui.unique_id(),
                    &mut egui::accesskit::Node::set_busy,
                );
            }
            // min-inline-size and min-block-size: 28px; gap: 8px.
            let avatar = 28.0;
            let gap = 8.0;
            let full = ui.available_rect_before_wrap();
            let room = if self.avatar.is_some() {
                avatar + gap
            } else {
                0.0
            };
            let content_rect = match self.align {
                MessageAlign::Start => Rect::from_min_max(
                    pos2(full.min.x + room, full.min.y),
                    pos2(full.max.x, full.max.y),
                ),
                MessageAlign::End => {
                    Rect::from_min_max(full.min, pos2(full.max.x - room, full.max.y))
                }
            };
            let cross = match self.align {
                MessageAlign::Start => Align::Min,
                MessageAlign::End => Align::Max,
            };
            let content = ui.scope_builder(
                UiBuilder::new()
                    .max_rect(content_rect)
                    .layout(Layout::top_down(cross)),
                |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    if self.avatar.is_some() {
                        ui.set_min_height(avatar);
                    }
                    if let Some(header) = &self.header {
                        ui.label(
                            crate::common::rich(
                                &theme,
                                header,
                                theme.font(tokens.font_size_sm, Weight::Medium),
                            )
                            .color(theme.muted()),
                        );
                    }
                    body(ui);
                    if let Some(footer) = self.footer {
                        // `.ui-message__footer { gap: 4px }`, against the end edge for an end
                        // message. Laid out left to right after last frame's spare room, so the
                        // items keep their order (a right-to-left row would reverse them).
                        let width_id = ui.unique_id().with("footer-width");
                        let end = self.align == MessageAlign::End;
                        let room = ui.available_width();
                        let last: Option<f32> =
                            crate::common::memory::recall_drawn(ui.ctx(), width_id);
                        // Items that fit on one line are laid out on it, measured exactly; a
                        // footer wider than the message wraps, its texts too.
                        let fits = last.is_none_or(|last| last <= room);
                        let spare = match last {
                            Some(last) if end && fits => room - last,
                            Some(_) | None => 0.0,
                        };
                        let layout = if fits {
                            Layout::left_to_right(Align::Center)
                        } else {
                            Layout::left_to_right(Align::Center).with_main_wrap(true)
                        };
                        ui.allocate_ui_with_layout(vec2(room, 0.0), layout, |ui| {
                            ui.spacing_mut().item_spacing = Vec2::splat(4.0);
                            if fits {
                                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                            }
                            // An end footer not measured yet stays hidden for its first frame,
                            // rather than flash at the start edge; discarding the pass instead
                            // would replay its input, and run a press in the footer twice.
                            if end && last.is_none() {
                                ui.set_invisible();
                            }
                            ui.add_space(spare);
                            let start = ui.cursor().min.x;
                            footer(ui);
                            // A wrapping row claims its whole width, so it keeps the width the
                            // footer took on one line: it wraps until the message is that wide,
                            // or its items came out on one line again, a point within the room.
                            let line = ui.cursor().min.x - 4.0 - start;
                            let one_line = ui.min_rect().height() <= ui.cursor().height() + 0.5;
                            let used = match last {
                                Some(_) if !fits && one_line && line + 1.0 <= room => line,
                                Some(last) if !fits => last,
                                Some(_) | None => ui.min_rect().right() - start,
                            };
                            crate::common::memory::keep_drawn(ui.ctx(), width_id, used);
                            // The next frame places an end footer, and wraps one that ran past
                            // the message.
                            let moved = last.is_none_or(|last| (last - used).abs() > 0.5);
                            if moved && (end || used > room) {
                                ui.ctx().request_repaint();
                            }
                        });
                    }
                },
            );
            if let Some(initials) = &self.avatar {
                let bottom = content.response.rect.max.y;
                let x = match self.align {
                    MessageAlign::Start => full.min.x,
                    MessageAlign::End => full.max.x - avatar,
                };
                let rect = Rect::from_min_size(pos2(x, bottom - avatar), Vec2::splat(avatar));
                let painter = ui.painter();
                painter.circle_filled(rect.center(), avatar / 2.0, theme.surface());
                let text = galley(
                    ui,
                    initials.as_str(),
                    theme.font(tokens.font_size_sm, Weight::Regular),
                );
                painter.galley(rect.center() - text.size() / 2.0, text, theme.muted());
                ui.expand_to_include_rect(rect);
            }
        })
        .response
    }
}
